import { OnScreenKeyboard } from "./osk.js";
import { sfx } from "./sfx.js";
import { createConnectivityController } from "./connectivity.js";
import { initWizard } from "./wizard.js";
import { state, PREVIEW_GAMES, PREVIEW_MEDIA, PREVIEW_SF, PREVIEW_REC, PREVIEW_VESKTOP, PREVIEW_UPDATES } from "./js/state.js";
import { invoke, listen, isTauri, $, toast, call, playConfirm } from "./js/ipc.js";
import { createNavController } from "./js/nav.js";
import { createGamesController } from "./js/views/games.js";
import { createClipsController } from "./js/views/clips.js";
import { createVoiceController } from "./js/views/voice.js";
import { createMediaController } from "./js/views/media.js";
import { createMusicController } from "./js/views/music.js";
import { createDownloadsController } from "./js/views/downloads.js";
import { createSystemController } from "./js/views/system.js";
import { createOverlayController } from "./js/views/overlay.js";

const views = {};
let clockTimer = null;
let launchHideTimer = null;

const osk = new OnScreenKeyboard({
  onEnter: (text) => {
    const value = text ? text.trim() : "";
    if (osk.targetInput?.closest?.("#wizard-modal, #add-game-modal")) {
      wizard?.onOskSubmit(text);
    } else if (osk.targetInput?.id === "wifi-pass-input") {
      connectivity.onWifiPassOskSubmit(text);
    } else if (osk.targetInput?.id === "upd-pass-input") {
      const input = $("upd-pass-input");
      if (input) input.value = text || "";
      requestAnimationFrame(() => nav.focusEl($("btn-upd-start")));
    } else if (osk.targetInput?.id === "games-search-input") {
      state.gamesSearch = value;
      views.games.renderAllGamesGrid();
      requestAnimationFrame(() => {
        const first = document.querySelector("#games-all-grid .grid-game-tile, #games-all-grid .game-tile");
        nav.focusEl(first || $("games-search-input"));
      });
    } else if (osk.targetInput?.id === "dl-query") {
      if (state.dlSource === "epic") views.downloads.loadEpicCatalog(value);
      else views.downloads.searchSteamCatalog(value, true);
    } else {
      views.music.searchTracks(value, true);
    }
  },
  onClose: () => {},
});

const nav = createNavController({
  state, sfx, osk,
  getWizard: () => wizard,
  getConnectivity: () => connectivity,
  getViews: () => views,
  setTab,
  cycleTab,
  setOverlay: (open) => views.overlay.setOverlay(open),
  resumeFromOverlay: () => views.overlay.resumeFromOverlay(),
  hideLaunchScreen: () => views.games.hideLaunchScreen(),
  isLaunchScreenOpen: () => views.games.isLaunchScreenOpen(),
  closeUpdateModal: (r) => views.system.closeUpdateModal(r),
  closeDlGameModal: (r) => views.downloads.closeDlGameModal(r),
  closeClipModal: (r) => views.clips.closeClipModal(r),
  closeProtonModal: (r) => views.games.closeProtonModal(r),
  onSelectGame: (id, scroll) => views.games.selectGame(id, scroll),
  onLaunchSelected: () => views.games.launchSelected(),
  onToggleFavorite: () => views.games.toggleFavorite(),
  onToggleGamescope: () => views.games.toggleGamescopeForSelected(),
  onOpenGamesSearch: () => views.games.openGamesSearchOsk(),
  onSaveClip: () => { if (isTauri) call("sanerec_save_clip"); },
});

const connectivity = createConnectivityController({
  state, osk, sfx, invoke, isTauri, toast,
  focusEl: (el) => nav.focusEl(el),
  setTab,
  isSuspended: () => Boolean(state.consoleSuspended),
  focusFallback: () => nav.focusPrimaryForTab(),
});

let wizard = null;
wizard = initWizard({
  invoke: (cmd, args) => (isTauri ? invoke(cmd, args) : Promise.resolve(null)),
  isPreview: !isTauri,
  showToast: toast,
  openOsk: (input, opts = {}) => osk.show(input, input?.value || "", opts),
  onConfigUpdated: handleConfigUpdated,
  onGamesUpdated: (cfg) => views.games.handleGamesUpdated(cfg),
  setFocusTo: (el) => nav.focusEl(el),
  focusFallback: () => nav.focusPrimaryForTab(),
});

views.games = createGamesController({ state, sfx, osk, nav, getWizard: () => wizard, getViews: () => views });
views.clips = createClipsController({ state, sfx, nav });
views.voice = createVoiceController({ state, nav, onHomeWidgets: () => views.games.renderHomeWidgets() });
views.media = createMediaController({ state, onLaunchMedia: (id, title) => views.games.launchMedia(id, title) });
views.music = createMusicController({ state, osk, nav, onHomeWidgets: () => views.games.renderHomeWidgets() });
views.downloads = createDownloadsController({ state, sfx, osk, nav, onLaunchGameId: (id) => { state.selectedId = id; views.games.launchSelected(); } });
views.system = createSystemController({ state, sfx, osk, nav, getWizard: () => wizard, getConnectivity: () => connectivity, onSetTab: setTab });
views.overlay = createOverlayController({ state, sfx, nav, getViews: () => views, onHideLaunchScreen: () => views.games.hideLaunchScreen(), onToggleSfx: () => views.system.toggleSfxMute(), onCycleProfile: () => views.system.cycleProfile(), onToggleCursor: toggleCursor, onCloseSession: () => views.games.closeSession(), onChangeMode: (m) => views.system.changeMode(m) });

function clearSysPowerConfirm() {
  views.system.clearSysPowerConfirm();
}

function setTab(tab) {
  if (tab !== "system") clearSysPowerConfirm();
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
  if (tab === "clips") {
    views.clips.loadClips();
    views.clips.refreshSanerec();
  }
  if (tab === "voice") views.voice.refreshVesktop();
  if (tab === "system") {
    views.system.refreshUpdates();
    connectivity.onTabChanged(tab);
    wizard?.onTabChanged?.(tab);
  }
  if (tab === "music" && !state.sfResultsLoaded) views.music.searchTracks("", false);
  if (tab === "downloads") {
    views.downloads.loadDownloads();
    if (state.dlSource === "epic") views.downloads.loadEpicCatalog($("dl-query")?.value.trim() || "");
    else if (!state.steamCatalogLoaded) views.downloads.searchSteamCatalog($("dl-query")?.value.trim() || "");
    views.downloads.startDownloadsPolling();
  } else {
    views.downloads.stopDownloadsPolling();
  }
  views.games.renderHomeWidgets();
  requestAnimationFrame(() => nav.focusPrimaryForTab());
}

function cycleTab(delta) {
  const tabs = ["games", "clips", "voice", "media", "music", "downloads", "system"];
  const idx = tabs.indexOf(state.tab);
  const next = tabs[(idx + delta + tabs.length) % tabs.length];
  setTab(next);
}

async function toggleCursor() {
  const next = !state.cursor;
  const res = await call("set_cursor_mode", { enabled: next });
  state.cursor = res !== null ? Boolean(res) : next;
  if ($("ov-cursor")) $("ov-cursor").textContent = state.cursor ? "ON" : "OFF";
  toast(`Cursor mando: ${state.cursor ? "ON" : "OFF"}`);
}

function renderControllers() {
  const dots = $("ctrl-dots");
  if (dots) {
    dots.innerHTML = "";
    const count = state.controllers.length;
    for (let i = 0; i < 4; i++) {
      const d = document.createElement("span");
      d.className = `ctrl-dot${i < count ? " on" : ""}`;
      dots.appendChild(d);
    }
  }
  connectivity.onControllersChanged(state.controllers);
}

async function handleConfigUpdated(cfg) {
  if (!cfg || typeof cfg !== "object") return;
  if (isTauri) {
    const sf = await call("spotifast_status");
    if (sf) { state.sf = sf; views.music.renderSpotifast(); }
  } else {
    views.music.renderSpotifast();
  }
  views.games.renderHomeWidgets();
}

function bindGlobalEvents() {
  document.querySelectorAll(".tab").forEach((btn) => {
    btn.addEventListener("click", () => setTab(btn.dataset.tab));
  });

  $("brand-btn")?.addEventListener("click", () => setTab("system"));
  $("pill-updates")?.addEventListener("click", () => {
    setTab("system");
    connectivity.setSystemPane("updates");
    requestAnimationFrame(() => nav.focusEl($("btn-upd-launch")));
  });
  $("pill-vesktop")?.addEventListener("click", () => setTab("voice"));
  $("pill-rec")?.addEventListener("click", () => setTab("clips"));
  $("btn-profile")?.addEventListener("click", () => views.system.cycleProfile());
  $("btn-sfx")?.addEventListener("click", () => views.system.toggleSfxMute());
  $("btn-menu")?.addEventListener("click", () => views.overlay.setOverlay(!state.overlayOpen));
  $("mini-music")?.addEventListener("click", () => setTab("music"));

  document.body.addEventListener("click", (e) => {
    const btn = e.target.closest("button");
    if (!btn || btn.id === "btn-sfx" || btn.id === "btn-sys-sfx") return;
    if (btn.closest("#osk-root")) return;
    if (btn.classList.contains("tab")) return;
    if (btn.dataset.action === "close-overlay" || btn.dataset.action === "close-clip") return;
    if (btn.classList.contains("media-tile")) return;
    playConfirm();
  });

  document.body.addEventListener("focusin", (e) => {
    const t = e.target;
    if (!t || !(t instanceof HTMLElement)) return;
    document.querySelectorAll(".is-focused").forEach((x) => x.classList.remove("is-focused"));
    if (t.matches("button, input, [tabindex]")) t.classList.add("is-focused");
  });

  window.addEventListener("keydown", (e) => nav.handleKeydown(e));
}

function bindTauriEvents() {
  if (!listen) return;

  listen("gamepad-action", ({ payload }) => {
    nav.handleGamepadAction(payload);
  });

  listen("input-device", ({ payload }) => {
    if (payload?.layout) nav.updateGlyphs(payload.layout);
  });

  listen("controllers-changed", ({ payload }) => {
    state.controllers = Array.isArray(payload) ? payload : [];
    renderControllers();
  });

  listen("session-changed", ({ payload }) => {
    state.session = payload || null;
    if (!state.session) {
      clearTimeout(launchHideTimer);
      views.games.hideLaunchScreen();
    }
    views.games.renderSession();
    views.overlay.syncOverlaySessionUi();
  });

  listen("launch-status", ({ payload }) => {
    const phase = payload?.phase;
    if (phase === "waiting") views.games.updateLaunchPhase("Esperando ventana del juego...");
    else if (phase === "focused") {
      views.games.updateLaunchPhase("Ventana detectada — cambiando a pantalla completa...");
      clearTimeout(launchHideTimer);
      launchHideTimer = setTimeout(() => views.games.hideLaunchScreen(), 1800);
    } else if (phase === "ready" || phase === "closed") {
      clearTimeout(launchHideTimer);
      views.games.hideLaunchScreen();
    } else if (phase === "timeout") {
      clearTimeout(launchHideTimer);
      views.games.hideLaunchScreen();
      toast("No se detectó ventana; puedes abrir Steam o reintentar.", 4500);
    }
  });

  listen("mode-changed", ({ payload }) => {
    if (payload?.mode) state.mode = payload.mode;
    if (payload?.profile) state.profile = payload.profile;
    views.system.renderModes();
    views.system.renderProfile();
  });

  listen("spotifast-changed", ({ payload }) => {
    if (payload) { state.sf = payload; views.music.renderSpotifast(); }
  });

  listen("sanerec-changed", ({ payload }) => {
    if (payload) { state.rec = payload; views.clips.renderSanerecStatus(); }
  });

  listen("vesktop-changed", ({ payload }) => {
    if (payload) { state.vesktop = payload; views.voice.renderVesktop(); }
  });

  listen("updates-changed", ({ payload }) => {
    if (payload) { state.updates = payload; views.system.renderUpdates(); }
  });

  listen("update-progress", ({ payload }) => {
    if (!payload) return;
    if (payload.stage && $("upd-stage")) $("upd-stage").textContent = payload.stage;
    if (typeof payload.percent === "number") {
      const pct = Math.max(0, Math.min(100, payload.percent));
      if ($("upd-pct")) $("upd-pct").textContent = `${pct}%`;
      if ($("upd-progress-fill")) $("upd-progress-fill").style.width = `${pct}%`;
    }
    if (payload.line) views.system.appendUpdateLog(payload.line);
    if (payload.invalid_password) {
      if ($("upd-auth-error")) {
        $("upd-auth-error").textContent = payload.error || "Contraseña incorrecta.";
        $("upd-auth-error").classList.remove("hidden");
      }
      if ($("upd-pass-input")) $("upd-pass-input").value = "";
    }
    if (payload.done) {
      state.updating = false;
      if ($("btn-upd-start")) $("btn-upd-start").disabled = false;
      if ($("btn-upd-close")) $("btn-upd-close").disabled = false;
      if ($("btn-upd-close-x")) $("btn-upd-close-x").disabled = false;
      if (payload.ok && payload.needs_reboot) {
        state.updateNeedsReboot = true;
        $("btn-upd-reboot")?.classList.remove("hidden");
        requestAnimationFrame(() => nav.focusEl($("btn-upd-reboot")));
      }
    }
  });

  listen("console-suspended", ({ payload }) => {
    state.consoleSuspended = Boolean(payload);
    if (state.consoleSuspended) {
      stopClock();
      views.downloads.stopDownloadsPolling();
      const v = $("clip-video");
      if (v && !v.paused) v.pause();
    } else {
      startClock();
      if (state.tab === "downloads") views.downloads.startDownloadsPolling();
    }
  });

  listen("capture-toast", ({ payload }) => {
    if (!payload) return;
    toast(`${payload.title}${payload.subtitle ? " · " + payload.subtitle : ""}`, payload.tone === "saving" ? 1800 : 3200);
    if (payload.tone === "saved" && state.tab === "clips") views.clips.loadClips();
  });
}

function tickClock() {
  const d = new Date();
  const clock = $("clock");
  if (clock) clock.textContent = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

function startClock() {
  if (clockTimer) return;
  tickClock();
  clockTimer = setInterval(tickClock, 10000);
}

function stopClock() {
  if (!clockTimer) return;
  clearInterval(clockTimer);
  clockTimer = null;
}

async function init() {
  startClock();
  bindGlobalEvents();
  views.games.bindEvents();
  views.clips.bindEvents();
  views.voice.bindEvents();
  views.media.bindEvents();
  views.music.bindEvents();
  views.downloads.bindEvents();
  views.system.bindEvents();
  views.overlay.bindEvents();
  bindTauriEvents();

  if (isTauri) {
    const [st, games, media, sf, protons, rec, vk, upd] = await Promise.all([
      call("get_state"),
      call("list_games"),
      call("list_media_apps"),
      call("spotifast_status"),
      call("list_proton_tools"),
      call("sanerec_status"),
      call("vesktop_status"),
      call("updates_status"),
    ]);
    if (Array.isArray(protons) && protons.length > 0) state.protonTools = protons;
    if (st) {
      state.mode = st.mode;
      state.profile = st.profile;
      state.controllers = st.controllers || [];
      state.session = st.active_session || null;
    }
    state.games = Array.isArray(games) ? games : [];
    state.media = Array.isArray(media) ? media : [];
    if (sf) state.sf = sf;
    if (rec) state.rec = rec;
    if (vk) state.vesktop = vk;
    if (upd) state.updates = upd;
  } else {
    state.games = PREVIEW_GAMES;
    state.media = PREVIEW_MEDIA;
    state.sf = PREVIEW_SF;
    state.rec = PREVIEW_REC;
    state.vesktop = PREVIEW_VESKTOP;
    state.updates = PREVIEW_UPDATES;
  }

  if (state.games.length > 0) state.selectedId = state.games[0].id;
  if (state.controllers.length > 0 && state.controllers[0]?.layout) {
    nav.updateGlyphs(state.controllers[0].layout);
  }

  views.games.initFavorites();
  views.system.renderProfile();
  views.system.renderModes();
  renderControllers();
  views.games.renderSession();
  views.games.renderHero();
  views.games.renderShelf();
  views.media.renderMedia();
  views.music.renderSpotifast();
  views.clips.renderSanerecStatus();
  views.clips.renderClipVolume();
  views.voice.renderVesktop();
  views.system.renderUpdates();
  views.system.renderSfxUi();
  await wizard.init();
  views.system.renderModes();
  if (isTauri) call("sfx_set_muted", { muted: sfx.isMuted() });
  requestAnimationFrame(() => nav.focusPrimaryForTab());
}

init();
