/**
 * sane-console - clips.js
 * Vista Clips (sane-rec): estado, lista y modal de reproducción.
 */

import { $, call, captureFocus, fmtBytes, fmtDate, fmtTime, imgUrl, isTauri, restoreFocus, toast } from "../ipc.js";
import { PREVIEW_CLIPS } from "../state.js";

const SFX_ICON_ON = '<svg class="icon-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/></svg>';
const SFX_ICON_OFF = '<svg class="icon-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><line x1="22" y1="9" x2="16" y2="15"/><line x1="16" y1="9" x2="22" y2="15"/></svg>';

export function createClipsController({ state, sfx, nav }) {
  nav = nav || {};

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
    const cap = captureFocus(grid, (el) => el.dataset.clipPath);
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
      restoreFocus(grid, cap, (k) => `[data-clip-path="${String(k).replace(/["\\]/g, "\\$&")}"]`, [$("btn-rec-save")], nav.focusEl);
      return;
    }

    for (const clip of list) {
      const btn = document.createElement("button");
      btn.className = "clip-card";
      btn.dataset.clipPath = clip.path;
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
    restoreFocus(grid, cap, (k) => `[data-clip-path="${String(k).replace(/["\\]/g, "\\$&")}"]`, [$("btn-rec-save")], nav.focusEl);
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
    requestAnimationFrame(() => nav.focusEl?.(preserveTime ? $("clip-btn-variant") : $("clip-btn-play")));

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
    if (restoreFocus) requestAnimationFrame(() => nav.focusPrimaryForTab?.());
  }

  function bindEvents() {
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
  }

  return { renderSanerecStatus, refreshSanerec, renderClips, loadClips, renderClipVolume, setClipVolume, toggleClipMute, openClipModal, closeClipModal, switchClipVariant, bindEvents };
}
