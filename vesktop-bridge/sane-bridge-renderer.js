// SaneConsoleBridge — Renderer voice watcher & actions for sane-console (v2.2)
(() => {
  try {
    if (globalThis.__SANE_CONSOLE_BRIDGE_RENDERER__) return;
    globalThis.__SANE_CONSOLE_BRIDGE_RENDERER__ = true;

    const bridge = () => globalThis.SaneConsoleBridge || null;

    function waitForVencord(attemptsLeft, onReady) {
      const vc = globalThis.Vencord;
      if (bridge() && vc && vc.Webpack && vc.Webpack.onceReady) {
        Promise.resolve(vc.Webpack.onceReady)
          .then(() => onReady(vc.Webpack))
          .catch(() => setTimeout(() => waitForVencord(attemptsLeft - 1, onReady), 500));
        return;
      }
      if (attemptsLeft <= 0) return;
      setTimeout(() => waitForVencord(attemptsLeft - 1, onReady), 500);
    }

    function initBridge(webpack) {
      const findStore = (name) => {
        try {
          return webpack.findStore?.(name) || null;
        } catch {
          return null;
        }
      };
      const findByProps = (...props) => {
        try {
          return webpack.findByProps?.(...props) || null;
        } catch {
          return null;
        }
      };

      const FluxDispatcher = webpack.Common?.FluxDispatcher || findByProps("dispatch", "subscribe");
      const SelectedChannelStore = findStore("SelectedChannelStore");
      const VoiceStateStore = findStore("VoiceStateStore");
      const MediaEngineStore = findStore("MediaEngineStore");
      const ChannelStore = findStore("ChannelStore");
      const GuildStore = findStore("GuildStore");
      const SortedGuildStore = findStore("SortedGuildStore");
      const UserStore = findStore("UserStore");
      const GuildChannelStore = findStore("GuildChannelStore");
      const PermissionStore = findStore("PermissionStore");
      const PermissionsBits =
        webpack.Common?.PermissionsBits || findByProps("VIEW_CHANNEL", "CONNECT") || {};
      const PERM_VIEW = PermissionsBits.VIEW_CHANNEL ?? (1n << 10n);
      const PERM_CONNECT = PermissionsBits.CONNECT ?? (1n << 20n);

      const audioActions = findByProps("toggleSelfMute", "toggleSelfDeaf") || {};
      const channelActions = findByProps("selectVoiceChannel") || {};
      const volumeActions = findByProps("setLocalVolume") || {};

      const speakingUsers = new Map(); // userId -> boolean
      let lastPushAt = 0;
      let pushTimer = null;

      function displayNameOf(userId) {
        try {
          const user = UserStore?.getUser?.(userId);
          return user?.globalName || user?.username || String(userId).slice(0, 8);
        } catch {
          return "Usuario";
        }
      }

      function avatarUrlOf(userId, guildId) {
        try {
          const user = UserStore?.getUser?.(userId);
          if (!user) return "";
          if (typeof user.getAvatarURL === "function") {
            const url = user.getAvatarURL(guildId || undefined, 64, false);
            if (url && /^https?:\/\//.test(url)) return String(url);
          }
          if (user.avatar) {
            return `https://cdn.discordapp.com/avatars/${userId}/${user.avatar}.webp?size=64`;
          }
        } catch {}
        return "";
      }

      function guildAcronymOf(guild) {
        if (guild?.acronym && String(guild.acronym).trim()) return String(guild.acronym).trim();
        const name = String(guild?.name || "S").trim();
        const parts = name
          .replace(/'s /g, " ")
          .split(/\s+/)
          .filter(Boolean);
        return parts
          .map((w) => w[0] || "")
          .join("")
          .slice(0, 4);
      }

      function guildIconUrlOf(guild) {
        if (!guild?.id || !guild?.icon) return "";
        const ext = String(guild.icon).startsWith("a_") ? "webp" : "webp";
        return `https://cdn.discordapp.com/icons/${guild.id}/${guild.icon}.${ext}?size=64`;
      }

      function orderedGuildIds() {
        const ordered = [];
        const seen = new Set();
        const pushId = (gid) => {
          const s = gid ? String(gid) : "";
          if (!s || seen.has(s)) return;
          seen.add(s);
          ordered.push(s);
        };

        try {
          const folders = SortedGuildStore?.getGuildFolders?.();
          if (Array.isArray(folders)) {
            for (const folder of folders) {
              if (Array.isArray(folder?.guildIds)) {
                for (const gid of folder.guildIds) pushId(gid);
              }
            }
          }
        } catch {}

        if (ordered.length === 0) {
          try {
            const flat = SortedGuildStore?.getFlattenedGuildIds?.();
            if (Array.isArray(flat)) {
              for (const gid of flat) pushId(gid);
            }
          } catch {}
        }

        try {
          const allGuilds = GuildStore?.getGuilds?.() || {};
          for (const gid of Object.keys(allGuilds)) pushId(gid);
        } catch {}

        return ordered;
      }

      function buildMembersForChannel(channelId, guildId, selfId) {
        const members = [];
        let states = {};
        try {
          states = VoiceStateStore?.getVoiceStatesForChannel?.(channelId) || {};
        } catch {}

        for (const [uid, vs] of Object.entries(states)) {
          let vol = 100;
          try {
            const raw = MediaEngineStore?.getLocalVolume?.(uid);
            if (typeof raw === "number" && Number.isFinite(raw)) {
              vol = Math.round(raw);
            }
          } catch {}
          members.push({
            id: String(uid),
            name: displayNameOf(uid),
            avatar_url: avatarUrlOf(uid, guildId),
            speaking: Boolean(speakingUsers.get(String(uid))),
            mute: Boolean(vs?.mute || vs?.selfMute),
            deaf: Boolean(vs?.deaf || vs?.selfDeaf),
            volume: Math.max(0, Math.min(200, vol)),
            is_self: String(uid) === selfId,
          });
        }

        members.sort((a, b) => {
          if (a.speaking !== b.speaking) return a.speaking ? -1 : 1;
          if (a.is_self !== b.is_self) return a.is_self ? -1 : 1;
          return a.name.localeCompare(b.name);
        });
        return members;
      }

      function canAccessVoiceChannel(channel, isCurrentChannel) {
        if (isCurrentChannel) return true;
        try {
          if (PermissionStore?.can) {
            if (PermissionStore.can(PERM_VIEW, channel) === false) return false;
            if (PermissionStore.can(PERM_CONNECT, channel) === false) return false;
          }
        } catch {}
        return true;
      }

      function isAfkChannel(ch, guild) {
        if (guild?.afkChannelId && String(ch.id) === String(guild.afkChannelId)) return true;
        return /\bafk\b/i.test(String(ch?.name || ""));
      }

      function buildGuildsAndChannels(currentChannelId, selfId) {
        const gIds = orderedGuildIds();
        const guilds = [];
        const activeChannels = [];

        for (const guildId of gIds) {
          const guild = GuildStore?.getGuild?.(guildId);
          if (!guild) continue;
          const guildName = String(guild.name || "Servidor");
          const channelsObj = GuildChannelStore?.getChannels?.(guildId);
          const rawVocal = Array.isArray(channelsObj?.VOCAL) ? [...channelsObj.VOCAL] : [];
          if (rawVocal.length === 0) continue;

          const vocal = rawVocal
            .map((entry) => entry?.channel || entry)
            .filter((ch) => ch?.id && canAccessVoiceChannel(ch, String(ch.id) === String(currentChannelId || "")));

          if (vocal.length === 0) continue;

          vocal.sort((a, b) => {
            const afkA = isAfkChannel(a, guild);
            const afkB = isAfkChannel(b, guild);
            if (afkA !== afkB) return afkA ? 1 : -1;
            const pa = a?.position ?? 0;
            const pb = b?.position ?? 0;
            return pa - pb;
          });

          const chList = [];
          let activeCount = 0;

          for (const ch of vocal) {
            const members = buildMembersForChannel(ch.id, guildId, selfId);
            activeCount += members.length;
            const item = {
              id: String(ch.id),
              name: String(ch.name || "Canal de voz"),
              guild_id: String(guildId),
              guild_name: guildName,
              member_count: members.length,
              members,
            };
            chList.push(item);
            if (members.length > 0) activeChannels.push(item);
          }

          if (chList.length > 0) {
            guilds.push({
              id: String(guildId),
              name: guildName,
              acronym: guildAcronymOf(guild),
              icon_url: guildIconUrlOf(guild),
              active_voice_count: activeCount,
              channels: chList,
            });
          }
        }

        const voice_channels = activeChannels.slice(0, 24);
        return { guilds, voice_channels };
      }

      let cachedTree = { guilds: [], voice_channels: [], channelId: null, builtAt: 0 };

      function invalidateTree() {
        cachedTree.builtAt = 0;
      }

      function buildSnapshot(fullTree = false) {
        const selfId = String(UserStore?.getCurrentUser?.()?.id || "");
        const channelId = SelectedChannelStore?.getVoiceChannelId?.() || null;
        const selfMute = Boolean(MediaEngineStore?.isSelfMute?.());
        const selfDeaf = Boolean(MediaEngineStore?.isSelfDeaf?.());

        let channelName = "";
        let guildId = null;
        let guildName = "";
        let members = [];

        if (channelId) {
          const ch = ChannelStore?.getChannel?.(channelId);
          channelName = String(ch?.name || "Llamada");
          guildId = ch?.guild_id || null;
          if (guildId) {
            guildName = String(GuildStore?.getGuild?.(guildId)?.name || "");
          }
          members = buildMembersForChannel(channelId, guildId, selfId);
        }

        const now = Date.now();
        const needTree =
          fullTree ||
          cachedTree.builtAt === 0 ||
          cachedTree.channelId !== channelId ||
          now - cachedTree.builtAt > 5000;
        if (needTree) {
          const tree = buildGuildsAndChannels(channelId, selfId);
          cachedTree.guilds = tree.guilds;
          cachedTree.voice_channels = tree.voice_channels;
          cachedTree.channelId = channelId;
          cachedTree.builtAt = now;
        } else if (channelId) {
          // Actualizar solo el estado speaking/members del canal actual sin recorrer todos los servidores.
          for (const ch of cachedTree.voice_channels) {
            if (String(ch.id) === String(channelId)) {
              ch.members = members;
              ch.member_count = members.length;
            }
          }
          for (const g of cachedTree.guilds) {
            for (const ch of g.channels || []) {
              if (String(ch.id) === String(channelId)) {
                ch.members = members;
                ch.member_count = members.length;
              }
            }
          }
        }

        return {
          bridge_version: "2.2.1",
          in_voice: Boolean(channelId),
          channel_id: channelId ? String(channelId) : null,
          channel_name: channelName,
          guild_name: guildName,
          self_mute: selfMute,
          self_deaf: selfDeaf,
          members,
          voice_channels: cachedTree.voice_channels,
          guilds: cachedTree.guilds,
        };
      }

      function pushNow() {
        lastPushAt = Date.now();
        pushTimer = null;
        try {
          bridge()?.sendState(buildSnapshot(false));
        } catch {}
      }

      function schedulePush(fullTree = false) {
        if (fullTree) invalidateTree();
        const elapsed = Date.now() - lastPushAt;
        if (elapsed >= 90) {
          pushNow();
        } else if (!pushTimer) {
          pushTimer = setTimeout(pushNow, 90 - elapsed);
        }
      }

      if (FluxDispatcher?.subscribe) {
        try {
          FluxDispatcher.subscribe("SPEAKING", (ev) => {
            const uid = ev?.userId ? String(ev.userId) : "";
            if (!uid) return;
            const active = Boolean(ev.speakingFlags && ev.speakingFlags > 0);
            if (Boolean(speakingUsers.get(uid)) !== active) {
              speakingUsers.set(uid, active);
              schedulePush(false);
            }
          });
        } catch {}

        for (const evName of [
          "VOICE_STATE_UPDATES",
          "VOICE_CHANNEL_SELECT",
          "AUDIO_TOGGLE_SELF_MUTE",
          "AUDIO_TOGGLE_SELF_DEAF",
          "AUDIO_SET_LOCAL_VOLUME",
        ]) {
          try {
            const rebuild = evName === "VOICE_STATE_UPDATES" || evName === "VOICE_CHANNEL_SELECT";
            FluxDispatcher.subscribe(evName, () => schedulePush(rebuild));
          } catch {}
        }
      }

      bridge()?.onCommand((cmd) => {
        const id = cmd?.id;
        const action = String(cmd?.action || "");
        let ok = true;
        let error = null;

        try {
          if (action === "toggle_mute") {
            if (typeof audioActions.toggleSelfMute === "function") {
              audioActions.toggleSelfMute();
            } else {
              ok = false;
              error = "toggleSelfMute no disponible";
            }
          } else if (action === "toggle_deafen") {
            if (typeof audioActions.toggleSelfDeaf === "function") {
              audioActions.toggleSelfDeaf();
            } else {
              ok = false;
              error = "toggleSelfDeaf no disponible";
            }
          } else if (action === "disconnect") {
            if (typeof channelActions.selectVoiceChannel === "function") {
              channelActions.selectVoiceChannel(null);
            } else {
              ok = false;
              error = "selectVoiceChannel no disponible";
            }
          } else if (action === "join_voice") {
            if (typeof channelActions.selectVoiceChannel === "function" && cmd?.channel_id) {
              channelActions.selectVoiceChannel(String(cmd.channel_id));
            } else {
              ok = false;
              error = "Canal inválido o selectVoiceChannel no disponible";
            }
          } else if (action === "set_user_volume") {
            const uid = cmd?.user_id ? String(cmd.user_id) : "";
            const vol = Number(cmd?.volume);
            if (
              uid &&
              Number.isFinite(vol) &&
              typeof volumeActions.setLocalVolume === "function"
            ) {
              volumeActions.setLocalVolume(uid, Math.max(0, Math.min(200, vol)));
            } else {
              ok = false;
              error = "Parámetros de volumen inválidos";
            }
          } else {
            ok = false;
            error = "Acción no soportada: " + action;
          }
        } catch (err) {
          ok = false;
          error = String(err);
        }

        setTimeout(() => {
          const snap = buildSnapshot();
          try {
            bridge()?.sendState(snap);
            if (id != null) bridge()?.reply(id, { ok, error, state: snap });
          } catch {}
        }, 60);
      });

      pushNow();
      setInterval(pushNow, 4000);
    }

    waitForVencord(60, initBridge);
  } catch (err) {
    console.error("[sane-bridge-renderer]", err);
  }
})();
