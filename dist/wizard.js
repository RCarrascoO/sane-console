/**
 * sane-console - wizard.js
 * Fase D Bloque 4: asistente de primer arranque (4 pasos), modal para añadir
 * juegos y extras de Sistema (Sunshine, Tailscale, entorno detectado).
 * 100% navegable con mando mediante activeRoot()/moveSpatial() de app.js.
 */

const STEP_LABELS = ["Pantalla", "Conexión", "Listo", "Avanzado"];
const OLED_STORAGE_KEY = "sane-oled-mode";
const PROFILE_NAMES = { pc: "Monitor", tv: "TV", mobile: "Portátil" };
const PREVIEW_WIZARD_SEEN_KEY = "sane-preview-wizard-seen";

const PREVIEW_CONFIG = {
  default_mode: "gaming",
  default_profile: "pc",
  monitors: { primary: "", secondary: "", disable_secondary_on_tv_mobile: false },
  music: { backend: "auto", preferred_player: "" },
  paths: {
    niri_active_mode: "~/.config/niri/active-mode.kdl",
    steam_libraries: ["~/.local/share/Steam"],
    dolphin_ini: "~/.config/dolphin-emu/Dolphin.ini",
    epic_appimage: "~/Applications/EpicGamesLauncher-x86_64.AppImage",
    epic_games_dir: "~/Games",
    pepomote_bin: "~/.local/bin/PepoMote",
    spotifast_bin: "spotifast",
    sanerec_bin: "sane-rec",
    vesktop_bin: "vesktop",
    web_browser_bin: "firefox",
    vacuumtube_cmd: [],
    netflix_cmd: [],
    crunchyroll_cmd: [],
  },
  gamescope: {
    default_width: 1920,
    default_height: 1080,
    refresh_hz: 60,
    extra_args: ["-f", "--force-grab-cursor"],
  },
  custom_games: [
    {
      id: "custom:sonic",
      title: "Sonic Dream Team",
      exec: "sonic-dream-team",
      args: [],
      cover: null,
      use_gamescope: false,
    },
  ],
  app_overrides: {},
  wizard_completed: false,
};

const PREVIEW_OUTPUTS = [
  { name: "DP-1", width: 2560, height: 1440, x: 0, y: 0, transform: "Normal", enabled: true },
  { name: "HDMI-A-1", width: 1920, height: 1080, x: 2560, y: 0, transform: "Normal", enabled: true },
];

const PREVIEW_INTEGRATIONS = [
  { id: "steam", name: "Steam", category: "Juegos", installed: true, detail: "Detectado en PATH", hint: "Librería y descargas de juegos de Steam." },
  { id: "dolphin", name: "Dolphin", category: "Emulación", installed: true, detail: "Detectado en PATH", hint: "Emulador de GameCube y Wii." },
  { id: "sanerec", name: "sane-rec", category: "Captura", installed: true, detail: "Detectado en PATH", hint: "Búfer de clips y grabación de partidas." },
  { id: "sunshine", name: "Sunshine", category: "Remoto", installed: true, detail: "Detectado en PATH", hint: "Servidor de streaming de juegos." },
  { id: "tailscale", name: "Tailscale", category: "Remoto", installed: true, detail: "Detectado en PATH", hint: "VPN mesh para acceso remoto." },
  { id: "vesktop", name: "Vesktop", category: "Voz", installed: true, detail: "Detectado en PATH", hint: "Cliente de voz con puente local." },
  { id: "gamescope", name: "Gamescope", category: "Juegos", installed: false, detail: "No detectado", hint: "Compositor de sesión de juego." },
];

const PREVIEW_CANDIDATES = [
  { id: "desktop:juego-demo.desktop", title: "Juego Demo", exec: "/usr/bin/juego-demo", source: "desktop", cover: null },
  { id: "desktop:retro-arcade.desktop", title: "Retro Arcade", exec: "/usr/bin/retro-arcade", source: "desktop", cover: null },
];

const PREVIEW_SUNSHINE = {
  installed: true,
  running: true,
  via_systemd: true,
  unit_name: "sunshine.service",
};

const PREVIEW_TAILSCALE = {
  installed: true,
  running: true,
  online: true,
  ipv4: "100.64.0.10",
  hostname: "consola",
  dns_name: "consola.tailnet.ts.net",
  backend_state: "Running",
};

function byId(id) {
  return document.getElementById(id);
}

function cloneJson(value) {
  try {
    return JSON.parse(JSON.stringify(value));
  } catch {
    return value;
  }
}

function errorText(err) {
  if (err && typeof err === "object" && "message" in err) return String(err.message || "Error");
  return String(err || "Error");
}

function slugify(value) {
  const slug = String(value || "")
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return slug || "juego";
}

function parseLibraries(raw) {
  const seen = new Set();
  const out = [];
  String(raw || "")
    .split(/[,;\n]+/)
    .map((part) => part.trim())
    .filter(Boolean)
    .forEach((part) => {
      if (seen.has(part)) return;
      seen.add(part);
      out.push(part);
    });
  return out;
}

function parseArgs(raw) {
  const text = String(raw || "");
  const out = [];
  let cur = "";
  let quote = "";
  let hasToken = false;
  for (let i = 0; i < text.length; i += 1) {
    const ch = text[i];
    if (quote) {
      if (ch === quote) quote = "";
      else cur += ch;
      continue;
    }
    if (ch === '"' || ch === "'") {
      quote = ch;
      hasToken = true;
    } else if (/\s/.test(ch)) {
      if (hasToken) {
        out.push(cur);
        cur = "";
        hasToken = false;
      }
    } else {
      cur += ch;
      hasToken = true;
    }
  }
  if (hasToken) out.push(cur);
  return out.filter((part) => part.length > 0);
}

function normalizeReport(raw) {
  if (!raw || typeof raw !== "object") return null;
  const reports = (value) => (Array.isArray(value) ? value : []);
  return {
    backend: raw.backend && typeof raw.backend === "object"
      ? {
          kind: String(raw.backend.kind || ""),
          label: String(raw.backend.label || "Entorno desconocido"),
          supports_modes: Boolean(raw.backend.supports_modes),
          supports_window_tracking: Boolean(raw.backend.supports_window_tracking),
          supports_output_toggle: Boolean(raw.backend.supports_output_toggle),
        }
      : { kind: "", label: "Entorno desconocido", supports_modes: false, supports_window_tracking: false, supports_output_toggle: false },
    outputs: reports(raw.outputs),
    browsers: reports(raw.browsers).map((item) => String(item)),
    music_players: reports(raw.music_players).map((item) => String(item)),
    integrations: reports(raw.integrations),
    needs_wizard: Boolean(raw.needs_wizard),
    config_path: String(raw.config_path || ""),
    config: raw.config && typeof raw.config === "object" ? raw.config : cloneJson(PREVIEW_CONFIG),
  };
}

function normalizeSunshine(raw) {
  if (!raw || typeof raw !== "object") return null;
  return {
    installed: Boolean(raw.installed),
    running: Boolean(raw.running),
    via_systemd: Boolean(raw.via_systemd),
    unit_name: String(raw.unit_name || ""),
  };
}

function normalizeTailscale(raw) {
  if (!raw || typeof raw !== "object") return null;
  return {
    installed: Boolean(raw.installed),
    running: Boolean(raw.running),
    online: Boolean(raw.online),
    ipv4: String(raw.ipv4 || ""),
    hostname: String(raw.hostname || ""),
    dns_name: String(raw.dns_name || ""),
    backend_state: String(raw.backend_state || ""),
  };
}

export function initWizard(opts = {}) {
  const {
    invoke,
    isPreview = false,
    showToast,
    openOsk,
    onConfigUpdated,
    onGamesUpdated,
    setFocusTo,
    focusFallback,
  } = opts;

  const notify = typeof showToast === "function" ? showToast : () => {};
  const focus = typeof setFocusTo === "function" ? setFocusTo : (el) => { try { el?.focus?.(); } catch {} };
  const restoreSafeFocus = typeof focusFallback === "function" ? focusFallback : null;
  const openKeyboard = typeof openOsk === "function" ? openOsk : () => {};
  const rawInvoke = typeof invoke === "function" ? invoke : null;

  let envReport = null;
  let previewConfig = cloneJson(PREVIEW_CONFIG);
  const previewSunshine = { ...PREVIEW_SUNSHINE };
  const previewTailscale = { ...PREVIEW_TAILSCALE };

  let sunshineStatus = null;
  let tailscaleStatus = null;
  let sunshineConfirm = false;
  let sunshineConfirmTimer = null;
  let sunshineBusy = false;
  let tailscaleBusy = false;

  let wizardOpen = false;
  let addGameOpen = false;
  let wizardStep = 0;
  let advancedUnlocked = false;
  let userPickedProfile = false;
  let laptopDetected = false;
  let wizardSaving = false;
  let addGameBusy = false;
  let draft = emptyDraft();
  let wizardReturnFocus = null;
  let addGameReturnFocus = null;
  let lastOskInput = null;

  function emptyDraft() {
    return {
      defaultProfile: "pc",
      primary: "",
      secondary: "",
      disableSecondary: false,
      musicBackend: "auto",
      preferredPlayer: "",
      browser: "",
      steamLibraries: [],
    };
  }

  function readOledMode() {
    try { return localStorage.getItem(OLED_STORAGE_KEY) === "1"; } catch { return false; }
  }

  function applyOledMode(enabled) {
    const on = Boolean(enabled);
    try { localStorage.setItem(OLED_STORAGE_KEY, on ? "1" : "0"); } catch {}
    document.documentElement.dataset.oled = on ? "true" : "false";
    const check = byId("wizard-oled-mode");
    if (check) check.checked = on;
    const sysBtn = byId("btn-sys-oled");
    if (sysBtn) {
      sysBtn.textContent = on ? "Modo OLED (negro puro): ON" : "Modo OLED (negro puro): OFF";
      sysBtn.setAttribute("aria-pressed", String(on));
      sysBtn.classList.toggle("active", on);
    }
  }

  function syncProfileCards() {
    const cur = ["pc", "tv", "mobile"].includes(draft.defaultProfile) ? draft.defaultProfile : "pc";
    document.querySelectorAll("[data-wizard-profile]").forEach((btn) => {
      const on = btn.dataset.wizardProfile === cur;
      btn.classList.toggle("active", on);
      btn.setAttribute("aria-checked", String(on));
    });
  }

  async function refreshWizardIndicators() {
    let ind = typeof window !== "undefined" && window.saneIndicators ? window.saneIndicators : null;
    if (!ind && !isPreview) {
      ind = await callInvoke("system_indicators", {}, true);
    }
    laptopDetected = Boolean(ind?.battery_available);
    const hint = byId("wizard-laptop-hint");
    if (hint) {
      hint.textContent = "Detectamos un portátil — recomendamos el modo OLED para ahorrar batería y cuidar la pantalla.";
      hint.classList.toggle("hidden", !laptopDetected);
    }
    if (laptopDetected && !envReport?.config?.wizard_completed && !userPickedProfile && draft.defaultProfile === "pc") {
      draft.defaultProfile = "mobile";
      syncProfileCards();
    }
  }

  async function refreshWizardConnectionStatus() {
    const netEl = byId("wizard-net-status");
    const ctrlEl = byId("wizard-ctrl-status");
    if (isPreview) {
      if (netEl) netEl.textContent = "Ethernet · Casa Sane 5G";
      if (ctrlEl) ctrlEl.textContent = "3 mandos detectados";
      return;
    }
    const [wifi, st] = await Promise.all([
      callInvoke("wifi_get_state", {}, true),
      callInvoke("get_state", {}, true),
    ]);
    if (netEl) {
      if (wifi?.ethernet_connected) netEl.textContent = "Conectado por Ethernet";
      else if (wifi?.active_ssid) netEl.textContent = `Wi-Fi · ${wifi.active_ssid}`;
      else if (wifi?.wifi_available) netEl.textContent = wifi.wifi_enabled ? "Wi-Fi encendido · sin red" : "Wi-Fi apagado";
      else netEl.textContent = "Sin conexión de red detectada";
    }
    if (ctrlEl) {
      const list = Array.isArray(st?.controllers) ? st.controllers : [];
      ctrlEl.textContent = list.length === 0
        ? "Ninguno conectado aún"
        : list.length === 1
          ? `1 mando · ${list[0].name || "Mando"}`
          : `${list.length} mandos detectados`;
    }
  }

  function buildPreviewReport() {
    return normalizeReport({
      backend: {
        kind: "niri",
        label: "Niri (Wayland)",
        supports_modes: true,
        supports_window_tracking: true,
        supports_output_toggle: true,
      },
      outputs: PREVIEW_OUTPUTS,
      browsers: ["firefox", "chromium"],
      music_players: ["vlc", "audacious"],
      integrations: PREVIEW_INTEGRATIONS,
      needs_wizard: !previewConfig.wizard_completed,
      config_path: "~/.config/sane-console/config.toml",
      config: cloneJson(previewConfig),
    });
  }

  async function callInvoke(command, args = {}, silent = false) {
    if (!rawInvoke) {
      if (!silent) notify("Acción no disponible en este entorno", 2800);
      return null;
    }
    try {
      return await rawInvoke(command, args);
    } catch (err) {
      if (!silent) notify(`Error: ${errorText(err)}`, 3600);
      return null;
    }
  }

  function isWizardOpen() {
    return wizardOpen && !byId("wizard-modal")?.classList.contains("hidden");
  }

  function isAddGameOpen() {
    return addGameOpen && !byId("add-game-modal")?.classList.contains("hidden");
  }

  function markPreviewSeen() {
    if (!isPreview) return;
    try { localStorage.setItem(PREVIEW_WIZARD_SEEN_KEY, "1"); } catch {}
  }

  function previewSeen() {
    if (!isPreview) return false;
    try { return localStorage.getItem(PREVIEW_WIZARD_SEEN_KEY) === "1"; } catch { return false; }
  }

  // ── Entorno ───────────────────────────────────────────────────────────────
  async function loadEnvironment(silent = true) {
    if (isPreview) {
      envReport = buildPreviewReport();
      renderEnvironment();
      document.dispatchEvent(new CustomEvent("sane-env-report", { detail: envReport }));
      return envReport;
    }
    const raw = await callInvoke("detect_environment", {}, silent);
    const next = normalizeReport(raw);
    if (next) {
      envReport = next;
      renderEnvironment();
      document.dispatchEvent(new CustomEvent("sane-env-report", { detail: envReport }));
    }
    return envReport;
  }

  function renderIntegrationChips(container, integrations) {
    if (!container) return;
    container.innerHTML = "";
    const list = Array.isArray(integrations) ? integrations : [];
    if (!list.length) {
      const empty = document.createElement("span");
      empty.className = "conn-empty";
      empty.textContent = "Sin integraciones detectadas.";
      container.appendChild(empty);
      return;
    }
    list.forEach((item) => {
      const chip = document.createElement("span");
      chip.className = `extra-chip${item.installed ? " installed" : ""}`;
      chip.title = item.hint || "";
      const name = document.createElement("strong");
      name.textContent = item.name || item.id || "Integración";
      const detail = document.createElement("small");
      detail.textContent = item.installed ? (item.detail || "Detectado") : "No detectado";
      chip.append(name, detail);
      container.appendChild(chip);
    });
  }

  function renderEnvSummary() {
    const env = envReport;
    const backendEl = byId("wizard-env-backend");
    if (backendEl) {
      backendEl.textContent = env?.backend ? `${env.backend.label}` : "Sin datos de entorno";
    }
    const outputsEl = byId("wizard-env-outputs");
    if (outputsEl) {
      const outputs = Array.isArray(env?.outputs) ? env.outputs : [];
      outputsEl.textContent = outputs.length
        ? outputs.map((o) => `${o.name}${o.width && o.height ? ` (${o.width}×${o.height})` : ""}`).join(", ")
        : "Sin salidas detectadas";
    }
    const browsersEl = byId("wizard-env-browsers");
    if (browsersEl) {
      const browsers = Array.isArray(env?.browsers) ? env.browsers : [];
      browsersEl.textContent = browsers.length ? browsers.join(", ") : "No detectados";
    }
    const playersEl = byId("wizard-env-players");
    if (playersEl) {
      const players = Array.isArray(env?.music_players) ? env.music_players : [];
      playersEl.textContent = players.length ? players.join(", ") : "No detectados";
    }
    renderIntegrationChips(byId("wizard-env-integrations"), env?.integrations || []);
    renderIntegrationChips(byId("extras-integrations"), env?.integrations || []);
  }

  function renderEnvironment() {
    renderEnvSummary();
    if (wizardOpen && !wizardSaving) {
      const stepAtOpen = wizardStep;
      buildWizardOptions();
      applyDraftToDom();
      setWizardStep(stepAtOpen, false);
    }
  }

  // ── Extras de Sistema: Sunshine + Tailscale ───────────────────────────────
  function updateSunshineButton() {
    const btn = byId("btn-sunshine-toggle");
    const refresh = byId("btn-sunshine-refresh");
    if (refresh) refresh.disabled = sunshineBusy;
    if (!btn) return;
    const st = sunshineStatus;
    btn.classList.toggle("danger", Boolean(st?.running && sunshineConfirm));
    btn.disabled = sunshineBusy || !st || !st.installed;
    if (sunshineBusy) btn.textContent = "…";
    else if (!st) btn.textContent = "…";
    else if (!st.installed) btn.textContent = "No instalado";
    else if (st.running && sunshineConfirm) btn.textContent = "¿Detener?";
    else if (st.running) btn.textContent = "Detener";
    else btn.textContent = "Iniciar";
  }

  function renderExtras() {
    const sunStatus = byId("sunshine-status");
    const sunDetail = byId("sunshine-detail");
    const sun = sunshineStatus;
    if (sunStatus) {
      if (!sun) sunStatus.textContent = "Leyendo…";
      else if (!sun.installed) sunStatus.textContent = "No instalado";
      else if (sun.running) sunStatus.textContent = sun.via_systemd ? `Activo · ${sun.unit_name || "systemd"}` : "Activo";
      else sunStatus.textContent = "Detenido";
    }
    if (sunDetail) {
      if (!sun) sunDetail.textContent = "Comprobando estado de Sunshine…";
      else if (!sun.installed) sunDetail.textContent = "Instala Sunshine para transmitir juegos a otros dispositivos.";
      else if (sun.running) sunDetail.textContent = "Transmisión remota disponible.";
      else sunDetail.textContent = "Pulsa Iniciar para habilitar la transmisión remota.";
    }
    updateSunshineButton();

    const tsStatus = byId("tailscale-status");
    const tsDetail = byId("tailscale-detail");
    const tsCopy = byId("btn-tailscale-copy");
    const tsRefresh = byId("btn-tailscale-refresh");
    const ts = tailscaleStatus;
    if (tsStatus) {
      if (!ts) tsStatus.textContent = "Leyendo…";
      else if (!ts.installed) tsStatus.textContent = "No instalado";
      else if (ts.running && ts.online) tsStatus.textContent = `Conectado${ts.hostname ? ` · ${ts.hostname}` : ""}`;
      else if (ts.running) tsStatus.textContent = "Iniciado · sin conexión";
      else tsStatus.textContent = `Detenido${ts.backend_state ? ` (${ts.backend_state})` : ""}`;
    }
    if (tsDetail) {
      if (!ts) tsDetail.textContent = "Comprobando estado de Tailscale…";
      else if (!ts.installed) tsDetail.textContent = "Instala Tailscale para acceder a la consola desde tu red privada.";
      else if (ts.ipv4) tsDetail.textContent = `${ts.ipv4}${ts.dns_name ? ` · ${ts.dns_name}` : ""}`;
      else tsDetail.textContent = ts.backend_state ? `Estado: ${ts.backend_state}` : "Sin dirección asignada.";
    }
    if (tsCopy) tsCopy.disabled = tailscaleBusy || !ts || !ts.installed || !ts.ipv4;
    if (tsRefresh) tsRefresh.disabled = tailscaleBusy;
  }

  async function refreshSunshine(showErrors = false) {
    if (sunshineBusy) return;
    if (isPreview) {
      sunshineStatus = { ...previewSunshine };
      renderExtras();
      return;
    }
    const res = normalizeSunshine(await callInvoke("sunshine_status", {}, !showErrors));
    if (res) {
      sunshineStatus = res;
      sunshineConfirm = false;
      clearTimeout(sunshineConfirmTimer);
      renderExtras();
    } else if (showErrors) {
      notify("No se pudo consultar Sunshine", 2600);
    }
  }

  async function refreshTailscale(showErrors = false) {
    if (tailscaleBusy) return;
    tailscaleBusy = true;
    renderExtras();
    try {
      if (isPreview) {
        tailscaleStatus = { ...previewTailscale };
        return;
      }
      const res = normalizeTailscale(await callInvoke("tailscale_status", {}, !showErrors));
      if (res) tailscaleStatus = res;
      else if (showErrors) notify("No se pudo consultar Tailscale", 2600);
    } finally {
      tailscaleBusy = false;
      renderExtras();
    }
  }

  async function refreshExtras() {
    if (isPreview) {
      renderExtras();
      return;
    }
    await Promise.all([refreshSunshine(false), refreshTailscale(false)]);
  }

  async function toggleSunshine(enable) {
    if (sunshineBusy) return;
    sunshineBusy = true;
    renderExtras();
    try {
      if (isPreview) {
        previewSunshine.running = Boolean(enable);
        sunshineStatus = { ...previewSunshine };
        notify(enable ? "Sunshine iniciado" : "Sunshine detenido", 2000);
        return;
      }
      const res = normalizeSunshine(await callInvoke("sunshine_toggle", { enable }, false));
      if (res) {
        sunshineStatus = res;
        notify(res.running ? "Sunshine iniciado" : "Sunshine detenido", 2000);
      }
    } finally {
      sunshineBusy = false;
      sunshineConfirm = false;
      clearTimeout(sunshineConfirmTimer);
      renderExtras();
    }
  }

  function handleSunshineToggle() {
    const st = sunshineStatus;
    if (sunshineBusy || !st || !st.installed) return;
    if (!st.running) {
      toggleSunshine(true);
      return;
    }
    if (!sunshineConfirm) {
      sunshineConfirm = true;
      clearTimeout(sunshineConfirmTimer);
      sunshineConfirmTimer = setTimeout(() => {
        sunshineConfirm = false;
        updateSunshineButton();
      }, 3500);
      updateSunshineButton();
      return;
    }
    sunshineConfirm = false;
    clearTimeout(sunshineConfirmTimer);
    toggleSunshine(false);
  }

  async function copyTailscaleIp() {
    const ip = tailscaleStatus?.ipv4 || "";
    if (!ip) return;
    if (isPreview) {
      notify(`IP ${ip} copiada (preview)`, 2200);
      return;
    }
    try {
      if (!rawInvoke) throw new Error("Portapapeles no disponible");
      await rawInvoke("copy_text", { text: ip });
      notify("IP de Tailscale copiada", 2200);
    } catch (err) {
      notify(`Error: ${errorText(err)}`, 3200);
    }
  }

  // ── Asistente de 4 pasos ──────────────────────────────────────────────────
  function draftFromConfig() {
    const cfg = envReport?.config || previewConfig || {};
    const monitors = cfg.monitors || {};
    const music = cfg.music || {};
    const paths = cfg.paths || {};
    const browser = String(paths.web_browser_bin || "");
    const rawProfile = String(cfg.default_profile || "pc");
    return {
      defaultProfile: ["pc", "tv", "mobile"].includes(rawProfile) ? rawProfile : "pc",
      primary: String(monitors.primary || ""),
      secondary: String(monitors.secondary || ""),
      disableSecondary: Boolean(monitors.disable_secondary_on_tv_mobile),
      musicBackend: ["auto", "spotifast", "mpris"].includes(music.backend) ? music.backend : "auto",
      preferredPlayer: String(music.preferred_player || ""),
      browser,
      steamLibraries: Array.isArray(paths.steam_libraries)
        ? paths.steam_libraries.map((item) => String(item))
        : [],
    };
  }

  function choiceOptions(kind) {
    const env = envReport || {};
    const outputs = Array.isArray(env.outputs) ? env.outputs : [];
    if (kind === "primary") {
      const options = [{ value: "", label: "Automático" }];
      outputs.forEach((o) => {
        if (!o?.name) return;
        options.push({
          value: String(o.name),
          label: `${o.name}${o.width && o.height ? ` · ${o.width}×${o.height}` : ""}`,
        });
      });
      if (draft.primary && !options.some((o) => o.value === draft.primary)) {
        options.push({ value: draft.primary, label: draft.primary });
      }
      return options;
    }
    if (kind === "secondary") {
      const options = [{ value: "", label: "Ninguno / Automático" }];
      outputs.forEach((o) => {
        if (!o?.name) return;
        options.push({
          value: String(o.name),
          label: `${o.name}${o.width && o.height ? ` · ${o.width}×${o.height}` : ""}`,
        });
      });
      if (draft.secondary && !options.some((o) => o.value === draft.secondary)) {
        options.push({ value: draft.secondary, label: draft.secondary });
      }
      return options;
    }
    if (kind === "music") {
      return [
        { value: "auto", label: "Automático" },
        { value: "spotifast", label: "Spotifast" },
        { value: "mpris", label: "MPRIS" },
      ];
    }
    if (kind === "player") {
      const options = [{ value: "", label: "Cualquiera" }];
      (env.music_players || []).forEach((name) => {
        if (name) options.push({ value: String(name), label: String(name) });
      });
      if (draft.preferredPlayer && !options.some((o) => o.value === draft.preferredPlayer)) {
        options.push({ value: draft.preferredPlayer, label: draft.preferredPlayer });
      }
      return options;
    }
    if (kind === "browser") {
      const options = [{ value: "", label: "Automático" }];
      (env.browsers || []).forEach((name) => {
        if (name) options.push({ value: String(name), label: String(name) });
      });
      if (draft.browser && !options.some((o) => o.value === draft.browser)) {
        options.push({ value: draft.browser, label: draft.browser });
      }
      return options;
    }
    return [];
  }

  function setChoiceValue(containerId, value) {
    const container = byId(containerId);
    if (!container) return;
    container.querySelectorAll(".wizard-choice").forEach((btn) => {
      const on = btn.dataset.value === (value || "");
      btn.classList.toggle("active", on);
      btn.setAttribute("aria-checked", String(on));
    });
  }

  function renderChoiceGroup(containerId, options, value, onSelect) {
    const container = byId(containerId);
    if (!container) return;
    container.innerHTML = "";
    options.forEach((option) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = `wizard-choice${option.value === (value || "") ? " active" : ""}`;
      btn.dataset.value = option.value;
      btn.setAttribute("role", "radio");
      btn.setAttribute("aria-checked", String(option.value === (value || "")));
      btn.textContent = option.label;
      btn.addEventListener("click", () => {
        onSelect(option.value);
        setChoiceValue(containerId, option.value);
        if (wizardStep === 3) renderWizardSummary();
      });
      container.appendChild(btn);
    });
  }

  function buildWizardOptions() {
    renderChoiceGroup("wizard-primary-options", choiceOptions("primary"), draft.primary, (value) => {
      draft.primary = value;
    });
    renderChoiceGroup("wizard-secondary-options", choiceOptions("secondary"), draft.secondary, (value) => {
      draft.secondary = value;
    });
    renderChoiceGroup("wizard-music-options", choiceOptions("music"), draft.musicBackend, (value) => {
      draft.musicBackend = value;
    });
    renderChoiceGroup("wizard-player-options", choiceOptions("player"), draft.preferredPlayer, (value) => {
      draft.preferredPlayer = value;
      const input = byId("wizard-preferred-player");
      if (input) input.value = value;
    });
    renderChoiceGroup("wizard-browser-options", choiceOptions("browser"), draft.browser, (value) => {
      draft.browser = value;
      const input = byId("wizard-browser");
      if (input) input.value = value;
    });
  }

  function applyDraftToDom() {
    const dis = byId("wizard-disable-secondary");
    if (dis) dis.checked = Boolean(draft.disableSecondary);
    const player = byId("wizard-preferred-player");
    if (player) player.value = draft.preferredPlayer;
    const browser = byId("wizard-browser");
    if (browser) browser.value = draft.browser;
    const libs = byId("wizard-steam-libraries");
    if (libs) libs.value = (draft.steamLibraries || []).join(", ");
    setChoiceValue("wizard-primary-options", draft.primary);
    setChoiceValue("wizard-secondary-options", draft.secondary);
    setChoiceValue("wizard-music-options", draft.musicBackend);
    setChoiceValue("wizard-player-options", draft.preferredPlayer);
    setChoiceValue("wizard-browser-options", draft.browser);
    syncProfileCards();
    const oled = byId("wizard-oled-mode");
    if (oled) oled.checked = readOledMode();
  }

  function syncDraftFromDom() {
    const dis = byId("wizard-disable-secondary");
    if (dis) draft.disableSecondary = Boolean(dis.checked);
    const player = byId("wizard-preferred-player");
    if (player) draft.preferredPlayer = String(player.value || "").trim();
    const browser = byId("wizard-browser");
    if (browser) draft.browser = String(browser.value || "").trim();
    const libs = byId("wizard-steam-libraries");
    if (libs) draft.steamLibraries = parseLibraries(libs.value || "");
  }

  function showWizardError(message) {
    const el = byId("wizard-error");
    if (!el) return;
    if (message) {
      el.textContent = message;
      el.classList.remove("hidden");
    } else {
      el.textContent = "";
      el.classList.add("hidden");
    }
  }

  function updateWizardButtons() {
    const back = byId("btn-wizard-back");
    const next = byId("btn-wizard-next");
    const skip = byId("btn-wizard-skip");
    const closeX = byId("wizard-close-x");
    if (back) back.disabled = wizardSaving || wizardStep === 0;
    if (next) {
      next.disabled = wizardSaving;
      next.textContent = wizardSaving ? "Guardando…" : wizardStep >= 2 ? "Finalizar" : "Siguiente";
    }
    if (skip) skip.disabled = wizardSaving;
    if (closeX) closeX.disabled = wizardSaving;
  }

  function renderWizardSummary() {
    const box = byId("wizard-summary");
    if (!box) return;
    const rows = [
      ["Interfaz", PROFILE_NAMES[draft.defaultProfile] || "Monitor"],
      ["Entorno", envReport?.backend?.label || "Sin datos"],
      ["Monitor principal", draft.primary || "Automático"],
      ["Monitor secundario", draft.secondary || "Ninguno / Automático"],
      ["Desactivar secundario en TV/Móvil", draft.disableSecondary ? "Sí" : "No"],
      ["Música", draft.musicBackend === "auto" ? "Automático" : draft.musicBackend === "mpris" ? "MPRIS" : "Spotifast"],
      ["Reproductor preferido", draft.preferredPlayer || "Cualquiera"],
      ["Navegador", draft.browser || "Automático"],
      ["Bibliotecas de Steam", draft.steamLibraries.length ? draft.steamLibraries.join(", ") : "Ninguna"],
    ];
    box.innerHTML = "";
    rows.forEach(([label, value]) => {
      const row = document.createElement("div");
      row.className = "wizard-summary-row";
      const key = document.createElement("span");
      key.textContent = label;
      const val = document.createElement("strong");
      val.textContent = value;
      row.append(key, val);
      box.appendChild(row);
    });
  }

  function focusWizardStep() {
    const stepEl = byId(`wizard-step-${wizardStep + 1}`);
    const target =
      stepEl?.querySelector("button:not(:disabled):not(.hidden), input:not(:disabled):not(.hidden)") ||
      byId("btn-wizard-next");
    if (target && typeof target.focus === "function") {
      requestAnimationFrame(() => focus(target));
    }
  }

  function setWizardStep(next, focusStep = true) {
    if (wizardOpen) syncDraftFromDom();
    wizardStep = Math.max(0, Math.min(3, Number(next) || 0));
    if (wizardStep === 3) advancedUnlocked = true;
    for (let i = 0; i < 4; i += 1) {
      const stepEl = byId(`wizard-step-${i + 1}`);
      if (stepEl) stepEl.classList.toggle("hidden", i !== wizardStep);
      document.querySelectorAll(`[data-wizard-dot="${i}"]`).forEach((dot) => {
        if (i === 3) dot.classList.toggle("hidden", !advancedUnlocked && wizardStep !== 3);
        dot.classList.toggle("active", i === wizardStep);
        dot.classList.toggle("done", i < wizardStep);
      });
    }
    const sub = byId("wizard-sub");
    if (sub) {
      const total = advancedUnlocked || wizardStep === 3 ? 4 : 3;
      sub.textContent = `Paso ${wizardStep + 1} de ${total} · ${STEP_LABELS[wizardStep]}`;
    }
    updateWizardButtons();
    showWizardError("");
    if (wizardStep === 1) refreshWizardConnectionStatus();
    if (wizardStep === 3) renderWizardSummary();
    const body = byId("wizard-body");
    if (body) body.scrollTop = 0;
    if (focusStep) focusWizardStep();
  }

  function stepBy(delta) {
    if (wizardSaving || !wizardOpen) return;
    const maxStep = advancedUnlocked ? 3 : 2;
    const next = Math.max(0, Math.min(maxStep, wizardStep + (delta > 0 ? 1 : -1)));
    if (next !== wizardStep) setWizardStep(next, true);
  }

  function collectPatch() {
    syncDraftFromDom();
    return {
      default_profile: ["pc", "tv", "mobile"].includes(draft.defaultProfile) ? draft.defaultProfile : "pc",
      primary_monitor: draft.primary || "",
      secondary_monitor: draft.secondary || "",
      disable_secondary_on_tv_mobile: Boolean(draft.disableSecondary),
      music_backend: ["auto", "spotifast", "mpris"].includes(draft.musicBackend) ? draft.musicBackend : "auto",
      preferred_player: draft.preferredPlayer || "",
      web_browser_bin: draft.browser || "",
      steam_libraries: Array.isArray(draft.steamLibraries) ? draft.steamLibraries : [],
      wizard_completed: true,
    };
  }

  function applyPreviewPatch(patch) {
    if (!previewConfig.monitors) previewConfig.monitors = {};
    if (!previewConfig.music) previewConfig.music = {};
    if (!previewConfig.paths) previewConfig.paths = {};
    previewConfig.default_profile = patch.default_profile || "pc";
    previewConfig.monitors.primary = patch.primary_monitor || "";
    previewConfig.monitors.secondary = patch.secondary_monitor || "";
    previewConfig.monitors.disable_secondary_on_tv_mobile = Boolean(patch.disable_secondary_on_tv_mobile);
    previewConfig.music.backend = patch.music_backend || "auto";
    previewConfig.music.preferred_player = patch.preferred_player || "";
    previewConfig.paths.web_browser_bin = patch.web_browser_bin || "";
    previewConfig.paths.steam_libraries = Array.isArray(patch.steam_libraries) ? patch.steam_libraries.slice() : [];
    previewConfig.wizard_completed = patch.wizard_completed !== false;
  }

  function pickSafeFallback() {
    if (restoreSafeFocus) {
      restoreSafeFocus();
      return;
    }
    const safe = Array.from(document.querySelectorAll(".view.active button, .view.active input")).find(
      (el) =>
        !el.disabled &&
        el.offsetParent !== null &&
        !el.closest("#widget-voice, #hw-vk-mute, #hw-vk-deaf, #hw-vk-main") &&
        !el.hasAttribute("data-power")
    );
    if (safe) focus(safe);
  }

  function focusWizardFallback() {
    const prev = wizardReturnFocus;
    wizardReturnFocus = null;
    requestAnimationFrame(() => {
      if (
        prev &&
        prev.isConnected &&
        prev.offsetParent !== null &&
        !prev.disabled &&
        !prev.closest(".topbar, #widget-voice, #ambient-voice, #hw-vk-mute, #hw-vk-deaf, #hw-vk-main") &&
        !prev.hasAttribute("data-power")
      ) {
        focus(prev);
        return;
      }
      const fallback = byId("btn-open-wizard");
      if (fallback && fallback.offsetParent !== null) {
        focus(fallback);
        return;
      }
      pickSafeFallback();
    });
  }

  function openWizardModal() {
    const modal = byId("wizard-modal");
    if (!modal) return;
    if (isAddGameOpen()) closeAddGameModal(false);
    wizardReturnFocus = document.activeElement;
    wizardOpen = true;
    advancedUnlocked = false;
    userPickedProfile = false;
    draft = draftFromConfig();
    buildWizardOptions();
    applyDraftToDom();
    showWizardError("");
    modal.classList.remove("hidden");
    wizardStep = -1;
    setWizardStep(0, false);
    refreshWizardIndicators();
    focusWizardStep();
  }

  function closeWizardModal(restoreFocus = true) {
    if (!wizardOpen || wizardSaving) return;
    wizardOpen = false;
    byId("wizard-modal")?.classList.add("hidden");
    showWizardError("");
    if (isPreview) markPreviewSeen();
    if (restoreFocus) focusWizardFallback();
  }

  async function openAssistant() {
    await loadEnvironment(false);
    openWizardModal();
  }

  async function saveWizard() {
    if (wizardSaving) return;
    const patch = collectPatch();
    showWizardError("");
    wizardSaving = true;
    updateWizardButtons();
    try {
      let result = null;
      if (isPreview) {
        applyPreviewPatch(patch);
        result = buildPreviewReport();
      } else {
        if (!rawInvoke) throw new Error("Asistente no disponible en este entorno");
        result = await rawInvoke("save_wizard_config", { patch });
      }
      const next = normalizeReport(result);
      if (!next) throw new Error("No se pudo guardar la configuración");
      envReport = next;
      if (isPreview) markPreviewSeen();
      renderEnvironment();
      if (typeof onConfigUpdated === "function") {
        try { await onConfigUpdated(envReport.config); } catch {}
      }
      notify("Configuración guardada", 2400);
      wizardSaving = false;
      closeWizardModal(true);
    } catch (err) {
      const msg = errorText(err);
      showWizardError(msg);
      notify(`Error: ${msg}`, 3600);
    } finally {
      wizardSaving = false;
      updateWizardButtons();
    }
  }

  function handleWizardBack() {
    if (isWizardOpen()) {
      if (wizardSaving) return true;
      if (wizardStep === 3) setWizardStep(2);
      else if (wizardStep > 0) setWizardStep(wizardStep - 1);
      else closeWizardModal(true);
      return true;
    }
    if (isAddGameOpen()) {
      closeAddGameModal(true);
      return true;
    }
    return false;
  }

  // ── Modal Añadir juego ────────────────────────────────────────────────────
  function applySavedConfig(cfg) {
    const saved = cfg && typeof cfg === "object" ? cfg : null;
    if (!saved) return;
    if (envReport) envReport = { ...envReport, config: saved };
    else envReport = buildPreviewReport();
    renderEnvironment();
    if (typeof onConfigUpdated === "function") {
      try { onConfigUpdated(saved); } catch {}
    }
    if (typeof onGamesUpdated === "function") {
      try { onGamesUpdated(saved); } catch {}
    }
  }

  function previewAddCustomGame(game) {
    const title = String(game.title || "").trim();
    const exec = String(game.exec || "").trim();
    const rawId = String(game.id || "").trim();
    const body = rawId.startsWith("custom:") ? rawId.slice("custom:".length) : rawId;
    const id = `custom:${slugify(body || title)}`;
    if (!Array.isArray(previewConfig.custom_games)) previewConfig.custom_games = [];
    if (previewConfig.custom_games.some((item) => item.id === id)) {
      throw new Error(`Ya existe un juego personalizado con el id ${id}`);
    }
    previewConfig.custom_games.push({
      id,
      title,
      exec,
      args: Array.isArray(game.args) ? game.args.slice() : [],
      cover: game.cover || null,
      use_gamescope: Boolean(game.use_gamescope),
    });
    return cloneJson(previewConfig);
  }

  function previewRemoveCustomGame(id) {
    if (!Array.isArray(previewConfig.custom_games)) previewConfig.custom_games = [];
    const idx = previewConfig.custom_games.findIndex((item) => item.id === id);
    if (idx < 0) throw new Error("Juego personalizado no encontrado");
    previewConfig.custom_games.splice(idx, 1);
    return cloneJson(previewConfig);
  }

  function showAddGameError(message) {
    const el = byId("add-game-error");
    if (!el) return;
    if (message) {
      el.textContent = message;
      el.classList.remove("hidden");
    } else {
      el.textContent = "";
      el.classList.add("hidden");
    }
  }

  function renderCandidates(items, loading = false) {
    const list = byId("add-game-candidates");
    if (!list) return;
    list.innerHTML = "";
    if (loading) {
      const box = document.createElement("div");
      box.className = "conn-empty";
      box.textContent = "Buscando apps instaladas…";
      list.appendChild(box);
      return;
    }
    const candidates = Array.isArray(items) ? items : [];
    if (!candidates.length) {
      const box = document.createElement("div");
      box.className = "conn-empty";
      box.textContent = "No se encontraron apps nuevas para añadir.";
      list.appendChild(box);
      return;
    }
    candidates.forEach((candidate) => {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "add-game-candidate";
      const main = document.createElement("span");
      main.className = "add-game-candidate-main";
      const title = document.createElement("strong");
      title.textContent = candidate.title || "App";
      const exec = document.createElement("small");
      exec.textContent = candidate.exec || "";
      main.append(title, exec);
      const badge = document.createElement("span");
      badge.className = "conn-badge available";
      badge.textContent = candidate.source === "desktop" ? "DESKTOP" : "APPIMAGE";
      btn.append(main, badge);
      btn.addEventListener("click", () => {
        submitCustomGame({
          id: "",
          title: candidate.title || "",
          exec: candidate.exec || "",
          args: [],
          cover: candidate.cover || null,
          use_gamescope: false,
        });
      });
      list.appendChild(btn);
    });
  }

  async function scanCandidates() {
    showAddGameError("");
    renderCandidates([], true);
    if (isPreview) {
      const cfg = envReport?.config || previewConfig;
      const customTitles = new Set((cfg.custom_games || []).map((g) => String(g.title || "").toLowerCase()));
      const customExecs = new Set((cfg.custom_games || []).map((g) => String(g.exec || "").toLowerCase()));
      const items = PREVIEW_CANDIDATES.filter(
        (c) => !customTitles.has(c.title.toLowerCase()) && !customExecs.has(String(c.exec).toLowerCase())
      );
      renderCandidates(items);
      return;
    }
    const items = await callInvoke("scan_addable_apps", {}, false);
    if (isAddGameOpen()) renderCandidates(Array.isArray(items) ? items : []);
  }

  function renderCustomGames() {
    const list = byId("add-game-custom-list");
    if (!list) return;
    list.innerHTML = "";
    const cfg = envReport?.config || previewConfig;
    const games = Array.isArray(cfg.custom_games) ? cfg.custom_games : [];
    if (!games.length) {
      const box = document.createElement("div");
      box.className = "conn-empty";
      box.textContent = "Sin juegos personalizados.";
      list.appendChild(box);
      return;
    }
    games.forEach((game) => {
      const row = document.createElement("div");
      row.className = "add-game-custom-row";
      const main = document.createElement("span");
      main.className = "add-game-candidate-main";
      const title = document.createElement("strong");
      title.textContent = game.title || game.id || "Juego";
      const exec = document.createElement("small");
      exec.textContent = `${game.id || ""} · ${game.exec || ""}`;
      main.append(title, exec);
      const remove = document.createElement("button");
      remove.type = "button";
      remove.className = "cta-danger conn-mini-btn";
      remove.textContent = "Quitar";
      remove.addEventListener("click", () => removeCustomGame(game.id));
      row.append(main, remove);
      list.appendChild(row);
    });
  }

  async function submitCustomGame(game) {
    if (addGameBusy) return;
    const title = String(game.title || "").trim();
    const exec = String(game.exec || "").trim();
    if (!title) {
      showAddGameError("El título no puede estar vacío");
      notify("Escribe un título para el juego", 2600);
      return;
    }
    if (!exec) {
      showAddGameError("El comando o ejecutable no puede estar vacío");
      notify("Escribe el comando o ejecutable", 2600);
      return;
    }
    addGameBusy = true;
    showAddGameError("");
    const payload = {
      id: String(game.id || ""),
      title,
      exec,
      args: Array.isArray(game.args) ? game.args : [],
      cover: game.cover || null,
      use_gamescope: Boolean(game.use_gamescope),
    };
    try {
      let saved = null;
      if (isPreview) {
        saved = previewAddCustomGame(payload);
        previewConfig = cloneJson(saved);
      } else {
        if (!rawInvoke) throw new Error("Acción no disponible en este entorno");
        saved = await rawInvoke("add_custom_game", { game: payload });
      }
      if (!saved) throw new Error("No se pudo añadir el juego");
      applySavedConfig(saved);
      notify(`Juego añadido: ${title}`, 2400);
      closeAddGameModal(true);
    } catch (err) {
      const msg = errorText(err);
      showAddGameError(msg);
      notify(`Error: ${msg}`, 3400);
    } finally {
      addGameBusy = false;
    }
  }

  function submitManualGame() {
    const title = byId("add-game-title")?.value || "";
    const exec = byId("add-game-exec")?.value || "";
    const args = parseArgs(byId("add-game-args")?.value || "");
    const coverRaw = String(byId("add-game-cover")?.value || "").trim();
    const useGamescope = Boolean(byId("add-game-gamescope")?.checked);
    submitCustomGame({
      id: "",
      title,
      exec,
      args,
      cover: coverRaw || null,
      use_gamescope: useGamescope,
    });
  }

  async function removeCustomGame(id) {
    if (!id || addGameBusy) return;
    addGameBusy = true;
    showAddGameError("");
    try {
      let saved = null;
      if (isPreview) {
        saved = previewRemoveCustomGame(id);
        previewConfig = cloneJson(saved);
      } else {
        if (!rawInvoke) throw new Error("Acción no disponible en este entorno");
        saved = await rawInvoke("remove_custom_game", { id });
      }
      if (!saved) throw new Error("No se pudo quitar el juego");
      applySavedConfig(saved);
      renderCustomGames();
      scanCandidates();
      notify("Juego eliminado", 2000);
    } catch (err) {
      const msg = errorText(err);
      showAddGameError(msg);
      notify(`Error: ${msg}`, 3200);
    } finally {
      addGameBusy = false;
    }
  }

  function focusAddGameFallback() {
    const prev = addGameReturnFocus;
    addGameReturnFocus = null;
    requestAnimationFrame(() => {
      if (
        prev &&
        prev.isConnected &&
        prev.offsetParent !== null &&
        !prev.disabled &&
        !prev.closest("#widget-voice, #hw-vk-mute, #hw-vk-deaf, #hw-vk-main") &&
        !prev.hasAttribute("data-power")
      ) {
        focus(prev);
        return;
      }
      const fallback = byId("btn-add-game");
      if (fallback && fallback.offsetParent !== null) {
        focus(fallback);
        return;
      }
      pickSafeFallback();
    });
  }

  function openAddGameModal() {
    const modal = byId("add-game-modal");
    if (!modal) return;
    if (isWizardOpen()) closeWizardModal(false);
    addGameReturnFocus = document.activeElement;
    addGameOpen = true;
    showAddGameError("");
    const title = byId("add-game-title");
    const exec = byId("add-game-exec");
    const args = byId("add-game-args");
    const cover = byId("add-game-cover");
    const gs = byId("add-game-gamescope");
    if (title) title.value = "";
    if (exec) exec.value = "";
    if (args) args.value = "";
    if (cover) cover.value = "";
    if (gs) gs.checked = false;
    renderCustomGames();
    modal.classList.remove("hidden");
    scanCandidates();
    requestAnimationFrame(() => {
      const target = byId("add-game-title") || byId("btn-add-game-rescan");
      if (target) focus(target);
    });
  }

  function closeAddGameModal(restoreFocus = true) {
    if (!addGameOpen) return;
    addGameOpen = false;
    byId("add-game-modal")?.classList.add("hidden");
    showAddGameError("");
    if (restoreFocus) focusAddGameFallback();
  }

  // ── OSK ───────────────────────────────────────────────────────────────────
  function openOskFor(input) {
    if (!input) return;
    lastOskInput = input;
    const label = input.type === "password" ? "Confirmar" : "Listo";
    openKeyboard(input, { submitLabel: label });
  }

  function onOskSubmit(text) {
    const target = lastOskInput;
    if (!target || !target.isConnected) return;
    if (typeof text === "string" && target.value !== text) target.value = text;
    target.dispatchEvent(new Event("input", { bubbles: true }));
    requestAnimationFrame(() => focus(target));
  }

  // ── Eventos ───────────────────────────────────────────────────────────────
  function bindEvents() {
    document.querySelectorAll('[data-action="close-wizard"]').forEach((el) => {
      el.addEventListener("click", () => closeWizardModal(true));
    });
    document.querySelectorAll('[data-action="close-add-game"]').forEach((el) => {
      el.addEventListener("click", () => closeAddGameModal(true));
    });
    byId("btn-wizard-back")?.addEventListener("click", () => {
      if (wizardSaving) return;
      if (wizardStep === 3) setWizardStep(2);
      else if (wizardStep > 0) setWizardStep(wizardStep - 1);
      else closeWizardModal(true);
    });
    byId("btn-wizard-skip")?.addEventListener("click", () => closeWizardModal(true));
    byId("btn-wizard-next")?.addEventListener("click", () => {
      if (wizardSaving) return;
      if (wizardStep < 2) setWizardStep(wizardStep + 1);
      else saveWizard();
    });
    document.querySelectorAll("[data-wizard-profile]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const val = btn.dataset.wizardProfile;
        if (!["pc", "tv", "mobile"].includes(val)) return;
        userPickedProfile = true;
        draft.defaultProfile = val;
        syncProfileCards();
      });
    });
    byId("wizard-oled-mode")?.addEventListener("change", (e) => {
      applyOledMode(Boolean(e.target?.checked));
    });
    byId("btn-wizard-wifi")?.addEventListener("click", () => {
      closeWizardModal(false);
      document.dispatchEvent(new CustomEvent("sane-wizard-open-conn", { detail: "wifi" }));
    });
    byId("btn-wizard-bt")?.addEventListener("click", () => {
      closeWizardModal(false);
      document.dispatchEvent(new CustomEvent("sane-wizard-open-conn", { detail: "bt" }));
    });
    byId("btn-wizard-advanced")?.addEventListener("click", () => {
      advancedUnlocked = true;
      setWizardStep(3);
    });
    byId("btn-open-wizard")?.addEventListener("click", () => openAssistant());
    byId("btn-add-game")?.addEventListener("click", () => openAddGameModal());
    byId("btn-add-game-rescan")?.addEventListener("click", () => scanCandidates());
    byId("btn-add-game-submit")?.addEventListener("click", () => submitManualGame());
    byId("btn-sunshine-toggle")?.addEventListener("click", () => handleSunshineToggle());
    byId("btn-sunshine-refresh")?.addEventListener("click", () => refreshSunshine(true));
    byId("btn-tailscale-refresh")?.addEventListener("click", () => refreshTailscale(true));
    byId("btn-tailscale-copy")?.addEventListener("click", () => copyTailscaleIp());

    document.querySelectorAll("[data-osk-for]").forEach((btn) => {
      btn.addEventListener("click", () => {
        const input = byId(btn.dataset.oskFor);
        if (input) openOskFor(input);
      });
    });

    byId("wizard-disable-secondary")?.addEventListener("change", (e) => {
      draft.disableSecondary = Boolean(e.target?.checked);
      if (wizardStep === 3) renderWizardSummary();
    });
    byId("wizard-preferred-player")?.addEventListener("input", (e) => {
      draft.preferredPlayer = String(e.target.value || "").trim();
      setChoiceValue("wizard-player-options", draft.preferredPlayer);
      if (wizardStep === 3) renderWizardSummary();
    });
    byId("wizard-browser")?.addEventListener("input", (e) => {
      draft.browser = String(e.target.value || "").trim();
      setChoiceValue("wizard-browser-options", draft.browser);
      if (wizardStep === 3) renderWizardSummary();
    });
    byId("wizard-steam-libraries")?.addEventListener("input", (e) => {
      draft.steamLibraries = parseLibraries(e.target.value || "");
      if (wizardStep === 3) renderWizardSummary();
    });
  }

  async function init() {
    bindEvents();
    if (isPreview) {
      envReport = buildPreviewReport();
      sunshineStatus = { ...previewSunshine };
      tailscaleStatus = { ...previewTailscale };
      renderEnvironment();
      renderExtras();
      document.dispatchEvent(new CustomEvent("sane-env-report", { detail: envReport }));
    } else {
      await loadEnvironment(true);
      renderExtras();
    }
    const autoOpen = Boolean(envReport?.needs_wizard) && !(isPreview && previewSeen());
    if (autoOpen) openWizardModal();
  }

  return {
    init,
    getEnvReport: () => envReport,
    getConfig: () => envReport?.config || null,
    openWizardModal,
    closeWizardModal,
    handleWizardBack,
    stepBy,
    openAddGameModal,
    closeAddGameModal,
    openOskFor,
    onOskSubmit,
    onTabChanged: (tab) => {
      if (tab === "system") refreshExtras();
    },
    refreshExtras,
    refreshSunshine,
    refreshTailscale,
  };
}
