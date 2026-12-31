/**
 * sane-console - Overlay (menú rápido)
 */
import { $, call, invoke, isTauri, toast } from "../ipc.js";

export function createOverlayController({
  state, sfx, nav, getViews,
  onHideLaunchScreen, onToggleSfx, onCycleProfile, onToggleCursor,
  onCloseSession, onChangeMode,
} = {}) {
  const views = () => (typeof getViews === "function" ? getViews() : getViews) || {};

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
      focus($("overlay")?.querySelector(".ov-item"));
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
        if (a === "resume") { resumeFromOverlay(); return; }
        if (a === "sfx") { onToggleSfx?.(); return; }
        if (a === "sf-vol-down") { sfCmd("volume-down", "5"); return; }
        if (a === "sf-vol-up") { sfCmd("volume-up", "5"); return; }
        if (a === "rec-save") { call("sanerec_save_clip"); setOverlay(false); return; }
        if (a === "rec-toggle") { call("sanerec_toggle_record"); return; }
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
        setOverlay(false);
        if (a === "sf-toggle") sfCmd("play-pause");
        else if (a === "sf-next") sfCmd("next");
        else if (a === "profile") onCycleProfile?.();
        else if (a === "cursor") onToggleCursor?.();
        else if (a === "close-session") onCloseSession?.();
        else if (a === "mode-all") onChangeMode?.("all");
        else if (a === "suspend" || a === "reboot" || a === "poweroff" || a === "quit") {
          call("power_action", { action: a });
        }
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
    setOverlay, resumeFromOverlay, bindEvents,
  };
}
