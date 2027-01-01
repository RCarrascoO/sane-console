import { OnScreenKeyboard } from "./osk.js";
import { sfx } from "./sfx.js";
import { createConnectivityController } from "./connectivity.js";
import { initWizard } from "./wizard.js";
import { state, PREVIEW_GAMES, PREVIEW_MEDIA, PREVIEW_SF, PREVIEW_REC, PREVIEW_VESKTOP, PREVIEW_UPDATES, PREVIEW_APP_UPDATE } from "./js/state.js";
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
import { createPepoMoteView } from "./js/views/pepomote.js";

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
    } else if (osk.targetInput?.id === "emu-dolphin-dir-input") {
      const input = $("emu-dolphin-dir-input");
      if (input) input.value = text || "";
      requestAnimationFrame(() => nav.focusEl($("btn-emu-dolphin-add-dir")));
    } else if (osk.targetInput?.id === "sgdb-key-input") {
      const input = $("sgdb-key-input");
      if (input) input.value = text || "";
      requestAnimationFrame(() => nav.focusEl($("btn-sgdb-save")));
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
  setOverlay: (open, tab) => views.overlay.setOverlay(open, tab),
  resumeFromOverlay: () => views.overlay.resumeFromOverlay(),
  hideLaunchScreen: () => views.games.hideLaunchScreen(),
  isLaunchScreenOpen: () => views.games.isLaunchScreenOpen(),
  closeUpdateModal: (r) => views.system.closeUpdateModal(r),
  closeDlGameModal: (r) => views.downloads.closeDlGameModal(r),
  closeClipModal: (r) => views.clips.closeClipModal(r),
  closeClipSettingsModal: (r) => views.clips.closeClipSettingsModal?.(r),
  closeProtonModal: (r) => views.games.closeProtonModal(r),
  closeGameOptionsModal: (r) => views.games.closeGameOptionsModal?.(r),
  onSelectGame: (id, scroll) => views.games.selectGame(id, scroll),
  onLaunchSelected: () => views.games.launchSelected(),
  onToggleFavorite: () => views.games.toggleFavorite(),
  onOpenGameOptions: () => views.games.openGameOptionsModal?.(),
  onOpenGamesSearch: () => views.games.openGamesSearchOsk(),
  onSaveClip: () => { if (isTauri) call("sanerec_save_clip"); },
});

const connectivity = createConnectivityController({
  state, osk, sfx, invoke, isTauri, toast,
  focusEl: (el) => nav.focusEl(el),
  setTab,
  isSuspended: () => Boolean(state.consoleSuspended),
  focusFallback: () => nav.focusPrimaryForTab(),
  onOpenPepoMote: () => views.pepomote?.open?.(),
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
views.system = createSystemController({ state, sfx, osk, nav, getWizard: () => wizard, getConnectivity: () => connectivity, getViews: () => views, onSetTab: setTab });
views.pepomote = createPepoMoteView({
  state,
  call,
  toast,
  sfx,
  nav,
  onPrelaunchReady: (g) => views.games.launchGameDirect(g, "use"),
  onPrelaunchPhysical: (g) => views.games.launchGameDirect(g, "physical"),
  onStatusChange: () => {
    renderControllers();
    views.overlay.renderOverlayControllers?.();
  },
});
views.overlay = createOverlayController({
  state, sfx, nav, getViews: () => views,
  getConnectivity: () => connectivity,
  onOpenTab: setTab,
  onHideLaunchScreen: () => views.games.hideLaunchScreen(),
  onToggleSfx: () => views.system.toggleSfxMute(),
  onCycleProfile: () => views.system.cycleProfile(),
  onToggleCursor: toggleCursor,
  onCloseSession: () => views.games.closeSession(),
  onChangeMode: (m) => views.system.changeMode(m),
});

const UTILITY_VIEW_LABELS = {
  clips: "Álbum",
  voice: "Chat de voz",
  music: "Música",
  downloads: "Descargas",
  system: "Ajustes",
};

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
  const backPill = $("topbar-back-pill");
  const viewName = $("topbar-view-name");
  const utilityLabel = UTILITY_VIEW_LABELS[tab] || "";
  if (backPill) backPill.classList.toggle("hidden", !utilityLabel);
  if (viewName && utilityLabel) viewName.textContent = utilityLabel;
  document.querySelectorAll(".view").forEach((v) => {
    v.classList.toggle("active", v.dataset.view === tab);
  });
  if (tab === "clips") {
    views.clips.loadClips();
    views.clips.refreshSanerec();
  }
  if (tab === "voice") views.voice.refreshVesktop();
  if (tab === "system") {
    views.system.renderAppUpdate?.();
    views.system.refreshUpdates();
    views.system.refreshDolphinEasy?.();
    views.system.refreshArtworkStatus?.();
    views.system.renderLibraryStats?.();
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

function cycleTab() {
  setTab(state.tab === "games" ? "media" : "games");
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
  views.overlay.renderOverlayControllers?.();
}

async function handleConfigUpdated(cfg) {
  if (!cfg || typeof cfg !== "object") return;
  if (cfg.default_profile && ["pc", "tv", "mobile"].includes(cfg.default_profile)) {
    state.profile = cfg.default_profile;
    views.system.renderProfile();
  }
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

  $("brand-btn")?.addEventListener("click", () => {
    views.games.closeAllGames?.(false);
    setTab("games");
  });
  $("topbar-back-pill")?.addEventListener("click", () => setTab("games"));
  $("pill-activity")?.addEventListener("click", (e) => {
    const target = e.currentTarget?.dataset?.targetTab || "games";
    setTab(target);
  });
  $("pill-updates")?.addEventListener("click", () => {
    state.lastDockOrigin = "system";
    setTab("system");
    connectivity.setSystemPane("updates");
    requestAnimationFrame(() => nav.focusEl($("btn-upd-launch")));
  });
  $("btn-menu")?.addEventListener("click", () => views.overlay.setOverlay(!state.overlayOpen));

  document.querySelectorAll("#home-dock [data-dock]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const dock = btn.dataset.dock;
      if (dock === "controllers") {
        state.lastDockOrigin = "controllers";
        connectivity.openControllersModal();
      } else if (dock === "power") {
        views.overlay.setOverlay(true, "power");
      } else if (dock) {
        state.lastDockOrigin = dock;
        setTab(dock);
      }
    });
  });

  $("btn-rescan-games")?.addEventListener("click", async () => {
    if (!isTauri) {
      views.system.renderLibraryStats?.();
      toast("Biblioteca actualizada (preview)");
      return;
    }
    toast("Escaneando biblioteca…");
    const games = await call("list_games");
    if (Array.isArray(games)) {
      state.games = games;
      views.games.initFavorites();
      views.games.renderShelf();
      views.games.renderHero();
      views.games.renderAllGamesGrid();
      views.system.renderLibraryStats?.();
      toast(`${games.length} juegos encontrados`);
      call("artwork_fetch_missing", { force: false });
    }
  });

  $("btn-sys-connect-bt-pad")?.addEventListener("click", () => {
    connectivity.connectBluetoothFromModal?.();
  });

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

  listen("pepomote-changed", ({ payload }) => {
    state.pepomote = payload || null;
    renderControllers();
    views.overlay.renderOverlayControllers?.();
    if (state.pepomoteModalOpen) views.pepomote.render?.(payload);
  });

  listen("open-pepomote-modal", () => {
    views.pepomote?.open?.();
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

  listen("sfx-changed", ({ payload }) => {
    sfx.setMuted(Boolean(payload));
    views.system.renderSfxUi();
  });

  listen("artwork-updated", ({ payload }) => views.games.applyArtworkUpdate?.(payload));

  listen("updates-changed", ({ payload }) => {
    if (payload) { state.updates = payload; views.system.renderUpdates(); }
  });

  listen("app-update-changed", ({ payload }) => {
    if (payload) { state.appUpdate = payload; views.system.renderAppUpdate?.(); }
  });

  listen("app-update-progress", ({ payload }) => {
    views.system.handleAppUpdateProgress?.(payload);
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
  const txt = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  const clock = $("clock");
  if (clock) clock.textContent = txt;
  const ovClock = $("ov-clock");
  if (ovClock) ovClock.textContent = txt;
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
  views.pepomote.bindEvents();
  bindTauriEvents();

  if (isTauri) {
    const [st, games, media, sf, protons, rec, vk, upd, appUpd, pmPrefs, dolphinEasy, artwork, pepomote] = await Promise.all([
      call("get_state"),
      call("list_games"),
      call("list_media_apps"),
      call("spotifast_status"),
      call("list_proton_tools"),
      call("sanerec_status"),
      call("vesktop_status"),
      call("updates_status"),
      call("app_update_status"),
      call("pepomote_get_game_prefs"),
      call("dolphin_easy_status"),
      call("artwork_status"),
      call("pepomote_status"),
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
    if (appUpd) state.appUpdate = appUpd;
    if (pmPrefs && typeof pmPrefs === "object") state.pepomotePrefs = pmPrefs;
    if (pepomote && typeof pepomote === "object") state.pepomote = pepomote;
    if (dolphinEasy && typeof dolphinEasy === "object") state.dolphinEasy = dolphinEasy;
    if (artwork && typeof artwork === "object") state.artwork = artwork;
    call("artwork_fetch_missing", { force: false });
  } else {
    state.games = PREVIEW_GAMES;
    state.media = PREVIEW_MEDIA;
    state.sf = PREVIEW_SF;
    state.rec = PREVIEW_REC;
    state.vesktop = PREVIEW_VESKTOP;
    state.updates = PREVIEW_UPDATES;
    state.appUpdate = { ...PREVIEW_APP_UPDATE };
  }

  if (state.controllers.length > 0 && state.controllers[0]?.layout) {
    nav.updateGlyphs(state.controllers[0].layout);
  }

  views.games.initFavorites();
  views.system.initOledMode?.();
  views.system.renderProfile();
  views.system.renderModes();
  views.system.renderLibraryStats?.();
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
  views.system.renderAppUpdate?.();
  views.system.renderDolphinEasy?.();
  views.system.renderArtworkStatus?.();
  views.system.renderSfxUi();
  await wizard.init();
  views.system.renderModes();
  views.system.renderOledUi?.();
  if (isTauri) call("sfx_set_muted", { muted: sfx.isMuted() });
  requestAnimationFrame(() => nav.focusPrimaryForTab());
}

init();
