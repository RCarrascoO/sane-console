/**
 * sane-console - connectivity.js
 * Fase C Bloque 4: modal de Mandos estilo Nintendo Switch, sección Conectividad
 * (Bluetooth + Wi-Fi + brillo), modal de contraseña Wi-Fi y pills de barra superior.
 * 100% navegable con mando (D-Pad/confirm/back) mediante activeRoot()/spatialCandidates() de app.js.
 */
import { formatPepoMotePlayer } from "./js/views/pepomote.js";

const SVG_ATTR = 'viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"';
const CTRL_SVG_ATTR = 'viewBox="0 0 48 48" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"';

const ICON_BT = `<svg ${SVG_ATTR}><polyline points="6.5 6.5 17.5 17.5 12 23 12 1 17.5 6.5 6.5 17.5"/></svg>`;
const ICON_WIFI = `<svg ${SVG_ATTR}><path d="M5 12.55a11 11 0 0 1 14.08 0"/><path d="M1.42 9a16 16 0 0 1 21.16 0"/><path d="M8.53 16.11a6 6 0 0 1 6.95 0"/><line x1="12" y1="20" x2="12.01" y2="20"/></svg>`;
const ICON_ETHERNET = `<svg ${SVG_ATTR}><rect x="3" y="4" width="18" height="14" rx="2"/><path d="M7 18v3M17 18v3M8 9h8v5H8z"/><path d="M10.5 11.5h3"/></svg>`;
const ICON_BATTERY = `<svg ${SVG_ATTR}><rect x="2" y="7" width="18" height="10" rx="2"/><line x1="22" y1="11" x2="22" y2="13"/><rect x="5" y="10" width="9" height="4" rx="1" fill="currentColor" stroke="none"/></svg>`;
const ICON_BATTERY_CHARGING = `<svg ${SVG_ATTR}><rect x="2" y="7" width="18" height="10" rx="2"/><line x1="22" y1="11" x2="22" y2="13"/><polyline points="12 8.5 8.8 12.5 12.2 12.5 10.5 15.8 14.5 11.6 11.1 11.6"/></svg>`;
const ICON_LOCK = `<svg ${SVG_ATTR}><rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/></svg>`;
const ICON_GAMEPAD = `<svg ${SVG_ATTR}><path d="M7 8h10a5 5 0 0 1 4.8 3.6l1.1 3.6a3 3 0 0 1-5.7 1.8L16 15H8l-1.2 2A3 3 0 0 1 1.1 15.2l1.1-3.6A5 5 0 0 1 7 8z"/><path d="M8 11v3M6.5 12.5h3"/><circle cx="15.5" cy="11.8" r="1" fill="currentColor" stroke="none"/><circle cx="18" cy="13.8" r="1" fill="currentColor" stroke="none"/></svg>`;
const ICON_AUDIO = `<svg ${SVG_ATTR}><path d="M4 14v-2a8 8 0 0 1 16 0v2"/><rect x="3" y="13" width="4" height="7" rx="1.5"/><rect x="17" y="13" width="4" height="7" rx="1.5"/></svg>`;
const ICON_DEVICE = `<svg ${SVG_ATTR}><rect x="6" y="3" width="12" height="18" rx="3"/><circle cx="12" cy="12" r="2.2"/></svg>`;

const CONTROLLER_ICONS = {
  ps: `<svg ${CTRL_SVG_ATTR}><path d="M15 16h18a10 10 0 0 1 9.6 7.2l2 6.6a4.2 4.2 0 0 1-6.5 4.6L33 30H15l-5.1 4.4a4.2 4.2 0 0 1-6.5-4.6l2-6.6A10 10 0 0 1 15 16z"/><path d="M16 21v7M12.5 24.5h7"/><circle cx="31.5" cy="22.5" r="1.5" fill="currentColor" stroke="none"/><circle cx="35.5" cy="26.5" r="1.5" fill="currentColor" stroke="none"/><path d="M20.5 16h7"/></svg>`,
  xbox: `<svg ${CTRL_SVG_ATTR}><path d="M15 16h18a10 10 0 0 1 9.6 7.2l2 6.6a4.2 4.2 0 0 1-6.5 4.6L33 30H15l-5.1 4.4a4.2 4.2 0 0 1-6.5-4.6l2-6.6A10 10 0 0 1 15 16z"/><path d="M15 21l5 5M20 21l-5 5"/><path d="M31 21.5l4 4M35 21.5l-4 4"/></svg>`,
  switch: `<svg ${CTRL_SVG_ATTR}><rect x="9" y="6" width="13" height="36" rx="6.5"/><rect x="26" y="6" width="13" height="36" rx="6.5"/><circle cx="15.5" cy="15" r="2" fill="currentColor" stroke="none"/><circle cx="32.5" cy="24" r="2" fill="currentColor" stroke="none"/><path d="M12 22v8"/></svg>`,
  pepomote: `<svg ${CTRL_SVG_ATTR}><rect x="14" y="5" width="20" height="38" rx="6"/><circle cx="24" cy="31" r="5"/><circle cx="24" cy="31" r="1.5" fill="currentColor" stroke="none"/><path d="M18 14h12M24 11v6"/></svg>`,
  generic: `<svg ${CTRL_SVG_ATTR}><path d="M15 16h18a10 10 0 0 1 9.6 7.2l2 6.6a4.2 4.2 0 0 1-6.5 4.6L33 30H15l-5.1 4.4a4.2 4.2 0 0 1-6.5-4.6l2-6.6A10 10 0 0 1 15 16z"/><path d="M16 21v7M12.5 24.5h7"/><circle cx="31.5" cy="22.5" r="1.5" fill="currentColor" stroke="none"/><circle cx="35.5" cy="26.5" r="1.5" fill="currentColor" stroke="none"/></svg>`,
};

const PREVIEW_CONTROLLERS = [
  { id: 0, name: "DualSense Wireless Controller", layout: "ps", connection: "bluetooth", battery_pct: 82, charging: false, address: "AA:BB:CC:DD:EE:01" },
  { id: 1, name: "Xbox Wireless Controller", layout: "xbox", connection: "usb", battery_pct: null, charging: false, address: "" },
  { id: 2, name: "Nintendo Switch Pro Controller", layout: "switch", connection: "bluetooth", battery_pct: 65, charging: true, address: "AA:BB:CC:DD:EE:02" },
];

const PREVIEW_BT = {
  available: true,
  powered: true,
  discovering: false,
  blocked: false,
  adapter_name: "hci0",
  devices: [
    { address: "AA:BB:CC:DD:EE:01", name: "DualSense Wireless Controller", icon: "input-gaming", category: "gamepad", paired: true, trusted: true, connected: true, rssi: -48, battery_pct: 82 },
    { address: "AA:BB:CC:DD:EE:02", name: "Nintendo Switch Pro Controller", icon: "input-gaming", category: "gamepad", paired: true, trusted: true, connected: true, rssi: -56, battery_pct: 65 },
    { address: "AA:BB:CC:DD:EE:03", name: "Xbox Wireless Controller", icon: "input-gaming", category: "gamepad", paired: true, trusted: true, connected: false, rssi: -61, battery_pct: null },
    { address: "AA:BB:CC:DD:EE:04", name: "Sony WH-1000XM4", icon: "audio-headset", category: "audio", paired: true, trusted: true, connected: false, rssi: -55, battery_pct: 70 },
  ],
};

const PREVIEW_WIFI = {
  backend: "NetworkManager",
  wifi_available: true,
  wifi_enabled: true,
  ethernet_connected: true,
  active_ssid: "Casa Sane 5G",
  active_signal: 82,
  networks: [
    { ssid: "Casa Sane 5G", signal: 82, security: "WPA2", in_use: true, known: true },
    { ssid: "Casa Sane", signal: 64, security: "WPA2", in_use: false, known: true },
    { ssid: "Vecino_2.4G", signal: 38, security: "WPA2", in_use: false, known: false },
    { ssid: "CafeLibre", signal: 55, security: "", in_use: false, known: false },
  ],
};

const PREVIEW_INDICATORS = {
  battery_available: true,
  battery_pct: 87,
  battery_charging: false,
  brightness_available: true,
  brightness_pct: 60,
};

function byId(id) {
  return document.getElementById(id);
}

function clampPct(value) {
  if (value == null || value === "") return null;
  const n = Number(value);
  if (!Number.isFinite(n)) return null;
  return Math.max(0, Math.min(100, Math.round(n)));
}

function emptyBt() {
  return { available: false, powered: false, discovering: false, blocked: false, adapter_name: "", devices: [] };
}

function emptyWifi() {
  return { backend: "", wifi_available: false, wifi_enabled: false, ethernet_connected: false, active_ssid: null, active_signal: null, networks: [] };
}

function emptyIndicators() {
  return { battery_available: false, battery_pct: null, battery_charging: false, brightness_available: false, brightness_pct: null };
}

function btCategory(device) {
  const cat = String(device?.category || "").toLowerCase();
  if (cat === "gamepad" || cat.includes("gamepad") || cat.includes("controller") || cat.includes("input")) return "gamepad";
  if (cat === "audio" || cat.includes("audio") || cat.includes("head") || cat.includes("speaker")) return "audio";
  const icon = String(device?.icon || "").toLowerCase();
  if (icon.includes("gaming") || icon.includes("gamepad")) return "gamepad";
  if (icon.includes("audio") || icon.includes("head")) return "audio";
  return "other";
}

function normalizeBt(raw) {
  if (!raw || typeof raw !== "object") return null;
  const devices = (Array.isArray(raw.devices) ? raw.devices : [])
    .filter((d) => d && typeof d === "object")
    .map((d) => ({
      address: String(d.address || ""),
      name: String(d.name || ""),
      icon: String(d.icon || ""),
      category: btCategory(d),
      paired: Boolean(d.paired),
      trusted: Boolean(d.trusted),
      connected: Boolean(d.connected),
      rssi: d.rssi == null || !Number.isFinite(Number(d.rssi)) ? null : Number(d.rssi),
      battery_pct: clampPct(d.battery_pct),
    }));
  return {
    available: Boolean(raw.available),
    powered: Boolean(raw.powered),
    discovering: Boolean(raw.discovering),
    blocked: Boolean(raw.blocked),
    adapter_name: String(raw.adapter_name || ""),
    devices,
  };
}

function normalizeWifi(raw) {
  if (!raw || typeof raw !== "object") return null;
  const networks = (Array.isArray(raw.networks) ? raw.networks : [])
    .filter((n) => n && typeof n === "object" && n.ssid != null)
    .map((n) => ({
      ssid: String(n.ssid),
      signal: clampPct(n.signal) ?? 0,
      security: n.security == null ? "" : String(n.security),
      in_use: Boolean(n.in_use),
      known: Boolean(n.known),
    }));
  return {
    backend: String(raw.backend || ""),
    wifi_available: Boolean(raw.wifi_available),
    wifi_enabled: Boolean(raw.wifi_enabled),
    ethernet_connected: Boolean(raw.ethernet_connected),
    active_ssid: raw.active_ssid ? String(raw.active_ssid) : null,
    active_signal: raw.active_signal == null ? null : clampPct(raw.active_signal),
    networks,
  };
}

function normalizeIndicators(raw) {
  if (!raw || typeof raw !== "object") return null;
  return {
    battery_available: Boolean(raw.battery_available),
    battery_pct: clampPct(raw.battery_pct),
    battery_charging: Boolean(raw.battery_charging),
    brightness_available: Boolean(raw.brightness_available),
    brightness_pct: clampPct(raw.brightness_pct),
  };
}

function hasWifiSecurity(net) {
  const sec = String(net?.security || "").trim().toLowerCase();
  if (!sec) return false;
  return !["none", "open", "[none]", "--", "-", "abierta"].includes(sec);
}

function shortSsid(ssid) {
  const s = String(ssid || "");
  return s.length > 12 ? `${s.slice(0, 11)}…` : s;
}

export function createConnectivityController(opts = {}) {
  const {
    state,
    osk,
    sfx,
    invoke,
    isTauri,
    toast,
    focusEl,
    setTab,
    isSuspended,
    focusFallback,
    onOpenPepoMote,
  } = opts;

  const notify = typeof toast === "function" ? toast : () => {};
  const focus = typeof focusEl === "function" ? focusEl : (el) => { try { el?.focus?.(); } catch {} };
  const switchTab = typeof setTab === "function" ? setTab : () => {};
  const suspended = typeof isSuspended === "function" ? isSuspended : () => false;
  const sound = sfx || {};
  let pepomotePollTimer = null;

  function pmPlayers() {
    return Array.isArray(state?.pepomote?.players) ? state.pepomote.players : [];
  }

  function pmMode() {
    return String(state?.pepomote?.mode || "");
  }

  function pmModeLabel() {
    return pmMode().toLowerCase().includes("dolphin") ? "Wii (Dolphin)" : "Mando universal";
  }

  if (state) {
    if (state.controllersModalOpen === undefined) state.controllersModalOpen = false;
    if (state.wifiPassModalOpen === undefined) state.wifiPassModalOpen = false;
  }

  let controllers = Array.isArray(state?.controllers) ? state.controllers.slice() : [];
  let bt = emptyBt();
  let wifi = emptyWifi();
  let indicators = emptyIndicators();
  let btLoaded = false;
  let wifiLoaded = false;
  let indLoaded = false;

  let btBusy = false;
  let wifiBusy = false;
  let wifiScanning = false;
  let brightBusy = false;
  let wifiConnecting = false;

  const pendingBt = new Set();
  const pendingWifi = new Set();
  const pendingIdentify = new Set();

  let controllersReturnFocus = null;
  let wifiPassTarget = null;
  let wifiPassReturnFocus = null;
  let wifiPassReturnSsid = null;

  let refreshInFlight = null;
  let mutationSeq = 0;

  let lastBtStaticSig = "";
  let lastBtListSig = "";
  let lastWifiStaticSig = "";
  let lastWifiListSig = "";
  let lastBrightSig = "";
  let lastCtrlSig = "";

  function invalidatePolls() {
    mutationSeq += 1;
  }

  async function runTauri(command, args = {}, silent = false) {
    if (!invoke) return null;
    try {
      return await invoke(command, args);
    } catch (err) {
      if (!silent) {
        const msg = err && typeof err === "object" && "message" in err ? err.message : String(err || "Error");
        notify(`Error: ${msg}`, 3600);
      }
      return null;
    }
  }

  function isVisible(el) {
    return Boolean(
      el &&
      !el.disabled &&
      !el.classList.contains("hidden") &&
      !el.closest(".hidden") &&
      el.offsetParent !== null
    );
  }

  function firstEnabled(root) {
    if (!root) return null;
    const nodes = Array.from(root.querySelectorAll("button, input"));
    for (const el of nodes) {
      if (isVisible(el)) return el;
    }
    return null;
  }

  function captureFocus(root) {
    const active = document.activeElement;
    if (!root || !active || !root.contains(active)) return null;
    return {
      key: active.dataset?.navKey || "",
      owner: active.dataset?.ownerKey || "",
      id: active.id || "",
    };
  }

  function restoreFocus(root, cap, fallbackEls = []) {
    if (!root || !cap) return;
    let target = null;
    if (cap.key) {
      for (const el of root.querySelectorAll("[data-nav-key]")) {
        if (el.dataset.navKey === cap.key && isVisible(el)) { target = el; break; }
      }
    }
    if (!target && cap.owner) {
      for (const el of root.querySelectorAll("[data-owner-key]")) {
        if (el.dataset.ownerKey === cap.owner && isVisible(el)) { target = el; break; }
      }
    }
    if (!target && cap.id) {
      const byIdEl = document.getElementById(cap.id);
      if (byIdEl && root.contains(byIdEl) && isVisible(byIdEl)) target = byIdEl;
    }
    if (!target) {
      const list = Array.isArray(fallbackEls) ? fallbackEls : [fallbackEls];
      for (const el of list) {
        if (isVisible(el)) { target = el; break; }
      }
    }
    if (!target) target = firstEnabled(root);
    if (target && target !== document.activeElement) focus(target);
  }

  function emptyBox(text) {
    const div = document.createElement("div");
    div.className = "conn-empty";
    div.textContent = text;
    return div;
  }

  function makeActionButton(text, className, navKey, ownerKey, onClick, title = "") {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = className;
    btn.textContent = text;
    if (navKey) btn.dataset.navKey = navKey;
    if (ownerKey) btn.dataset.ownerKey = ownerKey;
    if (title) btn.title = title;
    btn.addEventListener("click", onClick);
    return btn;
  }

  function applyBt(raw) {
    const next = normalizeBt(raw);
    if (!next) return false;
    bt = next;
    btLoaded = true;
    return true;
  }

  function applyWifi(raw) {
    const next = normalizeWifi(raw);
    if (!next) return false;
    wifi = next;
    wifiLoaded = true;
    return true;
  }

  function applyIndicators(raw) {
    const next = normalizeIndicators(raw);
    if (!next) return false;
    indicators = next;
    indLoaded = true;
    return true;
  }

  function loadPreviewData() {
    if (!isTauri) {
      if (!controllers.length) {
        controllers = PREVIEW_CONTROLLERS.map((c) => ({ ...c }));
        if (state) state.controllers = controllers;
      }
      if (!btLoaded) { bt = normalizeBt(PREVIEW_BT); btLoaded = true; }
      if (!wifiLoaded) { wifi = normalizeWifi(PREVIEW_WIFI); wifiLoaded = true; }
      if (!indLoaded) { indicators = normalizeIndicators(PREVIEW_INDICATORS); indLoaded = true; }
    }
  }

  async function refreshAll() {
    if (suspended()) return;
    if (!isTauri) {
      loadPreviewData();
      renderAll();
      return;
    }
    if (refreshInFlight) return refreshInFlight;
    const seq = mutationSeq;
    refreshInFlight = (async () => {
      const [indRaw, btRaw, wifiRaw] = await Promise.all([
        runTauri("system_indicators", {}, true),
        runTauri("bt_get_state", {}, true),
        runTauri("wifi_get_state", {}, true),
      ]);
      if (seq !== mutationSeq || suspended()) return;
      if (indRaw) applyIndicators(indRaw);
      if (btRaw) applyBt(btRaw);
      if (wifiRaw) applyWifi(wifiRaw);
      renderAll();
    })().finally(() => {
      refreshInFlight = null;
    });
    return refreshInFlight;
  }

  // ── Barra superior ────────────────────────────────────────────────────────
  function renderTopbar() {
    const p1 = controllers[0];
    const ctrlBat = byId("ctrl-bat");
    if (ctrlBat) {
      const pct = p1 && p1.battery_pct != null ? clampPct(p1.battery_pct) : null;
      const has = pct != null;
      ctrlBat.classList.toggle("hidden", !has);
      ctrlBat.classList.toggle("charging", has && Boolean(p1.charging));
      if (has) ctrlBat.textContent = `${pct}%`;
      ctrlBat.title = has ? `Batería P1: ${pct}%${p1.charging ? " · Cargando" : ""}` : "";
    }
    const ctrlStatus = byId("ctrl-status");
    const p1Pct = p1 && p1.battery_pct != null ? clampPct(p1.battery_pct) : null;
    const n = controllers.length;
    const pmCount = pmPlayers().length;
    if (ctrlStatus) {
      const physical = n > 0 ? `${n} mando${n === 1 ? "" : "s"}` : "";
      const mobile = pmCount > 0 ? `${pmCount} móvil${pmCount === 1 ? "" : "es"}` : "";
      const base = [physical, mobile].filter(Boolean).join(" · ") || "Sin mandos";
      ctrlStatus.title = p1Pct != null ? `${base} · P1 ${p1Pct}%` : base;
    }

    const dockCtrlCount = byId("dock-ctrl-count");
    if (dockCtrlCount) {
      const total = n + pmCount;
      dockCtrlCount.classList.toggle("hidden", total === 0);
      dockCtrlCount.textContent = total > 0 ? String(total) : "";
    }

    const ovCtrlPill = byId("ov-ctrl-pill");
    if (ovCtrlPill) {
      const total = n + pmCount;
      ovCtrlPill.classList.toggle("hidden", total === 0);
      if (n > 0 && pmCount > 0) {
        ovCtrlPill.textContent = `${n} mando${n === 1 ? "" : "s"} · ${pmCount} móvil${pmCount === 1 ? "" : "es"}`;
      } else if (n > 0) {
        ovCtrlPill.textContent = `${n === 1 ? "1 mando" : `${n} mandos`}${p1Pct != null ? ` · P1 ${p1Pct}%` : ""}`;
      } else if (pmCount > 0) {
        ovCtrlPill.textContent = `${pmCount} móvil${pmCount === 1 ? "" : "es"} (PepoMote)`;
      }
    }

    const netPill = byId("pill-net");
    const netIco = byId("pill-net-icon");
    if (netPill) {
      let show = false;
      let icon = ICON_WIFI;
      let title = "Red";
      let tone = "";
      if (wifiLoaded) {
        if (wifi.ethernet_connected) {
          show = true;
          icon = ICON_ETHERNET;
          title = wifi.active_ssid ? `Ethernet conectado · Wi-Fi: ${wifi.active_ssid}` : "Ethernet conectado";
          tone = "ethernet";
        } else if (wifi.active_ssid) {
          show = true;
          icon = ICON_WIFI;
          title = `Wi-Fi: ${wifi.active_ssid}${wifi.active_signal != null ? ` (${wifi.active_signal}%)` : ""}`;
          tone = "online";
        } else if (wifi.wifi_available) {
          show = true;
          icon = ICON_WIFI;
          title = wifi.wifi_enabled ? "Wi-Fi encendido sin red" : "Wi-Fi apagado";
        }
      }
      netPill.classList.toggle("hidden", !show);
      netPill.classList.add("icon-only");
      netPill.classList.toggle("ethernet", tone === "ethernet");
      netPill.classList.toggle("online", tone === "online");
      netPill.title = title;
      netPill.setAttribute("aria-label", title);
      if (netIco) netIco.innerHTML = icon;
    }

    const btPill = byId("pill-bt");
    const btTxt = byId("pill-bt-txt");
    const btIco = byId("pill-bt-icon");
    if (btPill && btTxt) {
      const show = btLoaded && bt.powered;
      btPill.classList.toggle("hidden", !show);
      if (show) {
        const count = bt.devices.filter((d) => d.connected).length;
        btTxt.textContent = count > 0 ? `BT ${count}` : "BT";
        btPill.title = `Bluetooth encendido${count > 0 ? ` · ${count} conectado${count === 1 ? "" : "s"}` : ""}${bt.discovering ? " · Buscando…" : ""}`;
        if (btIco) btIco.innerHTML = ICON_BT;
      }
    }

    const batShow = indLoaded && indicators.battery_available;
    const batPct = indicators.battery_pct;
    const batCharging = indicators.battery_charging;
    const batLow = !batCharging && batPct != null && batPct <= 20;
    const batLabel = batPct == null ? "—" : `${batPct}%`;

    const batPill = byId("pill-bat");
    const batTxt = byId("pill-bat-txt");
    const batIco = byId("pill-bat-icon");
    if (batPill && batTxt) {
      batPill.classList.toggle("hidden", !batShow);
      if (batShow) {
        batPill.classList.toggle("charging", batCharging);
        batPill.classList.toggle("low", batLow);
        batTxt.textContent = batLabel;
        batPill.title = `Batería: ${batLabel}${batCharging ? " · Cargando" : ""}`;
        if (batIco) batIco.innerHTML = batCharging ? ICON_BATTERY_CHARGING : ICON_BATTERY;
      }
    }

    const ovBatPill = byId("ov-bat-pill");
    if (ovBatPill) {
      ovBatPill.classList.toggle("hidden", !batShow);
      if (batShow) {
        ovBatPill.classList.toggle("charging", batCharging);
        ovBatPill.classList.toggle("low", batLow);
        ovBatPill.textContent = batLabel;
      }
    }
  }

  // ── Sección Conectividad (Bluetooth / Wi-Fi / Brillo) ─────────────────────
  function btStatusText() {
    if (!btLoaded) return "Leyendo…";
    if (!bt.available) return "Sin adaptador Bluetooth";
    if (bt.blocked && !bt.powered) return "Apagado · Pulsa Encender para desbloquear";
    const adapter = bt.adapter_name ? `${bt.adapter_name} · ` : "";
    if (bt.discovering) return `${adapter}Buscando dispositivos…`;
    return `${adapter}${bt.powered ? "Encendido" : "Apagado"}`;
  }

  function wifiStatusText() {
    if (!wifiLoaded) return "Leyendo…";
    if (!wifi.wifi_available) {
      return wifi.ethernet_connected ? "Sin adaptador Wi-Fi · Ethernet conectado" : "Sin adaptador Wi-Fi";
    }
    let base;
    if (!wifi.wifi_enabled) base = "Wi-Fi apagado";
    else if (wifi.active_ssid) base = `Conectado a ${wifi.active_ssid}`;
    else base = "Wi-Fi encendido · Sin red";
    if (wifi.ethernet_connected) base += " · Ethernet conectado";
    return base;
  }

  function renderBtStatic() {
    const status = byId("bt-adapter-status");
    if (status) status.textContent = btStatusText();
    const toggle = byId("btn-bt-toggle");
    if (toggle) {
      toggle.textContent = !btLoaded ? "…" : bt.powered ? "Apagar" : "Encender";
      toggle.disabled = !btLoaded || !bt.available || btBusy;
      toggle.classList.toggle("active", btLoaded && bt.powered);
      toggle.title = bt.powered ? "Apagar Bluetooth" : "Encender Bluetooth";
      toggle.setAttribute("aria-pressed", String(Boolean(bt.powered)));
    }
    const scan = byId("btn-bt-scan");
    if (scan) {
      scan.textContent = bt.discovering ? "Detener" : "Escanear";
      scan.disabled = !btLoaded || !bt.available || !bt.powered || btBusy;
      scan.classList.toggle("active", Boolean(bt.discovering));
      scan.title = bt.discovering ? "Detener búsqueda Bluetooth" : "Buscar dispositivos Bluetooth";
      scan.setAttribute("aria-pressed", String(Boolean(bt.discovering)));
    }
  }

  function buildBtRow(d) {
    const row = document.createElement("div");
    row.className = `conn-device${d.connected ? " is-connected" : ""}`;
    row.setAttribute("role", "listitem");
    row.dataset.deviceKey = `bt:${d.address}`;

    const icon = document.createElement("span");
    icon.className = "conn-dev-icon";
    icon.setAttribute("aria-hidden", "true");
    icon.innerHTML = d.category === "gamepad" ? ICON_GAMEPAD : d.category === "audio" ? ICON_AUDIO : ICON_DEVICE;

    const main = document.createElement("div");
    main.className = "conn-dev-main";
    const top = document.createElement("div");
    top.className = "conn-dev-row";
    const name = document.createElement("span");
    name.className = "conn-dev-name";
    name.textContent = d.name || d.address || "Dispositivo Bluetooth";
    name.title = d.name ? `${d.name} · ${d.address}` : d.address;
    top.appendChild(name);

    const paired = d.paired || d.trusted;
    const stateBadge = document.createElement("span");
    stateBadge.className = `conn-badge ${d.connected ? "connected" : paired ? "paired" : "available"}`;
    stateBadge.textContent = d.connected ? "Conectado" : paired ? "Emparejado" : "Disponible";
    top.appendChild(stateBadge);

    const meta = document.createElement("div");
    meta.className = "conn-dev-meta";
    if (d.battery_pct != null) {
      const bat = document.createElement("span");
      bat.className = "conn-battery tabular-nums";
      bat.innerHTML = `<span class="conn-bat-ico" aria-hidden="true">${ICON_BATTERY}</span><span>${d.battery_pct}%</span>`;
      meta.appendChild(bat);
    }

    main.append(top, meta);

    const actions = document.createElement("div");
    actions.className = "conn-dev-actions";
    const ownerKey = `bt:${d.address}`;
    if (d.connected) {
      actions.appendChild(makeActionButton(
        "Desconectar", "cta-ghost", `${ownerKey}:disconnect`, ownerKey,
        (ev) => handleBtDevice("disconnect", d, ev.currentTarget)
      ));
    } else {
      actions.appendChild(makeActionButton(
        "Conectar", "cta-ghost", `${ownerKey}:connect`, ownerKey,
        (ev) => handleBtDevice("connect", d, ev.currentTarget)
      ));
    }
    if (paired || d.connected) {
      actions.appendChild(makeActionButton(
        "Olvidar", "cta-danger", `${ownerKey}:remove`, ownerKey,
        (ev) => handleBtDevice("remove", d, ev.currentTarget)
      ));
    }

    row.append(icon, main, actions);
    return row;
  }

  function renderBtList() {
    const list = byId("bt-list");
    if (!list) return;
    const cap = captureFocus(list);
    list.innerHTML = "";
    if (!btLoaded) {
      list.appendChild(emptyBox("Leyendo dispositivos Bluetooth…"));
    } else if (!bt.available) {
      list.appendChild(emptyBox("Sin adaptador Bluetooth"));
    } else if (!bt.powered) {
      list.appendChild(emptyBox("Enciende Bluetooth para ver dispositivos."));
    } else {
      const devices = bt.devices.slice().sort((a, b) => {
        if (a.connected !== b.connected) return a.connected ? -1 : 1;
        const ap = a.paired || a.trusted ? 1 : 0;
        const bp = b.paired || b.trusted ? 1 : 0;
        if (ap !== bp) return bp - ap;
        return (b.rssi ?? -999) - (a.rssi ?? -999);
      });
      if (!devices.length) {
        list.appendChild(emptyBox(bt.discovering ? "Buscando dispositivos cercanos…" : "Sin dispositivos cercanos."));
      } else {
        for (const d of devices) list.appendChild(buildBtRow(d));
      }
    }
    restoreFocus(list, cap, [byId("btn-bt-scan"), byId("btn-bt-toggle"), firstEnabled(byId("conn-bt-card"))]);
  }

  function renderWifiStatic() {
    const status = byId("wifi-adapter-status");
    if (status) status.textContent = wifiStatusText();
    const toggle = byId("btn-wifi-toggle");
    if (toggle) {
      toggle.textContent = !wifiLoaded ? "…" : !wifi.wifi_available ? "No disponible" : wifi.wifi_enabled ? "Wi-Fi ON" : "Wi-Fi OFF";
      toggle.disabled = !wifiLoaded || !wifi.wifi_available || wifiBusy;
      toggle.classList.toggle("active", wifiLoaded && wifi.wifi_available && wifi.wifi_enabled);
      toggle.title = !wifi.wifi_available ? "Sin adaptador Wi-Fi" : wifi.wifi_enabled ? "Apagar Wi-Fi" : "Encender Wi-Fi";
      toggle.setAttribute("aria-pressed", String(Boolean(wifi.wifi_available && wifi.wifi_enabled)));
    }
    const scan = byId("btn-wifi-scan");
    if (scan) {
      scan.textContent = wifiScanning ? "Escaneando…" : "Escanear";
      scan.disabled = !wifiLoaded || !wifi.wifi_available || !wifi.wifi_enabled || wifiBusy;
      scan.classList.toggle("active", wifiScanning);
      scan.title = wifiScanning ? "Buscando redes Wi-Fi…" : "Buscar redes Wi-Fi";
    }
  }

  function buildWifiRow(n) {
    const inUse = Boolean(n.in_use) || Boolean(wifi.active_ssid && n.ssid === wifi.active_ssid);
    const secured = hasWifiSecurity(n);
    const row = document.createElement("div");
    row.className = `conn-device${inUse ? " is-connected" : ""}`;
    row.setAttribute("role", "listitem");
    row.dataset.deviceKey = `wifi:${n.ssid}`;

    const level = n.signal >= 75 ? 4 : n.signal >= 50 ? 3 : n.signal >= 25 ? 2 : 1;
    const icon = document.createElement("span");
    icon.className = "conn-dev-icon conn-wifi-icon";
    icon.setAttribute("aria-hidden", "true");
    icon.innerHTML = `<span class="wifi-bars s${level}"><i></i><i></i><i></i><i></i></span>`;

    const main = document.createElement("div");
    main.className = "conn-dev-main";
    const top = document.createElement("div");
    top.className = "conn-dev-row";
    if (secured) {
      const lock = document.createElement("span");
      lock.className = "conn-lock";
      lock.innerHTML = ICON_LOCK;
      lock.title = `Seguridad: ${n.security}`;
      top.appendChild(lock);
    }
    const name = document.createElement("span");
    name.className = "conn-dev-name";
    name.textContent = n.ssid || "Red oculta";
    name.title = n.ssid || "Red oculta";
    top.appendChild(name);
    if (inUse || n.known) {
      const badge = document.createElement("span");
      badge.className = `conn-badge ${inUse ? "connected" : "saved"}`;
      badge.textContent = inUse ? "Conectado" : "Guardada";
      top.appendChild(badge);
    }

    const meta = document.createElement("div");
    meta.className = "conn-dev-meta tabular-nums";
    const metaParts = [`${n.signal}%`];
    if (secured && n.security) metaParts.push(n.security);
    meta.textContent = metaParts.join(" · ");
    main.append(top, meta);

    const actions = document.createElement("div");
    actions.className = "conn-dev-actions";
    const ownerKey = `wifi:${n.ssid}`;
    if (inUse) {
      actions.appendChild(makeActionButton(
        "Desconectar", "cta-ghost", `${ownerKey}:disconnect`, ownerKey,
        (ev) => handleWifiDisconnect(ev.currentTarget)
      ));
      actions.appendChild(makeActionButton(
        "Olvidar", "cta-danger", `${ownerKey}:forget`, ownerKey,
        (ev) => handleWifiForget(n, ev.currentTarget)
      ));
    } else {
      actions.appendChild(makeActionButton(
        "Conectar", "cta-ghost", `${ownerKey}:connect`, ownerKey,
        (ev) => connectWifiNetwork(n, ev.currentTarget)
      ));
      if (n.known) {
        actions.appendChild(makeActionButton(
          "Olvidar", "cta-danger", `${ownerKey}:forget`, ownerKey,
          (ev) => handleWifiForget(n, ev.currentTarget)
        ));
      }
    }

    row.append(icon, main, actions);
    return row;
  }

  function renderWifiList() {
    const list = byId("wifi-list");
    if (!list) return;
    const cap = captureFocus(list);
    list.innerHTML = "";
    if (!wifiLoaded) {
      list.appendChild(emptyBox("Leyendo redes Wi-Fi…"));
    } else if (!wifi.wifi_available) {
      list.appendChild(emptyBox("Sin adaptador Wi-Fi"));
    } else if (!wifi.wifi_enabled) {
      list.appendChild(emptyBox("Enciende Wi-Fi para buscar redes."));
    } else {
      const networks = wifi.networks.slice().sort((a, b) => {
        const ai = a.in_use || (wifi.active_ssid && a.ssid === wifi.active_ssid) ? 1 : 0;
        const bi = b.in_use || (wifi.active_ssid && b.ssid === wifi.active_ssid) ? 1 : 0;
        if (ai !== bi) return bi - ai;
        if (a.signal !== b.signal) return b.signal - a.signal;
        return a.ssid.localeCompare(b.ssid);
      });
      if (!networks.length) {
        list.appendChild(emptyBox("Sin redes disponibles."));
      } else {
        for (const n of networks) list.appendChild(buildWifiRow(n));
      }
    }
    restoreFocus(list, cap, [byId("btn-wifi-scan"), byId("btn-wifi-toggle"), firstEnabled(byId("conn-wifi-card"))]);
  }

  function renderBrightness() {
    const sig = JSON.stringify([indLoaded, indicators.brightness_available, indicators.brightness_pct, brightBusy]);
    if (sig === lastBrightSig) return;
    lastBrightSig = sig;
    const show = indLoaded && indicators.brightness_available;
    const pctText = indicators.brightness_pct == null ? "—" : `${indicators.brightness_pct}%`;
    const box = byId("sys-brightness");
    if (box) box.classList.toggle("hidden", !show);
    const pctEl = byId("sys-bright-pct");
    if (pctEl) pctEl.textContent = pctText;
    const down = byId("btn-bright-down");
    const up = byId("btn-bright-up");
    if (down) down.disabled = !show || brightBusy;
    if (up) up.disabled = !show || brightBusy;
    const ovGroup = byId("ov-bright-group");
    if (ovGroup) ovGroup.classList.toggle("hidden", !show);
    const ovPct = byId("ov-bright-pct");
    if (ovPct) ovPct.textContent = pctText;
  }

  function renderConnectivity(force = false) {
    renderBrightness();
    const btStaticSig = JSON.stringify([btLoaded, bt.available, bt.powered, bt.discovering, bt.blocked, bt.adapter_name, btBusy]);
    if (force || btStaticSig !== lastBtStaticSig) {
      lastBtStaticSig = btStaticSig;
      renderBtStatic();
    }
    const btListSig = JSON.stringify([btLoaded, bt.available, bt.powered, bt.discovering, bt.blocked, bt.devices]);
    if (force || btListSig !== lastBtListSig) {
      lastBtListSig = btListSig;
      renderBtList();
    }
    const wifiStaticSig = JSON.stringify([wifiLoaded, wifi.wifi_available, wifi.wifi_enabled, wifi.active_ssid, wifi.ethernet_connected, wifiBusy, wifiScanning]);
    if (force || wifiStaticSig !== lastWifiStaticSig) {
      lastWifiStaticSig = wifiStaticSig;
      renderWifiStatic();
    }
    const wifiListSig = JSON.stringify([wifiLoaded, wifi.wifi_available, wifi.wifi_enabled, wifi.active_ssid, wifi.networks]);
    if (force || wifiListSig !== lastWifiListSig) {
      lastWifiListSig = wifiListSig;
      renderWifiList();
    }
  }

  // ── Controllers modal ─────────────────────────────────────────────────────
  function controllerIcon(layout) {
    const key = String(layout || "").toLowerCase();
    return CONTROLLER_ICONS[key] || CONTROLLER_ICONS.generic;
  }

  function connectionLabel(connection) {
    const c = String(connection || "").toLowerCase();
    if (c === "usb") return "USB";
    if (c === "bluetooth") return "BT";
    if (c === "virtual") return "Virtual";
    return "—";
  }

  function buildControllerSlot(index, c) {
    const slot = document.createElement("div");
    const p = `p${index + 1}`;
    slot.dataset.slot = String(index + 1);

    if (!c) {
      slot.className = `ctrl-slot ${p} empty`;
      const head = document.createElement("div");
      head.className = "ctrl-slot-head";
      const badge = document.createElement("span");
      badge.className = "ctrl-player-badge";
      badge.textContent = `P${index + 1}`;
      head.appendChild(badge);
      const body = document.createElement("div");
      body.className = "ctrl-empty-body";
      const mark = document.createElement("span");
      mark.className = "ctrl-empty-mark";
      mark.setAttribute("aria-hidden", "true");
      mark.textContent = "+";
      const title = document.createElement("strong");
      title.textContent = "Ranura libre";
      const sub = document.createElement("span");
      sub.textContent = "Conecta por USB o Bluetooth";
      body.append(mark, title, sub);
      slot.append(head, body);
      return slot;
    }

    const connKey = String(c.connection || "").toLowerCase();
    const pct = c.battery_pct != null ? clampPct(c.battery_pct) : null;
    slot.className = `ctrl-slot ${p}${pct != null && pct <= 20 && !c.charging ? " low-battery" : ""}`;

    const head = document.createElement("div");
    head.className = "ctrl-slot-head";
    const badge = document.createElement("span");
    badge.className = "ctrl-player-badge";
    badge.textContent = `P${index + 1}`;
    const connBadge = document.createElement("span");
    connBadge.className = `ctrl-conn-badge ${["usb", "bluetooth", "virtual"].includes(connKey) ? connKey : "unknown"}`;
    connBadge.textContent = connectionLabel(connKey);
    head.append(badge, connBadge);

    const icon = document.createElement("div");
    icon.className = "ctrl-device-icon";
    icon.setAttribute("aria-hidden", "true");
    icon.innerHTML = controllerIcon(c.layout);

    const name = document.createElement("div");
    name.className = "ctrl-device-name";
    name.textContent = c.name || "Mando";
    name.title = c.name || "Mando";

    const batRow = document.createElement("div");
    batRow.className = "ctrl-bat-row";
    const batTrack = document.createElement("div");
    batTrack.className = "ctrl-bat-track";
    const batFill = document.createElement("div");
    batFill.className = "ctrl-bat-fill";
    batFill.style.width = `${pct == null ? 0 : pct}%`;
    batTrack.appendChild(batFill);
    const batTxt = document.createElement("span");
    batTxt.className = "ctrl-bat-txt tabular-nums";
    batTxt.textContent = pct == null ? "—" : `${pct}%${c.charging ? " · Cargando" : ""}`;
    batRow.append(batTrack, batTxt);

    const actions = document.createElement("div");
    actions.className = "ctrl-slot-actions";
    const ownerKey = `ctrl:${index}`;
    actions.appendChild(makeActionButton(
      "Identificar", "cta-ghost", `${ownerKey}:identify`, ownerKey,
      (ev) => identifyController(index, c, ev.currentTarget)
    ));
    if (connKey === "bluetooth" && c.address) {
      actions.appendChild(makeActionButton(
        "Desconectar", "cta-ghost", `${ownerKey}:disconnect`, ownerKey,
        (ev) => handleControllerDisconnect(index, c, ev.currentTarget)
      ));
    }

    slot.append(head, icon, name, batRow, actions);
    return slot;
  }

  function renderPepoMoteSection(box) {
    if (!box) return;
    const players = pmPlayers();
    box.innerHTML = "";
    box.classList.toggle("hidden", players.length === 0);
    if (players.length === 0) return;

    const head = document.createElement("div");
    head.className = "ctrl-pm-head";
    const title = document.createElement("strong");
    title.textContent = "Móviles · PepoMote";
    const mode = document.createElement("span");
    mode.className = "ctrl-pm-mode";
    mode.textContent = pmModeLabel();
    head.append(title, mode);

    const grid = document.createElement("div");
    grid.className = "ctrl-pm-grid";
    players.forEach((player) => {
      const p = player && typeof player === "object" ? player : {};
      const format = formatPepoMotePlayer(p, pmMode(), players);
      const card = document.createElement("div");
      card.className = "ctrl-pm-card";

      const badge = document.createElement("span");
      badge.className = `ctrl-pm-badge tabular-nums${p.role === "nunchuk" ? " is-nunchuk" : ""}`;
      badge.textContent = format.badge;

      const name = document.createElement("strong");
      name.className = "ctrl-pm-name";
      name.textContent = p.name ? String(p.name) : "Móvil PepoMote";

      const role = document.createElement("span");
      role.className = "ctrl-pm-role";
      role.textContent = format.roleLabel;

      const meta = document.createElement("span");
      meta.className = "ctrl-pm-meta tabular-nums";
      const battery = p.battery_pct == null ? null : Math.max(0, Math.min(100, Math.round(Number(p.battery_pct))));
      const rtt = p.rtt_ms == null ? null : Math.round(Number(p.rtt_ms));
      meta.textContent = `${battery == null ? "—" : `${battery}%`} · ${rtt == null ? "—" : `${rtt} ms`}`;

      card.append(badge, name, role, meta);
      grid.appendChild(card);
    });
    box.append(head, grid);
  }

  function renderControllersModal(force = false) {
    const open = Boolean(state?.controllersModalOpen);
    const sig = `${open ? "1" : "0"}|${JSON.stringify(controllers)}|${pmMode()}|${JSON.stringify(pmPlayers())}`;
    if (!force && sig === lastCtrlSig) return;
    lastCtrlSig = sig;
    if (!open) return;
    const meta = byId("controllers-meta");
    if (meta) {
      const pmCount = pmPlayers().length;
      meta.textContent = `${controllers.length} de 4 mandos físicos${pmCount ? ` · ${pmCount} móvil${pmCount === 1 ? "" : "es"} (PepoMote)` : " · USB y Bluetooth"}`;
    }
    const grid = byId("controllers-grid");
    if (!grid) return;
    const cap = captureFocus(grid);
    grid.innerHTML = "";
    for (let i = 0; i < 4; i++) grid.appendChild(buildControllerSlot(i, controllers[i]));
    renderPepoMoteSection(byId("controllers-pepomote"));
    restoreFocus(grid, cap, [byId("btn-connect-bt-pad")]);
  }

  function renderControllersSummary() {
    const box = byId("sys-controllers-summary");
    if (!box) return;
    box.innerHTML = "";
    for (let i = 0; i < 4; i++) {
      const c = controllers[i];
      const slot = document.createElement("div");
      slot.className = `ctrl-sum-slot p${i + 1}${c ? "" : " empty"}`;
      const head = document.createElement("div");
      head.className = "ctrl-slot-head";
      const badge = document.createElement("span");
      badge.className = "ctrl-player-badge";
      badge.textContent = `P${i + 1}`;
      const conn = document.createElement("span");
      conn.className = "ctrl-conn-badge";
      conn.textContent = c ? connectionLabel(c.connection) : "Libre";
      head.append(badge, conn);
      const name = document.createElement("strong");
      name.textContent = c ? (c.name || "Mando") : "Ranura libre";
      const sub = document.createElement("span");
      if (!c) {
        sub.textContent = "Conecta por USB o Bluetooth";
      } else {
        const pct = c.battery_pct != null ? clampPct(c.battery_pct) : null;
        sub.textContent = pct == null ? "Conectado" : `${pct}%${c.charging ? " · Cargando" : ""}`;
      }
      slot.append(head, name, sub);
      box.appendChild(slot);
    }
    renderPepoMoteSection(byId("sys-pepomote-summary"));
  }

  function renderAll(force = false) {
    renderTopbar();
    renderConnectivity(force);
    renderControllersSummary();
    renderControllersModal(force);
  }

  // ── Foco / navegación entre secciones ────────────────────────────────────
  function focusCard(kind) {
    const card = byId(kind === "wifi" ? "conn-wifi-card" : "conn-bt-card");
    if (!card) return;
    const list = card.querySelector(".conn-list");
    let target = firstEnabled(list);
    if (!target) {
      const scan = byId(kind === "wifi" ? "btn-wifi-scan" : "btn-bt-scan");
      if (isVisible(scan)) target = scan;
    }
    if (!target) target = firstEnabled(card);
    if (target) focus(target);
    try {
      card.scrollIntoView({ block: "nearest", inline: "nearest" });
    } catch {}
  }

  function findWifiRowButton(ssid) {
    const list = byId("wifi-list");
    if (!list) return null;
    const key = `wifi:${ssid}`;
    for (const row of list.querySelectorAll("[data-device-key]")) {
      if (row.dataset.deviceKey === key) return firstEnabled(row);
    }
    return null;
  }

  function focusWifiRow(ssid) {
    const target = findWifiRowButton(ssid) || firstEnabled(byId("conn-wifi-card")) || byId("btn-wifi-scan");
    if (target && isVisible(target)) focus(target);
  }

  function setSystemPane(pane = "display") {
    const valid = ["display", "controllers", "connectivity", "library", "updates", "power", "advanced"].includes(pane)
      ? pane
      : "display";
    if (state) state.sysTab = valid;
    document.querySelectorAll("#view-system [data-sys-tab]").forEach((btn) => {
      const on = btn.dataset.sysTab === valid;
      btn.classList.toggle("active", on);
      btn.setAttribute("aria-selected", String(on));
    });
    document.querySelectorAll("#view-system [data-sys-pane]").forEach((el) => {
      el.classList.toggle("hidden", el.dataset.sysPane !== valid);
    });
    document.dispatchEvent(new CustomEvent("sane-sys-pane-changed", { detail: valid }));
    if ((valid === "connectivity" || valid === "display" || valid === "controllers") && !suspended()) refreshAll();
  }

  async function openConnectivity(kind = "wifi") {
    if (state?.controllersModalOpen) closeControllersModal(false);
    if (state?.wifiPassModalOpen) closeWifiPassModal(false);
    switchTab("system");
    setSystemPane("connectivity");
    if (!suspended()) await refreshAll();
    requestAnimationFrame(() => focusCard(kind));
  }

  // ── Modal de Mandos ──────────────────────────────────────────────────────
  function openControllersModal() {
    const modal = byId("controllers-modal");
    if (!modal) return;
    controllersReturnFocus = document.activeElement;
    if (state) state.controllersModalOpen = true;
    modal.classList.remove("hidden");
    if (typeof sound.overlayOpen === "function") sound.overlayOpen();
    renderControllersModal(true);
    if (isTauri) {
      if (pepomotePollTimer != null) clearInterval(pepomotePollTimer);
      const refreshPepoMote = async () => {
        const res = await runTauri("pepomote_status", {}, true);
        if (res && typeof res === "object") {
          if (state) state.pepomote = res;
          renderAll();
        }
      };
      refreshPepoMote();
      pepomotePollTimer = setInterval(refreshPepoMote, 1500);
    }
    if (!suspended()) refreshAll();
    requestAnimationFrame(() => {
      const grid = byId("controllers-grid");
      const connectBtn = byId("btn-connect-bt-pad");
      const target = firstEnabled(grid) || (connectBtn && isVisible(connectBtn) ? connectBtn : null);
      if (target) focus(target);
    });
  }

  function closeControllersModal(restore = true) {
    if (pepomotePollTimer != null) {
      clearInterval(pepomotePollTimer);
      pepomotePollTimer = null;
    }
    if (!state?.controllersModalOpen) return;
    state.controllersModalOpen = false;
    byId("controllers-modal")?.classList.add("hidden");
    if (typeof sound.overlayClose === "function") sound.overlayClose();
    const prev = controllersReturnFocus;
    controllersReturnFocus = null;
    if (restore) {
      requestAnimationFrame(() => {
        const inTopbar = prev && prev.closest?.(".topbar");
        const btnCtrl = byId("btn-controllers");
        if (prev && prev.isConnected && !inTopbar && isVisible(prev)) {
          focus(prev);
        } else if (btnCtrl && isVisible(btnCtrl)) {
          focus(btnCtrl);
        } else if (typeof focusFallback === "function") {
          focusFallback();
        }
      });
    }
  }

  function onControllersChanged(list) {
    controllers = Array.isArray(list) ? list.slice() : [];
    if (state) state.controllers = controllers;
    renderTopbar();
    renderControllersSummary();
    renderControllersModal();
  }

  async function identifyController(index, c, btn) {
    if (pendingIdentify.has(index)) return;
    pendingIdentify.add(index);
    btn?.classList.add("is-busy");
    const slot = btn?.closest(".ctrl-slot");
    if (slot) {
      slot.classList.add("is-identifying");
      setTimeout(() => slot.classList.remove("is-identifying"), 900);
    }
    try {
      const rawId = c?.id;
      const playerId = typeof rawId === "number" && Number.isInteger(rawId) ? rawId : index;
      notify(`Identificando P${index + 1}…`, 1500);
      if (!isTauri) return;
      await runTauri("identify_controller", { playerId });
    } finally {
      pendingIdentify.delete(index);
      btn?.classList.remove("is-busy");
    }
  }

  async function handleControllerDisconnect(index, c, btn) {
    const address = String(c?.address || "");
    if (!address || pendingBt.has(address)) return;
    pendingBt.add(address);
    btn?.classList.add("is-busy");
    invalidatePolls();
    try {
      if (!isTauri) {
        controllers = controllers.filter((_, i) => i !== index);
        if (state) state.controllers = controllers;
        notify("Mando desconectado", 1600);
        return;
      }
      notify("Desconectando mando…", 1500);
      const res = await runTauri("bt_disconnect", { address });
      if (res) applyBt(res);
    } finally {
      pendingBt.delete(address);
      invalidatePolls();
      btn?.classList.remove("is-busy");
      renderAll();
    }
    if (isTauri) refreshAll();
  }

  async function connectBluetoothFromModal() {
    closeControllersModal(false);
    switchTab("system");
    setSystemPane("connectivity");
    if (suspended()) return;
    await refreshAll();
    if (!isTauri) {
      bt.powered = true;
      bt.discovering = true;
      renderAll();
      requestAnimationFrame(() => focusCard("bt"));
      return;
    }
    if (!btLoaded) {
      notify("No se pudo consultar Bluetooth");
    } else if (!bt.available) {
      notify("Sin adaptador Bluetooth");
    } else {
      invalidatePolls();
      if (!bt.powered) {
        const res = await runTauri("bt_set_powered", { on: true });
        if (res) applyBt(res);
      }
      if (bt.powered && !bt.discovering) {
        const res = await runTauri("bt_set_discovery", { on: true });
        if (res) applyBt(res);
      }
      invalidatePolls();
      renderAll();
    }
    requestAnimationFrame(() => focusCard("bt"));
  }

  // ── Bluetooth actions ────────────────────────────────────────────────────
  async function toggleBtPower() {
    if (btBusy || !btLoaded || !bt.available) return;
    if (!isTauri) {
      bt.powered = !bt.powered;
      if (!bt.powered) bt.discovering = false;
      renderAll();
      return;
    }
    invalidatePolls();
    btBusy = true;
    renderBtStatic();
    try {
      const res = await runTauri("bt_set_powered", { on: !bt.powered });
      if (res) {
        applyBt(res);
        notify(bt.powered ? "Bluetooth encendido" : "Bluetooth apagado", 1600);
      }
    } finally {
      invalidatePolls();
      btBusy = false;
      renderAll();
    }
  }

  async function toggleBtScan() {
    if (btBusy || !btLoaded || !bt.available || !bt.powered) return;
    if (!isTauri) {
      bt.discovering = !bt.discovering;
      renderAll();
      return;
    }
    invalidatePolls();
    btBusy = true;
    renderBtStatic();
    try {
      const res = await runTauri("bt_set_discovery", { on: !bt.discovering });
      if (res) {
        applyBt(res);
        notify(bt.discovering ? "Buscando dispositivos Bluetooth…" : "Búsqueda detenida", 1700);
      }
    } finally {
      invalidatePolls();
      btBusy = false;
      renderAll();
    }
  }

  async function handleBtDevice(action, device, btn) {
    const address = String(device?.address || "");
    if (!address || pendingBt.has(address)) return;
    const label = device?.name || address;
    pendingBt.add(address);
    btn?.classList.add("is-busy");
    invalidatePolls();
    try {
      if (!isTauri) {
        if (action === "connect") {
          const d = bt.devices.find((x) => x.address === address);
          if (d) { d.connected = true; d.paired = true; d.trusted = true; }
          notify(`${label} conectado`, 1600);
        } else if (action === "disconnect") {
          const d = bt.devices.find((x) => x.address === address);
          if (d) d.connected = false;
          notify("Dispositivo desconectado", 1600);
        } else if (action === "remove") {
          bt.devices = bt.devices.filter((x) => x.address !== address);
          notify("Dispositivo olvidado", 1600);
        }
        return;
      }
      let res = null;
      if (action === "connect") {
        notify(`Conectando ${label}…`, 1800);
        res = await runTauri("bt_connect", { address });
      } else if (action === "disconnect") {
        res = await runTauri("bt_disconnect", { address });
      } else if (action === "remove") {
        res = await runTauri("bt_remove", { address });
      }
      if (res) {
        applyBt(res);
        if (action === "remove") notify("Dispositivo olvidado", 1600);
        else if (action === "disconnect") notify("Dispositivo desconectado", 1600);
        else {
          const linked = bt.devices.find((x) => x.address === address);
          notify(linked?.connected ? `${label} conectado` : "Conexión solicitada", 1700);
        }
      }
    } finally {
      pendingBt.delete(address);
      invalidatePolls();
      btn?.classList.remove("is-busy");
      renderAll();
    }
  }

  // ── Wi-Fi actions ────────────────────────────────────────────────────────
  async function toggleWifiEnabled() {
    if (wifiBusy || !wifiLoaded || !wifi.wifi_available) return;
    if (!isTauri) {
      wifi.wifi_enabled = !wifi.wifi_enabled;
      if (!wifi.wifi_enabled) {
        wifi.active_ssid = null;
        wifi.active_signal = null;
        wifi.networks.forEach((n) => { n.in_use = false; });
      }
      renderAll();
      return;
    }
    invalidatePolls();
    wifiBusy = true;
    renderWifiStatic();
    try {
      const res = await runTauri("wifi_set_enabled", { on: !wifi.wifi_enabled });
      if (res) {
        applyWifi(res);
        notify(wifi.wifi_enabled ? "Wi-Fi encendido" : "Wi-Fi apagado", 1600);
      }
    } finally {
      invalidatePolls();
      wifiBusy = false;
      wifiScanning = false;
      renderAll();
    }
  }

  async function scanWifi() {
    if (wifiBusy || !wifiLoaded || !wifi.wifi_available || !wifi.wifi_enabled) return;
    if (!isTauri) {
      notify("Redes Wi-Fi actualizadas", 1400);
      return;
    }
    invalidatePolls();
    wifiBusy = true;
    wifiScanning = true;
    renderWifiStatic();
    try {
      const res = await runTauri("wifi_scan");
      if (res) {
        applyWifi(res);
        notify("Redes Wi-Fi actualizadas", 1500);
      }
    } finally {
      invalidatePolls();
      wifiBusy = false;
      wifiScanning = false;
      renderAll();
    }
  }

  function previewConnectWifi(ssid) {
    wifi.active_ssid = ssid;
    const found = wifi.networks.find((n) => n.ssid === ssid);
    if (found) {
      found.known = true;
      found.in_use = true;
      wifi.active_signal = found.signal;
    }
    wifi.networks.forEach((n) => {
      if (n.ssid !== ssid) n.in_use = false;
    });
  }

  function connectWifiNetwork(net, btn) {
    if (!net) return;
    if (hasWifiSecurity(net) && !net.known) {
      openWifiPassModal(net);
      return;
    }
    handleWifiDirectConnect(net, btn);
  }

  async function handleWifiDirectConnect(net, btn) {
    const ssid = String(net?.ssid || "");
    const key = `connect:${ssid}`;
    if (!ssid || pendingWifi.has(key)) return;
    pendingWifi.add(key);
    btn?.classList.add("is-busy");
    invalidatePolls();
    try {
      if (!isTauri) {
        previewConnectWifi(ssid);
        notify(`Conectado a ${ssid}`, 1700);
        return;
      }
      const res = await runTauri("wifi_connect", { ssid, password: null }, true);
      if (res) {
        applyWifi(res);
        notify(`Conectado a ${ssid}`, 1800);
      } else {
        notify(`No se pudo conectar a ${ssid}`, 2600);
      }
    } finally {
      pendingWifi.delete(key);
      invalidatePolls();
      btn?.classList.remove("is-busy");
      renderAll();
    }
  }

  async function handleWifiDisconnect(btn) {
    const key = "disconnect";
    if (pendingWifi.has(key)) return;
    pendingWifi.add(key);
    btn?.classList.add("is-busy");
    invalidatePolls();
    try {
      if (!isTauri) {
        wifi.active_ssid = null;
        wifi.active_signal = null;
        wifi.networks.forEach((n) => { n.in_use = false; });
        notify("Wi-Fi desconectado", 1600);
        return;
      }
      const res = await runTauri("wifi_disconnect");
      if (res) {
        applyWifi(res);
        notify("Wi-Fi desconectado", 1600);
      }
    } finally {
      pendingWifi.delete(key);
      invalidatePolls();
      btn?.classList.remove("is-busy");
      renderAll();
    }
  }

  async function handleWifiForget(net, btn) {
    const ssid = String(net?.ssid || "");
    const key = `forget:${ssid}`;
    if (!ssid || pendingWifi.has(key)) return;
    pendingWifi.add(key);
    btn?.classList.add("is-busy");
    invalidatePolls();
    try {
      if (!isTauri) {
        const found = wifi.networks.find((n) => n.ssid === ssid);
        if (found) found.known = false;
        notify(`Red olvidada: ${ssid}`, 1800);
        return;
      }
      const res = await runTauri("wifi_forget", { ssid });
      if (res) {
        applyWifi(res);
        notify(`Red olvidada: ${ssid}`, 1800);
      }
    } finally {
      pendingWifi.delete(key);
      invalidatePolls();
      btn?.classList.remove("is-busy");
      renderAll();
    }
  }

  // ── Modal contraseña Wi-Fi + OSK ─────────────────────────────────────────
  function showWifiPassError(msg) {
    const err = byId("wifi-pass-error");
    if (!err) return;
    err.textContent = msg || "";
    err.classList.toggle("hidden", !msg);
  }

  function openWifiPassModal(net) {
    const modal = byId("wifi-pass-modal");
    if (!modal || !net) return;
    wifiPassTarget = net;
    wifiPassReturnSsid = net.ssid;
    wifiPassReturnFocus = document.activeElement;
    if (state) state.wifiPassModalOpen = true;
    const title = byId("wifi-pass-title");
    if (title) title.textContent = `Conectar a ${net.ssid}`;
    const sub = byId("wifi-pass-sub");
    if (sub) {
      sub.textContent = net.security ? `Seguridad: ${net.security} · Ingresa la contraseña` : "Ingresa la contraseña de la red";
    }
    const input = byId("wifi-pass-input");
    if (input) {
      input.type = "password";
      input.value = "";
    }
    showWifiPassError("");
    const connectBtn = byId("btn-wifi-pass-connect");
    if (connectBtn) {
      connectBtn.disabled = false;
      connectBtn.textContent = "Conectar";
    }
    modal.classList.remove("hidden");
    if (typeof sound.overlayOpen === "function") sound.overlayOpen();
    requestAnimationFrame(() => { if (input) focus(input); });
  }

  function closeWifiPassModal(restore = true) {
    if (!state?.wifiPassModalOpen) return;
    const prev = wifiPassReturnFocus;
    const ssid = wifiPassReturnSsid;
    state.wifiPassModalOpen = false;
    byId("wifi-pass-modal")?.classList.add("hidden");
    const input = byId("wifi-pass-input");
    if (input) input.value = "";
    showWifiPassError("");
    wifiPassTarget = null;
    wifiPassReturnFocus = null;
    wifiPassReturnSsid = null;
    if (typeof sound.overlayClose === "function") sound.overlayClose();
    if (restore) {
      requestAnimationFrame(() => {
        let target = null;
        if (prev && prev.isConnected && isVisible(prev)) target = prev;
        if (!target && ssid) target = findWifiRowButton(ssid);
        if (!target) target = firstEnabled(byId("conn-wifi-card"));
        if (!target) target = byId("btn-wifi-scan") || byId("pill-net");
        if (target && isVisible(target)) focus(target);
      });
    }
  }

  function onWifiPassOskSubmit(text) {
    if (!state?.wifiPassModalOpen || !wifiPassTarget) return;
    const input = byId("wifi-pass-input");
    if (input) input.value = text || "";
    submitWifiPass();
  }

  async function submitWifiPass() {
    if (!wifiPassTarget || wifiConnecting) return;
    const net = wifiPassTarget;
    const input = byId("wifi-pass-input");
    const pass = input ? input.value : "";
    if (!pass) {
      showWifiPassError("Ingresa la contraseña Wi-Fi.");
      if (input) focus(input);
      return;
    }
    showWifiPassError("");
    invalidatePolls();
    wifiConnecting = true;
    const connectBtn = byId("btn-wifi-pass-connect");
    if (connectBtn) {
      connectBtn.disabled = true;
      connectBtn.textContent = "Conectando…";
    }
    try {
      if (!isTauri) {
        previewConnectWifi(net.ssid);
        closeWifiPassModal(false);
        renderAll();
        notify(`Conectado a ${net.ssid}`, 1700);
        requestAnimationFrame(() => focusWifiRow(net.ssid));
        return;
      }
      const res = await runTauri("wifi_connect", { ssid: net.ssid, password: pass }, true);
      if (res) {
        applyWifi(res);
        closeWifiPassModal(false);
        renderAll();
        notify(`Conectado a ${net.ssid}`, 1800);
        requestAnimationFrame(() => focusWifiRow(net.ssid));
      } else {
        showWifiPassError("No se pudo conectar. Verifica la contraseña.");
        if (input) requestAnimationFrame(() => focus(input));
      }
    } finally {
      wifiConnecting = false;
      invalidatePolls();
      if (connectBtn) {
        connectBtn.disabled = false;
        connectBtn.textContent = "Conectar";
      }
    }
  }

  // ── Brillo ───────────────────────────────────────────────────────────────
  async function adjustBrightness(delta) {
    if (brightBusy || !indicators.brightness_available) return;
    const cur = indicators.brightness_pct == null ? 50 : indicators.brightness_pct;
    // Piso 5% para evitar dejar pantallas OLED completamente negras.
    const pct = Math.max(5, Math.min(100, Math.round(cur + delta)));
    if (!isTauri) {
      indicators.brightness_pct = pct;
      renderBrightness();
      return;
    }
    invalidatePolls();
    brightBusy = true;
    renderBrightness();
    try {
      const res = await runTauri("set_brightness", { pct });
      const next = res == null ? null : clampPct(res);
      if (next != null) indicators.brightness_pct = next;
    } finally {
      invalidatePolls();
      brightBusy = false;
      renderBrightness();
    }
  }

  // ── Integración con app.js ───────────────────────────────────────────────
  function onTabChanged(tab) {
    if (tab === "system" && !suspended()) refreshAll();
  }

  function bindEvents() {
    byId("ctrl-status")?.addEventListener("click", openControllersModal);
    byId("btn-controllers")?.addEventListener("click", openControllersModal);
    document.querySelectorAll("#view-system [data-sys-tab]").forEach((btn) => {
      btn.addEventListener("click", () => setSystemPane(btn.dataset.sysTab));
    });
    byId("pill-net")?.addEventListener("click", () => openConnectivity("wifi"));
    byId("pill-bt")?.addEventListener("click", () => openConnectivity("bt"));
    byId("pill-bat")?.addEventListener("click", () => {
      if (!indicators.battery_available) return;
      const pct = indicators.battery_pct == null ? "—" : `${indicators.battery_pct}%`;
      notify(`Batería: ${pct}${indicators.battery_charging ? " · Cargando" : ""}`, 1700);
    });

    document.querySelectorAll('[data-action="close-controllers"]').forEach((el) => {
      el.addEventListener("click", () => closeControllersModal(true));
    });
    document.querySelectorAll('[data-action="close-wifi-pass"]').forEach((el) => {
      el.addEventListener("click", () => closeWifiPassModal(true));
    });

    byId("btn-connect-bt-pad")?.addEventListener("click", connectBluetoothFromModal);
    byId("btn-open-pepomote")?.addEventListener("click", () => {
      closeControllersModal(false);
      if (typeof onOpenPepoMote === "function") onOpenPepoMote();
    });
    byId("btn-bt-toggle")?.addEventListener("click", toggleBtPower);
    byId("btn-bt-scan")?.addEventListener("click", toggleBtScan);
    byId("btn-wifi-toggle")?.addEventListener("click", toggleWifiEnabled);
    byId("btn-wifi-scan")?.addEventListener("click", scanWifi);
    byId("btn-bright-down")?.addEventListener("click", () => adjustBrightness(-10));
    byId("btn-bright-up")?.addEventListener("click", () => adjustBrightness(10));

    document.addEventListener("sane-wizard-open-conn", (e) => {
      openConnectivity(e?.detail || "wifi");
    });

    byId("btn-wifi-pass-osk")?.addEventListener("click", () => {
      const input = byId("wifi-pass-input");
      if (!input || typeof osk?.show !== "function") return;
      osk.show(input, input.value, { mask: true, submitLabel: "Conectar" });
    });
    byId("btn-wifi-pass-connect")?.addEventListener("click", submitWifiPass);
    byId("wifi-pass-input")?.addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        submitWifiPass();
      }
    });
  }

  // ── Arranque ─────────────────────────────────────────────────────────────
  bindEvents();
  if (!isTauri) loadPreviewData();
  renderAll();
  if (isTauri && !suspended()) refreshAll();

  let pollTicks = 0;
  setInterval(() => {
    if (suspended()) return;
    pollTicks = (pollTicks + 1) % 3;
    if (bt.discovering || pollTicks === 0) refreshAll();
  }, 3000);

  return {
    refreshAll,
    onTabChanged,
    setSystemPane,
    onControllersChanged,
    openControllersModal,
    closeControllersModal,
    openConnectivity,
    openWifiPassModal,
    closeWifiPassModal,
    onWifiPassOskSubmit,
    getIndicators: () => ({ ...indicators }),
    adjustBrightness,
    identifyControllerByIndex: (index) => identifyController(index, controllers[index], null),
    connectBluetoothFromModal,
  };
}
