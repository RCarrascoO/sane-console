/**
 * sane-console - voice.js
 * Vista Voz (Vesktop): llamada, participantes, servidores y canales.
 */

import { $, call, captureFocus, isTauri, restoreFocus, toast } from "../ipc.js";
import { PREVIEW_VESKTOP } from "../state.js";

function syncActivityPill(state) {
  const pill = $("pill-activity");
  const txt = $("pill-activity-txt");
  if (!pill || !txt) return;
  const r = state.rec || {};
  const v = state.vesktop || {};
  const sf = state.sf || {};
  const activeDl = (state.downloads?.items || []).find(
    (it) => String(it.status ?? it.state ?? "").toLowerCase() === "downloading" || it.active === true
  );
  pill.classList.remove("rec", "live");
  if (r.is_recording) {
    const s = Math.max(0, Math.floor(r.recording_elapsed_secs || 0));
    txt.textContent = `REC ${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
    pill.dataset.targetTab = "clips";
    pill.classList.add("rec");
    pill.classList.remove("hidden");
  } else if (v.in_voice) {
    txt.textContent = `En voz · ${v.channel_name || "Sala"}`;
    pill.dataset.targetTab = "voice";
    pill.classList.add("live");
    pill.classList.remove("hidden");
  } else if (activeDl) {
    const pct = Math.round(Math.max(0, Math.min(100, Number(activeDl.progress_pct ?? activeDl.progress ?? 0))));
    txt.textContent = `Descargando · ${pct}%`;
    pill.dataset.targetTab = "downloads";
    pill.classList.remove("hidden");
  } else if (sf.available && sf.playing && sf.title) {
    txt.textContent = sf.title;
    pill.dataset.targetTab = "music";
    pill.classList.remove("hidden");
  } else {
    pill.classList.add("hidden");
  }
}

export function createVoiceController({ state, nav, onHomeWidgets }) {
  nav = nav || {};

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
        : "Micrófono";
    }
    if ($("ov-vk-deaf")) {
      $("ov-vk-deaf").textContent = connected
        ? v.self_deaf ? "Audio: DEAF" : "Audio: ON"
        : "Audio";
    }
    const ovVkMain = $("ov-vk-main");
    if (ovVkMain) {
      ovVkMain.textContent = v.in_voice ? "Colgar" : "Abrir chat";
      ovVkMain.classList.toggle("danger", Boolean(v.in_voice));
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
        : "Discord cerrado";
    $("voice-guild-sub").textContent = v.in_voice
      ? v.guild_name || "Llamada directa"
      : connected
        ? "Elige un servidor y sala a la derecha para entrar."
        : "Controles rápidos listos. Activa la integración para ver salas y amigos.";
    $("voice-badge").textContent = v.in_voice ? "EN VOZ" : v.running ? "ACTIVO" : "OFF";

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
      if (bridgeDesc) bridgeDesc.textContent = "Hay una actualización lista para Discord — reinícialo para ver tus salas y amigos.";
      restartBtn?.classList.remove("hidden");
      actBtn?.classList.add("hidden");
      deactBtn?.classList.remove("hidden");
    } else if (!connected) {
      if (bridgeTag) bridgeTag.textContent = "CONFIGURAR";
      if (bridgeDesc) bridgeDesc.textContent = "Conecta con Discord para ver salas activas, amigos y cambiar de canal desde el mando.";
      restartBtn?.classList.add("hidden");
      actBtn?.classList.remove("hidden");
      if (actBtn) actBtn.textContent = "Activar integración";
      deactBtn?.classList.add("hidden");
    }
    if ($("sys-bridge-sub")) {
      $("sys-bridge-sub").textContent = connected && !v.bridge_outdated
        ? `Conectado en tiempo real (v${v.bridge_version || "2.2.0"}).`
        : needsRestart
          ? "Integración actualizada — reinicia Discord para aplicar."
          : "No activado.";
    }
    $("dock-dot-voice")?.classList.toggle("hidden", !Boolean(v.in_voice || activeRemoteVoiceChannel()));
    syncActivityPill(state);

    // Participantes de llamada actual con avatares circulares
    const membersEl = $("voice-members");
    if (membersEl) {
      const cap = captureFocus(membersEl);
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
            minus.dataset.navKey = `vol-minus:${m.id}`;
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
            plus.dataset.navKey = `vol-plus:${m.id}`;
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
      restoreFocus(membersEl, cap, null, [$("btn-vk-mute")], nav.focusEl);
    }

    // Bloque "En voz ahora" (canales con gente en cualquier servidor)
    const liveSec = $("voice-live-section");
    const liveList = $("voice-live-list");
    const liveChannels = (Array.isArray(v.voice_channels) ? v.voice_channels : []).filter(
      (c) => Number(c.member_count || 0) > 0 && c.id !== v.channel_id
    );
    if (liveSec && liveList) {
      const cap = captureFocus(liveList);
      liveSec.classList.toggle("hidden", !liveChannels.length);
      liveList.innerHTML = "";
      for (const ch of liveChannels.slice(0, 6)) {
        const btn = document.createElement("button");
        btn.className = "channel-row";
        btn.dataset.navKey = `live:${ch.id}`;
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
      restoreFocus(liveList, cap, null, [$("btn-vk-mute")], nav.focusEl);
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
      const cap = captureFocus(guildStrip);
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
          pillBtn.dataset.navKey = `guild:${g.id}`;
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
      restoreFocus(guildStrip, cap, null, [$("btn-vk-mute")], nav.focusEl);
    }

    if (chEl) {
      const cap = captureFocus(chEl);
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
          btn.dataset.navKey = `ch:${ch.id}`;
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
      restoreFocus(chEl, cap, null, [$("btn-vk-mute")], nav.focusEl);
    }

    onHomeWidgets?.();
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

  function bindEvents() {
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
    $("btn-vesktop-restart")?.addEventListener("click", async () => {
      toast("Reiniciando Vesktop…", 3500);
      const msg = await call("vesktop_restart");
      if (msg) toast(msg, 4000);
      setTimeout(refreshVesktop, 2500);
    });
  }

  return { makeAvatarChip, activeRemoteVoiceChannel, renderVesktop, refreshVesktop, vesktopCmd, bindEvents };
}
