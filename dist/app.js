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
  sf: { available: false, playing: false, title: "", artist: "", art_url: "", position_sec: 0, duration_sec: 0 },
  overlayOpen: false,
  inputLayout: "pc",
};

let toastTimer = null;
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
    if (text?.trim()) playSearch(text.trim());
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
}

function setOverlay(open) {
  state.overlayOpen = open;
  $("overlay").classList.toggle("hidden", !open);
  const resumeBtn = document.querySelector('[data-ov="resume"]');
  if (resumeBtn) {
    resumeBtn.textContent = state.session ? `Volver a ${state.session.title}` : "Volver a consola";
  }
  if (isTauri) invoke("set_overlay_open", { open }).catch(() => {});
  if (open) $("overlay").querySelector(".ov-item")?.focus();
}

function resumeFromOverlay() {
  setOverlay(false);
  if (state.session) call("focus_game");
}

function updateGlyphs(layout) {
  state.inputLayout = layout || "pc";
  const map =
    layout === "ps"
      ? { ok: "✕", back: "○", tab: "L1 / R1", gs: "□", menu: "Share + Options" }
      : layout === "xbox"
        ? { ok: "A", back: "B", tab: "LB / RB", gs: "X", menu: "View + Menu" }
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

    btn.addEventListener("mouseenter", () => selectGame(g.id, false));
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
  if (!g || !g.installed) return;
  toast(`Lanzando ${g.title}...`);
  const session = await call("launch_game", { id: g.id, gamescope: state.gamescope });
  if (session) {
    state.session = session;
    renderSession();
  }
}

async function launchMedia(id, title) {
  toast(`Abriendo ${title}...`);
  const session = await call("launch_media", { id });
  if (session) {
    state.session = session;
    renderSession();
  }
}

async function closeSession() {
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

async function sfCmd(action) {
  const np = await call("spotifast_cmd", { action });
  if (np) {
    state.sf = np;
    renderSpotifast();
  }
}

async function playSearch(query) {
  if (!query) return;
  toast(`Buscando: ${query}`);
  const np = await call("spotifast_play_search", { query });
  if (np) {
    state.sf = np;
    renderSpotifast();
  }
}

async function toggleCursor() {
  const next = !state.cursor;
  const res = await call("set_cursor_mode", { enabled: next });
  state.cursor = res !== null ? Boolean(res) : next;
  $("ov-cursor").textContent = state.cursor ? "ON" : "OFF";
  toast(`Cursor mando: ${state.cursor ? "ON" : "OFF"}`);
}

function moveGameSelection(delta) {
  const visible = state.games.filter((g) => state.filter === "all" || g.source === state.filter);
  if (visible.length === 0) return;
  const i = Math.max(0, visible.findIndex((g) => g.id === state.selectedId));
  const next = visible[(i + delta + visible.length) % visible.length];
  selectGame(next.id, true);
}

function cycleTab(delta) {
  const tabs = ["games", "media", "music", "modes"];
  const i = tabs.indexOf(state.tab);
  setTab(tabs[(i + delta + tabs.length) % tabs.length]);
}

function moveFocus(delta) {
  const root = state.overlayOpen ? $("overlay") : document.querySelector(`.view.active`);
  if (!root) return;
  const items = Array.from(root.querySelectorAll("button:not(:disabled):not(.hidden), input")).filter(
    (el) => el.offsetParent !== null
  );
  if (items.length === 0) return;
  const cur = items.indexOf(document.activeElement);
  const next = items[(cur + delta + items.length) % items.length];
  next.focus();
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

  document.querySelectorAll("[data-sf]").forEach((b) => b.addEventListener("click", () => sfCmd(b.dataset.sf)));
  $("sf-search-btn").addEventListener("click", () => playSearch($("sf-query").value.trim()));
  $("sf-query").addEventListener("keydown", (e) => {
    if (e.key === "Enter") playSearch($("sf-query").value.trim());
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

  window.addEventListener("keydown", (e) => {
    if (osk.isOpen) return;
    if (e.target.tagName === "INPUT" && e.key !== "Escape") return;

    updateGlyphs("pc");
    if (e.key === "F10") { e.preventDefault(); setOverlay(!state.overlayOpen); return; }
    if (e.key === "Escape") {
      e.preventDefault();
      if (state.overlayOpen) resumeFromOverlay();
      else if (state.tab !== "games") setTab("games");
      return;
    }
    if (state.overlayOpen) {
      if (e.key === "ArrowDown") { e.preventDefault(); moveFocus(1); }
      else if (e.key === "ArrowUp") { e.preventDefault(); moveFocus(-1); }
      return;
    }
    if (e.key === "Tab") { e.preventDefault(); cycleTab(e.shiftKey ? -1 : 1); return; }
    if ((e.key === "x" || e.key === "X") && state.tab === "games") { $("btn-gamescope").click(); return; }
    if (state.tab === "games" && !state.overlayOpen) {
      const inHero = document.activeElement === $("btn-play") || document.activeElement === $("btn-gamescope");
      if (e.key === "ArrowUp") {
        e.preventDefault();
        $("btn-play").focus();
        return;
      }
      if (e.key === "ArrowDown") {
        e.preventDefault();
        document.querySelector(`.game-tile[data-id="${state.selectedId}"]`)?.focus();
        return;
      }
      if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
        e.preventDefault();
        if (inHero) {
          (document.activeElement === $("btn-play") ? $("btn-gamescope") : $("btn-play")).focus();
        } else {
          moveGameSelection(e.key === "ArrowRight" ? 1 : -1);
        }
        return;
      }
    }
    if (state.tab === "games" && e.key === "Enter" && document.activeElement === document.body) {
      launchSelected();
      return;
    }
    if (e.key === "ArrowDown" || e.key === "ArrowRight") { e.preventDefault(); moveFocus(1); }
    else if (e.key === "ArrowUp" || e.key === "ArrowLeft") { e.preventDefault(); moveFocus(-1); }
  });
}

function bindTauriEvents() {
  if (!listen) return;
  listen("gamepad-action", ({ payload }) => {
    const { action, layout } = payload || {};
    if (layout) updateGlyphs(layout);
    if (osk.isOpen) { osk.handleGamepadNav(action); return; }
    if (action === "overlay") { setOverlay(!state.overlayOpen); return; }
    if (state.overlayOpen) {
      if (action === "down") moveFocus(1);
      else if (action === "up") moveFocus(-1);
      else if (action === "confirm") document.activeElement?.click();
      else if (action === "back") resumeFromOverlay();
      return;
    }
    if (action === "lb") cycleTab(-1);
    else if (action === "rb") cycleTab(1);
    else if (action === "x" && state.tab === "games") $("btn-gamescope").click();
    else if (action === "right" && state.tab === "games") moveGameSelection(1);
    else if (action === "left" && state.tab === "games") moveGameSelection(-1);
    else if (action === "down") moveFocus(1);
    else if (action === "up") moveFocus(-1);
    else if (action === "confirm") {
      if (state.tab === "games" && (document.activeElement === document.body || document.activeElement?.classList.contains("game-tile"))) {
        launchSelected();
      } else {
        document.activeElement?.click();
      }
    } else if (action === "back") {
      if (state.tab !== "games") setTab("games");
      else setOverlay(true);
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
    renderSession();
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
}

init();
