import { OnScreenKeyboard } from "./osk.js";
import { sfx } from "./sfx.js";
import { createConnectivityController } from "./connectivity.js";
import { initWizard } from "./wizard.js";

const invoke = window.__TAURI__?.core?.invoke;
const listen = window.__TAURI__?.event?.listen;
const convertFileSrc = window.__TAURI__?.core?.convertFileSrc || ((p) => p);
const isTauri = Boolean(invoke);

const imgUrl = (p) => {
  if (!p) return "";
  if (/^(https?:|file:|data:|asset:|\.?\/assets\/)/.test(p)) return p;
  return convertFileSrc(p);
};

const fmtTime = (sec) => {
  const s = Math.max(0, Math.floor(sec || 0));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
};

const fmtBytes = (bytes) => {
  const n = Number(bytes || 0);
  if (n >= 1073741824) return `${(n / 1073741824).toFixed(2)} GB`;
  if (n >= 1048576) return `${(n / 1048576).toFixed(1)} MB`;
  if (n >= 1024) return `${Math.round(n / 1024)} KB`;
  return `${n} B`;
};

const fmtDate = (unix) => {
  if (!unix) return "";
  const d = new Date(unix * 1000);
  return d.toLocaleString("es-CL", { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" });
};

const $ = (id) => document.getElementById(id);

const PREVIEW_CLIPS = [
  {
    filename: "Replay_2026-12-24_22-41-10.mp4",
    path: "/tmp/Replay_1.mp4",
    discord_path: "/tmp/Replay_1_discord.mp4",
    thumb_path: "",
    size_bytes: 156300000,
    discord_size_bytes: 16400000,
    modified_unix: Math.floor(Date.now() / 1000) - 3600,
    duration_sec: 30,
    is_discord: false,
    pair_path: "/tmp/Replay_1_discord.mp4",
    pair_size_bytes: 16400000,
  },
  {
    filename: "Replay_2026-12-24_22-41-10_discord.mp4",
    path: "/tmp/Replay_1_discord.mp4",
    discord_path: "/tmp/Replay_1_discord.mp4",
    thumb_path: "",
    size_bytes: 16400000,
    discord_size_bytes: 16400000,
    modified_unix: Math.floor(Date.now() / 1000) - 3599,
    duration_sec: 30,
    is_discord: true,
    pair_path: "/tmp/Replay_1.mp4",
    pair_size_bytes: 156300000,
  },
  {
    filename: "Replay_2026-12-24_21-15-03.mp4",
    path: "/tmp/Replay_2.mp4",
    discord_path: null,
    thumb_path: "",
    size_bytes: 141300000,
    discord_size_bytes: null,
    modified_unix: Math.floor(Date.now() / 1000) - 9600,
    duration_sec: 30,
    is_discord: false,
    pair_path: null,
    pair_size_bytes: null,
  },
];

const PREVIEW_VESKTOP = {
  running: true,
  bridge_prepared: true,
  bridge_active_in_config: true,
  bridge_connected: true,
  in_voice: true,
  channel_id: "1001",
  channel_name: "Sala",
  guild_name: "San mierdin FC",
  self_mute: false,
  self_deaf: false,
  members: [
    { id: "u1", name: "LSane", avatar_url: "", speaking: true, mute: false, deaf: false, volume: 100, is_self: true },
    { id: "u2", name: "pepo", avatar_url: "", speaking: false, mute: true, deaf: false, volume: 85, is_self: false },
  ],
  voice_channels: [
    {
      id: "1001",
      name: "Sala",
      guild_id: "g1",
      guild_name: "San mierdin FC",
      member_count: 2,
      members: [
        { id: "u1", name: "LSane", avatar_url: "", speaking: true, mute: false, deaf: false, volume: 100, is_self: true },
        { id: "u2", name: "pepo", avatar_url: "", speaking: false, mute: true, deaf: false, volume: 85, is_self: false },
      ],
    },
    { id: "1002", name: "Juegos", guild_id: "g1", guild_name: "San mierdin FC", member_count: 0, members: [] },
  ],
  guilds: [
    {
      id: "g1",
      name: "San mierdin FC",
      acronym: "SmF",
      icon_url: "",
      active_voice_count: 2,
      channels: [
        {
          id: "1001",
          name: "Sala",
          guild_id: "g1",
          guild_name: "San mierdin FC",
          member_count: 2,
          members: [
            { id: "u1", name: "LSane", avatar_url: "", speaking: true, mute: false, deaf: false, volume: 100, is_self: true },
            { id: "u2", name: "pepo", avatar_url: "", speaking: false, mute: true, deaf: false, volume: 85, is_self: false },
          ],
        },
        { id: "1002", name: "Juegos", guild_id: "g1", guild_name: "San mierdin FC", member_count: 0, members: [] },
      ],
    },
    {
      id: "g2",
      name: "Japan Paw",
      acronym: "JP",
      icon_url: "",
      active_voice_count: 0,
      channels: [
        { id: "2001", name: "Sala Pública #1", guild_id: "g2", guild_name: "Japan Paw", member_count: 0, members: [] },
      ],
    },
  ],
};

const PREVIEW_UPDATES = {
  total: 3,
  pacman_count: 2,
  aur_count: 1,
  flatpak_count: 0,
  last_checked: "2026-12-25 05:00:01",
  last_run: "2026-12-23",
  checking: false,
  available: true,
  backend: "pacman",
  backend_label: "Pacman",
  system_count: 2,
  needs_sudo: true,
  packages: [
    { name: "antigravity", old_ver: "2.42.0-2", new_ver: "2.43.1-1", source: "pacman" },
    { name: "mesa", old_ver: "26.1.0-1", new_ver: "26.1.1-1", source: "pacman" },
    { name: "vesktop-bin", old_ver: "1.7.3-1", new_ver: "1.7.4-1", source: "aur" },
  ],
};

const savedClipVol = (() => {
  try {
    const raw = parseFloat(localStorage.getItem("sane-clip-volume") || "");
    if (Number.isFinite(raw)) return Math.max(0, Math.min(1, raw));
  } catch {}
  return 0.85;
})();

const state = {
  mode: "gaming",
  profile: "pc",
  tab: "games",
  filter: "all",
  clipFilter: "normal",
  clipVolume: savedClipVol,
  clipMuted: false,
  games: [],
  media: [],
  protonTools: [{ id: "", label: "Auto" }],
  protonByApp: {},
  gamescopeByApp: {},
  protonBusy: false,
  protonModalOpen: false,
  clipModalOpen: false,
  dlGameModalOpen: false,
  activeDlGame: null,
  updateModalOpen: false,
  updating: false,
  updateNeedsSudo: false,
  updateNeedsReboot: false,
  activeClip: null,
  selectedId: null,
  gamescope: false,
  cursor: false,
  controllers: [],
  session: null,
  sf: { available: false, playing: false, title: "", artist: "", album: "", art_url: "", position_sec: 0, duration_sec: 0, volume: 1, player_name: "", supports_search: false, supports_like: false },
  sysAudio: { available: false, volume_pct: 50, muted: false, default_sink_label: "", sinks: [] },
  sfResults: [],
  sfResultsQuery: "",
  sfResultsLoaded: false,
  rec: {
    available: false,
    is_running: false,
    is_recording: false,
    duration_secs: 30,
    current_buffer_secs: 0,
    recording_elapsed_secs: 0,
    max_memory_mb: 150,
    ram_usage_mb: 0,
    active_profile: "",
    output_dir: "",
    capture_desktop: true,
    capture_mic: false,
  },
  clips: [],
  clipsLoaded: false,
  vesktop: {
    running: false,
    bridge_prepared: false,
    bridge_active_in_config: false,
    bridge_connected: false,
    bridge_version: "",
    bridge_outdated: false,
    in_voice: false,
    channel_id: null,
    channel_name: "",
    guild_name: "",
    self_mute: false,
    self_deaf: false,
    members: [],
    voice_channels: [],
    guilds: [],
  },
  selectedGuildId: null,
  updates: {
    total: 0,
    pacman_count: 0,
    aur_count: 0,
    flatpak_count: 0,
    last_checked: "",
    last_run: "",
    checking: false,
    available: true,
    backend: "",
    backend_label: "",
    system_count: 0,
    needs_sudo: false,
    packages: [],
  },
  overlayOpen: false,
  ovPendingConfirm: "",
  inputLayout: "pc",
  downloads: { disks: [], items: [], loaded: false },
  dlSource: "steam",
  dlPrevBytes: {},
  dlSpeedMap: {},
  epicCatalog: [],
  epicLoaded: false,
  steamCatalog: [],
  steamCatalogQuery: "",
  steamCatalogLoaded: false,
};

let dlPollTimer = null;
let clockTimer = null;
let consoleSuspended = false;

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
  $("launch-screen")?.classList.add("hidden");
}

function toast(msg, ms = 2600) {
  const el = $("toast");
  if (!el) return;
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

let wizard = null;

const osk = new OnScreenKeyboard({
  onEnter: (text) => {
    const value = text ? text.trim() : "";
    if (osk.targetInput?.closest?.("#wizard-modal, #add-game-modal")) {
      wizard?.onOskSubmit(text);
    } else if (osk.targetInput?.id === "wifi-pass-input") {
      connectivity.onWifiPassOskSubmit(text);
    } else if (osk.targetInput?.id === "upd-pass-input") {
      $("upd-pass-input").value = text || "";
      requestAnimationFrame(() => focusEl($("btn-upd-start")));
    } else if (osk.targetInput?.id === "dl-query") {
      if (state.dlSource === "epic") loadEpicCatalog(value);
      else searchSteamCatalog(value, true);
    } else {
      searchTracks(value, true);
    }
  },
  onClose: () => {},
});

const connectivity = createConnectivityController({
  state, osk, sfx, invoke, isTauri, toast, focusEl, setTab,
  isSuspended: () => consoleSuspended,
});

wizard = initWizard({
  invoke: (cmd, args) => (isTauri ? invoke(cmd, args) : Promise.resolve(null)),
  isPreview: !isTauri,
  showToast: toast,
  openOsk: (input, opts = {}) => osk.show(input, input?.value || "", opts),
  onConfigUpdated: handleConfigUpdated,
  onGamesUpdated: handleGamesUpdated,
  setFocusTo: focusEl,
  focusFallback: () => focusPrimaryForTab(),
});

async function handleConfigUpdated(cfg) {
  if (!cfg || typeof cfg !== "object") return;
  if (isTauri) {
    const sf = await call("spotifast_status");
    if (sf) { state.sf = sf; renderSpotifast(); }
  } else {
    renderSpotifast();
  }
  renderHomeWidgets();
}

async function handleGamesUpdated(cfg) {
  if (isTauri) {
    const games = await call("list_games");
    if (Array.isArray(games)) {
      state.games = games;
      if (!state.games.some((g) => g.id === state.selectedId)) {
        state.selectedId = state.games[0]?.id || null;
      }
      renderShelf();
      renderHero();
    }
    return;
  }
  const custom = Array.isArray(cfg?.custom_games) ? cfg.custom_games : [];
  const base = state.games.filter((g) => g.source !== "custom");
  const mapped = custom.map((item) => ({
    id: item.id,
    title: item.title,
    source: "custom",
    exec: item.exec,
    args: Array.isArray(item.args) ? item.args : [],
    cover: item.cover || null,
    hero: null,
    installed: true,
    use_gamescope: Boolean(item.use_gamescope),
    app_id: null,
    rom_path: null,
  }));
  state.games = [...base, ...mapped];
  if (!state.games.some((g) => g.id === state.selectedId)) {
    state.selectedId = state.games[0]?.id || null;
  }
  renderShelf();
  renderHero();
}

function stopDownloadsPolling() {
  if (dlPollTimer) {
    clearInterval(dlPollTimer);
    dlPollTimer = null;
  }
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

function startDownloadsPolling() {
  stopDownloadsPolling();
  if (consoleSuspended) return;
  dlPollTimer = setInterval(() => {
    if (consoleSuspended || state.tab !== "downloads" || state.overlayOpen || state.dlSource !== "steam") return;
    loadDownloads(true);
  }, 2000);
}

let sysPowerPending = "";
let sysPowerTimer = null;

function clearSysPowerConfirm() {
  clearTimeout(sysPowerTimer);
  sysPowerTimer = null;
  if (!sysPowerPending) return;
  const btn = document.querySelector(`#view-system [data-power="${sysPowerPending}"]`);
  if (btn) {
    const title = btn.querySelector("strong");
    const sub = btn.querySelector("span");
    if (title && btn.dataset.origTitle) title.textContent = btn.dataset.origTitle;
    if (sub && btn.dataset.origSub) sub.textContent = btn.dataset.origSub;
    if (btn.dataset.origDanger !== "1") btn.classList.remove("danger");
  }
  sysPowerPending = "";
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
    loadClips();
    refreshSanerec();
  }
  if (tab === "voice") {
    refreshVesktop();
  }
  if (tab === "system") {
    refreshUpdates();
    connectivity.onTabChanged(tab);
    wizard?.onTabChanged?.(tab);
  }
  if (tab === "music" && !state.sfResultsLoaded) {
    searchTracks("", false);
  }
  if (tab === "downloads") {
    loadDownloads();
    if (state.dlSource === "epic") {
      loadEpicCatalog($("dl-query")?.value.trim() || "");
    } else if (!state.steamCatalogLoaded) {
      searchSteamCatalog($("dl-query")?.value.trim() || "");
    }
    startDownloadsPolling();
  } else {
    stopDownloadsPolling();
  }
  renderHomeWidgets();
  requestAnimationFrame(() => focusPrimaryForTab());
}

function primaryForTab(tab = state.tab) {
  if (tab === "games") {
    const tile =
      document.querySelector(`.game-tile[data-id="${state.selectedId}"]`) ||
      document.querySelector("#view-games .game-tile");
    if (tile) return tile;
    const play = $("btn-play");
    if (play && !play.disabled) return play;
    return (
      document.querySelector("#view-games .filter-row .chip.active") ||
      document.querySelector(".tab.active")
    );
  }
  if (tab === "clips") return $("btn-rec-save");
  if (tab === "voice") return $("btn-vk-mute");
  if (tab === "media") return document.querySelector("#view-media .media-tile");
  if (tab === "music") return $("sf-play-btn");
  if (tab === "downloads") return $("btn-open-steam-dl");
  if (tab === "system") {
    const mode =
      document.querySelector("#sys-modes-grid:not(.hidden) .mode-tile.active") ||
      document.querySelector("#sys-modes-grid:not(.hidden) .mode-tile");
    if (mode) return mode;
    return (
      document.querySelector(".sys-pane:not(.hidden) button:not(:disabled):not(.hidden)") ||
      $("btn-open-wizard") ||
      $("btn-add-game")
    );
  }
  return null;
}

function isModalOpenById(id) {
  const el = $(id);
  return Boolean(el && !el.classList.contains("hidden"));
}

function anyExtraModalOpen() {
  return isModalOpenById("wizard-modal") || isModalOpenById("add-game-modal");
}

function focusPrimaryForTab() {
  if (anyExtraModalOpen() || state.overlayOpen || state.protonModalOpen || state.clipModalOpen || state.updateModalOpen || state.dlGameModalOpen || state.controllersModalOpen || state.wifiPassModalOpen) return;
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
  if (titleEl) titleEl.textContent = state.session ? state.session.title : "Menú rápido";
}

function clearOvConfirm() {
  const a = state.ovPendingConfirm;
  state.ovPendingConfirm = "";
  if (!a) return;
  const btn = document.querySelector(`[data-ov="${a}"]`);
  if (!btn || btn.dataset.ovOrigText === undefined) return;
  btn.textContent = btn.dataset.ovOrigText;
  btn.classList.toggle("danger", btn.dataset.ovOrigDanger === "1");
  delete btn.dataset.ovOrigText;
  delete btn.dataset.ovOrigDanger;
}

function renderSysAudioOverlay() {
  const sa = state.sysAudio || {};
  const vol = Math.round(Number(sa.volume_pct) || 0);
  const muteSpan = $("ov-sys-mute");
  if (muteSpan) {
    muteSpan.textContent = sa.muted ? `MUTE (${vol}%)` : `Vol ${vol}%`;
    muteSpan.closest(".ov-item")?.classList.toggle("danger", Boolean(sa.muted));
  }
  const sinkSpan = $("ov-sys-sink");
  if (sinkSpan) {
    const label = (sa.default_sink_label || "").trim();
    sinkSpan.textContent = label ? `Salida: ${label}` : "Cambiar salida";
  }
}

async function refreshSysAudio() {
  if (!isTauri) {
    renderSysAudioOverlay();
    return;
  }
  const st = await call("audio_status");
  if (st) {
    state.sysAudio = { ...state.sysAudio, ...st };
    renderSysAudioOverlay();
  }
}

function setOverlay(open) {
  if (open && anyExtraModalOpen()) return;
  const wasOpen = state.overlayOpen;
  if (open && !wasOpen) sfx.overlayOpen();
  else if (!open && wasOpen) sfx.overlayClose();
  if (!open) clearOvConfirm();
  state.overlayOpen = open;
  if (open) hideLaunchScreen();
  $("overlay").classList.toggle("hidden", !open);
  syncOverlaySessionUi();
  if (isTauri) invoke("set_overlay_open", { open }).catch(() => {});
  if (open) {
    refreshSysAudio();
    focusEl($("overlay").querySelector(".ov-item"));
  } else {
    focusPrimaryForTab();
  }
}

function resumeFromOverlay() {
  setOverlay(false);
  if (state.session) call("focus_game");
}

const svgCircle = (text, fill, stroke, textColor = "#fff") =>
  `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="${fill}" stroke="${stroke}" stroke-width="1.5"/><text x="12" y="16" text-anchor="middle" font-family="system-ui,sans-serif" font-size="11.5" font-weight="800" fill="${textColor}">${text}</text></svg>`;

const svgBumper = (label) =>
  `<svg class="g-svg wide" viewBox="0 0 38 24" aria-hidden="true"><rect x="1" y="3" width="36" height="18" rx="6" fill="#272430" stroke="#534C63" stroke-width="1.4"/><text x="19" y="15.8" text-anchor="middle" font-family="system-ui,sans-serif" font-size="10.5" font-weight="800" fill="#F2EDE4">${label}</text></svg>`;

const GLYPH_SVGS = {
  ps: {
    ok: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="#1E1C24" stroke="#4D475C" stroke-width="1.4"/><path d="M8.5 8.5l7 7M15.5 8.5l-7 7" stroke="#7EB6FF" stroke-width="2.3" stroke-linecap="round"/></svg>`,
    back: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="#1E1C24" stroke="#4D475C" stroke-width="1.4"/><circle cx="12" cy="12" r="4.6" fill="none" stroke="#F27D84" stroke-width="2.2"/></svg>`,
    tab: `${svgBumper("L1")}<span class="g-sep">/</span>${svgBumper("R1")}`,
    gs: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="#1E1C24" stroke="#4D475C" stroke-width="1.4"/><rect x="7.8" y="7.8" width="8.4" height="8.4" rx="1.2" fill="none" stroke="#E599DC" stroke-width="2.1"/></svg>`,
    clip: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><rect x="6" y="4" width="12" height="16" rx="5.5" fill="#1E1C24" stroke="#534C63" stroke-width="1.4"/><path d="M9.5 10l2.5-2.5L14.5 10M12 7.5v6" stroke="#C9A9F0" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/></svg><span class="g-plus">+</span>${svgBumper("L1")}`,
    menu: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="#1E1C24" stroke="#6E3EA1" stroke-width="1.5"/><text x="12" y="15.5" text-anchor="middle" font-family="system-ui,sans-serif" font-size="8.8" font-weight="800" fill="#F2EDE4">PS</text></svg>`,
  },
  xbox: {
    ok: svgCircle("A", "#214029", "#6BD47E", "#D6F6DC"),
    back: svgCircle("B", "#472227", "#EB6B73", "#FDE0E3"),
    tab: `${svgBumper("LB")}<span class="g-sep">/</span>${svgBumper("RB")}`,
    gs: svgCircle("X", "#1D314B", "#68AEFF", "#DCEBFF"),
    clip: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="#1E1C24" stroke="#534C63" stroke-width="1.4"/><rect x="7" y="7.5" width="7" height="6" rx="1" fill="none" stroke="#F2EDE4" stroke-width="1.4"/><path d="M10 15.5h7v-6" fill="none" stroke="#F2EDE4" stroke-width="1.4" stroke-linecap="round"/></svg><span class="g-plus">+</span>${svgBumper("LB")}`,
    menu: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="#1E1C24" stroke="#6BD47E" stroke-width="1.5"/><path d="M8 7.5c2 1.8 4 4.2 4 9M16 7.5c-2 1.8-4 4.2-4 9" stroke="#F2EDE4" stroke-width="1.7" stroke-linecap="round" fill="none"/></svg>`,
  },
  switch: {
    ok: svgCircle("A", "#2A2535", "#F2EDE4", "#F2EDE4"),
    back: svgCircle("B", "#2A2535", "#B3ACBE", "#F2EDE4"),
    tab: `${svgBumper("L")}<span class="g-sep">/</span>${svgBumper("R")}`,
    gs: svgCircle("Y", "#2A2535", "#B3ACBE", "#F2EDE4"),
    clip: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="4" fill="#1E1C24" stroke="#534C63" stroke-width="1.5"/><circle cx="12" cy="12" r="4.5" fill="#B3ACBE"/></svg><span class="g-plus">+</span>${svgBumper("L")}`,
    menu: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="#1E1C24" stroke="#534C63" stroke-width="1.5"/><path d="M7.5 12.2L12 8.2l4.5 4V16h-9v-3.8z" fill="#F2EDE4"/></svg>`,
  },
  pc: {
    ok: `<kbd class="g-key">Enter</kbd>`,
    back: `<kbd class="g-key">Esc</kbd>`,
    tab: `<kbd class="g-key">Tab</kbd>`,
    gs: `<kbd class="g-key">X</kbd>`,
    clip: `<kbd class="g-key">F10</kbd>`,
    menu: `<kbd class="g-key">F12</kbd>`,
  },
};

function updateGlyphs(layout) {
  const normalized = layout === "ps" || layout === "xbox" || layout === "switch" ? layout : "pc";
  if (normalized === state.inputLayout && document.body.dataset.input === normalized) return;
  state.inputLayout = normalized;
  document.body.dataset.input = normalized;
  const map = GLYPH_SVGS[normalized];
  document.querySelectorAll("[data-g]").forEach((el) => {
    const key = el.dataset.g;
    if (map[key]) el.innerHTML = map[key];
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
  if ($("txt-profile")) $("txt-profile").textContent = label;
  if ($("ico-profile")) $("ico-profile").innerHTML = PROFILE_ICONS[p];
  if ($("ov-profile")) $("ov-profile").textContent = label;
  document.querySelectorAll("#view-system [data-profile]").forEach((b) => {
    b.classList.toggle("active", b.dataset.profile === p);
  });
}

function renderModes() {
  const env = wizard?.getEnvReport?.();
  const supports = env?.backend ? Boolean(env.backend.supports_modes) : true;
  const grid = $("sys-modes-grid");
  const fallback = $("sys-modes-fallback");
  const fallbackText = $("sys-modes-fallback-text");
  if (grid) grid.classList.toggle("hidden", !supports);
  if (fallback) fallback.classList.toggle("hidden", supports);
  if (fallbackText && env?.backend) {
    fallbackText.textContent = `${env.backend.label || "Este entorno"} no soporta el cambio de modos de sesión. Puedes salir al escritorio o usar los perfiles de la consola.`;
  }
  const allBtn = $("overlay-mode-all");
  if (allBtn) allBtn.textContent = supports ? "Cambiar a ALL (Escritorio)" : "Salir al escritorio";
  document.querySelectorAll("#view-system [data-mode]").forEach((b) => {
    b.classList.toggle("active", supports && b.dataset.mode === state.mode);
    b.disabled = !supports;
  });
}

function renderControllers() {
  const dots = $("ctrl-dots");
  if (!dots) return;
  dots.innerHTML = "";
  const count = state.controllers.length;
  for (let i = 0; i < 4; i++) {
    const d = document.createElement("span");
    d.className = `ctrl-dot${i < count ? " on" : ""}`;
    dots.appendChild(d);
  }
  connectivity.onControllersChanged(state.controllers);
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

  const isSteam = g.source === "steam" && Boolean(g.app_id);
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

  if (isSteam && isTauri) {
    const gsCached = state.gamescopeByApp[g.app_id];
    if (gsCached === undefined) {
      $("txt-gs").textContent = "...";
      refreshAppGamescope(g.app_id);
    } else {
      state.gamescope = Boolean(gsCached);
      $("txt-gs").textContent = gsCached ? "ON" : "OFF";
    }
  } else {
    $("txt-gs").textContent = state.gamescope ? "ON" : "OFF";
  }

  const pBtn = $("btn-proton");
  const pTxt = $("txt-proton");
  if (pBtn && pTxt) {
    pBtn.classList.toggle("hidden", !isSteam);
    if (isSteam) {
      if (!isTauri) {
        pTxt.textContent = "Auto";
      } else {
        const curId = state.protonByApp[g.app_id];
        if (curId === undefined) {
          pTxt.textContent = "...";
          refreshAppProton(g.app_id);
        } else {
          pTxt.textContent = protonLabelFor(curId);
        }
      }
    }
  }

  const art = imgUrl(g.hero || g.cover);
  bg.style.backgroundImage = art ? `url("${art}")` : "";
}

function updateShelfChrome() {
  const shelf = $("games-shelf");
  const frame = $("games-shelf-frame");
  const counter = $("shelf-counter");
  const list = state.games.filter((g) => state.filter === "all" || g.source === state.filter);
  if (counter) {
    if (list.length === 0) {
      counter.textContent = "0 / 0";
    } else {
      const idx = list.findIndex((g) => g.id === state.selectedId);
      counter.textContent = `${idx >= 0 ? idx + 1 : 1} / ${list.length}`;
    }
  }
  if (shelf && frame) {
    const maxScroll = Math.max(0, shelf.scrollWidth - shelf.clientWidth);
    frame.classList.toggle("has-left", shelf.scrollLeft > 8);
    frame.classList.toggle("has-right", maxScroll - shelf.scrollLeft > 8);
  }
}

function renderShelf() {
  const shelf = $("games-shelf");
  shelf.innerHTML = "";
  const list = state.games.filter((g) => state.filter === "all" || g.source === state.filter);

  if (list.length === 0) {
    const empty = document.createElement("div");
    empty.style.cssText = "color: var(--text-muted); padding: 1.5rem 0.4rem;";
    empty.textContent = "No hay juegos en esta fuente.";
    shelf.appendChild(empty);
    updateShelfChrome();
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
  requestAnimationFrame(updateShelfChrome);
}

function selectGame(id, scroll = false) {
  const g = state.games.find((x) => x.id === id);
  if (!g) return;
  const changed = state.selectedId !== id;
  state.selectedId = id;
  if (changed) sfx.move();
  if (g.source === "steam" && g.app_id && state.gamescopeByApp[g.app_id] !== undefined) {
    state.gamescope = Boolean(state.gamescopeByApp[g.app_id]);
  } else {
    state.gamescope = Boolean(g.use_gamescope);
  }
  renderHero();
  document.querySelectorAll(".game-tile").forEach((el) => {
    const sel = el.dataset.id === id;
    el.classList.toggle("selected", sel);
    el.setAttribute("aria-selected", String(sel));
    if (sel && scroll) el.scrollIntoView({ behavior: "smooth", inline: "center", block: "nearest" });
  });
  updateShelfChrome();
}

async function refreshAppGamescope(appId) {
  if (!isTauri || !appId) return;
  const on = await call("get_app_gamescope", { appId });
  state.gamescopeByApp[appId] = Boolean(on);
  const g = selectedGame();
  if (g && g.app_id === appId) {
    state.gamescope = Boolean(on);
    $("txt-gs").textContent = on ? "ON" : "OFF";
  }
}

async function toggleGamescopeForSelected() {
  const g = selectedGame();
  if (!g) return;
  const next = !state.gamescope;
  if (g.source === "steam" && g.app_id) {
    $("txt-gs").textContent = "...";
    toast(`${next ? "Activando" : "Desactivando"} Gamescope en ${g.title}...`, 3200);
    const applied = await call("set_app_gamescope", { appId: g.app_id, enable: next });
    if (applied !== null) {
      state.gamescopeByApp[g.app_id] = Boolean(applied);
      state.gamescope = Boolean(applied);
      $("txt-gs").textContent = applied ? "ON" : "OFF";
      toast(`Gamescope en ${g.title}: ${applied ? "ON" : "OFF"} (Steam recargado)`);
    } else {
      $("txt-gs").textContent = state.gamescope ? "ON" : "OFF";
    }
    return;
  }
  state.gamescope = next;
  g.use_gamescope = next;
  $("txt-gs").textContent = next ? "ON" : "OFF";
}

// ── sane-rec (Clips) ─────────────────────────────────────────────────────────
function renderSanerecStatus() {
  const r = state.rec || {};
  const notInstalled = !r.available && r.installed === false;
  const pill = $("pill-rec");
  const pillTxt = $("pill-rec-txt");
  if (pill && pillTxt) {
    pill.classList.toggle("rec", Boolean(r.is_recording));
    pill.classList.toggle("live", Boolean(!r.is_recording && r.is_running));
    pillTxt.textContent = notInstalled
      ? "Clips (OFF)"
      : r.is_recording
        ? `REC ${fmtTime(r.recording_elapsed_secs)}`
        : r.is_running
          ? `Clips ${r.duration_secs}s`
          : "Clips";
  }

  const discordChip = $("chip-clip-discord");
  if (discordChip) {
    discordChip.textContent = r.available && r.discord_target_mb
      ? `Discord (<${r.discord_target_mb} MB)`
      : "Discord";
  }

  for (const id of ["btn-rec-save", "btn-rec-record", "btn-rec-replay", "btn-rec-open", "btn-rec-desktop", "btn-rec-mic"]) {
    const el = $(id);
    if (el) el.disabled = notInstalled;
  }
  document.querySelectorAll(".dur-chip").forEach((b) => { b.disabled = notInstalled; });

  const capDesktop = r.capture_desktop !== false;
  const capMic = Boolean(r.capture_mic);
  if ($("btn-rec-desktop")) {
    $("btn-rec-desktop").textContent = `Audio clip: ${capDesktop ? "ON" : "OFF"}`;
    $("btn-rec-desktop").classList.toggle("active", capDesktop);
  }
  if ($("btn-rec-mic")) {
    $("btn-rec-mic").textContent = `Mic clip: ${capMic ? "ON" : "OFF"}`;
    $("btn-rec-mic").classList.toggle("active", capMic);
  }
  const ovDesktopBtn = document.querySelector('[data-ov="rec-toggle-desktop"]');
  const ovMicBtn = document.querySelector('[data-ov="rec-toggle-mic"]');
  if (ovDesktopBtn) ovDesktopBtn.disabled = notInstalled;
  if (ovMicBtn) ovMicBtn.disabled = notInstalled;
  if ($("ov-rec-desktop")) $("ov-rec-desktop").textContent = `Audio clip: ${capDesktop ? "ON" : "OFF"}`;
  if ($("ov-rec-mic")) $("ov-rec-mic").textContent = `Mic clip: ${capMic ? "ON" : "OFF"}`;

  const dur = r.duration_secs || 30;
  const buf = r.current_buffer_secs || 0;
  const ram = Math.round(r.ram_usage_mb || 0);
  const maxRam = r.max_memory_mb || 150;
  const saveSecs = r.is_running && buf > 0 && buf < dur ? buf : dur;
  if ($("txt-rec-save")) $("txt-rec-save").textContent = `Guardar ${saveSecs} s`;
  if ($("txt-rec-record")) {
    $("txt-rec-record").textContent = r.is_recording
      ? `Parar (${fmtTime(r.recording_elapsed_secs)})`
      : "Grabar";
  }
  if ($("ov-rec")) $("ov-rec").textContent = r.is_recording ? "Parar REC" : "Grabar";
  if ($("txt-rec-replay")) {
    $("txt-rec-replay").textContent = r.is_running ? `Búfer: ON (${buf}/${dur} s)` : "Búfer: OFF";
  }
  if ($("rec-summary")) {
    const micTxt = `Mic clips: ${r.capture_mic ? "ON" : "OFF"}`;
    const ramCapped = r.is_running && (r.ram_usage_mb || 0) >= maxRam * 0.88 && buf + 3 < dur;
    if (notInstalled) {
      $("rec-summary").textContent = "sane-rec no está instalado en este equipo.";
    } else if (!r.available) {
      $("rec-summary").textContent = "sane-rec está cerrado. Pulsa «Búfer: ON», «Grabar» o «Abrir sane-rec».";
    } else if (r.is_recording) {
      $("rec-summary").textContent = `Grabando · ${fmtTime(r.recording_elapsed_secs)} · ${micTxt} · ${r.active_profile || "auto"}`;
    } else if (ramCapped) {
      $("rec-summary").textContent = `Tope RAM (${maxRam} MB) limita el búfer a ~${buf} s · ${ram}/${maxRam} MB · ${micTxt}`;
    } else if (r.is_running) {
      $("rec-summary").textContent = `Búfer: ${buf}/${dur} s · ${ram}/${maxRam} MB RAM · ${micTxt} · ${r.active_profile || "auto"}`;
    } else {
      $("rec-summary").textContent = `Búfer detenido · ${micTxt} · ${r.output_dir || "Replays"}`;
    }
  }
  document.querySelectorAll(".dur-chip").forEach((b) => {
    b.classList.toggle("active", Number(b.dataset.recDur) === dur);
  });
}

async function refreshSanerec() {
  if (!isTauri) {
    renderSanerecStatus();
    return;
  }
  const st = await call("sanerec_status");
  if (st) {
    state.rec = st;
    renderSanerecStatus();
  }
}

function renderClips() {
  const grid = $("clips-grid");
  if (!grid) return;
  grid.innerHTML = "";
  const list = state.clips.filter((c) => {
    if (state.clipFilter === "discord") return Boolean(c.is_discord);
    if (state.clipFilter === "normal") return !c.is_discord;
    return true;
  });
  if (!list.length) {
    const empty = document.createElement("div");
    empty.className = "dl-empty";
    empty.textContent = !state.rec?.available && state.rec?.installed === false
      ? "sane-rec no está instalado en este equipo."
      : !state.rec?.available
        ? "sane-rec no está disponible en este momento."
        : state.clipFilter === "discord"
          ? "No hay clips comprimidos para Discord todavía."
          : state.clipFilter === "normal"
            ? "No hay clips originales en la carpeta de sane-rec."
            : "Todavía no hay clips en la carpeta de sane-rec.";
    grid.appendChild(empty);
    return;
  }

  for (const clip of list) {
    const btn = document.createElement("button");
    btn.className = "clip-card";
    const thumb = document.createElement("div");
    thumb.className = "clip-thumb";
    const src = imgUrl(clip.thumb_path);
    if (src) {
      const img = document.createElement("img");
      img.src = src;
      img.alt = clip.filename;
      img.loading = "lazy";
      thumb.appendChild(img);
    } else {
      const fb = document.createElement("div");
      fb.className = "clip-thumb-fallback";
      fb.textContent = "VIDEO MP4";
      thumb.appendChild(fb);
    }
    if (clip.is_discord) {
      const dBadge = document.createElement("span");
      dBadge.className = "clip-discord-pill tabular-nums";
      dBadge.textContent = `DISCORD · ${fmtBytes(clip.size_bytes)}`;
      thumb.appendChild(dBadge);
    }
    if (clip.duration_sec) {
      const dPill = document.createElement("span");
      dPill.className = "clip-dur-pill tabular-nums";
      dPill.textContent = fmtTime(clip.duration_sec);
      thumb.appendChild(dPill);
    }

    const body = document.createElement("div");
    body.className = "clip-body";
    const name = document.createElement("div");
    name.className = "clip-name";
    name.textContent = clip.filename;
    const meta = document.createElement("div");
    meta.className = "clip-meta tabular-nums";
    const twinNote =
      !clip.is_discord && clip.discord_size_bytes
        ? ` · + Discord ${fmtBytes(clip.discord_size_bytes)}`
        : "";
    meta.textContent = `${fmtDate(clip.modified_unix)} · ${fmtBytes(clip.size_bytes)}${twinNote}`;
    body.append(name, meta);

    btn.append(thumb, body);
    btn.addEventListener("click", () => openClipModal(clip));
    grid.appendChild(btn);
  }
}

async function loadClips() {
  const grid = $("clips-grid");
  if (!grid) return;
  if (!state.clipsLoaded) {
    grid.innerHTML = '<div class="dl-empty">Cargando clips...</div>';
  }
  const res = isTauri ? await call("sanerec_list_clips", { limit: 96 }) : PREVIEW_CLIPS;
  state.clips = Array.isArray(res) ? res : [];
  state.clipsLoaded = true;
  renderClips();
}

function renderClipVolume() {
  const muted = Boolean(state.clipMuted || state.clipVolume <= 0.001);
  const pct = muted ? 0 : Math.round(state.clipVolume * 100);
  if ($("clip-vol-fill")) $("clip-vol-fill").style.width = `${pct}%`;
  if ($("clip-vol-pct")) $("clip-vol-pct").textContent = `${pct}%`;
  const muteBtn = $("clip-btn-mute");
  if (muteBtn) {
    muteBtn.innerHTML = muted ? SFX_ICON_OFF : SFX_ICON_ON;
    muteBtn.title = muted ? "Activar audio" : "Silenciar";
    muteBtn.setAttribute("aria-label", muted ? "Activar audio del clip" : "Silenciar clip");
  }
  const video = $("clip-video");
  if (video) {
    if (Math.abs(video.volume - state.clipVolume) > 0.005) video.volume = state.clipVolume;
    if (video.muted !== state.clipMuted) video.muted = state.clipMuted;
  }
}

function setClipVolume(nextVol, unmute = false) {
  const clamped = Math.max(0, Math.min(1, Math.round(nextVol * 100) / 100));
  state.clipVolume = clamped;
  if (unmute && clamped > 0) state.clipMuted = false;
  try { localStorage.setItem("sane-clip-volume", String(clamped)); } catch {}
  renderClipVolume();
}

function toggleClipMute() {
  state.clipMuted = !state.clipMuted;
  renderClipVolume();
}

async function openClipModal(clip, preserveTime = false) {
  if (!clip) return;
  const video = $("clip-video");
  const prevTime = preserveTime ? video.currentTime || 0 : 0;
  state.activeClip = clip;
  state.clipModalOpen = true;
  $("clip-modal-title").textContent = clip.filename;
  const parts = [fmtBytes(clip.size_bytes)];
  if (clip.duration_sec) parts.push(fmtTime(clip.duration_sec));
  if (clip.is_discord) {
    parts.push("Versión Discord");
  } else if (clip.discord_size_bytes) {
    parts.push(`Discord: ${fmtBytes(clip.discord_size_bytes)}`);
  }
  $("clip-modal-meta").textContent = parts.join(" · ");

  const varBtn = $("clip-btn-variant");
  if (varBtn) {
    if (clip.pair_path) {
      const sz = clip.pair_size_bytes ? ` (${fmtBytes(clip.pair_size_bytes)})` : "";
      varBtn.textContent = clip.is_discord ? `Ver Original${sz}` : `Ver Discord${sz}`;
      varBtn.classList.remove("hidden");
    } else {
      varBtn.classList.add("hidden");
    }
  }

  video.pause();
  video.removeAttribute("src");
  renderClipVolume();
  $("clip-btn-play").textContent = "Pausar";
  $("clip-modal").classList.remove("hidden");
  if (!preserveTime) sfx.overlayOpen();
  requestAnimationFrame(() => focusEl(preserveTime ? $("clip-btn-variant") : $("clip-btn-play")));

  let src = imgUrl(clip.path);
  if (isTauri) {
    const streamUrl = await call("sanerec_clip_stream_url", { path: clip.path });
    if (typeof streamUrl === "string" && streamUrl.startsWith("http://127.0.0.1:")) {
      src = streamUrl;
    }
  }
  if (!state.clipModalOpen || state.activeClip?.path !== clip.path) return;
  video.src = src;
  video.load();
  if (prevTime > 0) {
    video.addEventListener("loadedmetadata", () => {
      try { video.currentTime = Math.min(prevTime, video.duration || prevTime); } catch {}
    }, { once: true });
  }
  video.play().catch(() => {});
}

function switchClipVariant() {
  const cur = state.activeClip;
  if (!cur || !cur.pair_path) return;
  const target = state.clips.find((c) => c.path === cur.pair_path);
  if (target) {
    openClipModal(target, true);
    return;
  }
  const fname = cur.pair_path.split("/").pop() || "clip.mp4";
  openClipModal(
    {
      filename: fname,
      path: cur.pair_path,
      discord_path: cur.is_discord ? cur.path : cur.pair_path,
      size_bytes: cur.pair_size_bytes || 0,
      discord_size_bytes: cur.is_discord ? cur.size_bytes : cur.pair_size_bytes,
      duration_sec: cur.duration_sec,
      is_discord: !cur.is_discord,
      pair_path: cur.path,
      pair_size_bytes: cur.size_bytes,
    },
    true
  );
}

function closeClipModal(restoreFocus = true) {
  if (!state.clipModalOpen) return;
  const video = $("clip-video");
  video.pause();
  video.removeAttribute("src");
  video.load();
  state.clipModalOpen = false;
  state.activeClip = null;
  $("clip-modal").classList.add("hidden");
  sfx.overlayClose();
  if (restoreFocus) requestAnimationFrame(() => focusPrimaryForTab());
}

function makeAvatarChip(member, small = false) {
  const chip = document.createElement("span");
  chip.className = `avatar-chip${small ? " sm" : ""}${member?.speaking ? " speaking" : ""}`;
  chip.title = member?.name || "";
  const url = String(member?.avatar_url || "");
  if (/^https?:\/\//.test(url)) {
    const img = document.createElement("img");
    img.src = url;
    img.alt = member?.name || "";
    img.loading = "lazy";
    img.addEventListener("error", () => {
      chip.textContent = (member?.name || "?").slice(0, 1).toUpperCase();
    });
    chip.appendChild(img);
  } else {
    chip.textContent = (member?.name || "?").slice(0, 1).toUpperCase();
  }
  return chip;
}

function activeRemoteVoiceChannel() {
  const v = state.vesktop || {};
  const list = Array.isArray(v.voice_channels) ? v.voice_channels : [];
  return list.find((c) => Number(c.member_count || 0) > 0 && c.id !== v.channel_id) || null;
}

function renderHomeWidgets() {
  const sf = state.sf || {};
  const musicWidget = $("widget-music");
  const showMusicWidget = state.tab === "games" && Boolean(sf.available && sf.title);
  if (musicWidget) {
    musicWidget.classList.toggle("hidden", !showMusicWidget);
    if (showMusicWidget) {
      $("hw-sf-title").textContent = sf.title || "Sin reproducción";
      $("hw-sf-artist").textContent = sf.artist || sf.player_name || "Música";
      const dur = sf.duration_sec || 0;
      const pos = sf.position_sec || 0;
      $("hw-sf-fill").style.width = dur > 0 ? `${Math.min(100, (pos / dur) * 100)}%` : "0%";
      const art = imgUrl(sf.art_url);
      if (art) {
        $("hw-sf-art").src = art;
        $("hw-sf-art").classList.remove("hidden");
        $("hw-sf-fb").classList.add("hidden");
      } else {
        $("hw-sf-art").classList.add("hidden");
        $("hw-sf-fb").classList.remove("hidden");
      }
      $("hw-sf-play").innerHTML = sf.playing
        ? '<svg class="icon-sm" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg>'
        : '<svg class="icon-sm" viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>';
    }
  }

  const mini = $("mini-music");
  if (mini) {
    const showMini = Boolean(sf.available && sf.title) && !showMusicWidget;
    mini.classList.toggle("hidden", !showMini);
    if (showMini) $("mini-text").textContent = `${sf.title}${sf.artist ? " · " + sf.artist : ""}`;
  }

  const v = state.vesktop || {};
  const voiceWidget = $("widget-voice");
  const liveCh = !v.in_voice ? activeRemoteVoiceChannel() : null;
  const showVoiceWidget = state.tab === "games" && Boolean(v.in_voice || liveCh);
  if (voiceWidget) {
    voiceWidget.classList.toggle("hidden", !showVoiceWidget);
    if (showVoiceWidget) {
      const avBox = $("hw-voice-avatars");
      avBox.innerHTML = "";
      if (v.in_voice) {
        $("hw-voice-title").textContent = v.channel_name || "En voz";
        $("hw-voice-sub").textContent = v.guild_name || "Vesktop";
        (v.members || []).slice(0, 4).forEach((m) => avBox.appendChild(makeAvatarChip(m, true)));
        $("hw-vk-mute").classList.remove("hidden");
        $("hw-vk-deaf").classList.remove("hidden");
        $("hw-vk-mute").textContent = v.self_mute ? "Mute" : "Mic";
        $("hw-vk-deaf").textContent = v.self_deaf ? "Deaf" : "Audio";
        $("hw-vk-main").textContent = "Colgar";
        $("hw-vk-main").className = "hw-btn danger";
        $("hw-vk-main").dataset.ch = "";
      } else if (liveCh) {
        $("hw-voice-title").textContent = liveCh.name;
        $("hw-voice-sub").textContent = `${liveCh.guild_name} · ${liveCh.member_count} en voz`;
        (liveCh.members || []).slice(0, 4).forEach((m) => avBox.appendChild(makeAvatarChip(m, true)));
        $("hw-vk-mute").classList.add("hidden");
        $("hw-vk-deaf").classList.add("hidden");
        $("hw-vk-main").textContent = "Unirse";
        $("hw-vk-main").className = "hw-btn primary";
        $("hw-vk-main").dataset.ch = liveCh.id;
      }
    }
  }
}

// ── Vesktop (Voz estilo Xbox Discord) ────────────────────────────────────────
function renderVesktop() {
  const v = state.vesktop || {};
  const connected = Boolean(v.bridge_connected);
  const pill = $("pill-vesktop");
  const pillTxt = $("pill-vesktop-txt");
  if (pill && pillTxt) {
    pill.classList.toggle("hidden", !v.in_voice);
    pill.classList.toggle("live", Boolean(v.in_voice && !v.self_mute));
    pill.classList.toggle("rec", Boolean(v.in_voice && v.self_mute));
    pillTxt.textContent = v.in_voice
      ? `${v.channel_name || "Voz"}${v.self_mute ? " · MUTE" : ""}`
      : "Voz";
  }

  if ($("ov-vk-mute")) {
    $("ov-vk-mute").textContent = connected
      ? v.self_mute ? "Mic: MUTE" : "Mic: ON"
      : "Vesktop Mic";
  }
  if ($("ov-vk-deaf")) {
    $("ov-vk-deaf").textContent = connected
      ? v.self_deaf ? "Audio: DEAF" : "Audio: ON"
      : "Vesktop Audio";
  }

  $("btn-vk-mute").textContent = connected
    ? v.self_mute ? "Micrófono: MUTE" : "Micrófono: ON"
    : "Alternar micrófono";
  $("btn-vk-deaf").textContent = connected
    ? v.self_deaf ? "Audio: DEAF" : "Audio: ON"
    : "Alternar audio";
  $("btn-vk-disconnect").disabled = connected ? !v.in_voice : false;

  $("voice-channel-title").textContent = v.in_voice
    ? v.channel_name || "En llamada"
    : v.running
      ? "Sin llamada activa"
      : "Vesktop cerrado";
  $("voice-guild-sub").textContent = v.in_voice
    ? v.guild_name || "Llamada directa"
    : connected
      ? "Elige un servidor y canal de voz a la derecha para entrar."
      : "Funcionando con atajos nativos de Vesktop (--run-shortcut).";
  $("voice-badge").textContent = v.in_voice ? "EN VOZ" : v.running ? "ACTIVO" : "OFF";

  // Caja técnica visible si no está conectado o si Vesktop corre un puente antiguo.
  const bridgeBox = $("voice-bridge-box");
  const needsRestart = Boolean(v.bridge_outdated || (v.bridge_active_in_config && !connected));
  if (bridgeBox) {
    bridgeBox.classList.toggle("hidden", connected && !v.bridge_outdated);
  }
  const bridgeTag = $("bridge-status-tag");
  const bridgeDesc = $("bridge-desc");
  const restartBtn = $("btn-vesktop-restart");
  const actBtn = $("btn-bridge-activate");
  const deactBtn = $("btn-bridge-deactivate");
  if (needsRestart) {
    if (bridgeTag) bridgeTag.textContent = "REINICIO PENDIENTE";
    if (bridgeDesc) bridgeDesc.textContent = "Vesktop está ejecutando una versión anterior del puente — reinícialo con un clic para ver tus servidores e iconos en orden.";
    restartBtn?.classList.remove("hidden");
    actBtn?.classList.add("hidden");
    deactBtn?.classList.remove("hidden");
  } else if (!connected) {
    if (bridgeTag) bridgeTag.textContent = "SOLO ATAJOS";
    if (bridgeDesc) bridgeDesc.textContent = "Activa el puente local (backup automático de state.json) para ver amigos, iconos y canales en orden.";
    restartBtn?.classList.add("hidden");
    actBtn?.classList.remove("hidden");
    if (actBtn) actBtn.textContent = "Activar puente Vesktop";
    deactBtn?.classList.add("hidden");
  }
  if ($("sys-bridge-sub")) {
    $("sys-bridge-sub").textContent = connected && !v.bridge_outdated
      ? `Conectado en tiempo real con Vesktop (v${v.bridge_version || "2.2.0"}).`
      : needsRestart
        ? "Puente actualizado — reinicia Vesktop para aplicar orden e iconos."
        : "No activado (usando --run-shortcut).";
  }

  // Participantes de llamada actual con avatares circulares
  const membersEl = $("voice-members");
  if (membersEl) {
    membersEl.innerHTML = "";
    const members = Array.isArray(v.members) ? v.members : [];
    if (!members.length) {
      const empty = document.createElement("div");
      empty.className = "dl-empty";
      empty.textContent = connected
        ? "No hay participantes en voz ahora mismo."
        : "Activa el puente SaneConsoleBridge para ver quién habla en el canal.";
      membersEl.appendChild(empty);
    } else {
      for (const m of members) {
        const row = document.createElement("div");
        row.className = `member-row${m.speaking ? " speaking" : ""}`;

        const info = document.createElement("div");
        info.className = "member-info";
        info.appendChild(makeAvatarChip(m, false));
        const nameEl = document.createElement("span");
        nameEl.className = "member-name";
        nameEl.textContent = m.is_self ? `${m.name} (tú)` : m.name;
        info.appendChild(nameEl);

        const right = document.createElement("div");
        right.className = "member-tags";
        if (m.mute) {
          const t = document.createElement("span");
          t.className = "dl-badge";
          t.textContent = "MUTE";
          right.appendChild(t);
        }
        if (m.deaf) {
          const t = document.createElement("span");
          t.className = "dl-badge";
          t.textContent = "DEAF";
          right.appendChild(t);
        }
        if (!m.is_self && connected) {
          const volWrap = document.createElement("div");
          volWrap.className = "member-vol";
          const minus = document.createElement("button");
          minus.className = "vol-mini";
          minus.textContent = "−";
          minus.addEventListener("click", () =>
            vesktopCmd("set_user_volume", { userId: m.id, volume: Math.max(0, (m.volume || 100) - 10) })
          );
          const pct = document.createElement("span");
          pct.className = "tabular-nums";
          pct.style.fontSize = "0.74rem";
          pct.textContent = `${Math.round(m.volume || 100)}%`;
          const plus = document.createElement("button");
          plus.className = "vol-mini";
          plus.textContent = "+";
          plus.addEventListener("click", () =>
            vesktopCmd("set_user_volume", { userId: m.id, volume: Math.min(200, (m.volume || 100) + 10) })
          );
          volWrap.append(minus, pct, plus);
          right.appendChild(volWrap);
        }
        row.append(info, right);
        membersEl.appendChild(row);
      }
    }
  }

  // Bloque "En voz ahora" (canales con gente en cualquier servidor)
  const liveSec = $("voice-live-section");
  const liveList = $("voice-live-list");
  const liveChannels = (Array.isArray(v.voice_channels) ? v.voice_channels : []).filter(
    (c) => Number(c.member_count || 0) > 0 && c.id !== v.channel_id
  );
  if (liveSec && liveList) {
    liveSec.classList.toggle("hidden", !liveChannels.length);
    liveList.innerHTML = "";
    for (const ch of liveChannels.slice(0, 6)) {
      const btn = document.createElement("button");
      btn.className = "channel-row";
      const meta = document.createElement("div");
      meta.className = "channel-meta";
      const strong = document.createElement("strong");
      strong.textContent = ch.name;
      const sub = document.createElement("span");
      sub.textContent = ch.guild_name || "Servidor";
      meta.append(strong, sub);

      const right = document.createElement("div");
      right.className = "ch-right";
      const avs = document.createElement("div");
      avs.className = "ch-avatars";
      (ch.members || []).slice(0, 4).forEach((m) => avs.appendChild(makeAvatarChip(m, true)));
      const tag = document.createElement("span");
      tag.className = "meta-live tabular-nums";
      tag.textContent = `${ch.member_count}`;
      right.append(avs, tag);

      btn.append(meta, right);
      btn.addEventListener("click", () => vesktopCmd("join_voice", { channelId: ch.id }));
      liveList.appendChild(btn);
    }
  }

  // Selector de servidores en orden real de Vesktop (SortedGuildStore)
  const guildStrip = $("voice-guild-strip");
  const chEl = $("voice-channels");
  const chHead = $("voice-channels-head");
  const guilds = Array.isArray(v.guilds) ? v.guilds : [];

  if (guilds.length > 0) {
    if (!state.selectedGuildId || !guilds.some((g) => g.id === state.selectedGuildId)) {
      const activeGuild = guilds.find((g) => g.channels?.some((c) => c.id === v.channel_id));
      state.selectedGuildId = activeGuild ? activeGuild.id : guilds[0].id;
    }
  }

  if (guildStrip) {
    guildStrip.innerHTML = "";
    if (!guilds.length) {
      const empty = document.createElement("div");
      empty.className = "dl-empty";
      empty.textContent = connected
        ? "No se encontraron servidores con canales de voz."
        : "Reinicia Vesktop tras actualizar el puente para ver tus servidores en orden.";
      guildStrip.appendChild(empty);
    } else {
      for (const g of guilds) {
        const pillBtn = document.createElement("button");
        pillBtn.className = `guild-pill${g.id === state.selectedGuildId ? " active" : ""}`;
        pillBtn.title = g.name;
        pillBtn.setAttribute("role", "tab");
        pillBtn.setAttribute("aria-selected", String(g.id === state.selectedGuildId));
        if (g.icon_url) {
          const img = document.createElement("img");
          img.src = g.icon_url;
          img.alt = g.name;
          img.loading = "lazy";
          img.addEventListener("error", () => { pillBtn.textContent = g.acronym || g.name.slice(0, 2); });
          pillBtn.appendChild(img);
        } else {
          pillBtn.textContent = g.acronym || g.name.slice(0, 3);
        }
        if (Number(g.active_voice_count || 0) > 0) {
          const dot = document.createElement("span");
          dot.className = "guild-dot tabular-nums";
          dot.textContent = String(g.active_voice_count);
          pillBtn.appendChild(dot);
        }
        pillBtn.addEventListener("click", () => {
          state.selectedGuildId = g.id;
          renderVesktop();
        });
        guildStrip.appendChild(pillBtn);
      }
    }
  }

  if (chEl) {
    chEl.innerHTML = "";
    const curGuild = guilds.find((g) => g.id === state.selectedGuildId) || null;
    const channelsToShow = curGuild
      ? curGuild.channels || []
      : Array.isArray(v.voice_channels) ? v.voice_channels : [];
    if (chHead) {
      chHead.textContent = curGuild
        ? `Canales · ${curGuild.name}`
        : "Canales de voz";
    }
    if (!channelsToShow.length) {
      const empty = document.createElement("div");
      empty.className = "dl-empty";
      empty.textContent = connected
        ? "Sin canales de voz en este servidor."
        : "Disponible al activar el puente.";
      chEl.appendChild(empty);
    } else {
      for (const ch of channelsToShow) {
        const btn = document.createElement("button");
        btn.className = `channel-row${v.channel_id === ch.id ? " active" : ""}`;
        const meta = document.createElement("div");
        meta.className = "channel-meta";
        const strong = document.createElement("strong");
        strong.textContent = ch.name;
        const sub = document.createElement("span");
        sub.textContent = ch.guild_name || curGuild?.name || "Servidor";
        meta.append(strong, sub);

        const right = document.createElement("div");
        right.className = "ch-right";
        if (Array.isArray(ch.members) && ch.members.length > 0) {
          const avs = document.createElement("div");
          avs.className = "ch-avatars";
          ch.members.slice(0, 4).forEach((m) => avs.appendChild(makeAvatarChip(m, true)));
          right.appendChild(avs);
        }
        const count = document.createElement("span");
        count.className = `tabular-nums ${ch.member_count > 0 ? "meta-live" : "meta-state"}`;
        count.textContent = ch.member_count > 0 ? `${ch.member_count} en voz` : "Vacío";
        right.appendChild(count);

        btn.append(meta, right);
        btn.addEventListener("click", () => vesktopCmd("join_voice", { channelId: ch.id }));
        chEl.appendChild(btn);
      }
    }
  }

  renderHomeWidgets();
}

// ── Actualizaciones del sistema ──────────────────────────────────────────────
const UPDATE_LOG_MAX_LINES = 180;

function diskShortLabel(libPath) {
  const s = String(libPath || "");
  if (s.includes("/.local/share/Steam") || s.startsWith("/home/")) return "SSD";
  const parts = s.split("/").filter(Boolean);
  return parts[parts.length - 1] || "Disco";
}

function renderUpdates() {
  const u = state.updates || {};
  const available = u.available !== false;
  const total = Number(u.total || 0);
  const pill = $("pill-updates");
  const pillTxt = $("pill-updates-txt");
  if (pill && pillTxt) {
    pill.classList.toggle("hidden", !available || total === 0);
    pillTxt.textContent = total === 1 ? "1 act." : `${total} act.`;
  }

  const titleEl = $("upd-title");
  const subEl = $("upd-sub");
  const listEl = $("upd-list");
  if (!titleEl || !subEl || !listEl) return;

  const checkBtn = $("btn-upd-check");
  const launchBtn = $("btn-upd-launch");
  if (!available) {
    if (checkBtn) checkBtn.disabled = true;
    if (launchBtn) launchBtn.disabled = true;
    titleEl.textContent = "Actualizaciones no disponibles en esta distro";
    subEl.textContent = u.backend_label
      ? `Backend: ${u.backend_label}`
      : "Backend no soportado en esta distro.";
    listEl.innerHTML = '<div class="dl-empty">Actualizaciones no disponibles en esta distro.</div>';
    return;
  }
  if (checkBtn) checkBtn.disabled = false;
  if (launchBtn) launchBtn.disabled = false;

  titleEl.textContent =
    total === 0
      ? "Sistema al día"
      : total === 1
        ? "1 actualización pendiente"
        : `${total} actualizaciones pendientes`;

  const breakdown = [];
  if (u.pacman_count) breakdown.push(`${u.pacman_count} pacman`);
  if (u.aur_count) breakdown.push(`${u.aur_count} AUR`);
  if (u.flatpak_count) breakdown.push(`${u.flatpak_count} Flatpak`);
  const metaParts = [];
  if (breakdown.length) metaParts.push(breakdown.join(" · "));
  if (u.system_count) metaParts.push(`${u.system_count} sistema`);
  if (u.backend_label) metaParts.push(`Backend: ${u.backend_label}`);
  if (u.last_checked) metaParts.push(`Revisado: ${u.last_checked}`);
  if (u.last_run) metaParts.push(`Última: ${u.last_run}`);
  subEl.textContent = metaParts.join(" · ") || "Sin datos previos.";

  listEl.innerHTML = "";
  const pkgs = Array.isArray(u.packages) ? u.packages : [];
  if (!pkgs.length) {
    listEl.innerHTML = '<div class="dl-empty">No hay paquetes pendientes.</div>';
    return;
  }
  for (const pkg of pkgs.slice(0, 60)) {
    const row = document.createElement("div");
    row.className = "upd-row";
    const name = document.createElement("strong");
    name.textContent = pkg.name;
    const ver = document.createElement("span");
    ver.className = "upd-ver tabular-nums";
    ver.textContent = pkg.old_ver ? `${pkg.old_ver} → ${pkg.new_ver}` : pkg.new_ver;
    const src = document.createElement("span");
    src.className = "dl-badge";
    src.textContent = String(pkg.source || "pacman").toUpperCase();
    row.append(name, ver, src);
    listEl.appendChild(row);
  }
}

function packagesLookLikeReboot(pkgs) {
  return (pkgs || []).some((p) => {
    const n = String(p?.name || "").toLowerCase();
    return (
      n === "linux" ||
      n.startsWith("linux-image-") ||
      n.includes("kernel") ||
      n.startsWith("linux-zen") ||
      n.startsWith("linux-lts") ||
      n === "systemd" ||
      n.startsWith("systemd-boot") ||
      n === "glibc" ||
      n === "libc6" ||
      n === "mesa" ||
      n === "amd-ucode" ||
      n === "intel-ucode"
    );
  });
}

function appendUpdateLog(line) {
  const el = $("upd-log");
  if (!el || !line) return;
  const lines = el.textContent ? el.textContent.split("\n") : [];
  lines.push(line);
  if (lines.length > UPDATE_LOG_MAX_LINES) {
    lines.splice(0, lines.length - UPDATE_LOG_MAX_LINES);
  }
  el.textContent = lines.join("\n");
  el.scrollTop = el.scrollHeight;
}

async function openUpdateModal() {
  const u = state.updates || {};
  if (u.available === false) {
    toast("Actualizaciones no disponibles en esta distro");
    return;
  }
  const pkgs = Array.isArray(u.packages) ? u.packages : [];
  const total = Number(u.total || pkgs.length || 0);
  const parts = [];
  if (u.pacman_count) parts.push(`${u.pacman_count} pacman`);
  if (u.aur_count) parts.push(`${u.aur_count} AUR`);
  if (u.flatpak_count) parts.push(`${u.flatpak_count} Flatpak`);
  if (u.system_count) parts.push(`${u.system_count} sistema`);
  if (u.backend_label) parts.push(`Backend: ${u.backend_label}`);
  $("upd-modal-title").textContent =
    total > 0 ? `Actualizar ${total} paquete${total === 1 ? "" : "s"}` : "Actualizar sistema";
  $("upd-modal-meta").textContent = parts.length ? parts.join(" · ") : "Sincronizar repositorios del sistema";

  state.updateNeedsReboot = packagesLookLikeReboot(pkgs);
  $("upd-reboot-banner").classList.toggle("hidden", !state.updateNeedsReboot);
  $("btn-upd-reboot").classList.add("hidden");
  $("upd-auth-error").classList.add("hidden");
  $("upd-pass-input").value = "";
  $("upd-stage").textContent = "Listo para iniciar";
  $("upd-pct").textContent = "0%";
  $("upd-progress-fill").style.width = "0%";
  $("upd-log").textContent = "";
  $("btn-upd-start").disabled = false;
  $("btn-upd-close").disabled = false;
  $("btn-upd-close-x").disabled = false;

  const needSudo = isTauri ? Boolean(await call("updates_needs_sudo")) : true;
  state.updateNeedsSudo = needSudo;
  $("upd-auth-box").classList.toggle("hidden", !needSudo);

  state.updateModalOpen = true;
  $("update-modal").classList.remove("hidden");
  sfx.overlayOpen();
  requestAnimationFrame(() =>
    focusEl(needSudo ? $("upd-pass-input") : $("btn-upd-start"))
  );
}

function closeUpdateModal(restoreFocus = true) {
  if (state.updating || !state.updateModalOpen) return;
  state.updateModalOpen = false;
  $("update-modal").classList.add("hidden");
  sfx.overlayClose();
  if (restoreFocus) requestAnimationFrame(() => focusEl($("btn-upd-launch")));
}

async function startNativeUpdate() {
  if (state.updating) return;
  const pw = $("upd-pass-input").value || "";
  if (state.updateNeedsSudo && !pw) {
    $("upd-auth-error").textContent = "Ingresa tu contraseña sudo (o pulsa Teclado en pantalla).";
    $("upd-auth-error").classList.remove("hidden");
    focusEl($("upd-pass-input"));
    return;
  }
  $("upd-auth-error").classList.add("hidden");
  state.updating = true;
  $("btn-upd-start").disabled = true;
  $("btn-upd-close").disabled = true;
  $("btn-upd-close-x").disabled = true;
  $("btn-upd-reboot").classList.add("hidden");
  $("upd-stage").textContent = "Iniciando actualización…";
  $("upd-pct").textContent = "2%";
  $("upd-progress-fill").style.width = "2%";
  $("upd-log").textContent = "";

  if (!isTauri) {
    appendUpdateLog("[preview] Simulando pacman -Syu…");
    state.updating = false;
    $("btn-upd-start").disabled = false;
    $("btn-upd-close").disabled = false;
    $("btn-upd-close-x").disabled = false;
    $("upd-stage").textContent = "Listo (preview)";
    $("upd-pct").textContent = "100%";
    $("upd-progress-fill").style.width = "100%";
    return;
  }

  try {
    const res = await invoke("updates_run_native", {
      password: state.updateNeedsSudo ? pw : null,
    });
    $("upd-pass-input").value = "";
    if (res) {
      state.updates = res;
      renderUpdates();
    }
  } catch (err) {
    const msg = String(err || "Error al actualizar");
    appendUpdateLog(msg);
    $("upd-stage").textContent = "Error";
    if (msg.toLowerCase().includes("contraseña")) {
      $("upd-auth-error").textContent = msg;
      $("upd-auth-error").classList.remove("hidden");
      $("upd-pass-input").value = "";
    }
  } finally {
    state.updating = false;
    $("btn-upd-start").disabled = false;
    $("btn-upd-close").disabled = false;
    $("btn-upd-close-x").disabled = false;
  }
}

async function refreshUpdates() {
  if (!isTauri) {
    state.updates = PREVIEW_UPDATES;
    renderUpdates();
    return;
  }
  const st = await call("updates_status");
  if (st) {
    state.updates = st;
    renderUpdates();
  }
}

async function refreshVesktop() {
  if (!isTauri) {
    state.vesktop = PREVIEW_VESKTOP;
    renderVesktop();
    return;
  }
  const st = await call("vesktop_status");
  if (st) {
    state.vesktop = st;
    renderVesktop();
  }
}

async function vesktopCmd(action, extra = {}) {
  const st = await call("vesktop_action", { action, ...extra });
  if (st) {
    state.vesktop = st;
    renderVesktop();
  }
}

// ── Media ────────────────────────────────────────────────────────────────────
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
    crunchyroll: {
      native: "Interfaz TV · Joystick nativo · Perfiles",
      web: "Web Kiosk · Cursor por mando automático",
    },
    netflix: {
      native: "Interfaz TV 1080p · Joystick nativo",
      web: "Web Kiosk · Cursor por mando automático",
    },
  };
  const badgeFor = (app) => {
    const badge = badges[app.id];
    if (badge && typeof badge === "object") return badge[app.kind] || app.exec;
    return badge || app.exec;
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
    btn.querySelector("p").textContent = badgeFor(app);
    btn.addEventListener("click", () => launchMedia(app.id, app.title));
    grid.appendChild(btn);
  }
}

// ── Downloads ────────────────────────────────────────────────────────────────
const PREVIEW_DOWNLOADS = {
  disks: [
    { label: "SSD Principal", mount: "/", free_gb: 234, total_gb: 300 },
    { label: "Disco de datos", mount: "/mnt/datos", free_gb: 409, total_gb: 458 },
  ],
  downloads: [
    { name: "Cyberpunk 2077", app_id: "1091500", progress: 100, downloaded_gb: 72.9, total_gb: 72.9, state: "installed" },
    { name: "Sonic Mania", app_id: "584400", progress: 100, downloaded_gb: 0.4, total_gb: 0.4, state: "installed" },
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
  return { disks: Array.isArray(disks) ? disks : [], items: Array.isArray(items) ? items : [] };
}

function fmtGb(value) {
  const n = Number(value);
  if (!Number.isFinite(n)) return "0";
  return n >= 100 ? Math.round(n).toString() : n.toFixed(1).replace(/\.0$/, "");
}

function fmtEta(sec) {
  if (!Number.isFinite(sec) || sec <= 0) return "";
  if (sec < 60) return `~${Math.round(sec)} s`;
  if (sec < 3600) return `~${Math.round(sec / 60)} min`;
  return `~${(sec / 3600).toFixed(1)} h`;
}

function makeThumbEl(coverUrl, className, fallbackText) {
  const box = document.createElement("div");
  box.className = className;
  const src = imgUrl(coverUrl || "");
  if (src) {
    const img = document.createElement("img");
    img.src = src;
    img.alt = "";
    img.loading = "lazy";
    img.addEventListener("error", () => { box.innerHTML = `<span>${fallbackText}</span>`; });
    box.appendChild(img);
  } else {
    box.innerHTML = `<span>${fallbackText}</span>`;
  }
  return box;
}

function openDlGameModal(item) {
  if (!item) return;
  state.activeDlGame = item;
  state.dlGameModalOpen = true;
  $("dl-game-title").textContent = item.name || `App ${item.app_id}`;
  const diskText = Number(item.size_on_disk || 0) > 0 ? fmtBytes(item.size_on_disk) : "—";
  $("dl-game-meta").textContent = `Steam App ${item.app_id} · ${diskText} · ${diskShortLabel(item.library_path)}`;
  $("dl-game-modal").classList.remove("hidden");
  sfx.overlayOpen();
  requestAnimationFrame(() => focusEl($("dl-game-play")));
}

function closeDlGameModal(restoreFocus = true) {
  if (!state.dlGameModalOpen) return;
  state.dlGameModalOpen = false;
  state.activeDlGame = null;
  $("dl-game-modal").classList.add("hidden");
  sfx.overlayClose();
  if (restoreFocus) requestAnimationFrame(() => focusPrimaryForTab());
}

function setDlSource(src) {
  state.dlSource = src === "epic" ? "epic" : "steam";
  document.querySelectorAll("[data-dl-source]").forEach((b) => {
    b.classList.toggle("active", b.dataset.dlSource === state.dlSource);
  });
  $("dl-steam-pane")?.classList.toggle("hidden", state.dlSource !== "steam");
  $("dl-epic-pane")?.classList.toggle("hidden", state.dlSource !== "epic");
  const q = $("dl-query");
  if (q) {
    q.placeholder =
      state.dlSource === "epic"
        ? "Buscar en tu biblioteca Epic Games..."
        : "Buscar juego en tu biblioteca Steam...";
  }
  if ($("dl-live-hint")) {
    $("dl-live-hint").classList.toggle("hidden", state.dlSource !== "steam");
  }
  if (state.dlSource === "epic") {
    loadEpicCatalog(q?.value.trim() || "");
  } else {
    loadDownloads();
  }
}

function steamActionToast(msg) {
  const extra =
    state.profile === "tv" || state.profile === "mobile"
      ? " · cursor por mando activado para confirmar"
      : "";
  toast(`${msg}${extra}`, 3800);
}

function renderDownloads(disks, items) {
  const disksEl = $("dl-disks");
  const activeEl = $("dl-active-list");
  const instEl = $("dl-installed-list");
  if (!disksEl || !activeEl || !instEl) return;

  const now = Date.now();
  disksEl.innerHTML = "";
  if (!disks.length) {
    disksEl.innerHTML = '<div class="dl-empty">No se encontraron discos disponibles.</div>';
  } else {
    for (const d of disks) {
      const total = Math.max(0, Number(d.total_gb ?? d.total ?? 0));
      const free = Math.max(0, Number(d.free_gb ?? d.free ?? 0));
      const used = Math.max(0, total - free);
      const usedPct = total > 0 ? Math.min(100, Math.round((used / total) * 100)) : 0;
      const card = document.createElement("div");
      card.className = "dl-disk";
      card.innerHTML = `
        <div class="dl-disk-top"><span class="dl-disk-label"></span><span class="dl-disk-pct tabular-nums">${usedPct}% usado</span></div>
        <div class="dl-disk-meta tabular-nums"><strong>${fmtGb(free)} GB</strong> libres de ${fmtGb(total)} GB</div>
        <div class="dl-bar"><div class="dl-fill" style="width:${usedPct}%"></div></div>
      `;
      card.querySelector(".dl-disk-label").textContent = d.label || d.mount || d.name || "Disco";
      disksEl.appendChild(card);
    }
  }

  const activeItems = [];
  const installedItems = [];
  for (const it of items) {
    const st = String(it.status ?? it.state ?? "").toLowerCase();
    const isAct = st === "downloading" || st === "update_pending" || it.active === true;
    if (isAct) activeItems.push(it);
    else installedItems.push(it);
  }

  activeEl.innerHTML = "";
  if (!activeItems.length) {
    activeEl.innerHTML = '<div class="dl-active-empty">Sin descargas activas en Steam</div>';
  } else {
    for (const it of activeItems) {
      const aid = String(it.app_id ?? "");
      const rawTotal = Math.max(0, Number(it.bytes_to_download ?? 0));
      const rawDone = Math.max(0, Number(it.bytes_downloaded ?? 0));
      const bytesTotal = rawTotal / 1073741824;
      const bytesDone = rawDone / 1073741824;
      let progress = Number(it.progress_pct ?? it.progress ?? 0);
      if (!Number.isFinite(progress)) progress = rawTotal > 0 ? (rawDone / rawTotal) * 100 : 0;
      progress = Math.max(0, Math.min(100, progress));
      const pending = String(it.status || "") === "update_pending";

      let speedTxt = "";
      if (!pending && aid && rawDone >= 0) {
        const prev = state.dlPrevBytes[aid];
        if (prev && now > prev.ts + 300) {
          const dt = (now - prev.ts) / 1000;
          const db = rawDone - prev.bytes;
          if (db > 0) {
            const bps = db / dt;
            state.dlSpeedMap[aid] = bps;
          }
        }
        state.dlPrevBytes[aid] = { bytes: rawDone, ts: now };
        const bps = state.dlSpeedMap[aid] || 0;
        if (bps > 1024) {
          const mbps = (bps / 1048576).toFixed(1);
          const eta = rawTotal > rawDone ? fmtEta((rawTotal - rawDone) / bps) : "";
          speedTxt = ` · ${mbps} MB/s${eta ? " · " + eta : ""}`;
        }
      }

      const row = document.createElement("div");
      row.className = "dl-item";
      row.appendChild(makeThumbEl(it.cover_url, "dl-active-cover", "STEAM"));

      const main = document.createElement("div");
      main.className = "dl-item-main";
      main.innerHTML = `<div class="dl-item-name"></div><div class="dl-item-id tabular-nums"></div>`;
      main.querySelector(".dl-item-name").textContent = it.name || it.title || "Juego";
      main.querySelector(".dl-item-id").textContent = `App ID ${aid || "—"}`;

      const prog = document.createElement("div");
      prog.className = "dl-item-progress";
      prog.innerHTML = `
        <div class="dl-bar"><div class="dl-fill" style="width:${progress}%"></div></div>
        <div class="dl-item-progress-row tabular-nums"><span class="dl-pct">${Math.round(progress)}%${speedTxt}</span><span class="dl-gb">${fmtGb(bytesDone)} / ${fmtGb(bytesTotal)} GB</span></div>
      `;

      const status = document.createElement("span");
      status.className = "dl-status";
      status.textContent = pending ? "Actualización" : "Descargando";

      row.append(main, prog, status);
      activeEl.appendChild(row);
    }
  }

  instEl.innerHTML = "";
  if (!installedItems.length) {
    instEl.innerHTML = '<div class="dl-empty">No hay juegos instalados detectados.</div>';
  } else {
    for (const it of installedItems) {
      const diskBytes = Number(it.size_on_disk ?? 0);
      const fallbackGb = Number(it.total_gb ?? 0);
      const sizeText = diskBytes > 0 ? fmtBytes(diskBytes) : fallbackGb > 0 ? `${fmtGb(fallbackGb)} GB` : "—";
      const card = document.createElement("button");
      card.type = "button";
      card.className = "dl-inst-card";
      const left = document.createElement("div");
      left.className = "dl-inst-left";
      left.appendChild(makeThumbEl(it.cover_url, "dl-inst-cover", "STEAM"));
      const main = document.createElement("div");
      main.className = "dl-inst-main";
      main.innerHTML = `<strong></strong><span class="tabular-nums"></span>`;
      main.querySelector("strong").textContent = it.name || it.title || "Juego";
      main.querySelector("span").textContent = `${sizeText} · App ${it.app_id ?? "—"}`;
      left.appendChild(main);

      const side = document.createElement("div");
      side.className = "dl-inst-side";
      side.innerHTML = `<span class="dl-badge"></span><span class="dl-badge installed">LISTO</span>`;
      side.querySelector(".dl-badge").textContent = diskShortLabel(it.library_path);

      card.append(left, side);
      card.addEventListener("click", () => openDlGameModal(it));
      instEl.appendChild(card);
    }
  }
}

const PREVIEW_CATALOG = [
  { app_id: "1145350", name: "Hades II", cover_url: "", installed: false, in_library: true },
  { app_id: "1091500", name: "Cyberpunk 2077", cover_url: "", installed: true, in_library: true },
];

const PREVIEW_EPIC = [
  { item_id: "fn1", app_name: "Fortnite", title: "Fortnite", cover_url: "", installed: true, install_dir: "/home/sane/Games/Fortnite" },
  { item_id: "aw1", app_name: "Heron", title: "Alan Wake", cover_url: "", installed: false, install_dir: null },
];

async function loadDownloads(silent = false) {
  const activeEl = $("dl-active-list");
  const disksEl = $("dl-disks");
  const instEl = $("dl-installed-list");
  if (!activeEl || !disksEl || !instEl) return;
  if (!silent && !state.downloads.loaded) {
    activeEl.innerHTML = '<div class="dl-empty">Cargando descargas de Steam...</div>';
    disksEl.innerHTML = "";
    instEl.innerHTML = "";
  }
  const res = isTauri ? await call("list_steam_downloads") : PREVIEW_DOWNLOADS;
  const { disks, items } = normalizeDownloads(res);
  state.downloads = { disks, items, loaded: true };
  renderDownloads(disks, items);
}

function renderEpicCatalog(items, query = "") {
  const el = $("dl-epic-grid");
  if (!el) return;
  el.innerHTML = "";
  if (!items.length) {
    const empty = document.createElement("div");
    empty.className = "dl-empty";
    empty.textContent = query
      ? `Sin coincidencias en Epic para «${query}».`
      : "No se encontraron juegos en el caché local de EpicGamesLauncher.";
    el.appendChild(empty);
    return;
  }
  for (const it of items) {
    const card = document.createElement("div");
    card.className = "dl-cat-card";
    card.appendChild(makeThumbEl(it.cover_url, "dl-cat-cover", "EPIC"));
    const meta = document.createElement("div");
    meta.className = "dl-cat-meta";
    const name = document.createElement("strong");
    name.textContent = it.title || it.app_name;
    const badges = document.createElement("div");
    badges.className = "dl-cat-badges";
    const b = document.createElement("span");
    b.className = `dl-badge ${it.installed ? "installed" : "owned"}`;
    b.textContent = it.installed ? "INSTALADO" : "BIBLIOTECA";
    badges.appendChild(b);
    meta.append(name, badges);

    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "cta-primary dl-cat-install";
    btn.textContent = it.installed ? "Jugar" : "Abrir en Epic";
    btn.addEventListener("click", () => {
      const target = state.games.find((g) => g.source === "epic" && (g.title.toLowerCase() === it.title.toLowerCase() || g.id === `epic:${it.app_name}`));
      if (it.installed && target) {
        state.selectedId = target.id;
        launchSelected();
      } else {
        const launcher = state.games.find((g) => g.id === "epic:launcher");
        if (launcher) {
          state.selectedId = launcher.id;
          launchSelected();
        } else {
          toast("Abre Epic Games Launcher desde Juegos → Epic.");
        }
      }
    });
    card.append(meta, btn);
    el.appendChild(card);
  }
}

async function loadEpicCatalog(query = "") {
  const el = $("dl-epic-grid");
  if (!el) return;
  const q = (query || "").trim();
  if (!state.epicLoaded) el.innerHTML = '<div class="dl-empty">Leyendo biblioteca de Epic…</div>';
  const res = isTauri ? await call("list_epic_catalog", { query: q }) : PREVIEW_EPIC.filter((it) => !q || it.title.toLowerCase().includes(q.toLowerCase()));
  state.epicCatalog = Array.isArray(res) ? res : [];
  state.epicLoaded = true;
  if (!q && $("dl-epic-count")) {
    $("dl-epic-count").textContent = state.epicCatalog.length ? `(${state.epicCatalog.length}${state.epicCatalog.length === 24 ? "+" : ""})` : "";
  }
  renderEpicCatalog(state.epicCatalog, q);
}

function renderSteamCatalog(items, query = "") {
  const el = $("dl-catalog");
  if (!el) return;
  el.innerHTML = "";
  if (!items.length) {
    const empty = document.createElement("div");
    empty.className = "dl-empty";
    empty.textContent = query
      ? `Sin resultados en tu biblioteca para «${query}».`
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
    const showFallback = () => { cover.innerHTML = "<span>STEAM</span>"; };
    if (coverSrc) {
      const img = document.createElement("img");
      img.src = coverSrc;
      img.alt = "";
      img.loading = "lazy";
      img.addEventListener("error", showFallback);
      cover.appendChild(img);
    } else showFallback();

    const meta = document.createElement("div");
    meta.className = "dl-cat-meta";
    const name = document.createElement("strong");
    name.textContent = it.name || `App ${it.app_id ?? ""}`;
    meta.appendChild(name);
    const badges = document.createElement("div");
    badges.className = "dl-cat-badges";
    if (it.in_library ?? it.owned) {
      const b = document.createElement("span");
      b.className = "dl-badge owned";
      b.textContent = "BIBLIOTECA";
      badges.appendChild(b);
    }
    if (it.installed) {
      const b = document.createElement("span");
      b.className = "dl-badge installed";
      b.textContent = "INSTALADO";
      badges.appendChild(b);
    }
    meta.appendChild(badges);

    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "cta-primary dl-cat-install";
    btn.textContent = it.installed ? "Instalado" : "Instalar";
    btn.disabled = Boolean(it.installed);
    btn.addEventListener("click", () => {
      if (it.installed) return;
      steamActionToast(`Abriendo instalador de Steam para ${it.name}`);
      call("trigger_steam_install", { appId: String(it.app_id) });
    });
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
  let items = [];
  if (isTauri) {
    const res = await call("search_steam_catalog", { query: q });
    if (res === null) {
      el.innerHTML = '<div class="dl-empty">No se pudo consultar el catálogo de Steam.</div>';
      return;
    }
    items = Array.isArray(res) ? res : [];
  } else {
    const ql = q.toLowerCase();
    items = PREVIEW_CATALOG.filter((it) => (!q ? !it.installed : it.name.toLowerCase().includes(ql)));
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

// ── Música ───────────────────────────────────────────────────────────────────
function renderSpotifast() {
  const sf = state.sf || {};
  const playerLabel = sf.player_name || "Música";
  $("sf-badge").textContent = sf.available ? (sf.playing ? "REPRODUCIENDO" : "PAUSADO") : "MÚSICA CERRADA";
  $("sf-title").textContent = sf.title || "Sin reproducción";
  $("sf-artist").textContent = sf.artist || (sf.available ? playerLabel : "Pulsa «Abrir música» para iniciar.");
  const musicLabel = $("ov-music-label");
  if (musicLabel) musicLabel.textContent = playerLabel;
  $("ov-sf").textContent = sf.playing ? "Pausar" : "Reproducir";

  const searchSupported = !(sf.available && !sf.supports_search);
  const searchBar = $("sf-search-bar");
  if (searchBar) searchBar.classList.toggle("hidden", !searchSupported);
  for (const id of ["sf-query", "sf-search-btn", "sf-osk-btn"]) {
    const el = $(id);
    if (el) el.disabled = !searchSupported;
  }
  const likeBtn = document.querySelector('[data-sf="like"]');
  if (likeBtn) {
    const likeSupported = !(sf.available && !sf.supports_like);
    likeBtn.disabled = !likeSupported;
    likeBtn.classList.toggle("hidden", !likeSupported);
  }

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
  if ($("sf-vol-fill")) $("sf-vol-fill").style.width = `${volPct}%`;
  if ($("sf-vol-pct")) $("sf-vol-pct").textContent = `${volPct}%`;

  renderHomeWidgets();
}

async function sfCmd(action, value) {
  if (action === "like" && state.sf?.available && !state.sf?.supports_like) return;
  const args = value !== undefined ? { action, value: String(value) } : { action };
  const np = await call("spotifast_cmd", args);
  if (np) { state.sf = np; renderSpotifast(); }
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
  const sf = state.sf || {};
  const playerLabel = sf.player_name || "Música";
  if (sf.available && !sf.supports_search) {
    label.textContent = "Búsqueda no disponible";
    grid.innerHTML = "";
    const empty = document.createElement("div");
    empty.className = "results-empty";
    empty.textContent = `Este reproductor (${playerLabel}) no permite búsqueda desde la consola.`;
    grid.appendChild(empty);
    return;
  }
  const q = state.sfResultsQuery;
  label.textContent = q ? `Resultados para «${q}»` : "Escuchado recientemente";
  grid.innerHTML = "";
  if (!state.sfResults.length) {
    const empty = document.createElement("div");
    empty.className = "results-empty";
    empty.textContent = q
      ? `Sin coincidencias. Prueba otro término o abre ${playerLabel}.`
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
    if (artSrc) { artEl.src = artSrc; artEl.alt = ""; artEl.loading = "lazy"; }
    const meta = document.createElement("div");
    meta.className = "result-meta";
    meta.innerHTML = "<strong></strong><span></span>";
    meta.querySelector("strong").textContent = item.title;
    meta.querySelector("span").textContent = (item.album ? `${item.artist} · ${item.album}` : item.artist) || state.sf?.player_name || "Música";
    const side = document.createElement("div");
    side.className = "result-side";
    side.innerHTML = `<small class="tabular-nums">${fmtTime(item.duration_sec)}</small><span class="result-badge">${item.source === "historial" ? "HISTORIAL" : "CATÁLOGO"}</span>`;
    btn.append(artEl, meta, side);
    btn.addEventListener("click", () => playCandidate(item));
    grid.appendChild(btn);
  }
}

async function searchTracks(query, focusFirst = true) {
  state.sfResultsLoaded = true;
  if (state.sf?.available && !state.sf?.supports_search) {
    state.sfResults = [];
    renderResults();
    return;
  }
  const q = (query || "").trim();
  state.sfResultsQuery = q;
  if ($("sf-results-label") && q) $("sf-results-label").textContent = `Buscando «${q}»...`;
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
  if (np) { state.sf = np; renderSpotifast(); }
  for (const ms of [400, 1200]) {
    setTimeout(async () => {
      const fresh = await call("spotifast_status");
      if (fresh) { state.sf = fresh; renderSpotifast(); }
    }, ms);
  }
}

// ── Proton ───────────────────────────────────────────────────────────────────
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

function sortGamesList(list) {
  list.sort((a, b) => {
    const diff = (Number(b.last_played) || 0) - (Number(a.last_played) || 0);
    if (diff !== 0) return diff;
    const titleCmp = String(a.title || "").toLowerCase().localeCompare(String(b.title || "").toLowerCase());
    if (titleCmp !== 0) return titleCmp;
    return String(a.id || "").localeCompare(String(b.id || ""));
  });
}

// ── Launch / Modes / Navigation ──────────────────────────────────────────────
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
    const session = await call("launch_game", { id: g.id, gamescope: g.source === "steam" ? false : state.gamescope });
    if (session) {
      const maxPlayed = state.games.reduce((m, item) => Math.max(m, Number(item.last_played) || 0), 0);
      g.last_played = Math.max(Math.floor(Date.now() / 1000), maxPlayed + 1);
      sortGamesList(state.games);
      state.selectedId = g.id;
      renderShelf();
      renderHero();
      const shelf = $("games-shelf");
      if (shelf) shelf.scrollLeft = 0;
      updateShelfChrome();
      state.session = session;
      renderSession();
      updateLaunchPhase("Esperando ventana del juego...");
    } else hideLaunchScreen();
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
  } else hideLaunchScreen();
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
  if (res?.profile) { state.profile = res.profile; renderProfile(); }
  const label = state.profile === "tv" ? "TV" : state.profile === "mobile" ? "MÓVIL" : "PC";
  toast(`Perfil: ${label}`);
}

function cycleProfile() {
  const order = ["pc", "tv", "mobile"];
  changeProfile(order[(order.indexOf(state.profile) + 1) % order.length]);
}

async function toggleCursor() {
  const next = !state.cursor;
  const res = await call("set_cursor_mode", { enabled: next });
  state.cursor = res !== null ? Boolean(res) : next;
  if ($("ov-cursor")) $("ov-cursor").textContent = state.cursor ? "ON" : "OFF";
  toast(`Cursor mando: ${state.cursor ? "ON" : "OFF"}`);
}

function cycleTab(delta) {
  const tabs = ["games", "clips", "voice", "media", "music", "downloads", "system"];
  const i = tabs.indexOf(state.tab);
  setTab(tabs[(i + delta + tabs.length) % tabs.length]);
}

function focusEl(el) {
  if (!el) return;
  document.querySelectorAll(".is-focused").forEach((x) => x.classList.remove("is-focused"));
  el.classList.add("is-focused");
  try { el.focus({ preventScroll: true }); } catch { el.focus(); }
  el.scrollIntoView({ block: "nearest", inline: "nearest" });
  if (el.classList.contains("game-tile") && el.dataset.id) {
    selectGame(el.dataset.id, true);
  }
}

function activeRoot() {
  if (isModalOpenById("wizard-modal")) return $("wizard-modal");
  if (isModalOpenById("add-game-modal")) return $("add-game-modal");
  if (state.updateModalOpen) return $("update-modal");
  if (state.dlGameModalOpen) return $("dl-game-modal");
  if (state.clipModalOpen) return $("clip-modal");
  if (state.protonModalOpen) return $("proton-modal");
  if (state.controllersModalOpen) return $("controllers-modal");
  if (state.wifiPassModalOpen) return $("wifi-pass-modal");
  if (state.overlayOpen) return $("overlay");
  return document.querySelector(".view.active");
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

function groupVisualRows(items) {
  const rows = [];
  const entries = items
    .map((el) => ({ el, r: el.getBoundingClientRect() }))
    .filter(({ r }) => r.width > 0 && r.height > 0)
    .sort((a, b) => a.r.top - b.r.top || a.r.left - b.r.left);
  for (const entry of entries) {
    const lastRow = rows[rows.length - 1];
    if (lastRow && Math.abs(lastRow[0].r.top - entry.r.top) < 12) {
      lastRow.push(entry);
    } else {
      rows.push([entry]);
    }
  }
  return rows;
}

function moveOverlayRows(root, items, cur, dir) {
  const rows = groupVisualRows(items);
  if (!rows.length) return;
  let rIdx = -1;
  let cIdx = -1;
  for (let i = 0; i < rows.length; i++) {
    const j = rows[i].findIndex((e) => e.el === cur);
    if (j >= 0) { rIdx = i; cIdx = j; break; }
  }
  if (rIdx < 0) {
    sfx.move();
    focusEl(rows[0][0].el);
    return;
  }
  const curRow = rows[rIdx];
  let target = null;
  if (dir === "left" && cIdx > 0) {
    target = curRow[cIdx - 1].el;
  } else if (dir === "right" && cIdx + 1 < curRow.length) {
    target = curRow[cIdx + 1].el;
  } else if (dir === "down" && rIdx + 1 < rows.length) {
    const nextRow = rows[rIdx + 1];
    target = nextRow[Math.min(cIdx, nextRow.length - 1)].el;
  } else if (dir === "up" && rIdx > 0) {
    const prevRow = rows[rIdx - 1];
    target = prevRow[Math.min(cIdx, prevRow.length - 1)].el;
  }
  if (target && target !== cur) {
    sfx.move();
    focusEl(target);
  }
}

function intervalGap(aStart, aEnd, bStart, bEnd) {
  return Math.max(0, Math.max(aStart, bStart) - Math.min(aEnd, bEnd));
}

function moveSpatial(dir) {
  const root = activeRoot();
  if (!root) return;
  const items = spatialCandidates(root);
  if (!items.length) return;

  const cur = document.activeElement;
  if (!cur || !items.includes(cur)) {
    const primary = isModalOpenById("wizard-modal")
      ? (root.querySelector(".wizard-step:not(.hidden) button:not(:disabled), .wizard-step:not(.hidden) input:not(:disabled)") || $("btn-wizard-next"))
      : isModalOpenById("add-game-modal")
        ? (root.querySelector("#add-game-candidates button:not(:disabled)") || $("add-game-title") || $("btn-add-game-rescan"))
        : state.updateModalOpen
          ? (state.updateNeedsSudo ? $("upd-pass-input") : $("btn-upd-start"))
          : state.dlGameModalOpen
            ? $("dl-game-play")
            : state.clipModalOpen
              ? $("clip-btn-play")
              : state.protonModalOpen
                ? root.querySelector(".proton-opt")
                : state.overlayOpen
                  ? root.querySelector(".ov-item")
                  : primaryForTab();
    const target = items.includes(primary) ? primary : items[0];
    if (target && target !== cur) { sfx.move(); focusEl(target); }
    return;
  }

  // En el menú rápido usamos navegación estricta por filas visuales (sin saltos).
  if (root.id === "overlay") {
    moveOverlayRows(root, items, cur, dir);
    return;
  }

  const cr = cur.getBoundingClientRect();
  const cx = cr.left + cr.width / 2;
  const cy = cr.top + cr.height / 2;
  const isHoriz = dir === "left" || dir === "right";

  // Pasada 1: candidatos que comparten banda (solapamiento en el eje perpendicular).
  let best = null;
  let bestScore = Infinity;

  for (const el of items) {
    if (el === cur) continue;
    const r = el.getBoundingClientRect();
    if (r.width === 0 && r.height === 0) continue;
    const dx = r.left + r.width / 2 - cx;
    const dy = r.top + r.height / 2 - cy;

    if (isHoriz) {
      if (intervalGap(cr.top, cr.bottom, r.top, r.bottom) > 0) continue;
      if (dir === "right" && !(r.left >= cr.right - 8 || dx > 6)) continue;
      if (dir === "left" && !(r.right <= cr.left + 8 || dx < -6)) continue;
      const edgeDist = dir === "right" ? Math.max(0, r.left - cr.right) : Math.max(0, cr.left - r.right);
      const score = edgeDist + 0.25 * Math.abs(dy);
      if (score < bestScore) { bestScore = score; best = el; }
    } else {
      if (intervalGap(cr.left, cr.right, r.left, r.right) > 0) continue;
      if (dir === "down" && !(r.top >= cr.bottom - 8 || dy > 6)) continue;
      if (dir === "up" && !(r.bottom <= cr.top + 8 || dy < -6)) continue;
      const edgeDist = dir === "down" ? Math.max(0, r.top - cr.bottom) : Math.max(0, cr.top - r.bottom);
      const score = edgeDist + 0.25 * Math.abs(dx);
      if (score < bestScore) { bestScore = score; best = el; }
    }
  }

  // Pasada 2: fallback cónico cuando no existe elemento en la misma banda.
  if (!best) {
    bestScore = Infinity;
    for (const el of items) {
      if (el === cur) continue;
      const r = el.getBoundingClientRect();
      if (r.width === 0 && r.height === 0) continue;
      const dx = r.left + r.width / 2 - cx;
      const dy = r.top + r.height / 2 - cy;
      let score;
      if (dir === "right") {
        if (dx <= 6) continue;
        const gapY = intervalGap(cr.top, cr.bottom, r.top, r.bottom);
        if (gapY > dx * 0.75) continue;
        score = dx + gapY * 2.0;
      } else if (dir === "left") {
        if (dx >= -6) continue;
        const gapY = intervalGap(cr.top, cr.bottom, r.top, r.bottom);
        if (gapY > -dx * 0.75) continue;
        score = -dx + gapY * 2.0;
      } else if (dir === "down") {
        if (dy <= 6) continue;
        const gapX = intervalGap(cr.left, cr.right, r.left, r.right);
        score = dy * 2.2 + gapX;
      } else {
        if (dy >= -6) continue;
        const gapX = intervalGap(cr.left, cr.right, r.left, r.right);
        score = -dy * 2.2 + gapX;
      }
      if (score < bestScore) { bestScore = score; best = el; }
    }
  }

  if (best && best !== cur) { sfx.move(); focusEl(best); }
}

function resetFilter() {
  state.filter = "all";
  document.querySelectorAll("#view-games .filter-row .chip").forEach((x) => {
    x.classList.toggle("active", x.dataset.filter === "all");
  });
  renderShelf();
  const first = state.games[0];
  if (first) selectGame(first.id, false);
  requestAnimationFrame(() => focusPrimaryForTab());
}

function goBack() {
  sfx.back();
  if (wizard?.handleWizardBack?.()) return;
  if (state.updateModalOpen) {
    if (!state.updating) closeUpdateModal(true);
    return;
  }
  if (state.dlGameModalOpen) { closeDlGameModal(true); return; }
  if (state.clipModalOpen) { closeClipModal(true); return; }
  if (state.protonModalOpen) { closeProtonModal(true); return; }
  if (state.controllersModalOpen) { connectivity.closeControllersModal(true); return; }
  if (state.wifiPassModalOpen) { connectivity.closeWifiPassModal(true); return; }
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
  document.addEventListener("sane-env-report", () => renderModes());
  document.querySelectorAll(".tab").forEach((b) => b.addEventListener("click", () => setTab(b.dataset.tab)));
  $("brand-btn").addEventListener("click", () => setTab("system"));
  $("pill-updates")?.addEventListener("click", () => {
    setTab("system");
    connectivity.setSystemPane("updates");
    requestAnimationFrame(() => focusEl($("btn-upd-launch")));
  });
  $("pill-vesktop").addEventListener("click", () => setTab("voice"));
  $("pill-rec").addEventListener("click", () => setTab("clips"));
  document.querySelector('[data-action="open-voice"]')?.addEventListener("click", () => setTab("voice"));
  document.querySelector('[data-action="open-music"]')?.addEventListener("click", () => setTab("music"));
  document.querySelectorAll("[data-hw-sf]").forEach((b) =>
    b.addEventListener("click", (e) => { e.stopPropagation(); sfCmd(b.dataset.hwSf); })
  );
  $("hw-vk-mute")?.addEventListener("click", (e) => { e.stopPropagation(); vesktopCmd("toggle_mute"); });
  $("hw-vk-deaf")?.addEventListener("click", (e) => { e.stopPropagation(); vesktopCmd("toggle_deafen"); });
  $("hw-vk-main")?.addEventListener("click", (e) => {
    e.stopPropagation();
    const ch = e.currentTarget.dataset.ch;
    if (ch) vesktopCmd("join_voice", { channelId: ch });
    else vesktopCmd("disconnect");
  });
  $("btn-upd-check")?.addEventListener("click", async () => {
    if (state.updates?.available === false) {
      toast("Actualizaciones no disponibles en esta distro");
      return;
    }
    toast("Comprobando actualizaciones…", 3500);
    const st = await call("updates_check_now");
    if (st) {
      state.updates = st;
      renderUpdates();
      if (st.available === false) toast("Actualizaciones no disponibles en esta distro");
      else toast(st.total ? `${st.total} actualizaciones disponibles.` : "Sistema al día.");
    }
  });
  $("btn-upd-launch")?.addEventListener("click", () => openUpdateModal());
  $("btn-upd-start")?.addEventListener("click", () => startNativeUpdate());
  $("btn-upd-osk")?.addEventListener("click", () =>
    osk.show($("upd-pass-input"), $("upd-pass-input").value, { mask: true, submitLabel: "Confirmar" })
  );
  $("upd-pass-input")?.addEventListener("keydown", (e) => {
    if (e.key === "Enter") { e.preventDefault(); startNativeUpdate(); }
  });
  $("btn-upd-reboot")?.addEventListener("click", () => call("power_action", { action: "reboot" }));
  $("btn-upd-terminal")?.addEventListener("click", () => {
    toast("Abriendo actualizador en terminal…");
    call("updates_launch_terminal");
  });
  document.querySelectorAll('[data-action="close-update"]').forEach((el) =>
    el.addEventListener("click", () => closeUpdateModal(true))
  );
  $("btn-vesktop-restart")?.addEventListener("click", async () => {
    toast("Reiniciando Vesktop…", 3500);
    const msg = await call("vesktop_restart");
    if (msg) toast(msg, 4000);
    setTimeout(refreshVesktop, 2500);
  });
  $("btn-sys-vesktop-restart")?.addEventListener("click", async () => {
    toast("Reiniciando Vesktop…", 3500);
    const msg = await call("vesktop_restart");
    if (msg) toast(msg, 4000);
    setTimeout(refreshVesktop, 2500);
  });
  $("btn-sys-bridge-update")?.addEventListener("click", async () => {
    const msg = await call("vesktop_activate_bridge");
    if (msg) { toast(msg, 4500); refreshVesktop(); }
  });
  $("btn-sys-bridge-reset")?.addEventListener("click", async () => {
    const msg = await call("vesktop_deactivate_bridge");
    if (msg) { toast(msg, 4500); refreshVesktop(); }
  });
  $("btn-profile").addEventListener("click", cycleProfile);
  $("btn-pepomote")?.addEventListener("click", () => {
    toast("Abriendo PepoMote...");
    call("launch_pepomote");
  });
  $("btn-sfx")?.addEventListener("click", () => {
    const muted = sfx.toggleMute();
    renderSfxButton();
    if (isTauri) call("sfx_set_muted", { muted });
    toast(`Sonidos: ${muted ? "OFF" : "ON"}`);
  });
  $("btn-menu").addEventListener("click", () => setOverlay(!state.overlayOpen));
  $("mini-music").addEventListener("click", () => setTab("music"));
  $("launch-hide-btn")?.addEventListener("click", () => hideLaunchScreen());
  $("launch-cancel-btn")?.addEventListener("click", () => closeSession());

  $("games-shelf")?.addEventListener("scroll", updateShelfChrome, { passive: true });
  window.addEventListener("resize", updateShelfChrome, { passive: true });

  // Juegos
  $("btn-play").addEventListener("click", launchSelected);
  $("btn-gamescope").addEventListener("click", toggleGamescopeForSelected);
  $("btn-proton")?.addEventListener("click", () => { sfx.confirm(); openProtonModal(); });
  document.querySelectorAll('[data-action="close-proton"]').forEach((el) =>
    el.addEventListener("click", () => closeProtonModal(true))
  );
  $("btn-close-session").addEventListener("click", closeSession);
  document.querySelectorAll("#view-games .filter-row .chip").forEach((c) => {
    c.addEventListener("click", () => {
      state.filter = c.dataset.filter;
      document.querySelectorAll("#view-games .filter-row .chip").forEach((x) => x.classList.toggle("active", x === c));
      renderShelf();
      const first = state.games.find((g) => state.filter === "all" || g.source === state.filter);
      if (first) selectGame(first.id, true);
    });
  });

  // Clips (sane-rec)
  $("btn-rec-save")?.addEventListener("click", async () => {
    await call("sanerec_save_clip");
    setTimeout(loadClips, 900);
  });
  $("btn-rec-record")?.addEventListener("click", async () => {
    const res = await call("sanerec_toggle_record");
    if (res?.status) { state.rec = res.status; renderSanerecStatus(); }
    if (res && !res.status.is_recording) setTimeout(loadClips, 800);
  });
  $("btn-rec-replay")?.addEventListener("click", async () => {
    const res = await call("sanerec_toggle_replay");
    if (res?.status) { state.rec = res.status; renderSanerecStatus(); toast(res.message); }
  });
  $("btn-rec-open")?.addEventListener("click", () => call("sanerec_open_app"));
  $("btn-rec-desktop")?.addEventListener("click", async () => {
    const res = await call("sanerec_set_capture_desktop", { enabled: !(state.rec?.capture_desktop !== false) });
    if (res?.status) { state.rec = res.status; renderSanerecStatus(); toast(res.message || "Captura de escritorio actualizada"); }
  });
  $("btn-rec-mic")?.addEventListener("click", async () => {
    const res = await call("sanerec_set_capture_mic", { enabled: !state.rec?.capture_mic });
    if (res?.status) { state.rec = res.status; renderSanerecStatus(); toast(res.message || "Captura de micrófono actualizada"); }
  });
  document.querySelectorAll("[data-clip-filter]").forEach((c) => {
    c.addEventListener("click", () => {
      state.clipFilter = c.dataset.clipFilter;
      document.querySelectorAll("[data-clip-filter]").forEach((x) => x.classList.toggle("active", x === c));
      renderClips();
    });
  });
  document.querySelectorAll("[data-rec-dur]").forEach((b) => {
    b.addEventListener("click", async () => {
      const secs = Number(b.dataset.recDur);
      const res = await call("sanerec_set_duration", { secs });
      if (res?.status) { state.rec = res.status; renderSanerecStatus(); toast(`Búfer: ${secs} s`); }
    });
  });

  // Modal Clip Player
  document.querySelectorAll('[data-action="close-clip"]').forEach((el) =>
    el.addEventListener("click", () => closeClipModal(true))
  );
  $("clip-btn-play")?.addEventListener("click", () => {
    const v = $("clip-video");
    if (v.paused) { v.play().catch(() => {}); $("clip-btn-play").textContent = "Pausar"; }
    else { v.pause(); $("clip-btn-play").textContent = "Reproducir"; }
  });
  $("clip-btn-back5")?.addEventListener("click", () => { const v = $("clip-video"); v.currentTime = Math.max(0, v.currentTime - 5); });
  $("clip-btn-fwd5")?.addEventListener("click", () => { const v = $("clip-video"); v.currentTime = Math.min(v.duration || 9999, v.currentTime + 5); });
  $("clip-btn-mute")?.addEventListener("click", () => toggleClipMute());
  $("clip-btn-vol-down")?.addEventListener("click", () => setClipVolume(state.clipVolume - 0.1, true));
  $("clip-btn-vol-up")?.addEventListener("click", () => setClipVolume(state.clipVolume + 0.1, true));
  $("clip-btn-variant")?.addEventListener("click", () => switchClipVariant());
  $("clip-video")?.addEventListener("volumechange", () => {
    const v = $("clip-video");
    if (!v) return;
    state.clipVolume = Math.max(0, Math.min(1, v.volume));
    state.clipMuted = Boolean(v.muted);
    try { localStorage.setItem("sane-clip-volume", String(state.clipVolume)); } catch {}
    renderClipVolume();
  });
  $("clip-btn-share")?.addEventListener("click", async () => {
    if (!state.activeClip) return;
    const useDiscord = Boolean(state.activeClip.discord_path);
    const p = state.activeClip.discord_path || state.activeClip.path;
    const sz = state.activeClip.discord_size_bytes || state.activeClip.size_bytes;
    const res = await call("vesktop_share_clip", { path: p });
    if (res !== null) {
      toast(
        useDiscord
          ? `Clip Discord (${fmtBytes(sz)}) copiado. Pega con Ctrl+V en Vesktop.`
          : "Clip copiado. Pega con Ctrl+V en Vesktop.",
        3600
      );
    }
  });
  $("clip-btn-external")?.addEventListener("click", async () => {
    if (!state.activeClip) return;
    await call("sanerec_open_external", { path: state.activeClip.path });
    toast("Abriendo clip en reproductor externo…");
  });
  $("clip-btn-copy")?.addEventListener("click", async () => {
    if (!state.activeClip) return;
    const p = state.activeClip.discord_path || state.activeClip.path;
    const res = await call("sanerec_copy_clip", { path: p });
    if (res !== null) toast("Clip copiado al portapapeles.");
  });
  $("clip-btn-delete")?.addEventListener("click", async () => {
    if (!state.activeClip) return;
    const p = state.activeClip.path;
    const ok = await call("sanerec_delete_clip", { path: p });
    if (ok !== null || !isTauri) {
      toast("Clip eliminado");
      closeClipModal(true);
      loadClips();
    }
  });

  // Voz (Vesktop)
  $("btn-vesktop-focus")?.addEventListener("click", () => vesktopCmd("focus_vesktop"));
  $("btn-vk-mute")?.addEventListener("click", () => vesktopCmd("toggle_mute"));
  $("btn-vk-deaf")?.addEventListener("click", () => vesktopCmd("toggle_deafen"));
  $("btn-vk-disconnect")?.addEventListener("click", () => vesktopCmd("disconnect"));
  $("btn-bridge-activate")?.addEventListener("click", async () => {
    const msg = await call("vesktop_activate_bridge");
    if (msg) { toast(msg, 4500); refreshVesktop(); }
  });
  $("btn-bridge-deactivate")?.addEventListener("click", async () => {
    const msg = await call("vesktop_deactivate_bridge");
    if (msg) { toast(msg, 4500); refreshVesktop(); }
  });

  // Descargas
  document.querySelectorAll("[data-dl-source]").forEach((b) =>
    b.addEventListener("click", () => setDlSource(b.dataset.dlSource))
  );
  $("btn-open-steam-dl")?.addEventListener("click", () => call("open_steam_downloads"));
  $("btn-refresh-dl")?.addEventListener("click", () => {
    loadDownloads();
    const q = $("dl-query")?.value.trim() || "";
    if (state.dlSource === "epic") loadEpicCatalog(q);
    else searchSteamCatalog(q);
  });
  $("dl-search-btn")?.addEventListener("click", () => {
    const q = $("dl-query").value;
    if (state.dlSource === "epic") loadEpicCatalog(q);
    else searchSteamCatalog(q, true);
  });
  $("dl-query")?.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      if (state.dlSource === "epic") loadEpicCatalog($("dl-query").value);
      else searchSteamCatalog($("dl-query").value, true);
    }
  });
  $("dl-osk-btn")?.addEventListener("click", () => osk.show($("dl-query"), $("dl-query").value));
  document.querySelectorAll('[data-action="close-dl-game"]').forEach((el) =>
    el.addEventListener("click", () => closeDlGameModal(true))
  );
  $("dl-game-play")?.addEventListener("click", () => {
    const g = state.activeDlGame;
    closeDlGameModal(false);
    if (!g) return;
    const found = state.games.find((x) => x.app_id === String(g.app_id));
    if (found) {
      state.selectedId = found.id;
      launchSelected();
    } else {
      toast("No se encontró el ejecutable del juego en la biblioteca.");
    }
  });
  $("dl-game-validate")?.addEventListener("click", () => {
    const g = state.activeDlGame;
    closeDlGameModal(true);
    if (!g) return;
    steamActionToast(`Verificando ${g.name} en Steam`);
    call("trigger_steam_validate", { appId: String(g.app_id) });
  });
  $("dl-game-uninstall")?.addEventListener("click", () => {
    const g = state.activeDlGame;
    closeDlGameModal(true);
    if (!g) return;
    steamActionToast(`Abriendo desinstalación de ${g.name} en Steam`);
    call("trigger_steam_uninstall", { appId: String(g.app_id) });
  });

  // Música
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

  // Sistema
  document.querySelectorAll("#view-system [data-mode]").forEach((b) => b.addEventListener("click", () => changeMode(b.dataset.mode)));
  document.querySelectorAll("#view-system [data-profile]").forEach((b) => b.addEventListener("click", () => changeProfile(b.dataset.profile)));
  document.querySelectorAll("#view-system [data-power]").forEach((b) =>
    b.addEventListener("click", () => {
      const action = b.dataset.power;
      if (action === "suspend" || action === "reboot" || action === "poweroff") {
        if (sysPowerPending !== action) {
          clearSysPowerConfirm();
          const title = b.querySelector("strong");
          const sub = b.querySelector("span");
          if (title) {
            b.dataset.origTitle = title.textContent;
            title.textContent = "¿Confirmar?";
          }
          if (sub) {
            b.dataset.origSub = sub.textContent;
            sub.textContent = "Pulsa de nuevo para ejecutar";
          }
          b.dataset.origDanger = b.classList.contains("danger") ? "1" : "0";
          b.classList.add("danger");
          sysPowerPending = action;
          sysPowerTimer = setTimeout(clearSysPowerConfirm, 3500);
          return;
        }
        clearSysPowerConfirm();
      }
      call("power_action", { action });
    })
  );

  // Overlay fallback
  document.querySelectorAll('[data-action="close-overlay"]').forEach((el) => el.addEventListener("click", () => setOverlay(false)));
  document.querySelectorAll("[data-ov]").forEach((b) => {
    b.addEventListener("click", async () => {
      const a = b.dataset.ov;
      if (state.ovPendingConfirm && state.ovPendingConfirm !== a) clearOvConfirm();
      if (a === "close-session" || a === "reboot" || a === "poweroff") {
        if (state.ovPendingConfirm !== a) {
          state.ovPendingConfirm = a;
          b.dataset.ovOrigText = b.textContent;
          b.dataset.ovOrigDanger = b.classList.contains("danger") ? "1" : "0";
          b.textContent = "¿Confirmar?";
          b.classList.add("danger");
          return;
        }
        clearOvConfirm();
      }
      if (a === "resume") { resumeFromOverlay(); return; }
      if (a === "sf-vol-down") { sfCmd("volume-down", "5"); return; }
      if (a === "sf-vol-up") { sfCmd("volume-up", "5"); return; }
      if (a === "rec-save") { call("sanerec_save_clip"); setOverlay(false); return; }
      if (a === "rec-toggle") { call("sanerec_toggle_record"); return; }
      if (a === "rec-toggle-desktop") {
        const res = await call("sanerec_set_capture_desktop", { enabled: !(state.rec?.capture_desktop !== false) });
        if (res?.status) { state.rec = res.status; renderSanerecStatus(); }
        if (res?.message) toast(res.message);
        return;
      }
      if (a === "rec-toggle-mic") {
        const res = await call("sanerec_set_capture_mic", { enabled: !state.rec?.capture_mic });
        if (res?.status) { state.rec = res.status; renderSanerecStatus(); }
        if (res?.message) toast(res.message);
        return;
      }
      if (a === "sys-vol-down" || a === "sys-vol-up") {
        const res = await call("audio_change_volume", { deltaPct: a === "sys-vol-up" ? 5 : -5 });
        if (res) { state.sysAudio = { ...state.sysAudio, ...res }; renderSysAudioOverlay(); }
        return;
      }
      if (a === "sys-mute") {
        const res = await call("audio_toggle_mute");
        if (res) { state.sysAudio = { ...state.sysAudio, ...res }; renderSysAudioOverlay(); }
        return;
      }
      if (a === "sys-sink-next") {
        const res = await call("audio_cycle_sink");
        if (res) { state.sysAudio = { ...state.sysAudio, ...res }; renderSysAudioOverlay(); }
        return;
      }
      if (a === "suspend") { setOverlay(false); call("power_action", { action: "suspend" }); return; }
      if (a === "vk-mute") { vesktopCmd("toggle_mute"); return; }
      if (a === "vk-deaf") { vesktopCmd("toggle_deafen"); return; }
      setOverlay(false);
      if (a === "sf-toggle") sfCmd("play-pause");
      else if (a === "sf-next") sfCmd("next");
      else if (a === "profile") cycleProfile();
      else if (a === "cursor") toggleCursor();
      else if (a === "close-session") closeSession();
      else if (a === "mode-all") changeMode("all");
      else if (a === "reboot" || a === "poweroff" || a === "quit") call("power_action", { action: a });
    });
  });

  document.addEventListener("click", (e) => {
    if (!state.ovPendingConfirm) return;
    const ovBtn = e.target instanceof Element ? e.target.closest("[data-ov]") : null;
    if (!ovBtn || ovBtn.dataset.ov !== state.ovPendingConfirm) clearOvConfirm();
  });

  document.addEventListener("click", (e) => {
    const btn = e.target instanceof Element ? e.target.closest("button") : null;
    if (!btn) return;
    if (btn.matches('.tab, #btn-sfx, [data-action="close-overlay"], [data-action="close-clip"], .media-tile')) return;
    playConfirm();
  });

  window.addEventListener("focusin", (e) => {
    const t = e.target;
    if (state.ovPendingConfirm && (!(t instanceof Element) || t.closest("[data-ov]")?.dataset.ov !== state.ovPendingConfirm)) clearOvConfirm();
    if (t && (t.tagName === "BUTTON" || t.tagName === "INPUT")) {
      document.querySelectorAll(".is-focused").forEach((x) => { if (x !== t) x.classList.remove("is-focused"); });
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
    if (inInput && !["Escape", "Tab", "F12", "ArrowUp", "ArrowDown"].includes(e.key)) return;

    updateGlyphs("pc");
    if (e.key === "F12") { e.preventDefault(); lastInputAt = Date.now(); setOverlay(!state.overlayOpen); return; }
    if (e.key === "F10" && isTauri) { e.preventDefault(); call("sanerec_save_clip"); return; }
    if (e.key === "Escape") { e.preventDefault(); lastInputAt = Date.now(); goBack(); return; }
    if (e.key === "Tab" && !anyExtraModalOpen() && !state.overlayOpen && !state.clipModalOpen && !state.protonModalOpen && !state.updateModalOpen && !state.dlGameModalOpen && !state.controllersModalOpen && !state.wifiPassModalOpen) {
      e.preventDefault();
      lastInputAt = Date.now();
      cycleTab(e.shiftKey ? -1 : 1);
      return;
    }
    if ((e.key === "x" || e.key === "X") && state.tab === "games" && !anyExtraModalOpen() && !state.overlayOpen && !state.protonModalOpen && !state.updateModalOpen && !state.dlGameModalOpen && !state.controllersModalOpen && !state.wifiPassModalOpen) {
      $("btn-gamescope").click();
      return;
    }
    if (["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(e.key)) {
      e.preventDefault();
      lastInputAt = Date.now();
      moveSpatial(e.key.slice(5).toLowerCase());
      return;
    }
    if (!anyExtraModalOpen() && !state.overlayOpen && !state.clipModalOpen && state.tab === "games" && e.key === "Enter" && document.activeElement === document.body) {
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
    if (["up", "down", "left", "right"].includes(action)) {
      lastInputAt = Date.now();
      moveSpatial(action);
      return;
    }
    if (action === "lb") {
      if (state.clipModalOpen) {
        sfx.move();
        setClipVolume(state.clipVolume - 0.1, true);
        return;
      }
      if (!anyExtraModalOpen() && !state.protonModalOpen && !state.updateModalOpen && !state.dlGameModalOpen && !state.controllersModalOpen && !state.wifiPassModalOpen) { lastInputAt = Date.now(); cycleTab(-1); }
      return;
    }
    if (action === "rb") {
      if (state.clipModalOpen) {
        sfx.move();
        setClipVolume(state.clipVolume + 0.1, true);
        return;
      }
      if (!anyExtraModalOpen() && !state.protonModalOpen && !state.updateModalOpen && !state.dlGameModalOpen && !state.controllersModalOpen && !state.wifiPassModalOpen) { lastInputAt = Date.now(); cycleTab(1); }
      return;
    }
    if (action === "x" && state.tab === "games" && !anyExtraModalOpen() && !state.overlayOpen && !state.protonModalOpen && !state.updateModalOpen && !state.dlGameModalOpen && !state.controllersModalOpen && !state.wifiPassModalOpen) {
      $("btn-gamescope").click();
      return;
    }
    if (action === "confirm") {
      lastInputAt = Date.now();
      playConfirm();
      const root = activeRoot();
      const el = document.activeElement;
      if (!root || !el || !root.contains(el)) return;
      if (el.closest("#wizard-modal, #add-game-modal") && el.tagName === "INPUT") {
        if (el.type === "checkbox") el.click();
        else wizard?.openOskFor?.(el);
        return;
      }
      if (el.classList.contains("game-tile")) {
        if (el.dataset.id === state.selectedId) launchSelected();
        else el.click();
      } else if (el.id === "upd-pass-input") {
        osk.show(el, el.value, { mask: true, submitLabel: "Confirmar" });
      } else if (el.id === "wifi-pass-input") {
        osk.show(el, el.value, { mask: true, submitLabel: "Conectar" });
      } else if (el.id === "sf-query" || el.id === "dl-query") {
        osk.show(el, el.value);
      } else if (el.tagName === "BUTTON" || el.tagName === "INPUT") {
        el.click();
      }
      return;
    }
    if (action === "back") { lastInputAt = Date.now(); goBack(); }
  });
  listen("input-device", ({ payload }) => { if (payload?.layout) updateGlyphs(payload.layout); });
  listen("controllers-changed", ({ payload }) => { state.controllers = Array.isArray(payload) ? payload : []; renderControllers(); });
  listen("session-changed", ({ payload }) => {
    state.session = payload || null;
    if (!state.session) hideLaunchScreen();
    renderSession();
    syncOverlaySessionUi();
  });
  listen("launch-status", ({ payload }) => {
    const phase = payload?.phase;
    if (phase === "waiting") updateLaunchPhase("Esperando ventana del juego...");
    else if (phase === "focused") {
      updateLaunchPhase("Ventana detectada — cambiando a pantalla completa...");
      clearTimeout(launchHideTimer);
      launchHideTimer = setTimeout(() => hideLaunchScreen(), 1800);
    } else if (phase === "ready" || phase === "closed") hideLaunchScreen();
    else if (phase === "timeout") {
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
    if (payload) { state.sf = payload; renderSpotifast(); }
  });
  listen("sanerec-changed", ({ payload }) => {
    if (payload) { state.rec = payload; renderSanerecStatus(); }
  });
  listen("vesktop-changed", ({ payload }) => {
    if (payload) { state.vesktop = payload; renderVesktop(); }
  });
  listen("updates-changed", ({ payload }) => {
    if (payload) { state.updates = payload; renderUpdates(); }
  });
  listen("update-progress", ({ payload }) => {
    if (!payload) return;
    if (payload.stage) $("upd-stage").textContent = payload.stage;
    if (typeof payload.percent === "number") {
      const pct = Math.max(0, Math.min(100, payload.percent));
      $("upd-pct").textContent = `${pct}%`;
      $("upd-progress-fill").style.width = `${pct}%`;
    }
    if (payload.line) appendUpdateLog(payload.line);
    if (payload.invalid_password) {
      $("upd-auth-error").textContent = payload.error || "Contraseña incorrecta.";
      $("upd-auth-error").classList.remove("hidden");
      $("upd-pass-input").value = "";
    }
    if (payload.done) {
      state.updating = false;
      $("btn-upd-start").disabled = false;
      $("btn-upd-close").disabled = false;
      $("btn-upd-close-x").disabled = false;
      if (payload.ok && payload.needs_reboot) {
        state.updateNeedsReboot = true;
        $("btn-upd-reboot").classList.remove("hidden");
        requestAnimationFrame(() => focusEl($("btn-upd-reboot")));
      }
    }
  });
  listen("console-suspended", ({ payload }) => {
    consoleSuspended = Boolean(payload);
    if (consoleSuspended) {
      stopClock();
      stopDownloadsPolling();
      const v = $("clip-video");
      if (v && !v.paused) v.pause();
    } else {
      startClock();
      if (state.tab === "downloads") startDownloadsPolling();
    }
  });
  listen("capture-toast", ({ payload }) => {
    if (!payload) return;
    toast(`${payload.title}${payload.subtitle ? " · " + payload.subtitle : ""}`, payload.tone === "saving" ? 1800 : 3200);
    if (payload.tone === "saved" && state.tab === "clips") loadClips();
  });
}

function tickClock() {
  const d = new Date();
  $("clock").textContent = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

async function init() {
  startClock();
  bindEvents();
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
    state.games = [
      { id: "steam:1091500", title: "Cyberpunk 2077", source: "steam", exec: "steam", installed: true, use_gamescope: false, app_id: "1091500" },
      { id: "steam:252950", title: "Rocket League", source: "steam", exec: "steam", installed: true, use_gamescope: false, app_id: "252950" },
      { id: "custom:sonic", title: "Sonic Dream Team", source: "custom", exec: "sonic-dream-team", installed: true, use_gamescope: false },
    ];
    state.media = [
      { id: "youtube", title: "YouTube (VacuumTube)", kind: "native", exec: "flatpak" },
      { id: "crunchyroll", title: "Crunchyroll", kind: "web", exec: "firefox" },
      { id: "netflix", title: "Netflix", kind: "web", exec: "firefox" },
    ];
    state.sf = {
      available: true,
      playing: true,
      title: "Dedicated",
      artist: "Sweet Trip",
      album: "You Will Never Know Why",
      art_url: "",
      position_sec: 74,
      duration_sec: 221,
      volume: 0.72,
      player_name: "Reproductor local",
      supports_search: true,
      supports_like: true,
    };
    state.rec = { available: true, is_running: true, is_recording: false, duration_secs: 30, current_buffer_secs: 30, recording_elapsed_secs: 0, max_memory_mb: 150, ram_usage_mb: 68, active_profile: "amd-vaapi", output_dir: "~/.local/share/sane-console/replays", capture_mic: false };
    state.vesktop = PREVIEW_VESKTOP;
    state.updates = PREVIEW_UPDATES;
  }

  if (state.games.length > 0) state.selectedId = state.games[0].id;
  if (state.controllers.length > 0 && state.controllers[0]?.layout) {
    updateGlyphs(state.controllers[0].layout);
  }
  renderProfile();
  renderModes();
  renderControllers();
  renderSession();
  renderHero();
  renderShelf();
  renderMedia();
  renderSpotifast();
  renderSanerecStatus();
  renderVesktop();
  renderUpdates();
  renderSfxButton();
  renderClipVolume();
  await wizard.init();
  renderModes();
  if (isTauri) call("sfx_set_muted", { muted: sfx.isMuted() });
  requestAnimationFrame(() => focusPrimaryForTab());
}

init();
