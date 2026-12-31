/**
 * sane-console - Descargas (Steam / Epic)
 */
import {
  $, call, captureFocus, fmtBytes, fmtEta, fmtGb, imgUrl,
  isTauri, restoreFocus, toast,
} from "../ipc.js";
import { PREVIEW_CATALOG, PREVIEW_DOWNLOADS, PREVIEW_EPIC } from "../state.js";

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

export function createDownloadsController({ state, sfx, osk, nav, onLaunchGameId } = {}) {
  let dlPollTimer = null;

  const focus = (el) => {
    if (!el) return;
    if (nav?.focusEl) nav.focusEl(el);
    else {
      try { el.focus({ preventScroll: true }); } catch { el.focus(); }
    }
  };
  const restore = (container, captured) => restoreFocus(container, captured, [], [], focus);
  const focusPrimary = () => nav?.focusPrimaryForTab?.();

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

  function diskShortLabel(libPath) {
    const s = String(libPath || "");
    if (s.includes("/.local/share/Steam") || s.startsWith("/home/")) return "SSD";
    const parts = s.split("/").filter(Boolean);
    return parts[parts.length - 1] || "Disco";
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

    const captured = captureFocus(instEl);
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
        card.dataset.navKey = `inst:${it.app_id}`;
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
    restore(instEl, captured);
    $("dock-dot-downloads")?.classList.toggle("hidden", activeItems.length === 0);
    syncActivityPill(state);
  }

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
    const captured = captureFocus(el);
    el.innerHTML = "";
    if (!items.length) {
      const empty = document.createElement("div");
      empty.className = "dl-empty";
      empty.textContent = query
        ? `Sin coincidencias en Epic para «${query}».`
        : "No se encontraron juegos en el caché local de EpicGamesLauncher.";
      el.appendChild(empty);
      restore(el, captured);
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
      btn.dataset.navKey = `epic:${it.app_name || it.item_id}`;
      btn.textContent = it.installed ? "Jugar" : "Abrir en Epic";
      btn.addEventListener("click", () => {
        const target = state.games.find((g) => g.source === "epic" && (g.title.toLowerCase() === it.title.toLowerCase() || g.id === `epic:${it.app_name}`));
        if (it.installed && target) {
          state.selectedId = target.id;
          onLaunchGameId?.(target.id);
        } else {
          const launcher = state.games.find((g) => g.id === "epic:launcher");
          if (launcher) {
            state.selectedId = launcher.id;
            onLaunchGameId?.(launcher.id);
          } else {
            toast("Abre Epic Games Launcher desde Juegos → Epic.");
          }
        }
      });
      card.append(meta, btn);
      el.appendChild(card);
    }
    restore(el, captured);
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
    const captured = captureFocus(el);
    el.innerHTML = "";
    if (!items.length) {
      const empty = document.createElement("div");
      empty.className = "dl-empty";
      empty.textContent = query
        ? `Sin resultados en tu biblioteca para «${query}».`
        : "No hay juegos de Steam pendientes de instalar.";
      el.appendChild(empty);
      restore(el, captured);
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
      btn.dataset.navKey = `cat:${it.app_id}`;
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
    restore(el, captured);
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
        if (first) focus(first);
      });
    }
  }

  function openDlGameModal(item) {
    if (!item) return;
    state.activeDlGame = item;
    state.dlGameModalOpen = true;
    $("dl-game-title").textContent = item.name || `App ${item.app_id}`;
    const diskText = Number(item.size_on_disk || 0) > 0 ? fmtBytes(item.size_on_disk) : "—";
    $("dl-game-meta").textContent = `Steam App ${item.app_id} · ${diskText} · ${diskShortLabel(item.library_path)}`;
    $("dl-game-modal").classList.remove("hidden");
    sfx?.overlayOpen?.();
    requestAnimationFrame(() => focus($("dl-game-play")));
  }

  function closeDlGameModal(restoreFocus = true) {
    if (!state.dlGameModalOpen) return;
    state.dlGameModalOpen = false;
    state.activeDlGame = null;
    $("dl-game-modal").classList.add("hidden");
    sfx?.overlayClose?.();
    if (restoreFocus) requestAnimationFrame(() => focusPrimary());
  }

  function setDlPane(pane = "active") {
    const next = pane === "install" ? "install" : "active";
    state.dlPane = next;
    document.querySelectorAll("[data-dl-pane]").forEach((b) => {
      const on = b.dataset.dlPane === next;
      b.classList.toggle("active", on);
      b.setAttribute("aria-selected", String(on));
    });
    $("dl-pane-active")?.classList.toggle("hidden", next !== "active");
    $("dl-pane-install")?.classList.toggle("hidden", next !== "install");
    if (next === "install") {
      const q = $("dl-query")?.value.trim() || "";
      if (state.dlSource === "epic") loadEpicCatalog(q);
      else if (!state.steamCatalogLoaded) searchSteamCatalog(q, false);
    }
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
    if (state.dlSource === "epic") {
      loadEpicCatalog(q?.value.trim() || "");
    } else {
      loadDownloads();
    }
  }

  function stopDownloadsPolling() {
    if (dlPollTimer) {
      clearInterval(dlPollTimer);
      dlPollTimer = null;
    }
  }

  function startDownloadsPolling() {
    stopDownloadsPolling();
    if (state.consoleSuspended) return;
    dlPollTimer = setInterval(() => {
      if (state.consoleSuspended || state.tab !== "downloads" || state.overlayOpen || state.dlSource !== "steam") return;
      loadDownloads(true);
    }, 2000);
  }

  function bindEvents() {
    document.querySelectorAll("[data-dl-pane]").forEach((b) =>
      b.addEventListener("click", () => setDlPane(b.dataset.dlPane))
    );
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
    $("dl-osk-btn")?.addEventListener("click", () => osk?.show?.($("dl-query"), $("dl-query").value));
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
        onLaunchGameId?.(found.id);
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
  }

  return {
    renderDownloads, loadDownloads, renderSteamCatalog, searchSteamCatalog,
    renderEpicCatalog, loadEpicCatalog, setDlPane, setDlSource,
    openDlGameModal, closeDlGameModal,
    startDownloadsPolling, stopDownloadsPolling, bindEvents,
  };
}
