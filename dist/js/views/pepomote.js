/**
 * sane-console - pepomote.js
 * Modal de emparejamiento PepoMote: QR + PIN, modo universal/Wii y APK oficial.
 */

import { $, call as ipcCall, toast as ipcToast } from "../ipc.js";

export function formatPepoMotePlayer(player, mode, allPlayers) {
  const list = Array.isArray(allPlayers) ? allPlayers : [];
  const wiimotes = list.filter((p) => p && p.role !== "nunchuk").sort((a, b) => (Number(a.slot) || 0) - (Number(b.slot) || 0));
  const nunchuks = list.filter((p) => p && p.role === "nunchuk").sort((a, b) => (Number(b.slot) || 0) - (Number(a.slot) || 0));
  const rawMode = String(mode || "").toLowerCase();
  const isNunchuk = player?.role === "nunchuk";
  if (rawMode === "gamepad") {
    if (isNunchuk) return { badge: "NC", roleLabel: "Nunchuk (solo Wii)" };
    const i = Math.max(0, wiimotes.findIndex((p) => Number(p.slot) === Number(player?.slot)));
    return { badge: `M${i + 1}`, roleLabel: "Mando universal" };
  }
  if (isNunchuk) {
    const k = nunchuks.findIndex((p) => Number(p.slot) === Number(player?.slot));
    if (k >= 0 && k < wiimotes.length) return { badge: `NC${k + 1}`, roleLabel: `Nunchuk de J${k + 1}` };
    return { badge: "NC", roleLabel: "Nunchuk (esperando Wiimote)" };
  }
  const i = Math.max(0, wiimotes.findIndex((p) => Number(p.slot) === Number(player?.slot)));
  if (player?.own_nunchuk) return { badge: `J${i + 1}`, roleLabel: "Wiimote + Nunchuk" };
  if (i < nunchuks.length) return { badge: `J${i + 1}`, roleLabel: "Wiimote (con Nunchuk móvil)" };
  return { badge: `J${i + 1}`, roleLabel: "Wiimote" };
}

export function createPepoMoteView({ state, call, toast, sfx, nav, onPrelaunchReady, onPrelaunchPhysical, onStatusChange }) {
  const invokeCall = typeof call === "function" ? call : ipcCall;
  const notify = typeof toast === "function" ? toast : ipcToast;

  let pollTimer = null;
  let savedFocus = null;
  let currentPrelaunchGame = null;
  let apkViewOpen = false;
  let isOpen = false;
  let bound = false;
  let lastPairSvg = "";
  let lastApkSvg = "";

  function focusButton(el) {
    if (!el) return;
    if (typeof nav?.focusEl === "function") {
      nav.focusEl(el);
      return;
    }
    try {
      el.focus({ preventScroll: true });
    } catch {
      try { el.focus(); } catch {}
    }
  }

  function safeSvg(svg) {
    if (typeof svg !== "string") return "";
    const trimmed = svg.trim();
    if (!trimmed.startsWith("<svg ") && !trimmed.startsWith("<svg>") && !trimmed.startsWith("<svg\n") && !trimmed.startsWith("<svg\r")) return "";
    const lower = trimmed.toLowerCase();
    if (lower.includes("<script") || lower.includes("javascript:") || /\son[a-z]+\s*=/i.test(trimmed)) return "";
    return trimmed;
  }

  function setQr(box, svg, cacheKey) {
    if (!box) return;
    const safe = safeSvg(svg);
    if (safe) {
      const cached = cacheKey === "apk" ? lastApkSvg : lastPairSvg;
      if (cached !== safe) {
        box.innerHTML = safe;
        if (cacheKey === "apk") lastApkSvg = safe;
        else lastPairSvg = safe;
      }
      return;
    }
    if (!box.querySelector("svg") && box.textContent !== "Generando QR…") {
      box.textContent = "Generando QR…";
    }
  }

  function applyMode(modeValue) {
    const raw = String(modeValue || "").toLowerCase();
    const isDolphin = raw.includes("dolphin") || raw.includes("wii");
    const gamepadBtn = $("pm-mode-gamepad");
    const dolphinBtn = $("pm-mode-dolphin");
    if (gamepadBtn) {
      gamepadBtn.classList.toggle("active", !isDolphin);
      gamepadBtn.setAttribute("aria-pressed", String(!isDolphin));
    }
    if (dolphinBtn) {
      dolphinBtn.classList.toggle("active", isDolphin);
      dolphinBtn.setAttribute("aria-pressed", String(isDolphin));
    }
  }

  function render(status) {
    const s = status && typeof status === "object" ? status : (state?.pepomote && typeof state.pepomote === "object" ? state.pepomote : {});
    if (state && status && typeof status === "object") state.pepomote = status;

    setQr($("pm-qr-box"), s.pair_qr_svg ?? s.qr_svg, "pair");
    setQr($("pm-apk-qr-box"), s.apk_qr_svg, "apk");

    const pinRaw = s.pair_code ?? s.pin ?? s.pin_code ?? s.pairing_pin ?? s.code ?? "";
    let pinText = pinRaw === "" || pinRaw == null ? "----" : String(pinRaw);
    if (/^\d+$/.test(pinText) && pinText.length < 4) pinText = pinText.padStart(4, "0");
    const pinEl = $("pm-pin-code");
    if (pinEl) pinEl.textContent = pinText;

    let endpoint = typeof s.endpoint === "string" ? s.endpoint.trim() : "";
    if (!endpoint && s.host) endpoint = s.port ? `${s.host}:${s.port}` : String(s.host);
    if (!endpoint && s.address) endpoint = String(s.address);
    const endpointEl = $("pm-endpoint");
    if (endpointEl) endpointEl.textContent = endpoint;

    const players = Array.isArray(s.players) ? s.players : [];
    const pill = $("pm-status-pill");
    if (pill) {
      let pillText = "Esperando móvil";
      let pillClass = "is-waiting";
      const rawState = String(s.state || "").toLowerCase();
      if (s.error || rawState.includes("error")) {
        pillText = "Error";
        pillClass = "is-error";
      } else if (s.installed === false || s.available === false || rawState.includes("not_installed") || rawState.includes("missing")) {
        pillText = "No instalado";
        pillClass = "is-error";
      } else if (players.length > 0 || s.connected === true || rawState.includes("connected")) {
        pillText = "Conectado";
        pillClass = "is-connected";
      }
      pill.textContent = pillText;
      pill.classList.remove("is-connected", "is-waiting", "is-error");
      pill.classList.add(pillClass);
    }

    const list = $("pm-players-list");
    if (list) {
      list.textContent = "";
      if (!players.length) {
        const empty = document.createElement("div");
        empty.className = "pm-players-empty";
        empty.textContent = "Sin móviles conectados";
        list.appendChild(empty);
      } else {
        players.forEach((player, index) => {
          const p = player && typeof player === "object" ? player : {};
          const slotNum = Number(p.slot);
          const slot = Number.isFinite(slotNum) && slotNum >= 0 ? Math.floor(slotNum) : index;
          const format = formatPepoMotePlayer(p, s.mode, players);
          const row = document.createElement("div");
          row.className = "pm-player-row";

          const badge = document.createElement("span");
          badge.className = `pm-player-slot tabular-nums${p.role === "nunchuk" ? " is-nunchuk" : ""}`;
          badge.textContent = format.badge;

          const name = document.createElement("span");
          name.className = "pm-player-name";
          name.textContent = p.name ? String(p.name) : `Móvil ${slot + 1}`;

          const metaParts = [];
          if (p.battery_pct != null && p.battery_pct !== "") metaParts.push(`${p.battery_pct}%`);
          if (p.rtt_ms != null && p.rtt_ms !== "") metaParts.push(`${Math.round(Number(p.rtt_ms))} ms`);
          metaParts.unshift(format.roleLabel);
          const meta = document.createElement("small");
          meta.className = "pm-player-meta tabular-nums";
          meta.textContent = metaParts.join(" · ");

          row.append(badge, name, meta);
          list.appendChild(row);
        });
      }
    }

    applyMode(s.mode ?? s.input_mode ?? "");
  }

  function stopPolling() {
    if (pollTimer != null) {
      clearInterval(pollTimer);
      pollTimer = null;
    }
  }

  function startPolling() {
    stopPolling();
    pollTimer = setInterval(() => { refresh(); }, 1200);
  }

  function readyIfPrelaunch(status) {
    if (!currentPrelaunchGame || !Array.isArray(status?.players) || status.players.length === 0) return false;
    const game = currentPrelaunchGame;
    close(false);
    onPrelaunchReady?.(game);
    return true;
  }

  async function fetchStatus() {
    try {
      const res = await invokeCall("pepomote_status");
      if (res && typeof res === "object") {
        if (state) state.pepomote = res;
        render(res);
        onStatusChange?.(res);
        return res;
      }
      return null;
    } catch (err) {
      render({ error: err?.message ? String(err.message) : String(err) });
      return null;
    }
  }

  async function refresh() {
    const status = await fetchStatus();
    if (isOpen) readyIfPrelaunch(status);
    return status;
  }

  function prelaunchText(game) {
    const title = typeof game === "string" ? game : typeof game?.title === "string" ? game.title : "";
    return title
      ? `Empareja tu móvil para ${title} o continúa con mando físico`
      : "Empareja tu móvil o continúa con mando físico";
  }

  async function open({ prelaunchGame = null } = {}) {
    const modal = $("pepomote-modal");
    if (!modal) return;
    if (!isOpen) {
      const active = document.activeElement;
      savedFocus = active && active !== document.body ? active : null;
    }
    currentPrelaunchGame = prelaunchGame ?? null;
    isOpen = true;
    apkViewOpen = false;
    if (state) state.pepomoteModalOpen = true;

    $("pm-view-pair")?.classList.remove("hidden");
    $("pm-view-apk")?.classList.add("hidden");
    $("pm-prelaunch-actions")?.classList.toggle("hidden", currentPrelaunchGame == null);
    const sub = $("pm-sub");
    if (sub) sub.textContent = currentPrelaunchGame != null ? prelaunchText(currentPrelaunchGame) : "Escanea con la app oficial de PepoMote";

    modal.classList.remove("hidden");
    sfx?.overlayOpen?.();
    focusButton(currentPrelaunchGame != null ? $("btn-pm-continue-physical") : $("pm-mode-gamepad") || $("btn-pm-show-apk"));

    let status = await fetchStatus();
    if (!isOpen) return;
    if (readyIfPrelaunch(status)) return;

    const running = status?.running ?? status?.is_running;
    if (running !== true) {
      try { await invokeCall("pepomote_start"); } catch {}
      if (!isOpen) return;
      status = await fetchStatus();
      if (readyIfPrelaunch(status)) return;
    }
    startPolling();
  }

  function close(restoreFocus = true) {
    const wasOpen = isOpen || Boolean(state?.pepomoteModalOpen);
    stopPolling();
    isOpen = false;
    apkViewOpen = false;
    if (state) state.pepomoteModalOpen = false;
    $("pepomote-modal")?.classList.add("hidden");
    const focusTarget = savedFocus;
    savedFocus = null;
    currentPrelaunchGame = null;
    if (!wasOpen) return;
    sfx?.overlayClose?.();
    if (restoreFocus && focusTarget && focusTarget.isConnected !== false) focusButton(focusTarget);
  }

  function showApkView(show) {
    apkViewOpen = Boolean(show);
    $("pm-view-pair")?.classList.toggle("hidden", apkViewOpen);
    $("pm-view-apk")?.classList.toggle("hidden", !apkViewOpen);
    focusButton(apkViewOpen ? $("btn-pm-back-pair") : $("btn-pm-show-apk"));
  }

  function isApkViewOpen() {
    return apkViewOpen;
  }

  async function setMode(mode) {
    applyMode(mode);
    let res = null;
    try {
      res = await invokeCall("pepomote_set_mode", { mode });
    } catch {
      res = null;
    }
    if (res && typeof res === "object") {
      if (state) state.pepomote = res;
      render(res);
      onStatusChange?.(res);
      readyIfPrelaunch(res);
      if (typeof res.message === "string" && res.message) notify?.(res.message);
    }
  }

  function bindEvents() {
    if (bound) return;
    bound = true;
    document.querySelectorAll('[data-action="close-pepomote"]').forEach((el) =>
      el.addEventListener("click", () => close(true))
    );
    $("btn-pm-show-apk")?.addEventListener("click", () => showApkView(true));
    $("btn-pm-back-pair")?.addEventListener("click", () => showApkView(false));
    $("pm-mode-gamepad")?.addEventListener("click", () => { setMode("gamepad"); });
    $("pm-mode-dolphin")?.addEventListener("click", () => { setMode("dolphin"); });
    $("btn-pm-continue-physical")?.addEventListener("click", () => {
      const game = currentPrelaunchGame;
      close(true);
      onPrelaunchPhysical?.(game);
    });
    $("btn-pm-cancel-launch")?.addEventListener("click", () => close(true));
  }

  return { open, close, render, refresh, showApkView, isApkViewOpen, bindEvents };
}
