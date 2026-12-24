import { OnScreenKeyboard } from "./osk.js";
import { sfx } from "./sfx.js";

const invoke = window.__TAURI__?.core?.invoke;
const listen = window.__TAURI__?.event?.listen;
const convertFileSrc = window.__TAURI__?.core?.convertFileSrc || ((p) => p);
const isTauri = Boolean(invoke);

const imgUrl = (p) => {
  if (!p) return "";
  if (/^(https?|file|data|asset):/.test(p)) return p;
  return convertFileSrc(p);
};

const fmtTime = (sec) => {
  const s = Math.max(0, Math.floor(sec || 0));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
};

const $ = (id) => document.getElementById(id);

const state = {
  mode: "gaming",
  profile: "pc",
  tab: "games",
  filter: "all",
  games: [],
  media: [],
  protonTools: [{ id: "", label: "Auto" }],
  protonByApp: {},
  protonBusy: false,
  protonModalOpen: false,
  selectedId: null,
  gamescope: false,
  cursor: false,
  controllers: [],
  session: null,
  sf: { available: false, playing: false, title: "", artist: "", art_url: "", position_sec: 0, duration_sec: 0, volume: 1 },
  sfResults: [],
  sfResultsQuery: "",
  sfResultsLoaded: false,
  overlayOpen: false,
  inputLayout: "pc",
  downloads: { disks: [], items: [], loaded: false },
  steamCatalog: [],
  steamCatalogQuery: "",
  steamCatalogLoaded: false,
};

let lastInputAt = 0;
let launching = false;
let launchTimer = null;
let launchStartedAt = 0;
let launchHideTimer = null;
let toastTimer = null;
let confirmSfxAt = 0;

function playConfirm() {
  const now = Date.now();
  if (now - confirmSfxAt < 70) return;
  confirmSfxAt = now;
  sfx.confirm();
}

function showLaunchScreen(title, coverPath, phaseText = "Preparando lanzamiento...") {
  const el = $("launch-screen");
  if (!el) return;
  clearTimeout(launchHideTimer);
  $("launch-title").textContent = `Iniciando ${title}`;
  $("launch-phase").textContent = phaseText;
  const cover = imgUrl(coverPath);
  const bg = $("launch-bg");
  const img = $("launch-cover");
  if (cover) {
    bg.style.backgroundImage = `url("${cover}")`;
    img.src = cover;
    img.classList.remove("hidden");
  } else {
    bg.style.backgroundImage = "none";
    img.classList.add("hidden");
  }
  launchStartedAt = Date.now();
  $("launch-elapsed").textContent = "0s";
  clearInterval(launchTimer);
  launchTimer = setInterval(() => {
    const secs = Math.max(0, Math.floor((Date.now() - launchStartedAt) / 1000));
    $("launch-elapsed").textContent = `${secs}s`;
  }, 500);
  el.classList.remove("hidden");
}

function updateLaunchPhase(phaseText) {
  const el = $("launch-phase");
  if (el) el.textContent = phaseText;
}

function hideLaunchScreen() {
  clearInterval(launchTimer);
  clearTimeout(launchHideTimer);
  const el = $("launch-screen");
  if (el) el.classList.add("hidden");
}
function toast(msg, ms = 2600) {
  const el = $("toast");
  el.textContent = msg;
  el.classList.remove("hidden");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.add("hidden"), ms);
}

async function call(cmd, args = {}) {
  if (!isTauri) {
    toast(`[preview] ${cmd}`);
    return null;
  }
  try {
    return await invoke(cmd, args);
  } catch (err) {
    toast(`Error: ${err}`, 4000);
    return null;
  }
}

const osk = new OnScreenKeyboard({
  onEnter: (text) => {
    const value = text ? text.trim() : "";
    if (osk.targetInput?.id === "dl-query") searchSteamCatalog(value, true);
    else searchTracks(value, true);
  },
  onClose: () => {},
});

function setTab(tab) {
  const changed = state.tab !== tab;
  if (changed) sfx.tab();
  state.tab = tab;
  document.body.dataset.tab = tab;
  document.querySelectorAll(".tab").forEach((b) => {
    const on = b.dataset.tab === tab;
    b.classList.toggle("active", on);
    b.setAttribute("aria-selected", String(on));
  });
  document.querySelectorAll(".view").forEach((v) => {
    v.classList.toggle("active", v.dataset.view === tab);
  });
  if (tab === "music" && !state.sfResultsLoaded) {
    searchTracks("", false);
  }
  if (tab === "downloads") {
    loadDownloads();
    if (!state.steamCatalogLoaded) {
      searchSteamCatalog($("dl-query")?.value.trim() || "");
    }
  }
  requestAnimationFrame(() => focusPrimaryForTab());
}

function primaryForTab(tab = state.tab) {
  if (tab === "games") {
    return (
      document.querySelector(`.game-tile[data-id="${state.selectedId}"]`) ||
      document.querySelector("#view-games .game-tile") ||
      $("btn-play")
    );
  }
  if (tab === "media") {
    return document.querySelector("#view-media .media-tile") || document.querySelector("#media-grid button");
  }
  if (tab === "music") return $("sf-play-btn");
  if (tab === "modes") {
    return (
      document.querySelector("#view-modes .mode-tile.active") ||
      document.querySelector("#view-modes .mode-tile")
    );
  }
  if (tab === "downloads") return $("btn-open-steam-dl");
  return null;
}

function focusPrimaryForTab() {
  if (state.overlayOpen) return;
  focusEl(primaryForTab());
}

function syncOverlaySessionUi() {
  const resumeBtn = document.querySelector('[data-ov="resume"]');
  if (resumeBtn) {
    resumeBtn.textContent = state.session ? `Volver a ${state.session.title}` : "Volver a consola";
  }
  const badge = $("ov-game-badge");
  const titleEl = $("ov-game-title");
  const inGame = Boolean(state.overlayOpen && state.session);
  document.body.classList.toggle("in-game-overlay", inGame);
  if (badge) badge.classList.toggle("hidden", !inGame);
  if (titleEl && state.session) titleEl.textContent = state.session.title;
}

function setOverlay(open) {
  const wasOpen = state.overlayOpen;
  if (open && !wasOpen) sfx.overlayOpen();
  else if (!open && wasOpen) sfx.overlayClose();
  state.overlayOpen = open;
  if (open) hideLaunchScreen();
  $("overlay").classList.toggle("hidden", !open);
  syncOverlaySessionUi();
  if (isTauri) invoke("set_overlay_open", { open }).catch(() => {});
  if (open) focusEl($("overlay").querySelector(".ov-item"));
  else focusPrimaryForTab();
}

function resumeFromOverlay() {
  setOverlay(false);
  if (state.session) call("focus_game");
}

function updateGlyphs(layout) {
  state.inputLayout = layout || "pc";
  const map =
    layout === "ps"
      ? { ok: "✕", back: "○", tab: "L1 / R1", gs: "□", menu: "PS / Share+Options" }
      : layout === "xbox"
        ? { ok: "A", back: "B", tab: "LB / RB", gs: "X", menu: "Guide / View+Menu" }
        : { ok: "Enter", back: "Esc", tab: "Tab", gs: "X", menu: "F10" };
  document.querySelectorAll("[data-g]").forEach((el) => {
    el.textContent = map[el.dataset.g] || el.textContent;
  });
}

const PROFILE_ICONS = {
  pc: '<svg class="icon-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="2" y="3" width="20" height="14" rx="2"/><line x1="8" y1="21" x2="16" y2="21"/><line x1="12" y1="17" x2="12" y2="21"/></svg>',
  tv: '<svg class="icon-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="2" y="4" width="20" height="14" rx="2"/><line x1="7" y1="21" x2="17" y2="21"/></svg>',
  mobile: '<svg class="icon-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="6" y="2" width="12" height="20" rx="2.5"/><line x1="12" y1="18" x2="12.01" y2="18"/></svg>',
};

function renderProfile() {
  const p = state.profile === "tv" || state.profile === "mobile" ? state.profile : "pc";
  state.profile = p;
  document.documentElement.dataset.profile = p;
  document.body.dataset.profile = p;
  const label = p === "tv" ? "TV" : p === "mobile" ? "MÓVIL" : "PC";
  const txt = $("txt-profile");
  if (txt) txt.textContent = label;
  const ico = $("ico-profile");
  if (ico) ico.innerHTML = PROFILE_ICONS[p];
  const ov = $("ov-profile");
  if (ov) ov.textContent = label;
  document.querySelectorAll("#view-modes [data-profile]").forEach((b) => {
    b.classList.toggle("active", b.dataset.profile === p);
  });
}

function renderModes() {
  document.querySelectorAll("#view-modes [data-mode]").forEach((b) => {
    b.classList.toggle("active", b.dataset.mode === state.mode);
  });
}

function renderControllers() {
  const dots = $("ctrl-dots");
  dots.innerHTML = "";
  const count = state.controllers.length;
  for (let i = 0; i < 4; i++) {
    const d = document.createElement("span");
    d.className = `ctrl-dot${i < count ? " on" : ""}`;
    dots.appendChild(d);
  }
}

function renderSession() {
  const active = Boolean(state.session);
  $("hero-session").classList.toggle("hidden", !active);
  $("btn-close-session").classList.toggle("hidden", !active);
  $("ov-close-session").classList.toggle("hidden", !active);
  if (active) $("hero-session").textContent = `Activo: ${state.session.title}`;
}

function selectedGame() {
  return state.games.find((g) => g.id === state.selectedId) || null;
}

function renderHero() {
  const g = selectedGame();
  const bg = $("hero-bg");
  if (!g) {
    $("hero-title").textContent = "Sin juegos";
    $("hero-sub").textContent = "Añade juegos en Steam, Dolphin, Epic o config.toml.";
    $("hero-source").textContent = "LIBRERÍA";
    $("hero-state").textContent = "Vacía";
    $("btn-play").disabled = true;
    bg.style.backgroundImage = "";
    return;
  }

  $("hero-source").textContent = g.source.toUpperCase();
  $("hero-state").textContent = g.installed ? "Instalado" : "No instalado";
  $("hero-state").classList.toggle("missing", !g.installed);
  $("hero-title").textContent = g.title;
  $("hero-sub").textContent =
    g.source === "steam"
      ? `Steam App ${g.app_id || ""}`
      : g.source === "dolphin"
        ? `ROM · ${g.rom_path || ""}`
        : g.exec;
  $("btn-play").disabled = !g.installed;
  $("txt-gs").textContent = state.gamescope ? "ON" : "OFF";

  const pBtn = $("btn-proton");
  const pTxt = $("txt-proton");
  if (pBtn && pTxt) {
    const isSteam = g.source === "steam" && Boolean(g.app_id);
    pBtn.classList.toggle("hidden", !isSteam);
    if (isSteam) {
      const curId = state.protonByApp[g.app_id];
      if (curId === undefined) {
        pTxt.textContent = "...";
        refreshAppProton(g.app_id);
      } else {
        pTxt.textContent = protonLabelFor(curId);
      }
    }
  }

  const art = imgUrl(g.hero || g.cover);
  bg.style.backgroundImage = art ? `url("${art}")` : "";
}

function renderShelf() {
  const shelf = $("games-shelf");
  shelf.innerHTML = "";
  const list = state.games.filter((g) => state.filter === "all" || g.source === state.filter);

  if (list.length === 0) {
    const empty = document.createElement("div");
    empty.style.cssText = "color: var(--muted); padding: 2rem 0.5rem;";
    empty.textContent = "No hay juegos en esta fuente.";
    shelf.appendChild(empty);
    return;
  }

  for (const g of list) {
    const btn = document.createElement("button");
    const cover = imgUrl(g.cover);
    btn.className = `game-tile${g.id === state.selectedId ? " selected" : ""}${cover ? "" : " no-cover"}`;
    btn.dataset.id = g.id;
    btn.setAttribute("role", "option");
    btn.setAttribute("aria-selected", String(g.id === state.selectedId));

    if (cover) {
      const img = document.createElement("img");
      img.src = cover;
      img.alt = g.title;
      img.loading = "lazy";
      btn.appendChild(img);
    } else {
      const fb = document.createElement("div");
      fb.className = "game-tile-fallback";
      fb.innerHTML = `<span>${g.source}</span><strong></strong>`;
      fb.querySelector("strong").textContent = g.title;
      btn.appendChild(fb);
    }

    if (!g.installed) {
      const b = document.createElement("span");
      b.className = "tile-badge";
      b.textContent = "FALTA";
      btn.appendChild(b);
    }

    const cap = document.createElement("div");
    cap.className = "game-tile-cap";
    cap.innerHTML = `<div></div><small>${g.source}</small>`;
    cap.querySelector("div").textContent = g.title;
    btn.appendChild(cap);

    btn.addEventListener("mouseenter", () => {
      if (Date.now() - lastInputAt < 1500) return;
      if (state.selectedId !== g.id) selectGame(g.id, false);
    });
    btn.addEventListener("focus", () => selectGame(g.id, false));
    btn.addEventListener("click", () => {
      if (state.selectedId === g.id) launchSelected();
      else selectGame(g.id, true);
    });

    shelf.appendChild(btn);
  }
}

function selectGame(id, scroll = false) {
  const g = state.games.find((x) => x.id === id);
  if (!g) return;
  const changed = state.selectedId !== id;
  state.selectedId = id;
  if (changed) sfx.move();
  state.gamescope = Boolean(g.use_gamescope);
  renderHero();
  document.querySelectorAll(".game-tile").forEach((el) => {
    const sel = el.dataset.id === id;
    el.classList.toggle("selected", sel);
    el.setAttribute("aria-selected", String(sel));
    if (sel && scroll) el.scrollIntoView({ behavior: "smooth", inline: "center", block: "nearest" });
  });
}

const MEDIA_EMBLEMS = {
  youtube: `
    <svg viewBox="0 0 96 96" fill="none" aria-hidden="true">
      <rect x="7" y="22" width="82" height="56" rx="18" fill="#ff2b2b"/>
      <polygon points="41,35 41,61 63,48" fill="#ffffff"/>
    </svg>`,
  crunchyroll: `
    <svg viewBox="0 0 96 96" fill="none" aria-hidden="true">
      <circle cx="48" cy="48" r="33" stroke="#f97316" stroke-width="10" stroke-linecap="round" stroke-dasharray="168 40" transform="rotate(-38 48 48)"/>
      <circle cx="48" cy="48" r="12" fill="#fb923c"/>
      <circle cx="43.5" cy="43.5" r="4" fill="#ffffff" fill-opacity=".9"/>
    </svg>`,
  netflix: `
    <svg viewBox="0 0 96 96" fill="none" aria-hidden="true">
      <path d="M25 16h13v64H25z" fill="#e50914"/>
      <path d="M58 16h13v64H58z" fill="#b20710"/>
      <path d="M25 16h13l33 64H58z" fill="#ff2d3f"/>
    </svg>`,
};

function renderMedia() {
  const grid = $("media-grid");
  grid.innerHTML = "";
  const badges = {
    youtube: "Sin anuncios · SponsorBlock · Joystick nativo",
    crunchyroll: "Web Kiosk · Cursor por mando automático",
    netflix: "Web Kiosk · Cursor por mando automático",
  };
  for (const app of state.media) {
    const btn = document.createElement("button");
    btn.className = "media-tile";
    btn.dataset.media = app.id;
    const emblem = MEDIA_EMBLEMS[app.id] || "";
    btn.innerHTML = `
      <span class="meta-tag">${app.kind === "native" ? "NATIVA" : "WEB KIOSK"}</span>
      ${emblem ? `<div class="media-emblem" aria-hidden="true">${emblem}</div>` : ""}
      <div><h2></h2><p></p></div>
    `;
    btn.querySelector("h2").textContent = app.title;
    btn.querySelector("p").textContent = badges[app.id] || app.exec;
    btn.addEventListener("click", () => launchMedia(app.id, app.title));
    grid.appendChild(btn);
  }
}

const PREVIEW_DOWNLOADS = {
  disks: [
    { label: "SSD Principal", mount: "/", free_gb: 312.4, total_gb: 1000 },
    { label: "Biblioteca Juegos", mount: "/mnt/games", free_gb: 842.1, total_gb: 2000 },
  ],
  downloads: [
    { name: "Hades II", app_id: "1145350", progress: 64, downloaded_gb: 8.4, total_gb: 13.0, state: "downloading" },
    { name: "Balatro", app_id: "2379780", progress: 100, downloaded_gb: 0.3, total_gb: 0.3, state: "installed" },
    { name: "Cyberpunk 2077", app_id: "1091500", progress: 100, downloaded_gb: 72.9, total_gb: 72.9, state: "installed" },
  ],
};

function normalizeDownloads(payload) {
  let disks = [];
  let items = [];
  if (Array.isArray(payload)) {
    items = payload;
  } else if (payload && typeof payload === "object") {
    disks = payload.disks || payload.drives || [];
    if (Array.isArray(payload.downloads)) items = payload.downloads;
    else if (Array.isArray(payload.items)) items = payload.items;
    else if (Array.isArray(payload.games)) items = payload.games;
    else {
      for (const key of ["active", "installed", "downloading", "installed_games"]) {
        if (Array.isArray(payload[key])) items = items.concat(payload[key]);
      }
    }
  }
  return {
    disks: Array.isArray(disks) ? disks : [],
    items: Array.isArray(items) ? items : [],
  };
}

function fmtGb(value) {
  const n = Number(value);
  if (!Number.isFinite(n)) return "0";
  return n >= 100 ? Math.round(n).toString() : n.toFixed(1).replace(/\.0$/, "");
}

function renderDownloads(disks, items) {
  const disksEl = $("dl-disks");
  const listEl = $("dl-list");
  if (!disksEl || !listEl) return;

  disksEl.innerHTML = "";
  if (!disks.length) {
    const empty = document.createElement("div");
    empty.className = "dl-empty";
    empty.textContent = "No se encontraron discos disponibles.";
    disksEl.appendChild(empty);
  } else {
    for (const d of disks) {
      const total = Math.max(0, Number(d.total_gb ?? d.total ?? 0));
      const free = Math.max(0, Number(d.free_gb ?? d.free ?? 0));
      const used = Math.max(0, total - free);
      const usedPct = total > 0 ? Math.min(100, Math.round((used / total) * 100)) : 0;
      const card = document.createElement("div");
      card.className = "dl-disk";
      card.innerHTML = `
        <div class="dl-disk-top">
          <span class="dl-disk-label"></span>
          <span class="dl-disk-pct tabular-nums">${usedPct}% usado</span>
        </div>
        <div class="dl-disk-meta tabular-nums"><strong>${fmtGb(free)} GB</strong> libres de ${fmtGb(total)} GB</div>
        <div class="dl-bar"><div class="dl-fill" style="width:${usedPct}%"></div></div>
      `;
      card.querySelector(".dl-disk-label").textContent = d.label || d.mount || d.name || "Disco";
      disksEl.appendChild(card);
    }
  }

  listEl.innerHTML = "";
  if (!items.length) {
    const empty = document.createElement("div");
    empty.className = "dl-empty";
    empty.textContent = "No hay descargas activas ni juegos instalados.";
    listEl.appendChild(empty);
    return;
  }

  for (const it of items) {
    const stateText = String(it.state ?? it.status ?? "").toLowerCase();
    const bytesTotal = Math.max(0, Number(it.bytes_to_download ?? 0) / 1073741824);
    const bytesDone = Math.max(0, Number(it.bytes_downloaded ?? 0) / 1073741824);
    const explicitInstalled =
      it.installed === true ||
      it.downloading === false ||
      /install|complete|ready|instalad/.test(stateText);
    const explicitlyActive =
      it.active === true ||
      it.downloading === true ||
      /download|descarg|paus|queue|verif/.test(stateText);
    const installed = explicitlyActive ? false : explicitInstalled || it.active === false;
    const total = Math.max(0, Number(it.total_gb ?? it.size_gb ?? it.total ?? bytesTotal) || 0);
    const rawDownloaded = Number(it.downloaded_gb ?? it.download_gb ?? it.downloaded ?? bytesDone);
    const downloaded = Math.max(
      0,
      Number.isFinite(rawDownloaded) ? rawDownloaded : installed ? total : 0
    );
    let progress = Number(it.progress ?? it.percent ?? it.pct ?? it.progress_pct);
    if (!Number.isFinite(progress)) {
      progress = total > 0 ? (downloaded / total) * 100 : 0;
    }
    progress = Math.max(0, Math.min(100, installed ? Math.max(progress, 100) : progress));
    const shownDownloaded = installed ? total : downloaded;

    const row = document.createElement("div");
    row.className = "dl-item";
    row.innerHTML = `
      <div class="dl-item-main">
        <div class="dl-item-name"></div>
        <div class="dl-item-id tabular-nums"></div>
      </div>
      <div class="dl-item-progress">
        <div class="dl-bar"><div class="dl-fill${installed ? " installed" : ""}" style="width:${progress}%"></div></div>
        <div class="dl-item-progress-row tabular-nums">
          <span class="dl-pct">${Math.round(progress)}%</span>
          <span class="dl-gb">${fmtGb(shownDownloaded)} / ${fmtGb(total)} GB</span>
        </div>
      </div>
      <span class="dl-status${installed ? " installed" : ""}"></span>
    `;
    row.querySelector(".dl-item-name").textContent = it.name || it.title || "Juego";
    row.querySelector(".dl-item-id").textContent = `App ID ${it.app_id ?? it.appid ?? it.id ?? "—"}`;
    row.querySelector(".dl-status").textContent = installed ? "Instalado" : "Descargando";
    listEl.appendChild(row);
  }
}

const PREVIEW_CATALOG = [
  { app_id: "1145350", name: "Hades II", cover_url: "", installed: false, in_library: true },
  { app_id: "1245620", name: "ELDEN RING", cover_url: "", installed: false, in_library: true },
  { app_id: "1091500", name: "Cyberpunk 2077", cover_url: "", installed: true, in_library: true },
  { app_id: "413150", name: "Stardew Valley", cover_url: "", installed: false, in_library: false },
];

async function loadDownloads() {
  const listEl = $("dl-list");
  const disksEl = $("dl-disks");
  if (!listEl || !disksEl) return;
  if (!state.downloads.loaded) {
    listEl.innerHTML = '<div class="dl-empty">Cargando descargas de Steam...</div>';
    disksEl.innerHTML = "";
  }
  const res = await call("list_steam_downloads");
  const payload = isTauri ? res : PREVIEW_DOWNLOADS;
  const { disks, items } = normalizeDownloads(payload);
  state.downloads = { disks, items, loaded: true };
  renderDownloads(disks, items);
}

function renderSteamCatalog(items, query = "") {
  const el = $("dl-catalog");
  if (!el) return;
  el.innerHTML = "";
  if (!items.length) {
    const empty = document.createElement("div");
    empty.className = "dl-empty";
    empty.textContent = query
      ? `Sin resultados en Steam para «${query}».`
      : "No hay juegos de Steam pendientes de instalar.";
    el.appendChild(empty);
    return;
  }
  for (const it of items) {
    const card = document.createElement("div");
    card.className = "dl-cat-card";

    const cover = document.createElement("div");
    cover.className = "dl-cat-cover";
    const coverSrc = imgUrl(it.cover_url || it.header_url || it.cover || "");
    const showFallback = () => {
      cover.innerHTML = "<span>STEAM</span>";
    };
    if (coverSrc) {
      const img = document.createElement("img");
      img.src = coverSrc;
      img.alt = "";
      img.loading = "lazy";
      img.addEventListener("error", showFallback);
      cover.appendChild(img);
    } else {
      showFallback();
    }

    const meta = document.createElement("div");
    meta.className = "dl-cat-meta";
    const name = document.createElement("strong");
    name.textContent = it.name || `App ${it.app_id ?? ""}`;
    name.title = name.textContent;
    meta.appendChild(name);

    const badges = document.createElement("div");
    badges.className = "dl-cat-badges";
    const installed = Boolean(it.installed);
    const owned = Boolean(it.in_library ?? it.owned);
    if (owned) {
      const b = document.createElement("span");
      b.className = "dl-badge owned";
      b.textContent = "EN TU BIBLIOTECA";
      badges.appendChild(b);
    }
    if (installed) {
      const b = document.createElement("span");
      b.className = "dl-badge installed";
      b.textContent = "INSTALADO";
      badges.appendChild(b);
    }
    if (!owned && !installed) {
      const b = document.createElement("span");
      b.className = "dl-badge";
      b.textContent = "CATÁLOGO STEAM";
      badges.appendChild(b);
    }
    meta.appendChild(badges);

    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "cta-primary dl-cat-install";
    btn.textContent = installed ? "Instalado" : "Instalar";
    btn.disabled = installed;
    btn.addEventListener("click", () => triggerSteamInstall(it));

    card.append(cover, meta, btn);
    el.appendChild(card);
  }
}

async function searchSteamCatalog(query = "", focusFirst = false) {
  const el = $("dl-catalog");
  if (!el) return;
  const q = (query || "").trim();
  state.steamCatalogQuery = q;
  state.steamCatalogLoaded = true;
  el.innerHTML = '<div class="dl-empty">Buscando en Steam...</div>';
  const res = await call("search_steam_catalog", { query: q });
  let items = [];
  if (isTauri) {
    if (res === null) {
      el.innerHTML = '<div class="dl-empty">No se pudo consultar el catálogo de Steam.</div>';
      return;
    }
    items = Array.isArray(res) ? res : [];
  } else {
    const ql = q.toLowerCase();
    items = PREVIEW_CATALOG.filter((it) => {
      if (!q) return !it.installed;
      return it.name.toLowerCase().includes(ql);
    });
  }
  state.steamCatalog = items;
  renderSteamCatalog(items, q);
  if (focusFirst && state.tab === "downloads" && !state.overlayOpen) {
    requestAnimationFrame(() => {
      const first = document.querySelector("#dl-catalog .dl-cat-install:not(:disabled)");
      if (first) focusEl(first);
    });
  }
}

async function triggerSteamInstall(item) {
  if (!item || item.installed) return;
  toast(`Abriendo instalador de Steam para ${item.name}...`, 3200);
  await call("trigger_steam_install", { appId: String(item.app_id) });
}

function renderSpotifast() {
  const sf = state.sf || {};
  $("sf-badge").textContent = sf.available ? (sf.playing ? "REPRODUCIENDO" : "PAUSADO") : "SPOTIFAST CERRADO";
  $("sf-title").textContent = sf.title || "Sin reproducción";
  $("sf-artist").textContent = sf.artist || (sf.available ? "Spotifast" : "Pulsa «Abrir Spotifast» para iniciar música.");
  $("ov-sf").textContent = sf.playing ? "Pausar" : "Reproducir";

  const playSvg = sf.playing
    ? '<svg class="icon" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg>'
    : '<svg class="icon" viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>';
  $("sf-play-btn").innerHTML = playSvg;

  const art = imgUrl(sf.art_url);
  if (art) {
    $("sf-art").src = art;
    $("sf-art").classList.remove("hidden");
    $("sf-art-fallback").classList.add("hidden");
  } else {
    $("sf-art").classList.add("hidden");
    $("sf-art-fallback").classList.remove("hidden");
  }

  const dur = sf.duration_sec || 0;
  const pos = sf.position_sec || 0;
  $("sf-cur").textContent = fmtTime(pos);
  $("sf-dur").textContent = fmtTime(dur);
  $("sf-fill").style.width = dur > 0 ? `${Math.min(100, (pos / dur) * 100)}%` : "0%";

  const volPct = Math.round(Math.max(0, Math.min(1, Number(sf.volume ?? 0))) * 100);
  const volFill = $("sf-vol-fill");
  const volLabel = $("sf-vol-pct");
  if (volFill) volFill.style.width = `${volPct}%`;
  if (volLabel) volLabel.textContent = `${volPct}%`;

  const mini = $("mini-music");
  if (sf.available && sf.title) {
    mini.classList.remove("hidden");
    $("mini-text").textContent = `${sf.title}${sf.artist ? " · " + sf.artist : ""}`;
  } else {
    mini.classList.add("hidden");
  }
}

// Actions
function protonLabelFor(toolId) {
  if (!toolId) return "Auto";
  const found = state.protonTools.find((t) => t.id === toolId);
  return found ? found.label : toolId.replace(/-x86_64$/, "");
}

async function refreshAppProton(appId) {
  if (!isTauri || !appId) return;
  const cur = await call("get_app_proton", { appId });
  state.protonByApp[appId] = typeof cur === "string" ? cur : "";
  const g = selectedGame();
  if (g && g.app_id === appId && $("txt-proton")) {
    $("txt-proton").textContent = protonLabelFor(state.protonByApp[appId]);
  }
}

function openProtonModal() {
  const g = selectedGame();
  if (!g || g.source !== "steam" || !g.app_id || state.protonBusy) return;
  const modal = $("proton-modal");
  const listEl = $("proton-list");
  if (!modal || !listEl) return;

  $("proton-modal-title").textContent = `Proton · ${g.title}`;
  const curId = state.protonByApp[g.app_id] ?? "";
  const tools = state.protonTools.length ? state.protonTools : [{ id: "", label: "Auto" }];

  listEl.innerHTML = "";
  let activeBtn = null;
  for (const tool of tools) {
    const btn = document.createElement("button");
    btn.className = `proton-opt${tool.id === curId ? " active" : ""}`;
    btn.setAttribute("role", "option");
    btn.setAttribute("aria-selected", String(tool.id === curId));
    const nameSpan = document.createElement("span");
    nameSpan.textContent = tool.label;
    btn.appendChild(nameSpan);
    if (tool.id === curId) {
      const tag = document.createElement("small");
      tag.textContent = "ACTIVO";
      btn.appendChild(tag);
      activeBtn = btn;
    }
    btn.addEventListener("click", () => selectProton(tool));
    listEl.appendChild(btn);
  }

  state.protonModalOpen = true;
  modal.classList.remove("hidden");
  sfx.overlayOpen();
  requestAnimationFrame(() => focusEl(activeBtn || listEl.querySelector(".proton-opt")));
}

function closeProtonModal(restoreFocus = true) {
  if (!state.protonModalOpen) return;
  state.protonModalOpen = false;
  $("proton-modal")?.classList.add("hidden");
  sfx.overlayClose();
  if (restoreFocus) requestAnimationFrame(() => focusEl($("btn-proton")));
}

async function selectProton(tool) {
  const g = selectedGame();
  closeProtonModal(true);
  if (!g || g.source !== "steam" || !g.app_id || state.protonBusy) return;
  const curId = state.protonByApp[g.app_id] ?? "";
  if (tool.id === curId) return;

  state.protonBusy = true;
  if ($("txt-proton")) $("txt-proton").textContent = `${tool.label}…`;
  toast(`Aplicando ${tool.label} a ${g.title}...`, 3500);
  try {
    const applied = await call("set_app_proton", { appId: g.app_id, toolId: tool.id });
    if (applied !== null) {
      state.protonByApp[g.app_id] = applied;
      if ($("txt-proton")) $("txt-proton").textContent = protonLabelFor(applied);
      toast(`Proton: ${protonLabelFor(applied)} (Steam recargado)`);
    }
  } finally {
    state.protonBusy = false;
  }
}

async function launchSelected() {
  const g = selectedGame();
  if (!g || !g.installed || launching || state.overlayOpen || state.session) {
    if (state.session) toast(`Ya hay un juego abierto: ${state.session.title}`);
    return;
  }
  sfx.launch();
  launching = true;
  showLaunchScreen(g.title, g.cover || g.hero, "Iniciando proceso...");
  try {
    const session = await call("launch_game", { id: g.id, gamescope: state.gamescope });
    if (session) {
      state.session = session;
      renderSession();
      updateLaunchPhase("Esperando ventana del juego...");
    } else {
      hideLaunchScreen();
    }
  } finally {
    setTimeout(() => { launching = false; }, 800);
  }
}

async function launchMedia(id, title) {
  sfx.launch();
  showLaunchScreen(title, "", "Abriendo aplicación...");
  const session = await call("launch_media", { id });
  if (session) {
    state.session = session;
    renderSession();
    updateLaunchPhase("Esperando ventana...");
  } else {
    hideLaunchScreen();
  }
}

async function closeSession() {
  hideLaunchScreen();
  await call("close_active_session");
  state.session = null;
  renderSession();
  toast("Sesión cerrada");
}

async function changeMode(mode) {
  toast(`Cambiando a ${mode}...`);
  const res = await call("switch_mode", { mode, profile: state.profile });
  if (res) {
    state.mode = res.mode;
    state.profile = res.profile;
    renderModes();
    renderProfile();
    if (mode === "gaming") setTab("games");
  }
}

async function changeProfile(profile) {
  state.profile = profile;
  renderProfile();
  const res = await call("set_gaming_profile", { profile });
  if (res?.profile) {
    state.profile = res.profile;
    renderProfile();
  }
  const label = state.profile === "tv" ? "TV" : state.profile === "mobile" ? "MÓVIL" : "PC";
  toast(`Perfil: ${label}`);
}

function cycleProfile() {
  const order = ["pc", "tv", "mobile"];
  changeProfile(order[(order.indexOf(state.profile) + 1) % order.length]);
}

async function sfCmd(action, value) {
  const args = value !== undefined ? { action, value: String(value) } : { action };
  const np = await call("spotifast_cmd", args);
  if (np) {
    state.sf = np;
    renderSpotifast();
  }
  if (action === "volume-up" || action === "volume-down" || action === "mute") {
    setTimeout(async () => {
      const fresh = await call("spotifast_status");
      if (fresh) { state.sf = fresh; renderSpotifast(); }
    }, 250);
  }
}

function renderResults() {
  const grid = $("sf-results");
  const label = $("sf-results-label");
  if (!grid || !label) return;
  const q = state.sfResultsQuery;
  label.textContent = q ? `Resultados para «${q}»` : "Escuchado recientemente";
  grid.innerHTML = "";
  if (!state.sfResults.length) {
    const empty = document.createElement("div");
    empty.className = "results-empty";
    empty.textContent = q
      ? "Sin coincidencias. Prueba otro término o abre Spotifast."
      : "No hay historial todavía. Usa el buscador para encontrar canciones.";
    grid.appendChild(empty);
    return;
  }
  for (const item of state.sfResults) {
    const btn = document.createElement("button");
    btn.className = "result-card";
    btn.setAttribute("role", "listitem");
    const artSrc = imgUrl(item.art_url);
    const artEl = document.createElement(artSrc ? "img" : "div");
    artEl.className = "result-art";
    if (artSrc) {
      artEl.src = artSrc;
      artEl.alt = "";
      artEl.loading = "lazy";
    }
    const sub = item.album ? `${item.artist} · ${item.album}` : item.artist;
    const badge = item.source === "historial" ? "HISTORIAL" : "CATÁLOGO";
    btn.appendChild(artEl);
    const meta = document.createElement("div");
    meta.className = "result-meta";
    meta.innerHTML = "<strong></strong><span></span>";
    meta.querySelector("strong").textContent = item.title;
    meta.querySelector("span").textContent = sub || "Spotifast";
    btn.appendChild(meta);
    const side = document.createElement("div");
    side.className = "result-side";
    side.innerHTML = `<small class="tabular-nums">${fmtTime(item.duration_sec)}</small><span class="result-badge">${badge}</span>`;
    btn.appendChild(side);
    btn.addEventListener("click", () => playCandidate(item));
    grid.appendChild(btn);
  }
}

async function searchTracks(query, focusFirst = true) {
  const q = (query || "").trim();
  state.sfResultsQuery = q;
  state.sfResultsLoaded = true;
  const label = $("sf-results-label");
  if (label && q) label.textContent = `Buscando «${q}»...`;
  const results = await call("spotifast_search", { query: q, limit: 8 });
  state.sfResults = Array.isArray(results) ? results : [];
  renderResults();
  if (focusFirst && state.tab === "music" && !state.overlayOpen) {
    requestAnimationFrame(() => {
      const first = document.querySelector("#sf-results .result-card");
      if (first) focusEl(first);
    });
  }
}

async function playCandidate(item) {
  if (!item) return;
  toast(`Reproduciendo: ${item.title}`);
  const np = item.uri
    ? await call("spotifast_play_uri", { uri: item.uri })
    : await call("spotifast_play_search", {
        query: `${item.artist ? item.artist + " " : ""}${item.title}`.trim(),
        kind: "track",
      });
  if (np) {
    state.sf = np;
    renderSpotifast();
  }
  for (const ms of [400, 1200]) {
    setTimeout(async () => {
      const fresh = await call("spotifast_status");
      if (fresh) { state.sf = fresh; renderSpotifast(); }
    }, ms);
  }
}

async function toggleCursor() {
  const next = !state.cursor;
  const res = await call("set_cursor_mode", { enabled: next });
  state.cursor = res !== null ? Boolean(res) : next;
  $("ov-cursor").textContent = state.cursor ? "ON" : "OFF";
  toast(`Cursor mando: ${state.cursor ? "ON" : "OFF"}`);
}

function cycleTab(delta) {
  const tabs = ["games", "media", "music", "modes", "downloads"];
  const i = tabs.indexOf(state.tab);
  setTab(tabs[(i + delta + tabs.length) % tabs.length]);
}

function focusEl(el) {
  if (!el) return;
  document.querySelectorAll(".is-focused").forEach((x) => x.classList.remove("is-focused"));
  el.classList.add("is-focused");
  try {
    el.focus({ preventScroll: true });
  } catch {
    el.focus();
  }
  el.scrollIntoView({ block: "nearest", inline: "nearest" });
  if (el.classList.contains("game-tile") && el.dataset.id) {
    selectGame(el.dataset.id, false);
  }
}

function spatialCandidates(root) {
  return Array.from(root.querySelectorAll("button, input, [tabindex]")).filter(
    (el) =>
      !el.disabled &&
      !el.classList.contains("hidden") &&
      !el.closest(".hidden") &&
      el.offsetParent !== null &&
      el.tabIndex >= 0
  );
}

function moveSpatial(dir) {
  const root = state.protonModalOpen
    ? $("proton-modal")
    : state.overlayOpen
      ? $("overlay")
      : document.querySelector(".view.active");
  if (!root) return;
  const items = spatialCandidates(root);
  if (items.length === 0) return;

  const cur = document.activeElement;
  if (!cur || !items.includes(cur)) {
    const primary = state.protonModalOpen
      ? root.querySelector(".proton-opt")
      : state.overlayOpen
        ? root.querySelector(".ov-item")
        : primaryForTab();
    const target = items.includes(primary) ? primary : items[0];
    if (target && target !== cur) {
      sfx.move();
      focusEl(target);
    }
    return;
  }

  const cr = cur.getBoundingClientRect();
  const cx = cr.left + cr.width / 2;
  const cy = cr.top + cr.height / 2;
  let best = null;
  let bestScore = Infinity;

  for (const el of items) {
    if (el === cur) continue;
    const r = el.getBoundingClientRect();
    if (r.width === 0 && r.height === 0) continue;
    const dx = r.left + r.width / 2 - cx;
    const dy = r.top + r.height / 2 - cy;
    let primaryDist;
    let secondaryDist;
    if (dir === "up") {
      if (dy > -6) continue;
      primaryDist = -dy;
      secondaryDist = Math.abs(dx);
    } else if (dir === "down") {
      if (dy < 6) continue;
      primaryDist = dy;
      secondaryDist = Math.abs(dx);
    } else if (dir === "left") {
      if (dx > -6) continue;
      primaryDist = -dx;
      secondaryDist = Math.abs(dy);
    } else if (dir === "right") {
      if (dx < 6) continue;
      primaryDist = dx;
      secondaryDist = Math.abs(dy);
    } else continue;

    const score = primaryDist + 2.8 * secondaryDist;
    if (score < bestScore) {
      bestScore = score;
      best = el;
    }
  }

  if (best && best !== cur) {
    sfx.move();
    focusEl(best);
  }
}

function resetFilter() {
  state.filter = "all";
  document.querySelectorAll(".filter-row .chip").forEach((x) => {
    x.classList.toggle("active", x.dataset.filter === "all");
  });
  renderShelf();
  const first = state.games.find((g) => state.filter === "all" || g.source === state.filter);
  if (first) selectGame(first.id, false);
  requestAnimationFrame(() => focusPrimaryForTab());
}

function goBack() {
  sfx.back();
  if (state.protonModalOpen) { closeProtonModal(true); return; }
  if (state.overlayOpen) { resumeFromOverlay(); return; }
  if (state.tab !== "games") { setTab("games"); return; }
  if (state.filter !== "all") { resetFilter(); return; }
  setOverlay(true);
}

const SFX_ICON_ON = '<svg class="icon-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>';
const SFX_ICON_OFF = '<svg class="icon-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><line x1="22" y1="9" x2="16" y2="15"/><line x1="16" y1="9" x2="22" y2="15"/></svg>';

function renderSfxButton() {
  const btn = $("btn-sfx");
  if (!btn) return;
  const muted = sfx.isMuted();
  btn.innerHTML = muted ? SFX_ICON_OFF : SFX_ICON_ON;
  btn.classList.toggle("muted", muted);
  btn.title = muted ? "Sonidos: OFF" : "Sonidos: ON";
  btn.setAttribute("aria-label", muted ? "Activar sonidos" : "Silenciar sonidos");
}

function bindEvents() {
  document.querySelectorAll(".tab").forEach((b) => b.addEventListener("click", () => setTab(b.dataset.tab)));
  $("brand-btn").addEventListener("click", () => setTab("modes"));
  $("btn-profile").addEventListener("click", cycleProfile);
  $("btn-pepomote").addEventListener("click", () => {
    toast("Abriendo PepoMote...");
    call("launch_pepomote");
  });
  $("btn-sfx")?.addEventListener("click", () => {
    const muted = sfx.toggleMute();
    renderSfxButton();
    toast(`Sonidos: ${muted ? "OFF" : "ON"}`);
  });
  $("btn-open-steam-dl")?.addEventListener("click", () => call("open_steam_downloads"));
  $("btn-refresh-dl")?.addEventListener("click", () => {
    loadDownloads();
    searchSteamCatalog($("dl-query")?.value.trim() || "");
  });
  $("dl-search-btn")?.addEventListener("click", () => searchSteamCatalog($("dl-query").value, true));
  $("dl-query")?.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      searchSteamCatalog($("dl-query").value, true);
    }
  });
  $("dl-osk-btn")?.addEventListener("click", () => osk.show($("dl-query"), $("dl-query").value));
  $("btn-menu").addEventListener("click", () => setOverlay(!state.overlayOpen));
  $("mini-music").addEventListener("click", () => setTab("music"));
  $("launch-hide-btn")?.addEventListener("click", () => hideLaunchScreen());
  $("launch-cancel-btn")?.addEventListener("click", () => closeSession());

  $("btn-play").addEventListener("click", launchSelected);
  $("btn-gamescope").addEventListener("click", () => {
    state.gamescope = !state.gamescope;
    const g = selectedGame();
    if (g) g.use_gamescope = state.gamescope;
    $("txt-gs").textContent = state.gamescope ? "ON" : "OFF";
  });
  $("btn-proton")?.addEventListener("click", () => {
    sfx.confirm();
    openProtonModal();
  });
  document.querySelectorAll('[data-action="close-proton"]').forEach((el) =>
    el.addEventListener("click", () => closeProtonModal(true))
  );
  $("btn-close-session").addEventListener("click", closeSession);

  document.querySelectorAll(".filter-row .chip").forEach((c) => {
    c.addEventListener("click", () => {
      state.filter = c.dataset.filter;
      document.querySelectorAll(".filter-row .chip").forEach((x) => x.classList.toggle("active", x === c));
      renderShelf();
      const first = state.games.find((g) => state.filter === "all" || g.source === state.filter);
      if (first) selectGame(first.id, true);
    });
  });

  document.querySelectorAll("[data-sf]").forEach((b) =>
    b.addEventListener("click", () => {
      const action = b.dataset.sf;
      if (action === "volume-up" || action === "volume-down") sfCmd(action, "5");
      else sfCmd(action);
    })
  );
  $("sf-search-btn").addEventListener("click", () => searchTracks($("sf-query").value, true));
  $("sf-query").addEventListener("keydown", (e) => {
    if (e.key === "Enter") searchTracks($("sf-query").value, true);
  });
  $("sf-osk-btn").addEventListener("click", () => osk.show($("sf-query"), $("sf-query").value));

  document.querySelectorAll("#view-modes [data-mode]").forEach((b) => b.addEventListener("click", () => changeMode(b.dataset.mode)));
  document.querySelectorAll("#view-modes [data-profile]").forEach((b) => b.addEventListener("click", () => changeProfile(b.dataset.profile)));
  document.querySelectorAll("#view-modes [data-power]").forEach((b) => b.addEventListener("click", () => call("power_action", { action: b.dataset.power })));

  document.querySelectorAll('[data-action="close-overlay"]').forEach((el) => el.addEventListener("click", () => setOverlay(false)));
  document.querySelectorAll("[data-ov]").forEach((b) => {
    b.addEventListener("click", () => {
      const a = b.dataset.ov;
      if (a === "resume") { resumeFromOverlay(); return; }
      if (a === "sf-vol-down") { sfCmd("volume-down", "5"); return; }
      if (a === "sf-vol-up") { sfCmd("volume-up", "5"); return; }
      setOverlay(false);
      if (a === "sf-toggle") sfCmd("play-pause");
      else if (a === "sf-next") sfCmd("next");
      else if (a === "profile") cycleProfile();
      else if (a === "cursor") toggleCursor();
      else if (a === "pepomote") call("launch_pepomote");
      else if (a === "close-session") closeSession();
      else if (a === "mode-trabajo") changeMode("trabajo");
      else if (a === "mode-all") changeMode("all");
      else if (a === "reboot" || a === "poweroff" || a === "quit") call("power_action", { action: a });
    });
  });

  document.addEventListener("click", (e) => {
    const btn = e.target instanceof Element ? e.target.closest("button") : null;
    if (!btn) return;
    if (btn.matches('.tab, #btn-sfx, [data-action="close-overlay"], .media-tile')) return;
    playConfirm();
  });

  window.addEventListener("focusin", (e) => {
    const t = e.target;
    if (t && (t.tagName === "BUTTON" || t.tagName === "INPUT")) {
      document.querySelectorAll(".is-focused").forEach((x) => {
        if (x !== t) x.classList.remove("is-focused");
      });
      t.classList.add("is-focused");
    }
  });

  window.addEventListener("keydown", (e) => {
    if (osk.isOpen) return;
    if (!$("launch-screen").classList.contains("hidden") && e.key === "Escape") {
      e.preventDefault();
      hideLaunchScreen();
      return;
    }
    const inInput = e.target.tagName === "INPUT";
    if (inInput && e.key !== "Escape" && e.key !== "Tab" && e.key !== "F10" && e.key !== "ArrowUp" && e.key !== "ArrowDown") return;

    updateGlyphs("pc");
    if (e.key === "F10") { e.preventDefault(); lastInputAt = Date.now(); setOverlay(!state.overlayOpen); return; }
    if (e.key === "Escape") { e.preventDefault(); lastInputAt = Date.now(); goBack(); return; }
    if (e.key === "Tab" && !state.overlayOpen) { e.preventDefault(); lastInputAt = Date.now(); cycleTab(e.shiftKey ? -1 : 1); return; }
    if ((e.key === "x" || e.key === "X") && state.tab === "games" && !state.overlayOpen) {
      $("btn-gamescope").click();
      return;
    }
    if (e.key === "ArrowUp" || e.key === "ArrowDown" || e.key === "ArrowLeft" || e.key === "ArrowRight") {
      e.preventDefault();
      lastInputAt = Date.now();
      moveSpatial(e.key.slice(5).toLowerCase());
      return;
    }
    if (!state.overlayOpen && state.tab === "games" && e.key === "Enter" && document.activeElement === document.body) {
      launchSelected();
    }
  });
}

function bindTauriEvents() {
  if (!listen) return;
  listen("gamepad-action", ({ payload }) => {
    const { action, layout } = payload || {};
    if (layout) updateGlyphs(layout);
    if (osk.isOpen) { osk.handleGamepadNav(action); return; }
    if (action === "overlay") { lastInputAt = Date.now(); setOverlay(!state.overlayOpen); return; }
    if (action === "up" || action === "down" || action === "left" || action === "right") {
      lastInputAt = Date.now();
      moveSpatial(action);
      return;
    }
    if (action === "lb") { if (!state.protonModalOpen) { lastInputAt = Date.now(); cycleTab(-1); } return; }
    if (action === "rb") { if (!state.protonModalOpen) { lastInputAt = Date.now(); cycleTab(1); } return; }
    if (action === "x" && state.tab === "games" && !state.overlayOpen && !state.protonModalOpen) {
      $("btn-gamescope").click();
      return;
    }
    if (action === "confirm") {
      lastInputAt = Date.now();
      playConfirm();
      const root = state.protonModalOpen
        ? $("proton-modal")
        : state.overlayOpen
          ? $("overlay")
          : document.querySelector(".view.active");
      const el = document.activeElement;
      if (!root || !el || !root.contains(el)) {
        return;
      }
      if (el.classList.contains("game-tile")) {
        if (el.dataset.id === state.selectedId) launchSelected();
        else el.click();
      } else if (el.id === "sf-query" || el.id === "dl-query") {
        osk.show(el, el.value);
      } else if (el.tagName === "BUTTON" || el.tagName === "INPUT") {
        el.click();
      }
      return;
    }
    if (action === "back") {
      lastInputAt = Date.now();
      goBack();
    }
  });
  listen("input-device", ({ payload }) => {
    if (payload?.layout) updateGlyphs(payload.layout);
  });
  listen("controllers-changed", ({ payload }) => {
    state.controllers = Array.isArray(payload) ? payload : [];
    renderControllers();
  });
  listen("session-changed", ({ payload }) => {
    state.session = payload || null;
    if (!state.session) hideLaunchScreen();
    renderSession();
    syncOverlaySessionUi();
  });
  listen("launch-status", ({ payload }) => {
    const phase = payload?.phase;
    if (phase === "waiting") {
      updateLaunchPhase("Esperando ventana del juego...");
    } else if (phase === "focused") {
      updateLaunchPhase("Ventana detectada — cambiando a pantalla completa...");
      clearTimeout(launchHideTimer);
      launchHideTimer = setTimeout(() => hideLaunchScreen(), 1800);
    } else if (phase === "ready" || phase === "closed") {
      hideLaunchScreen();
    } else if (phase === "timeout") {
      hideLaunchScreen();
      toast("No se detectó ventana; puedes abrir Steam o reintentar.", 4500);
    }
  });
  listen("mode-changed", ({ payload }) => {
    if (payload?.mode) state.mode = payload.mode;
    if (payload?.profile) state.profile = payload.profile;
    renderModes();
    renderProfile();
  });
  listen("spotifast-changed", ({ payload }) => {
    if (payload) {
      state.sf = payload;
      renderSpotifast();
    }
  });
}

function tickClock() {
  const d = new Date();
  $("clock").textContent = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

async function init() {
  tickClock();
  setInterval(tickClock, 10000);
  bindEvents();
  bindTauriEvents();

  if (isTauri) {
    const [st, games, media, sf, protons] = await Promise.all([
      call("get_state"),
      call("list_games"),
      call("list_media_apps"),
      call("spotifast_status"),
      call("list_proton_tools"),
    ]);
    if (Array.isArray(protons) && protons.length > 0) {
      state.protonTools = protons;
    }
    if (st) {
      state.mode = st.mode;
      state.profile = st.profile;
      state.controllers = st.controllers || [];
      state.session = st.active_session || null;
    }
    state.games = Array.isArray(games) ? games : [];
    state.media = Array.isArray(media) ? media : [];
    if (sf) state.sf = sf;
  } else {
    state.games = [
      { id: "steam:1091500", title: "Cyberpunk 2077", source: "steam", exec: "steam", installed: true, use_gamescope: false, app_id: "1091500" },
      { id: "steam:252950", title: "Rocket League", source: "steam", exec: "steam", installed: true, use_gamescope: false, app_id: "252950" },
      { id: "custom:sonic", title: "Sonic Dream Team", source: "custom", exec: "sonic-dream-team", installed: true, use_gamescope: false },
    ];
    state.media = [
      { id: "youtube", title: "YouTube (VacuumTube)", kind: "native", exec: "flatpak" },
      { id: "crunchyroll", title: "Crunchyroll", kind: "web", exec: "zen-browser" },
      { id: "netflix", title: "Netflix", kind: "web", exec: "zen-browser" },
    ];
  }

  if (state.games.length > 0) state.selectedId = state.games[0].id;
  renderProfile();
  renderModes();
  renderControllers();
  renderSession();
  renderHero();
  renderShelf();
  renderMedia();
  renderSpotifast();
  renderSfxButton();
  requestAnimationFrame(() => focusPrimaryForTab());
}

init();
