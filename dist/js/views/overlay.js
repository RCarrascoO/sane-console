/**
 * sane-console - Overlay (drawer derecho 4 pestañas, paridad con overlay/shell.qml)
 */
import { $, call, invoke, isTauri, toast } from "../ipc.js";
import { formatPepoMotePlayer } from "./pepomote.js";

const OV_TABS = ["quick", "controllers", "media", "power"];

export function createOverlayController({
  state, sfx, nav, getViews, getConnectivity,
  onOpenTab, onHideLaunchScreen, onToggleSfx, onCycleProfile, onToggleCursor,
  onCloseSession, onChangeMode,
} = {}) {
  const views = () => (typeof getViews === "function" ? getViews() : getViews) || {};
  const connectivity = () => (typeof getConnectivity === "function" ? getConnectivity() : getConnectivity);

  const focus = (el) => {
    if (!el) return;
    if (nav?.focusEl) nav.focusEl(el);
    else {
      try { el.focus({ preventScroll: true }); } catch { el.focus(); }
    }
  };

  async function sfCmd(action, value) {
    const cmd = views().music?.sfCmd || views().sfCmd;
    if (cmd) return cmd(action, value);
    const args = value !== undefined ? { action, value: String(value) } : { action };
    const np = await call("spotifast_cmd", args);
    if (np) {
      state.sf = np;
      views().music?.renderSpotifast?.();
    }
  }

  async function vesktopCmd(action, extra = {}) {
    const cmd = views().voice?.vesktopCmd || views().vesktopCmd;
    if (cmd) return cmd(action, extra);
    const st = await call("vesktop_action", { action, ...extra });
    if (st) {
      state.vesktop = st;
      views().voice?.renderVesktop?.();
    }
  }

  function syncOverlaySessionUi() {
    const resumeBtn = document.querySelector('[data-ov="resume"]');
    if (resumeBtn) {
      resumeBtn.textContent = state.session ? `Volver a ${state.session.title}` : "Volver a consola";
    }
    $("ov-close-session")?.classList.toggle("hidden", !Boolean(state.session));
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

  function renderOverlayBrightness() {
    const ind = connectivity()?.getIndicators?.();
    const show = Boolean(ind?.brightness_available);
    const group = $("ov-bright-group");
    if (group) group.classList.toggle("hidden", !show);
    const pct = $("ov-bright-pct");
    if (pct) pct.textContent = ind?.brightness_pct == null ? "—" : `${Math.round(ind.brightness_pct)}%`;
  }

  function renderOverlayControllers() {
    const box = $("ov-controllers-list");
    if (!box) return;
    const list = Array.isArray(state.controllers) ? state.controllers : [];
    const players = Array.isArray(state.pepomote?.players) ? state.pepomote.players : [];
    box.innerHTML = "";
    if (!list.length && !players.length) {
      const empty = document.createElement("div");
      empty.className = "conn-empty";
      empty.textContent = "Sin mandos conectados — conecta por USB o Bluetooth";
      box.appendChild(empty);
    } else {
      for (let i = 0; i < Math.min(4, list.length); i++) {
        const c = list[i];
        const connRaw = String(c.connection || "").toLowerCase();
        const conn = connRaw === "usb" ? "USB" : connRaw === "bluetooth" ? "BT" : connRaw === "virtual" ? "Virtual" : "—";
        const pct = c.battery_pct == null ? null : Math.max(0, Math.min(100, Math.round(c.battery_pct)));
        const card = document.createElement("div");
        card.className = `ov-ctrl-card p${i + 1}`;
        const head = document.createElement("div");
        head.className = "ctrl-slot-head";
        const badge = document.createElement("span");
        badge.className = "ctrl-player-badge";
        badge.textContent = `P${i + 1}`;
        const connEl = document.createElement("span");
        connEl.className = "ctrl-conn-badge";
        connEl.textContent = conn;
        head.append(badge, connEl);

        const name = document.createElement("strong");
        name.className = "ov-ctrl-name";
        name.textContent = c.name || `Mando P${i + 1}`;

        const foot = document.createElement("div");
        foot.className = "ov-ctrl-foot";
        const bat = document.createElement("span");
        bat.className = "ov-ctrl-bat tabular-nums";
        bat.textContent = pct == null ? (conn === "USB" ? "USB · Conectado" : "Conectado") : `${pct}%${c.charging ? " · Cargando" : ""}`;
        const idBtn = document.createElement("button");
        idBtn.type = "button";
        idBtn.className = "ov-item ov-ctrl-id-btn";
        idBtn.dataset.ov = `identify-p${i}`;
        idBtn.textContent = "Identificar";
        idBtn.addEventListener("click", () => connectivity()?.identifyControllerByIndex?.(i));
        foot.append(bat, idBtn);
        card.append(head, name, foot);
        box.appendChild(card);
      }
    }

    if (players.length > 0) {
      const title = document.createElement("div");
      title.className = "ov-ctrl-section-title";
      title.textContent = "Móviles · PepoMote";
      box.appendChild(title);
      players.forEach((player) => {
        const p = player && typeof player === "object" ? player : {};
        const format = formatPepoMotePlayer(p, state.pepomote?.mode, players);
        const card = document.createElement("div");
        card.className = `ov-ctrl-card is-mobile${p.role === "nunchuk" ? " is-nunchuk" : ""}`;
        const badge = document.createElement("span");
        badge.className = `ctrl-player-badge tabular-nums${p.role === "nunchuk" ? " is-nunchuk" : ""}`;
        badge.textContent = format.badge;
        const name = document.createElement("strong");
        name.className = "ov-ctrl-name";
        name.textContent = p.name ? String(p.name) : "Móvil PepoMote";
        const role = document.createElement("span");
        role.className = "ov-ctrl-role";
        role.textContent = format.roleLabel;
        const meta = document.createElement("div");
        meta.className = "ov-ctrl-foot ov-ctrl-bat tabular-nums";
        const battery = p.battery_pct == null ? "—" : `${Math.round(Number(p.battery_pct))}%`;
        const rtt = p.rtt_ms == null ? "—" : `${Math.round(Number(p.rtt_ms))} ms`;
        meta.textContent = `${battery} · ${rtt}`;
        card.append(badge, name, role, meta);
        box.appendChild(card);
      });
    }
  }

  function setOverlayTab(tab, focusFirst = true) {
    const next = OV_TABS.includes(tab) ? tab : "quick";
    clearOvConfirm();
    state.overlayTab = next;
    document.querySelectorAll("[data-ov-tab]").forEach((btn) => {
      const on = btn.dataset.ovTab === next;
      btn.classList.toggle("active", on);
      btn.setAttribute("aria-selected", String(on));
    });
    document.querySelectorAll("[data-ov-pane]").forEach((pane) => {
      pane.classList.toggle("hidden", pane.dataset.ovPane !== next);
    });
    if (next === "controllers") {
      if (isTauri) {
        call("pepomote_status").then((res) => {
          if (res) {
            state.pepomote = res;
            renderOverlayControllers();
          }
        }).catch(() => {});
      }
      renderOverlayControllers();
    }
    if (next === "quick") renderOverlayBrightness();
    if (focusFirst) {
      const activePane = document.querySelector(`[data-ov-pane="${next}"]`);
      const first = activePane?.querySelector("button:not(:disabled):not(.hidden)");
      if (first) requestAnimationFrame(() => focus(first));
    }
  }

  function cycleTab(delta) {
    const idx = OV_TABS.indexOf(state.overlayTab || "quick");
    const next = OV_TABS[(idx + delta + OV_TABS.length) % OV_TABS.length];
    sfx?.move?.();
    setOverlayTab(next, true);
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

  function setOverlay(open, initialTab = "quick") {
    if (open && nav?.anyExtraModalOpen?.()) return;
    const wasOpen = state.overlayOpen;
    if (open && !wasOpen) sfx?.overlayOpen?.();
    else if (!open && wasOpen) sfx?.overlayClose?.();
    if (!open) clearOvConfirm();
    state.overlayOpen = open;
    if (open) onHideLaunchScreen?.();
    $("overlay")?.classList.toggle("hidden", !open);
    syncOverlaySessionUi();
    if (isTauri) invoke("set_overlay_open", { open }).catch(() => {});
    if (open) {
      refreshSysAudio();
      renderOverlayBrightness();
      renderOverlayControllers();
      setOverlayTab(initialTab, true);
    } else {
      nav?.focusPrimaryForTab?.();
    }
  }

  function resumeFromOverlay() {
    setOverlay(false);
    if (state.session) call("focus_game");
  }

  function bindEvents() {
    document.querySelectorAll('[data-action="close-overlay"]').forEach((el) =>
      el.addEventListener("click", () => setOverlay(false))
    );
    document.querySelectorAll("[data-ov-tab]").forEach((btn) =>
      btn.addEventListener("click", () => setOverlayTab(btn.dataset.ovTab, true))
    );
    document.querySelectorAll("[data-ov]").forEach((b) => {
      b.addEventListener("click", async () => {
        const a = b.dataset.ov;
        if (state.ovPendingConfirm && state.ovPendingConfirm !== a) clearOvConfirm();
        if (a === "close-session" || a === "suspend" || a === "reboot" || a === "poweroff") {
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
        // Acciones que cierran el overlay
        if (a === "resume") { resumeFromOverlay(); return; }
        if (a === "rec-save") { call("sanerec_save_clip"); setOverlay(false); return; }
        if (a === "open-controllers") {
          setOverlay(false);
          connectivity()?.openControllersModal?.();
          return;
        }
        if (a === "pepomote") {
          setOverlay(false);
          views().pepomote?.open?.();
          return;
        }
        if (a === "vk-main") {
          if (state.vesktop?.in_voice) {
            vesktopCmd("disconnect");
          } else {
            setOverlay(false);
            onOpenTab?.("voice");
          }
          return;
        }
        if (a === "close-session") { setOverlay(false); onCloseSession?.(); return; }
        if (a === "mode-all") { setOverlay(false); onChangeMode?.("all"); return; }
        if (a === "suspend" || a === "reboot" || a === "poweroff" || a === "quit") {
          setOverlay(false);
          call("power_action", { action: a });
          return;
        }
        // Acciones en vivo (NO cierran el overlay)
        if (a === "sfx") { onToggleSfx?.(); return; }
        if (a === "profile") { onCycleProfile?.(); return; }
        if (a === "cursor") { onToggleCursor?.(); return; }
        if (a === "bright-down" || a === "bright-up") {
          await connectivity()?.adjustBrightness?.(a === "bright-up" ? 10 : -10);
          renderOverlayBrightness();
          return;
        }
        if (a === "sf-prev") { sfCmd("previous"); return; }
        if (a === "sf-toggle") { sfCmd("play-pause"); return; }
        if (a === "sf-next") { sfCmd("next"); return; }
        if (a === "sf-vol-down") { sfCmd("volume-down", "5"); return; }
        if (a === "sf-vol-up") { sfCmd("volume-up", "5"); return; }
        if (a === "rec-toggle") { call("sanerec_toggle_record"); return; }
        if (a === "rec-replay-toggle") {
          const res = await call("sanerec_toggle_replay");
          if (res?.status) { state.rec = res.status; views().clips?.renderSanerecStatus?.(); }
          if (res?.message) toast(res.message);
          return;
        }
        if (a === "rec-toggle-desktop") {
          const res = await call("sanerec_set_capture_desktop", { enabled: !(state.rec?.capture_desktop !== false) });
          if (res?.status) { state.rec = res.status; views().clips?.renderSanerecStatus?.(); }
          if (res?.message) toast(res.message);
          return;
        }
        if (a === "rec-toggle-mic") {
          const res = await call("sanerec_set_capture_mic", { enabled: !state.rec?.capture_mic });
          if (res?.status) { state.rec = res.status; views().clips?.renderSanerecStatus?.(); }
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
        if (a === "vk-mute") { vesktopCmd("toggle_mute"); return; }
        if (a === "vk-deaf") { vesktopCmd("toggle_deafen"); return; }
      });
    });

    document.addEventListener("click", (e) => {
      if (!state.ovPendingConfirm) return;
      const ovBtn = e.target instanceof Element ? e.target.closest("[data-ov]") : null;
      if (!ovBtn || ovBtn.dataset.ov !== state.ovPendingConfirm) clearOvConfirm();
    });
    window.addEventListener("focusin", (e) => {
      const t = e.target;
      if (state.ovPendingConfirm && (!(t instanceof Element) || t.closest("[data-ov]")?.dataset.ov !== state.ovPendingConfirm)) {
        clearOvConfirm();
      }
    });
  }

  return {
    syncOverlaySessionUi, clearOvConfirm, renderSysAudioOverlay, refreshSysAudio,
    renderOverlayControllers, renderOverlayBrightness,
    setOverlayTab, cycleTab, setOverlay, resumeFromOverlay, bindEvents,
  };
}
