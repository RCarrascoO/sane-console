/**
 * sane-console - app.js
 * Frontend de consola pura (PS5 / Steam Deck / Xbox aesthetic, 100% offline, Tauri IPC).
 */

import { OnScreenKeyboard } from "./osk.js";

// Tauri IPC helpers
const invoke = window.__TAURI__?.core?.invoke;
const listen = window.__TAURI__?.event?.listen;
const convertFileSrc = window.__TAURI__?.core?.convertFileSrc || ((p) => p);
const resolveImgSrc = (p) => {
  if (!p) return "";
  if (p.startsWith("http://") || p.startsWith("https://") || p.startsWith("file://") || p.startsWith("data:") || p.startsWith("asset://")) {
    return p;
  }
  return convertFileSrc(p);
};

class SaneConsoleApp {
  constructor() {
    this.state = {
      mode: "gaming", // "trabajo" | "gaming" | "all"
      profile: "pc",  // "pc" | "tv" | "mobile"
      controllers: [],
      active_session: null,
      outputs: [],
      inhibit_active: false
    };

    this.games = [];
    this.mediaApps = [];
    this.spotifast = {
      available: false,
      playing: false,
      title: "Sin reproducción",
      artist: "Spotifast",
      album: "-",
      art_url: "",
      position_sec: 0,
      duration_sec: 100,
      volume: 80,
      shuffle: false,
      repeat: "off"
    };

    this.activeTab = "games"; // "games" | "media" | "spotifast" | "modes"
    this.gamesFilter = "all"; // "all" | "steam" | "dolphin" | "epic" | "custom"
    this.selectedGameId = null;
    this.gamescopeEnabled = false;
    this.cursorModeEnabled = false;
    this.isOverlayOpen = false;

    // Demo data fallback if Tauri is absent
    this.isDemoMode = !window.__TAURI__;

    this.osk = null;
    this.spatialNavItems = [];
    this.spatialIndex = 0;

    this.init();
  }

  async init() {
    console.log("⚡ SaneConsoleApp initializing...", { isDemoMode: this.isDemoMode });

    this.initDOMReferences();
    this.initEventListeners();
    this.initClock();

    // Initialize OSK
    this.osk = new OnScreenKeyboard({
      onEnter: (txt) => {
        const activeEl = document.activeId || document.activeElement;
        if (activeEl && activeEl.id === "sf-search-input") {
          this.spotifastPlaySearch(txt);
        }
      },
      onClose: () => {
        // OSK closed
      }
    });

    await this.fetchBackendState();
    await this.fetchGames();
    await this.fetchMediaApps();
    await this.fetchSpotifastStatus();

    this.setupTauriListeners();
    this.renderAll();
    this.updateSpatialNavigation();
  }

  initDOMReferences() {
    this.dom = {
      body: document.body,
      consoleBg: document.getElementById("console-bg"),
      header: document.getElementById("console-header"),
      tabs: document.querySelectorAll(".tab-btn"),
      badgeProfile: document.getElementById("badge-profile"),
      txtProfile: document.getElementById("txt-profile"),
      badgePepomote: document.getElementById("badge-pepomote"),
      controllersCount: document.getElementById("controllers-count"),
      controllersSlots: document.getElementById("controllers-slots"),
      liveClock: document.getElementById("live-clock"),
      
      // Views
      viewSelector: document.getElementById("view-selector"),
      viewGames: document.getElementById("view-games"),
      viewMedia: document.getElementById("view-media"),
      viewSpotifast: document.getElementById("view-spotifast"),
      viewModes: document.getElementById("view-modes"),

      // Games View
      heroBanner: document.getElementById("game-hero-banner"),
      heroSourceBadge: document.getElementById("hero-source-badge"),
      heroInstalledBadge: document.getElementById("hero-installed-badge"),
      heroTitle: document.getElementById("hero-title"),
      heroDesc: document.getElementById("hero-desc"),
      btnPlayGame: document.getElementById("btn-play-game"),
      btnToggleGamescope: document.getElementById("btn-toggle-gamescope"),
      txtGamescopeStatus: document.getElementById("txt-gamescope-status"),
      gamesGrid: document.getElementById("games-grid"),
      filterChips: document.querySelectorAll(".filter-chip"),

      // Media View
      mediaGrid: document.getElementById("media-grid"),

      // Spotifast View
      sfArt: document.getElementById("sf-art"),
      sfStatusText: document.getElementById("sf-status-text"),
      sfTitle: document.getElementById("sf-title"),
      sfArtist: document.getElementById("sf-artist"),
      sfAlbum: document.getElementById("sf-album"),
      sfTimeCurrent: document.getElementById("sf-time-current"),
      sfTimeTotal: document.getElementById("sf-time-total"),
      sfProgressFill: document.getElementById("sf-progress-fill"),
      sfSearchInput: document.getElementById("sf-search-input"),
      sfBtnSearch: document.getElementById("sf-btn-search"),
      sfBtnOsk: document.getElementById("sf-btn-osk"),

      // Mini Spotifast
      miniSpotifast: document.getElementById("mini-spotifast"),
      miniSfArt: document.getElementById("mini-sf-art"),
      miniSfTitle: document.getElementById("mini-sf-title"),
      miniSfArtist: document.getElementById("mini-sf-artist"),
      miniSfPlay: document.getElementById("mini-sf-play"),
      miniSfPrev: document.getElementById("mini-sf-prev"),
      miniSfNext: document.getElementById("mini-sf-next"),

      // Quick Overlay
      quickOverlay: document.getElementById("quick-overlay"),
      overlaySfStatus: document.getElementById("overlay-sf-status"),
      overlayTxtProfile: document.getElementById("overlay-txt-profile"),
      overlayTxtCursor: document.getElementById("overlay-txt-cursor"),
      overlayBtnCloseSession: document.getElementById("overlay-btn-close-session"),

      // OSK
      oskRoot: document.getElementById("osk-root")
    };
  }

  initEventListeners() {
    // Header tabs
    this.dom.tabs.forEach(btn => {
      btn.addEventListener("click", () => {
        const tab = btn.getAttribute("data-tab");
        if (tab === "modes") {
          this.switchView("selector");
        } else {
          this.switchTab(tab);
        }
      });
    });

    // Profile Badge click (cycle PC -> TV -> Mobile -> PC)
    if (this.dom.badgeProfile) {
      this.dom.badgeProfile.addEventListener("click", () => this.cycleProfile());
    }

    // Pepomote Badge click
    if (this.dom.badgePepomote) {
      this.dom.badgePepomote.addEventListener("click", () => this.launchPepomote());
    }

    // Game play & gamescope buttons
    if (this.dom.btnPlayGame) {
      this.dom.btnPlayGame.addEventListener("click", () => this.launchSelectedGame());
    }
    if (this.dom.btnToggleGamescope) {
      this.dom.btnToggleGamescope.addEventListener("click", () => this.toggleGamescope());
    }

    // Games filter chips
    this.dom.filterChips.forEach(chip => {
      chip.addEventListener("click", () => {
        this.dom.filterChips.forEach(c => c.classList.remove("active"));
        chip.classList.add("active");
        this.gamesFilter = chip.getAttribute("data-filter");
        this.renderGamesGrid();
      });
    });

    // Media launch buttons
    document.querySelectorAll("[data-launch-media]").forEach(btn => {
      btn.addEventListener("click", () => {
        const mediaId = btn.getAttribute("data-launch-media");
        this.launchMedia(mediaId);
      });
    });

    // Spotifast controls
    document.querySelectorAll(".sf-ctl-btn[data-cmd]").forEach(btn => {
      btn.addEventListener("click", () => {
        const cmd = btn.getAttribute("data-cmd");
        this.sendSpotifastCmd(cmd);
      });
    });

    // Spotifast search
    if (this.dom.sfBtnSearch && this.dom.sfSearchInput) {
      this.dom.sfBtnSearch.addEventListener("click", () => {
        this.spotifastPlaySearch(this.dom.sfSearchInput.value);
      });
    }
    if (this.dom.sfBtnOsk && this.dom.sfSearchInput) {
      this.dom.sfBtnOsk.addEventListener("click", () => {
        this.osk.show(this.dom.sfSearchInput, this.dom.sfSearchInput.value);
      });
    }

    // Mini spotifast controls
    if (this.dom.miniSfPlay) {
      this.dom.miniSfPlay.addEventListener("click", () => this.sendSpotifastCmd("play-pause"));
    }
    if (this.dom.miniSfPrev) {
      this.dom.miniSfPrev.addEventListener("click", () => this.sendSpotifastCmd("previous"));
    }
    if (this.dom.miniSfNext) {
      this.dom.miniSfNext.addEventListener("click", () => this.sendSpotifastCmd("next"));
    }

    // Selector Mode cards
    document.querySelectorAll("[data-mode-action]").forEach(card => {
      card.addEventListener("click", () => {
        const mode = card.getAttribute("data-mode-action");
        this.switchMode(mode);
      });
    });

    // Submode buttons in selector/modes
    document.querySelectorAll("[data-profile]").forEach(btn => {
      btn.addEventListener("click", () => {
        const prof = btn.getAttribute("data-profile");
        this.setGamingProfile(prof);
      });
    });

    // Power actions
    document.querySelectorAll("[data-power]").forEach(btn => {
      btn.addEventListener("click", () => {
        const action = btn.getAttribute("data-power");
        this.powerAction(action);
      });
    });

    // Quick Overlay item actions
    document.querySelectorAll(".overlay-item[data-action]").forEach(btn => {
      btn.addEventListener("click", () => {
        const action = btn.getAttribute("data-action");
        this.handleOverlayAction(action);
      });
    });

    // Global keyboard navigation (Arrow keys, Enter, Esc, F10, Tab, X)
    window.addEventListener("keydown", (e) => {
      if (this.osk && this.osk.isOpen) {
        if (e.key === "Escape") {
          this.osk.hide();
          e.preventDefault();
        }
        return;
      }

      if (e.key === "F10") {
        this.toggleOverlay();
        e.preventDefault();
        return;
      }

      if (e.key === "Escape" || e.key === "Backspace") {
        if (this.isOverlayOpen) {
          this.toggleOverlay();
          e.preventDefault();
        } else if (this.dom.viewSelector.style.display !== "none" && this.activeTab) {
          this.switchTab(this.activeTab);
          e.preventDefault();
        }
        return;
      }

      if (e.key === "x" || e.key === "X") {
        if (this.activeTab === "games") {
          this.toggleGamescope();
          e.preventDefault();
        }
      }

      // Spatial navigation with arrows
      if (["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(e.key)) {
        this.handleSpatialNav(e.key);
        e.preventDefault();
      } else if (e.key === "Enter") {
        const active = document.activeElement;
        if (active && typeof active.click === "function" && active !== document.body) {
          active.click();
          e.preventDefault();
        }
      }
    });
  }

  initClock() {
    const update = () => {
      const now = new Date();
      const hours = String(now.getHours()).padStart(2, "0");
      const mins = String(now.getMinutes()).padStart(2, "0");
      if (this.dom.liveClock) {
        this.dom.liveClock.textContent = `${hours}:${mins}`;
      }
    };
    update();
    setInterval(update, 10000);
  }

  // --- Tauri IPC Calls & Fallbacks ---

  async fetchBackendState() {
    if (this.isDemoMode) {
      this.state = {
        mode: "gaming",
        profile: "pc",
        controllers: [{ id: 1, name: "Xbox Wireless Controller", layout: "xbox" }],
        active_session: null,
        outputs: [],
        inhibit_active: false
      };
      return;
    }
    try {
      const res = await invoke("get_state");
      if (res) this.state = res;
    } catch (e) {
      console.error("Failed to get_state:", e);
    }
  }

  async fetchGames() {
    if (this.isDemoMode) {
      this.games = [
        { id: "game-1", title: "Cyberpunk 2077", source: "steam", exec: "cyberpunk", args: "", cover: null, hero: null, installed: true, use_gamescope: true, app_id: "1091500", rom_path: "" },
        { id: "game-2", title: "Metroid Prime", source: "dolphin", exec: "dolphin-emu", args: "", cover: null, hero: null, installed: true, use_gamescope: false, app_id: "", rom_path: "/games/metroid.iso" },
        { id: "game-3", title: "Hades", source: "epic", exec: "hades", args: "", cover: null, hero: null, installed: false, use_gamescope: false, app_id: "", rom_path: "" },
        { id: "game-4", title: "Elden Ring", source: "steam", exec: "eldenring", args: "", cover: null, hero: null, installed: true, use_gamescope: true, app_id: "1245620", rom_path: "" }
      ];
      if (this.games.length > 0) this.selectGame(this.games[0].id);
      return;
    }
    try {
      const res = await invoke("list_games");
      if (Array.isArray(res)) {
        this.games = res;
        if (this.games.length > 0 && !this.selectedGameId) {
          this.selectGame(this.games[0].id);
        }
      }
    } catch (e) {
      console.error("Failed to list_games:", e);
    }
  }

  async fetchMediaApps() {
    if (this.isDemoMode) {
      this.mediaApps = [
        { id: "vacuumtube", title: "YouTube / VacuumTube", kind: "web", exec: "vacuumtube", args: "", url: "https://youtube.com" },
        { id: "crunchyroll", title: "Crunchyroll", kind: "web", exec: "crunchyroll", args: "", url: "https://crunchyroll.com" },
        { id: "netflix", title: "Netflix", kind: "web", exec: "netflix", args: "", url: "https://netflix.com" }
      ];
      return;
    }
    try {
      const res = await invoke("list_media_apps");
      if (Array.isArray(res)) this.mediaApps = res;
    } catch (e) {
      console.error("Failed to list_media_apps:", e);
    }
  }

  async fetchSpotifastStatus() {
    if (this.isDemoMode) {
      this.spotifast = {
        available: true,
        playing: true,
        title: "Cyberpunk 2077 - Main Theme",
        artist: "P.T. Adamczyk",
        album: "Cyberpunk 2077 OST",
        art_url: "",
        position_sec: 42,
        duration_sec: 215,
        volume: 80,
        shuffle: false,
        repeat: "off"
      };
      this.updateSpotifastUI();
      return;
    }
    try {
      const res = await invoke("spotifast_status");
      if (res) {
        this.spotifast = res;
        this.updateSpotifastUI();
      }
    } catch (e) {
      console.error("Failed to spotifast_status:", e);
    }
  }

  setupTauriListeners() {
    if (!listen) return;

    listen("gamepad-action", (event) => {
      const { player, action, layout } = event.payload || {};
      this.handleGamepadAction(action);
    });

    listen("input-device", (event) => {
      const { mode, layout } = event.payload || {};
      if (layout) this.dom.body.setAttribute("data-input", layout);
    });

    listen("controllers-changed", (event) => {
      const controllers = event.payload || [];
      this.state.controllers = controllers;
      this.updateControllersUI();
    });

    listen("session-changed", (event) => {
      const session = event.payload || null;
      this.state.active_session = session;
      this.updateSessionUI();
    });

    listen("mode-changed", (event) => {
      const { mode, profile } = event.payload || {};
      if (mode) this.state.mode = mode;
      if (profile) this.setGamingProfile(profile, false);
      this.renderAll();
    });

    listen("spotifast-changed", (event) => {
      const nowPlaying = event.payload;
      if (nowPlaying) {
        this.spotifast = nowPlaying;
        this.updateSpotifastUI();
      }
    });
  }

  // --- Actions & Commands ---

  async switchMode(mode) {
    if (this.isDemoMode) {
      this.state.mode = mode;
      if (mode === "gaming") this.switchTab("games");
      else this.switchTab("games");
      this.renderAll();
      return;
    }
    try {
      const res = await invoke("switch_mode", { mode, profile: this.state.profile });
      if (res) this.state = res;
      this.switchTab("games");
    } catch (e) {
      console.error("Failed to switch_mode:", e);
    }
  }

  async setGamingProfile(profile, invokeBackend = true) {
    this.state.profile = profile;
    this.dom.body.setAttribute("data-profile", profile);
    if (this.dom.txtProfile) this.dom.txtProfile.textContent = profile.toUpperCase();
    if (this.dom.overlayTxtProfile) this.dom.overlayTxtProfile.textContent = profile.toUpperCase();

    // Update active state on buttons
    document.querySelectorAll("[data-profile]").forEach(btn => {
      if (btn.getAttribute("data-profile") === profile) btn.classList.add("active");
      else btn.classList.remove("active");
    });

    if (!this.isDemoMode && invokeBackend) {
      try {
        const res = await invoke("set_gaming_profile", { profile });
        if (res) this.state = res;
      } catch (e) {
        console.error("Failed to set_gaming_profile:", e);
      }
    }
  }

  cycleProfile() {
    const profiles = ["pc", "tv", "mobile"];
    const idx = profiles.indexOf(this.state.profile);
    const next = profiles[(idx + 1) % profiles.length];
    this.setGamingProfile(next);
  }

  async launchSelectedGame() {
    if (!this.selectedGameId) return;
    const game = this.games.find(g => g.id === this.selectedGameId);
    if (!game) return;

    if (this.isDemoMode) {
      alert(`[DEMO] Lanzando juego: ${game.title} (Gamescope: ${this.gamescopeEnabled})`);
      return;
    }
    try {
      const session = await invoke("launch_game", { id: game.id, gamescope: this.gamescopeEnabled });
      this.state.active_session = session;
    } catch (e) {
      console.error("Failed to launch_game:", e);
    }
  }

  async launchMedia(mediaId) {
    if (this.isDemoMode) {
      alert(`[DEMO] Lanzando app media: ${mediaId}`);
      return;
    }
    try {
      const session = await invoke("launch_media", { id: mediaId });
      this.state.active_session = session;
    } catch (e) {
      console.error("Failed to launch_media:", e);
    }
  }

  async launchPepomote() {
    if (this.isDemoMode) {
      alert("[DEMO] Lanzando PepoMote");
      return;
    }
    try {
      await invoke("launch_pepomote");
    } catch (e) {
      console.error("Failed to launch_pepomote:", e);
    }
  }

  async closeActiveSession() {
    if (this.isDemoMode) {
      this.state.active_session = null;
      alert("[DEMO] Sesión activa cerrada.");
      return;
    }
    try {
      await invoke("close_active_session");
      this.state.active_session = null;
    } catch (e) {
      console.error("Failed to close_active_session:", e);
    }
  }

  async sendSpotifastCmd(action, value = null) {
    if (this.isDemoMode) {
      if (action === "play-pause") this.spotifast.playing = !this.spotifast.playing;
      this.updateSpotifastUI();
      return;
    }
    try {
      const res = await invoke("spotifast_cmd", { action, value });
      if (res) {
        this.spotifast = res;
        this.updateSpotifastUI();
      }
    } catch (e) {
      console.error("Failed to spotifast_cmd:", e);
    }
  }

  async spotifastPlaySearch(query) {
    if (!query) return;
    if (this.isDemoMode) {
      this.spotifast.title = `Resultado: ${query}`;
      this.spotifast.artist = "Búsqueda Local";
      this.spotifast.playing = true;
      this.updateSpotifastUI();
      return;
    }
    try {
      const res = await invoke("spotifast_play_search", { query });
      if (res) {
        this.spotifast = res;
        this.updateSpotifastUI();
      }
    } catch (e) {
      console.error("Failed to spotifast_play_search:", e);
    }
  }

  async toggleCursorMode() {
    this.cursorModeEnabled = !this.cursorModeEnabled;
    if (this.dom.overlayTxtCursor) {
      this.dom.overlayTxtCursor.textContent = this.cursorModeEnabled ? "ON" : "OFF";
    }
    if (!this.isDemoMode) {
      try {
        await invoke("set_cursor_mode", { enabled: this.cursorModeEnabled });
      } catch (e) {
        console.error("Failed to set_cursor_mode:", e);
      }
    }
  }

  async powerAction(action) {
    if (this.isDemoMode) {
      alert(`[DEMO] Power Action: ${action}`);
      return;
    }
    try {
      await invoke("power_action", { action });
    } catch (e) {
      console.error("Failed to power_action:", e);
    }
  }

  // --- Navigation & Views ---

  switchTab(tabName) {
    this.activeTab = tabName;
    this.dom.tabs.forEach(btn => {
      if (btn.getAttribute("data-tab") === tabName) {
        btn.classList.add("active");
        btn.setAttribute("aria-selected", "true");
      } else {
        btn.classList.remove("active");
        btn.setAttribute("aria-selected", "false");
      }
    });

    // Hide selector, show views
    this.dom.viewSelector.style.display = "none";
    this.dom.viewGames.style.display = tabName === "games" ? "flex" : "none";
    this.dom.viewMedia.style.display = tabName === "media" ? "flex" : "none";
    this.dom.viewSpotifast.style.display = tabName === "spotifast" ? "flex" : "none";
    this.dom.viewModes.style.display = tabName === "modes" ? "flex" : "none";

    // Manage Mini Spotifast visibility (only show in games or media if available)
    if (this.dom.miniSpotifast) {
      if ((tabName === "games" || tabName === "media") && this.spotifast.available) {
        this.dom.miniSpotifast.classList.remove("hidden");
      } else {
        this.dom.miniSpotifast.classList.add("hidden");
      }
    }

    this.updateSpatialNavigation();
  }

  switchView(viewName) {
    if (viewName === "selector") {
      this.dom.viewSelector.style.display = "flex";
      this.dom.viewGames.style.display = "none";
      this.dom.viewMedia.style.display = "none";
      this.dom.viewSpotifast.style.display = "none";
      this.dom.viewModes.style.display = "none";
      if (this.dom.miniSpotifast) this.dom.miniSpotifast.classList.add("hidden");
    }
    this.updateSpatialNavigation();
  }

  toggleOverlay() {
    this.isOverlayOpen = !this.isOverlayOpen;
    if (this.dom.quickOverlay) {
      this.dom.quickOverlay.style.display = this.isOverlayOpen ? "flex" : "none";
    }
    if (this.isOverlayOpen) {
      this.updateSpatialNavigation();
    }
  }

  handleOverlayAction(action) {
    this.toggleOverlay();
    switch (action) {
      case "resume":
        break;
      case "spotifast-toggle":
        this.sendSpotifastCmd("play-pause");
        break;
      case "submode-cycle":
        this.cycleProfile();
        break;
      case "cursor-toggle":
        this.toggleCursorMode();
        break;
      case "pepomote":
        this.launchPepomote();
        break;
      case "close-session":
        this.closeActiveSession();
        break;
      case "selector-mode":
        this.switchView("selector");
        break;
      case "poweroff":
        this.powerAction("poweroff");
        break;
    }
  }

  toggleGamescope() {
    this.gamescopeEnabled = !this.gamescopeEnabled;
    if (this.dom.txtGamescopeStatus) {
      this.dom.txtGamescopeStatus.textContent = this.gamescopeEnabled ? "ON" : "OFF";
    }
    const game = this.games.find(g => g.id === this.selectedGameId);
    if (game) game.use_gamescope = this.gamescopeEnabled;
  }

  selectGame(gameId) {
    this.selectedGameId = gameId;
    const game = this.games.find(g => g.id === gameId);
    if (!game) return;

    // Update Hero Banner
    if (this.dom.heroTitle) this.dom.heroTitle.textContent = game.title;
    if (this.dom.heroDesc) this.dom.heroDesc.textContent = `Fuente: ${game.source.toUpperCase()} · Ejecutable: ${game.exec}`;
    
    if (this.dom.heroSourceBadge) {
      this.dom.heroSourceBadge.textContent = game.source;
      this.dom.heroSourceBadge.className = `badge source-${game.source}`;
    }

    if (this.dom.heroInstalledBadge) {
      this.dom.heroInstalledBadge.textContent = game.installed ? "Instalado" : "No instalado";
      this.dom.heroInstalledBadge.className = `badge ${game.installed ? "installed-yes" : "installed-no"}`;
    }

    if (this.dom.btnPlayGame) {
      this.dom.btnPlayGame.disabled = !game.installed;
    }

    this.gamescopeEnabled = game.use_gamescope;
    if (this.dom.txtGamescopeStatus) {
      this.dom.txtGamescopeStatus.textContent = this.gamescopeEnabled ? "ON" : "OFF";
    }

    if (this.dom.consoleBg && game.hero) {
      this.dom.consoleBg.style.backgroundImage = `url('${resolveImgSrc(game.hero)}')`;
    }

    // Highlight card in grid
    document.querySelectorAll(".game-card").forEach(card => {
      if (card.getAttribute("data-game-id") === gameId) card.classList.add("focused");
      else card.classList.remove("focused");
    });
  }

  // --- Rendering UI ---

  renderAll() {
    this.setGamingProfile(this.state.profile, false);
    this.renderGamesGrid();
    this.updateControllersUI();
    this.updateSessionUI();
    this.updateSpotifastUI();
  }

  renderGamesGrid() {
    if (!this.dom.gamesGrid) return;
    this.dom.gamesGrid.innerHTML = "";

    const filtered = this.games.filter(g => {
      if (this.gamesFilter === "all") return true;
      return g.source === this.gamesFilter;
    });

    if (filtered.length === 0) {
      this.dom.gamesGrid.innerHTML = `<div style="grid-column: 1/-1; text-align: center; color: var(--text-muted); padding: 3rem;">No hay juegos en esta categoría.</div>`;
      return;
    }

    filtered.forEach(game => {
      const card = document.createElement("div");
      card.className = `game-card ${game.id === this.selectedGameId ? "focused" : ""}`;
      card.setAttribute("tabindex", "0");
      card.setAttribute("data-nav", "games");
      card.setAttribute("data-game-id", game.id);

      const coverUrl = game.cover ? resolveImgSrc(game.cover) : "";
      const coverStyle = coverUrl ? `background-image: url('${coverUrl}')` : "";

      card.innerHTML = `
        <div class="game-card-cover" style="${coverStyle}">
          ${!game.installed ? '<div style="position:absolute; top:8px; right:8px;" class="badge installed-no">No instalado</div>' : ''}
        </div>
        <div class="game-card-info">
          <div class="game-card-title">${game.title}</div>
          <div class="game-card-source">${game.source}</div>
        </div>
      `;

      card.addEventListener("click", () => {
        this.selectGame(game.id);
        this.launchSelectedGame();
      });
      card.addEventListener("focus", () => {
        this.selectGame(game.id);
      });

      this.dom.gamesGrid.appendChild(card);
    });
  }

  updateControllersUI() {
    const count = this.state.controllers.length;
    if (this.dom.controllersCount) this.dom.controllersCount.textContent = count;
    if (this.dom.controllersSlots) {
      this.dom.controllersSlots.innerHTML = "";
      for (let i = 0; i < 4; i++) {
        const dot = document.createElement("div");
        dot.className = `slot-dot ${i < count ? "connected" : ""}`;
        this.dom.controllersSlots.appendChild(dot);
      }
    }
  }

  updateSessionUI() {
    const hasSession = !!this.state.active_session;
    if (this.dom.overlayBtnCloseSession) {
      this.dom.overlayBtnCloseSession.style.display = hasSession ? "flex" : "none";
    }
  }

  updateSpotifastUI() {
    const sf = this.spotifast;
    if (this.dom.sfTitle) this.dom.sfTitle.textContent = sf.title || "Sin reproducción";
    if (this.dom.sfArtist) this.dom.sfArtist.textContent = sf.artist || "Spotifast";
    if (this.dom.sfAlbum) this.dom.sfAlbum.textContent = sf.album || "-";
    if (this.dom.sfStatusText) this.dom.sfStatusText.textContent = sf.playing ? "Reproduciendo" : "Pausado";
    if (this.dom.overlaySfStatus) this.dom.overlaySfStatus.textContent = sf.playing ? "Pausar" : "Reproducir";

    if (this.dom.sfArt && sf.art_url) {
      this.dom.sfArt.src = resolveImgSrc(sf.art_url);
    }

    // Mini spotifast
    if (this.dom.miniSfTitle) this.dom.miniSfTitle.textContent = sf.title || "Sin música";
    if (this.dom.miniSfArtist) this.dom.miniSfArtist.textContent = sf.artist || "Spotifast";
    if (this.dom.miniSfArt && sf.art_url) {
      this.dom.miniSfArt.src = resolveImgSrc(sf.art_url);
    }
    if (this.dom.miniSfPlay) {
      this.dom.miniSfPlay.textContent = sf.playing ? "⏸" : "▶";
    }

    if (this.dom.miniSpotifast) {
      if ((this.activeTab === "games" || this.activeTab === "media") && sf.available) {
        this.dom.miniSpotifast.classList.remove("hidden");
      } else {
        this.dom.miniSpotifast.classList.add("hidden");
      }
    }

    // Progress bar
    const cur = sf.position_sec || 0;
    const dur = sf.duration_sec || 100;
    const pct = Math.min(100, Math.max(0, (cur / dur) * 100));
    if (this.dom.sfProgFill) this.dom.sfProgFill.style.width = `${pct}%`;
    if (this.dom.sfTimeCurrent) this.dom.sfTimeCurrent.textContent = this.formatTime(cur);
    if (this.dom.sfTimeTotal) this.dom.sfTimeTotal.textContent = this.formatTime(dur);
  }

  formatTime(sec) {
    const m = Math.floor(sec / 60);
    const s = Math.floor(sec % 60);
    return `${m}:${s < 10 ? "0" : ""}${s}`;
  }

  // --- Gamepad & Spatial Navigation ---

  updateSpatialNavigation() {
    const activeViewSelector = this.isOverlayOpen ? this.dom.quickOverlay :
      (this.dom.viewSelector.style.display !== "none" ? this.dom.viewSelector : document.querySelector(`.console-view[data-view="${this.activeTab}"]`));

    if (!activeViewSelector) return;
    const focusable = Array.from(activeViewSelector.querySelectorAll("[tabindex='0'], button, input"));
    this.spatialNavItems = focusable.filter(el => el.offsetParent !== null);
    this.spatialIndex = 0;
  }

  handleSpatialNav(key) {
    if (this.spatialNavItems.length === 0) {
      this.updateSpatialNavigation();
      if (this.spatialNavItems.length === 0) return;
    }

    if (key === "ArrowRight" || key === "ArrowDown") {
      this.spatialIndex = (this.spatialIndex + 1) % this.spatialNavItems.length;
    } else if (key === "ArrowLeft" || key === "ArrowUp") {
      this.spatialIndex = (this.spatialIndex - 1 + this.spatialNavItems.length) % this.spatialNavItems.length;
    }

    const target = this.spatialNavItems[this.spatialIndex];
    if (target) {
      target.focus();
    }
  }

  handleGamepadAction(action) {
    if (this.osk && this.osk.isOpen) {
      this.osk.handleGamepadNav(action);
      return;
    }

    if (action === "overlay") {
      this.toggleOverlay();
      return;
    }

    if (this.isOverlayOpen) {
      if (action === "up" || action === "down") {
        this.handleSpatialNav(action === "down" ? "ArrowDown" : "ArrowUp");
      } else if (action === "confirm") {
        const active = document.activeElement;
        if (active) active.click();
      } else if (action === "back") {
        this.toggleOverlay();
      }
      return;
    }

    if (action === "lb" || action === "rb") {
      const tabs = ["games", "media", "spotifast", "modes"];
      let idx = tabs.indexOf(this.activeTab);
      if (action === "lb") idx = (idx - 1 + tabs.length) % tabs.length;
      else idx = (idx + 1) % tabs.length;
      if (tabs[idx] === "modes") this.switchView("selector");
      else this.switchTab(tabs[idx]);
      return;
    }

    if (action === "x") {
      if (this.activeTab === "games") {
        this.toggleGamescope();
      }
      return;
    }

    if (["up", "down", "left", "right"].includes(action)) {
      const keyMap = { up: "ArrowUp", down: "ArrowDown", left: "ArrowLeft", right: "ArrowRight" };
      this.handleSpatialNav(keyMap[action]);
    } else if (action === "confirm") {
      const active = document.activeElement;
      if (active && typeof active.click === "function") active.click();
    } else if (action === "back") {
      if (this.dom.viewSelector.style.display !== "none") {
        this.switchTab(this.activeTab);
      } else {
        this.toggleOverlay();
      }
    }
  }
}

// Start app when DOM loaded
window.addEventListener("DOMContentLoaded", () => {
  window.saneConsoleApp = new SaneConsoleApp();
});
