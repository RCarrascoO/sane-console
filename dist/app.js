import { OnScreenKeyboard } from "./osk.js";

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
};

let lastInputAt = 0;
let launching = false;
let launchTimer = null;
let launchStartedAt = 0;
let launchHideTimer = null;
let toastTimer = null;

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
    searchTracks(text ? text.trim() : "", true);
  },
  onClose: () => {},
});

function setTab(tab) {
  state.tab = tab;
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

function renderProfile() {
  document.body.dataset.profile = state.profile;
  const label = state.profile === "tv" ? "TV" : state.profile === "mobile" ? "MÓVIL" : "PC";
  $("txt-profile").textContent = label;
  $("ov-profile").textContent = label;
  document.querySelectorAll("#view-modes [data-profile]").forEach((b) => {
    b.classList.toggle("active", b.dataset.profile === state.profile);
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
  state.selectedId = id;
  state.gamescope = Boolean(g.use_gamescope);
  renderHero();
  document.querySelectorAll(".game-tile").forEach((el) => {
    const sel = el.dataset.id === id;
    el.classList.toggle("selected", sel);
    el.setAttribute("aria-selected", String(sel));
    if (sel && scroll) el.scrollIntoView({ behavior: "smooth", inline: "center", block: "nearest" });
  });
}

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
    btn.innerHTML = `
      <span class="meta-tag">${app.kind === "native" ? "NATIVA" : "WEB KIOSK"}</span>
      <div><h2></h2><p></p></div>
    `;
    btn.querySelector("h2").textContent = app.title;
    btn.querySelector("p").textContent = badges[app.id] || app.exec;
    btn.addEventListener("click", () => launchMedia(app.id, app.title));
    grid.appendChild(btn);
  }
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
async function launchSelected() {
  const g = selectedGame();
  if (!g || !g.installed || launching || state.overlayOpen || state.session) {
    if (state.session) toast(`Ya hay un juego abierto: ${state.session.title}`);
    return;
  }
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
  if (res) state.profile = res.profile;
  toast(`Perfil: ${profile.toUpperCase()}`);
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
  const tabs = ["games", "media", "music", "modes"];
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
  const root = state.overlayOpen ? $("overlay") : document.querySelector(".view.active");
  if (!root) return;
  const items = spatialCandidates(root);
  if (items.length === 0) return;

  const cur = document.activeElement;
  if (!cur || !items.includes(cur)) {
    const primary = state.overlayOpen ? root.querySelector(".ov-item") : primaryForTab();
    focusEl(items.includes(primary) ? primary : items[0]);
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

  if (best) focusEl(best);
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
  if (state.overlayOpen) { resumeFromOverlay(); return; }
  if (state.tab !== "games") { setTab("games"); return; }
  if (state.filter !== "all") { resetFilter(); return; }
  setOverlay(true);
}

function bindEvents() {
  document.querySelectorAll(".tab").forEach((b) => b.addEventListener("click", () => setTab(b.dataset.tab)));
  $("brand-btn").addEventListener("click", () => setTab("modes"));
  $("btn-profile").addEventListener("click", cycleProfile);
  $("btn-pepomote").addEventListener("click", () => {
    toast("Abriendo PepoMote...");
    call("launch_pepomote");
  });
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
    if (action === "lb") { lastInputAt = Date.now(); cycleTab(-1); return; }
    if (action === "rb") { lastInputAt = Date.now(); cycleTab(1); return; }
    if (action === "x" && state.tab === "games" && !state.overlayOpen) {
      $("btn-gamescope").click();
      return;
    }
    if (action === "confirm") {
      lastInputAt = Date.now();
      const root = state.overlayOpen ? $("overlay") : document.querySelector(".view.active");
      const el = document.activeElement;
      if (!root || !el || !root.contains(el)) {
        return;
      }
      if (el.classList.contains("game-tile")) {
        if (el.dataset.id === state.selectedId) launchSelected();
        else el.click();
      } else if (el.id === "sf-query") {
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
    const [st, games, media, sf] = await Promise.all([
      call("get_state"),
      call("list_games"),
      call("list_media_apps"),
      call("spotifast_status"),
    ]);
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
  requestAnimationFrame(() => focusPrimaryForTab());
}

init();
