/**
 * sane-console - Sistema (perfiles, modos, actualizaciones, energía, sonidos)
 */
import { $, call, captureFocus, invoke, isTauri, restoreFocus, toast } from "../ipc.js";
import { PREVIEW_APP_UPDATE, PREVIEW_UPDATES } from "../state.js";

const UPDATE_LOG_MAX_LINES = 180;
const OLED_STORAGE_KEY = "sane-oled-mode";

const PROFILE_ICONS = {
  pc: '<svg class="icon-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="2" y="3" width="20" height="14" rx="2"/><line x1="8" y1="21" x2="16" y2="21"/><line x1="12" y1="17" x2="12" y2="21"/></svg>',
  tv: '<svg class="icon-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="2" y="4" width="20" height="14" rx="2"/><line x1="7" y1="21" x2="17" y2="21"/></svg>',
  mobile: '<svg class="icon-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="6" y="2" width="12" height="20" rx="2.5"/><line x1="12" y1="18" x2="12.01" y2="18"/></svg>',
};

const SFX_ICON_ON = '<svg class="icon-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>';
const SFX_ICON_OFF = '<svg class="icon-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><line x1="22" y1="9" x2="16" y2="15"/><line x1="16" y1="9" x2="22" y2="15"/></svg>';

export function createSystemController({ state, sfx, osk, nav, getWizard, getConnectivity, getViews, onSetTab } = {}) {
  let sysPowerPending = "";
  let sysPowerTimer = null;
  let navFocusTimer = null;
  let notifiedAppVersion = "";
  let appChecking = false;

  const focus = (el) => {
    if (!el) return;
    if (nav?.focusEl) nav.focusEl(el);
    else {
      try { el.focus({ preventScroll: true }); } catch { el.focus(); }
    }
  };
  const wizard = () => (typeof getWizard === "function" ? getWizard() : getWizard);
  const connectivity = () => (typeof getConnectivity === "function" ? getConnectivity() : getConnectivity);
  const views = () => (typeof getViews === "function" ? getViews() : getViews) || {};

  function renderDolphinEasy() {
    const info = state.dolphinEasy;
    const statusEl = $("emu-dolphin-status");
    const installBtn = $("btn-emu-dolphin-install");
    const dirsEl = $("emu-dolphin-dirs");
    if (!statusEl) return;
    if (!info) {
      statusEl.textContent = "Dolphin: no comprobado";
      installBtn?.classList.add("hidden");
      return;
    }
    if (info.installed) {
      const kind = info.install_kind === "flatpak" ? "Flatpak" : "Nativo";
      statusEl.textContent = `Dolphin: ${kind} · ${info.game_count || 0} juego(s)`;
      installBtn?.classList.add("hidden");
    } else {
      statusEl.textContent = info.flatpak_available
        ? "Dolphin: no instalado (listo para Flatpak)"
        : "Dolphin: no instalado (instala dolphin-emu)";
      installBtn?.classList.toggle("hidden", !info.flatpak_available);
    }
    if (dirsEl) {
      dirsEl.textContent = "";
      const dirs = Array.isArray(info.rom_dirs) ? info.rom_dirs : [];
      if (!dirs.length) {
        const empty = document.createElement("small");
        empty.className = "clip-modal-meta";
        empty.textContent = "Sin carpetas de ROMs configuradas";
        dirsEl.appendChild(empty);
      } else {
        dirs.forEach((d) => {
          const item = document.createElement("div");
          item.className = "emu-dir-item";
          item.textContent = d;
          dirsEl.appendChild(item);
        });
      }
    }
  }

  function renderArtworkStatus() {
    const el = $("art-status");
    if (!el) return;
    const st = state.artwork || {};
    el.textContent = `GameTDB (Wii/GC) + SteamGridDB: Activo${st.steamgriddb_configured ? " (API v2)" : " (público)"}${st.cached_count ? ` · ${st.cached_count} en caché` : ""}`;
  }

  async function refreshArtworkStatus() {
    const st = await call("artwork_status");
    if (st) state.artwork = st;
    renderArtworkStatus();
  }

  async function refreshDolphinEasy() {
    if (!isTauri) {
      renderDolphinEasy();
      return;
    }
    const info = await call("dolphin_easy_status");
    if (info && typeof info === "object") {
      state.dolphinEasy = info;
      renderDolphinEasy();
    }
  }

  function renderProfile() {
    const p = state.profile === "tv" || state.profile === "mobile" ? state.profile : "pc";
    state.profile = p;
    document.documentElement.dataset.profile = p;
    document.body.dataset.profile = p;
    const label = p === "tv" ? "TV" : p === "mobile" ? "Portátil" : "Monitor";
    if ($("txt-profile")) $("txt-profile").textContent = label;
    if ($("ico-profile")) $("ico-profile").innerHTML = PROFILE_ICONS[p];
    if ($("ov-profile")) $("ov-profile").textContent = label;
    document.querySelectorAll("#view-system [data-profile]").forEach((b) => {
      b.classList.toggle("active", b.dataset.profile === p);
    });
  }

  function renderOledUi() {
    const on = Boolean(state.oledMode);
    document.documentElement.dataset.oled = on ? "true" : "false";
    const btn = $("btn-sys-oled");
    if (btn) {
      btn.textContent = on ? "Modo OLED (negro puro): ON" : "Modo OLED (negro puro): OFF";
      btn.setAttribute("aria-pressed", String(on));
      btn.classList.toggle("active", on);
    }
    const check = $("wizard-oled-mode");
    if (check) check.checked = on;
  }

  function initOledMode() {
    let on = false;
    try { on = localStorage.getItem(OLED_STORAGE_KEY) === "1"; } catch {}
    state.oledMode = on;
    renderOledUi();
  }

  function toggleOledMode() {
    state.oledMode = !state.oledMode;
    try { localStorage.setItem(OLED_STORAGE_KEY, state.oledMode ? "1" : "0"); } catch {}
    renderOledUi();
    toast(`Modo OLED: ${state.oledMode ? "ON" : "OFF"}`);
  }

  function renderLibraryStats() {
    const box = $("sys-library-stats");
    if (!box) return;
    const games = Array.isArray(state.games) ? state.games : [];
    const counts = { steam: 0, dolphin: 0, epic: 0, custom: 0 };
    for (const g of games) {
      if (g?.source && counts[g.source] !== undefined) counts[g.source] += 1;
    }
    box.textContent = `${games.length} juegos en total · Steam: ${counts.steam} · Dolphin: ${counts.dolphin} · Epic: ${counts.epic} · Personalizados: ${counts.custom}`;
  }

  function renderModes() {
    const env = wizard()?.getEnvReport?.();
    const supports = env?.backend ? Boolean(env.backend.supports_modes) : true;
    const grid = $("sys-modes-grid");
    const fallback = $("sys-modes-fallback");
    const fallbackText = $("sys-modes-fallback-text");
    if (grid) grid.classList.toggle("hidden", !supports);
    if (fallback) fallback.classList.toggle("hidden", supports);
    if (fallbackText && env?.backend) {
      fallbackText.textContent = `${env.backend.label || "Este entorno"} no soporta el cambio automático de modos. Puedes salir al escritorio desde el menú rápido.`;
    }
    const allBtn = $("overlay-mode-all");
    if (allBtn) allBtn.textContent = supports ? "Cambiar a Escritorio" : "Salir al escritorio";
    document.querySelectorAll("#view-system [data-mode]").forEach((b) => {
      b.classList.toggle("active", supports && b.dataset.mode === state.mode);
      b.disabled = !supports;
    });
  }

  async function changeMode(mode) {
    toast(`Cambiando a ${mode}...`);
    const res = await call("switch_mode", { mode, profile: state.profile });
    if (res) {
      state.mode = res.mode;
      state.profile = res.profile;
      renderModes();
      renderProfile();
      if (isTauri) connectivity()?.refreshAll?.();
      if (mode === "gaming") onSetTab?.("games");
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

  function syncUpdatesBadge() {
    const u = state.updates || {};
    const au = state.appUpdate || {};
    const sysCount = u.available !== false ? Number(u.total || 0) : 0;
    const hasApp = Boolean(au.update_available);
    $("dock-dot-updates")?.classList.toggle("hidden", sysCount === 0 && !hasApp);
  }

  function renderUpdates() {
    const pane = $("sys-pane-updates");
    const listEl = $("upd-list");
    const captured = captureFocus(pane) || captureFocus(listEl);
    try {
      const u = state.updates || {};
      const available = u.available !== false;
      const total = Number(u.total || 0);
      const pill = $("pill-updates");
      const pillTxt = $("pill-updates-txt");
      if (pill && pillTxt) {
        pill.classList.toggle("hidden", !available || total === 0);
        pillTxt.textContent = String(total);
      }
      syncUpdatesBadge();

      const titleEl = $("upd-title");
      const subEl = $("upd-sub");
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
    } finally {
      restoreFocus(pane, captured, [listEl, $("btn-upd-launch")], [], focus);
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

  function renderAppUpdate() {
    const card = $("app-upd-card");
    if (!card) return;
    const captured = captureFocus(card);
    try {
      const au = state.appUpdate || {};
      const titleEl = $("app-upd-title");
      const subEl = $("app-upd-sub");
      const notesEl = $("app-upd-notes");
      const checkBtn = $("btn-app-upd-check");
      const installBtn = $("btn-app-upd-install");

      if (titleEl) {
        if (au.update_available && au.latest_version) {
          titleEl.textContent = `Nueva versión v${au.latest_version}`;
        } else if (au.current_version) {
          titleEl.textContent = `sane-console v${au.current_version}`;
        } else {
          titleEl.textContent = "sane-console";
        }
      }

      if (subEl) {
        let msg = "";
        if (au.update_available) {
          msg = `Actual: v${au.current_version} · Disponible: v${au.latest_version}`;
        } else if (au.error) {
          msg = `v${au.current_version || "?"} · ${au.error}`;
        } else {
          msg = `v${au.current_version || "?"} · Al día`;
        }
        if (au.install_hint) msg += ` · ${au.install_hint}`;
        subEl.textContent = msg;
      }

      if (checkBtn) checkBtn.disabled = appChecking || Boolean(state.appUpdating);
      if (installBtn) {
        installBtn.classList.toggle("hidden", !(Boolean(au.update_available && au.can_self_update)));
        installBtn.disabled = Boolean(state.appUpdating);
      }
      if (notesEl) {
        const showNotes = Boolean(au.update_available && au.notes);
        notesEl.classList.toggle("hidden", !showNotes);
        notesEl.textContent = showNotes ? String(au.notes) : "";
      }

      syncUpdatesBadge();

      if (au.update_available && au.latest_version && au.latest_version !== notifiedAppVersion) {
        notifiedAppVersion = au.latest_version;
        toast(`Nueva versión de sane-console disponible (v${au.latest_version})`, 4200);
      }
    } finally {
      restoreFocus(card, captured, [$("btn-app-upd-install"), $("btn-app-upd-check")], [], focus);
    }
  }

  async function refreshAppUpdate(force = false) {
    if (!isTauri) {
      state.appUpdate = { ...PREVIEW_APP_UPDATE };
      renderAppUpdate();
      if (force) toast("sane-console al día (preview)");
      return;
    }
    appChecking = true;
    renderAppUpdate();
    try {
      const st = await call("app_update_check", { force });
      if (st) {
        state.appUpdate = st;
        if (force) {
          if (st.error) toast(st.error, 4000);
          else if (st.update_available) toast(`Disponible v${st.latest_version}`);
          else toast("sane-console está al día");
        }
      }
    } finally {
      appChecking = false;
      renderAppUpdate();
    }
  }

  function handleAppUpdateProgress(payload) {
    if (!payload) return;
    const progressEl = $("app-upd-progress");
    const stageEl = $("app-upd-stage");
    const pctEl = $("app-upd-pct");
    const barEl = $("app-upd-bar");
    if (progressEl) progressEl.classList.remove("hidden");
    const pct = Math.max(0, Math.min(100, Number(payload.percent ?? 0)));
    if (stageEl) stageEl.textContent = payload.stage || "Actualizando…";
    if (pctEl) pctEl.textContent = `${pct}%`;
    if (barEl) barEl.style.width = `${pct}%`;

    if (payload.done && !payload.ok) {
      state.appUpdating = false;
      renderAppUpdate();
      if (payload.error) toast(String(payload.error), 4500);
    }
    if (payload.done && payload.ok && payload.restarting) {
      toast("Actualizado. Reiniciando sane-console…");
    }
  }

  async function installAppUpdate() {
    if (!isTauri) { toast("[preview] app_update_install"); return; }
    if (state.appUpdating || !state.appUpdate?.can_self_update || !state.appUpdate?.update_available) return;
    state.appUpdating = true;
    renderAppUpdate();
    const progressEl = $("app-upd-progress");
    const stageEl = $("app-upd-stage");
    const pctEl = $("app-upd-pct");
    const barEl = $("app-upd-bar");
    if (progressEl) progressEl.classList.remove("hidden");
    if (stageEl) stageEl.textContent = "Preparando actualización…";
    if (pctEl) pctEl.textContent = "0%";
    if (barEl) barEl.style.width = "0%";
    try {
      await invoke("app_update_install");
    } catch (err) {
      state.appUpdating = false;
      renderAppUpdate();
      toast(String(err || "Error al actualizar sane-console"), 4500);
    }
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
    sfx?.overlayOpen?.();
    requestAnimationFrame(() =>
      focus(needSudo ? $("upd-pass-input") : $("btn-upd-start"))
    );
  }

  function closeUpdateModal(restoreFocusFlag = true) {
    if (state.updating || !state.updateModalOpen) return;
    state.updateModalOpen = false;
    $("update-modal").classList.add("hidden");
    sfx?.overlayClose?.();
    if (restoreFocusFlag) requestAnimationFrame(() => focus($("btn-upd-launch")));
  }

  async function startNativeUpdate() {
    if (state.updating) return;
    const pw = $("upd-pass-input").value || "";
    if (state.updateNeedsSudo && !pw) {
      $("upd-auth-error").textContent = "Ingresa tu contraseña sudo (o pulsa Teclado en pantalla).";
      $("upd-auth-error").classList.remove("hidden");
      focus($("upd-pass-input"));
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
      const res = await call("updates_run_native", {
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

  function renderSfxUi() {
    const muted = Boolean(sfx?.isMuted?.());
    const on = !muted;
    const iconBtn = $("btn-sfx");
    if (iconBtn) {
      iconBtn.innerHTML = muted ? SFX_ICON_OFF : SFX_ICON_ON;
      iconBtn.classList.toggle("muted", muted);
      iconBtn.title = muted ? "Sonidos: OFF" : "Sonidos: ON";
      iconBtn.setAttribute("aria-label", muted ? "Activar sonidos" : "Silenciar sonidos");
    }
    const sysBtn = $("btn-sys-sfx");
    if (sysBtn) {
      sysBtn.textContent = muted ? "Sonidos de interfaz: OFF" : "Sonidos de interfaz: ON";
      sysBtn.setAttribute("aria-pressed", String(on));
      sysBtn.classList.toggle("active", on);
    }
    const ovSpan = $("ov-sfx");
    if (ovSpan) ovSpan.textContent = muted ? "Sonidos UI: OFF" : "Sonidos UI: ON";
  }

  function toggleSfxMute() {
    const muted = sfx.toggleMute();
    renderSfxUi();
    if (isTauri) call("sfx_set_muted", { muted });
    toast(`Sonidos: ${muted ? "OFF" : "ON"}`);
  }

  async function refreshVesktopStatus() {
    const st = await call("vesktop_status");
    if (st) state.vesktop = st;
  }

  function bindEvents() {
    document.addEventListener("sane-env-report", () => renderModes());
    document.addEventListener("sane-sys-pane-changed", clearSysPowerConfirm);
    window.addEventListener("focusin", (e) => {
      if (!sysPowerPending) return;
      const t = e.target;
      if (!(t instanceof Element) || !t.closest(`#view-system [data-power="${sysPowerPending}"]`)) {
        clearSysPowerConfirm();
      }
    });

    document.querySelectorAll("#view-system [data-mode]").forEach((b) =>
      b.addEventListener("click", () => changeMode(b.dataset.mode))
    );
    document.querySelectorAll("#view-system [data-profile]").forEach((b) =>
      b.addEventListener("click", () => changeProfile(b.dataset.profile))
    );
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

    $("btn-sys-oled")?.addEventListener("click", toggleOledMode);
    $("btn-sys-sfx")?.addEventListener("click", toggleSfxMute);
    document.querySelectorAll(".settings-nav-item[data-sys-tab]").forEach((btn) => {
      btn.addEventListener("focus", () => {
        clearTimeout(navFocusTimer);
        navFocusTimer = setTimeout(() => {
          connectivity()?.setSystemPane?.(btn.dataset.sysTab);
        }, 150);
      });
    });
    const settingsNav = document.querySelector(".settings-nav");
    settingsNav?.addEventListener("focusout", (e) => {
      if (!settingsNav.contains(e.relatedTarget)) {
        clearTimeout(navFocusTimer);
      }
    });
    $("btn-pepomote")?.addEventListener("click", () => {
      views().pepomote?.open?.();
    });
    $("btn-emu-dolphin-install")?.addEventListener("click", async () => {
      const btn = $("btn-emu-dolphin-install");
      if (btn) btn.disabled = true;
      toast("Instalando Dolphin (Flatpak)…", 4500);
      try {
        const info = await call("dolphin_easy_install");
        if (info) {
          state.dolphinEasy = info;
          renderDolphinEasy();
          toast(info.installed ? "Dolphin listo para usar." : "No se completó la instalación de Dolphin.");
        }
      } finally {
        if (btn) btn.disabled = false;
      }
    });
    $("btn-emu-dolphin-osk")?.addEventListener("click", () => {
      const input = $("emu-dolphin-dir-input");
      if (input) osk?.show?.(input, input.value, { submitLabel: "Listo" });
    });
    $("btn-emu-dolphin-add-dir")?.addEventListener("click", async () => {
      const input = $("emu-dolphin-dir-input");
      const dirPath = input?.value?.trim() || "";
      if (!dirPath) {
        toast("Escribe la ruta de tu carpeta de ROMs.");
        return;
      }
      const info = await call("dolphin_add_rom_dir", { dirPath });
      if (info) {
        state.dolphinEasy = info;
        renderDolphinEasy();
        if (input) input.value = "";
        const games = await call("list_games");
        if (Array.isArray(games)) {
          state.games = games;
          views().games?.initFavorites?.();
          views().games?.renderShelf?.();
          views().games?.renderHero?.();
          views().games?.renderAllGamesGrid?.();
          renderLibraryStats();
        }
        toast(`Carpeta añadida · ${info.game_count || 0} juego(s) en Dolphin`);
        call("artwork_fetch_missing", { force: false });
      }
    });
    $("btn-sgdb-osk")?.addEventListener("click", () => {
      osk?.show?.($("sgdb-key-input"), $("sgdb-key-input")?.value || "", { mask: true, submitLabel: "Listo" });
    });
    $("btn-sgdb-save")?.addEventListener("click", async () => {
      const apiKey = $("sgdb-key-input")?.value?.trim() || "";
      const st = await call("artwork_set_sgdb_key", { apiKey });
      if (st) {
        state.artwork = st;
        const input = $("sgdb-key-input");
        if (input) input.value = "";
        renderArtworkStatus();
        toast(apiKey ? "Clave de SteamGridDB guardada" : "Clave de SteamGridDB eliminada");
        if (apiKey) call("artwork_fetch_missing", { force: false });
      }
    });
    $("btn-art-fetch-all")?.addEventListener("click", async () => {
      const btn = $("btn-art-fetch-all");
      if (btn) btn.disabled = true;
      toast("Buscando carátulas faltantes…");
      try {
        const n = await call("artwork_fetch_missing", { force: false, retryMisses: true });
        await refreshArtworkStatus();
        toast(n > 0 ? `${n} carátula(s) descargada(s)` : "No se encontraron carátulas nuevas");
      } finally {
        if (btn) btn.disabled = false;
      }
    });
    $("btn-app-upd-check")?.addEventListener("click", () => refreshAppUpdate(true));
    $("btn-app-upd-install")?.addEventListener("click", () => installAppUpdate());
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
      osk?.show?.($("upd-pass-input"), $("upd-pass-input").value, { mask: true, submitLabel: "Confirmar" })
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
    $("btn-sys-vesktop-restart")?.addEventListener("click", async () => {
      toast("Reiniciando Vesktop…", 3500);
      const msg = await call("vesktop_restart");
      if (msg) toast(msg, 4000);
      setTimeout(refreshVesktopStatus, 2500);
    });
    $("btn-sys-bridge-update")?.addEventListener("click", async () => {
      const msg = await call("vesktop_activate_bridge");
      if (msg) { toast(msg, 4500); refreshVesktopStatus(); }
    });
    $("btn-sys-bridge-reset")?.addEventListener("click", async () => {
      const msg = await call("vesktop_deactivate_bridge");
      if (msg) { toast(msg, 4500); refreshVesktopStatus(); }
    });
  }

  return {
    renderProfile, renderModes, changeMode, changeProfile, cycleProfile,
    initOledMode, toggleOledMode, renderOledUi, renderLibraryStats,
    renderUpdates, refreshUpdates, appendUpdateLog,
    renderAppUpdate, refreshAppUpdate, installAppUpdate, handleAppUpdateProgress,
    renderDolphinEasy, refreshDolphinEasy,
    renderArtworkStatus, refreshArtworkStatus,
    openUpdateModal, closeUpdateModal, startNativeUpdate,
    clearSysPowerConfirm, renderSfxUi, toggleSfxMute, bindEvents,
  };
}
