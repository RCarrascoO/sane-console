/**
 * sane-console - Música / Spotifast
 */
import { $, call, fmtTime, imgUrl, setArtSlot, toast } from "../ipc.js";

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
    txt.textContent = `REC ${fmtTime(r.recording_elapsed_secs)}`;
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

export function createMusicController({ state, osk, nav, onHomeWidgets } = {}) {
  const focus = (el) => {
    if (!el) return;
    if (nav?.focusEl) nav.focusEl(el);
    else {
      try { el.focus({ preventScroll: true }); } catch { el.focus(); }
    }
  };

  function renderSpotifast() {
    const sf = state.sf || {};
    const playerLabel = sf.player_name || "Música";
    $("sf-badge").textContent = sf.available ? (sf.playing ? "REPRODUCIENDO" : "PAUSADO") : "MÚSICA CERRADA";
    $("sf-title").textContent = sf.title || "Sin reproducción";
    $("sf-artist").textContent = sf.artist || (sf.available ? playerLabel : "Pulsa «Abrir música» para iniciar.");
    const musicLabel = $("ov-music-label");
    if (musicLabel) musicLabel.textContent = playerLabel;
    if ($("ov-sf")) $("ov-sf").textContent = sf.playing ? "Pausar" : "Reproducir";
    $("dock-dot-music")?.classList.toggle("hidden", !Boolean(sf.available && sf.playing));
    syncActivityPill(state);

    const searchSupported = !(sf.available && !sf.supports_search);
    const searchBar = $("sf-search-bar");
    if (searchBar) searchBar.classList.toggle("hidden", !searchSupported);
    for (const id of ["sf-query", "sf-search-btn", "sf-osk-btn"]) {
      const el = $(id);
      if (el) el.disabled = !searchSupported;
    }
    const likeBtn = document.querySelector('[data-sf="like"]');
    if (likeBtn) {
      const likeSupported = !(sf.available && !sf.supports_like);
      likeBtn.disabled = !likeSupported;
      likeBtn.classList.toggle("hidden", !likeSupported);
    }

    $("sf-play-btn").innerHTML = sf.playing
      ? '<svg class="icon" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/></svg>'
      : '<svg class="icon" viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>';

    const art = sf.art_url;
    setArtSlot($("sf-art-slot"), art, sf.title || "Portada", "art-img");

    const dur = sf.duration_sec || 0;
    const pos = sf.position_sec || 0;
    $("sf-cur").textContent = fmtTime(pos);
    $("sf-dur").textContent = fmtTime(dur);
    $("sf-fill").style.width = dur > 0 ? `${Math.min(100, (pos / dur) * 100)}%` : "0%";

    const volPct = Math.round(Math.max(0, Math.min(1, Number(sf.volume ?? 0))) * 100);
    if ($("sf-vol-fill")) $("sf-vol-fill").style.width = `${volPct}%`;
    if ($("sf-vol-pct")) $("sf-vol-pct").textContent = `${volPct}%`;

    onHomeWidgets?.();
  }

  async function sfCmd(action, value) {
    if (action === "like" && state.sf?.available && !state.sf?.supports_like) return;
    const args = value !== undefined ? { action, value: String(value) } : { action };
    const np = await call("spotifast_cmd", args);
    if (np) { state.sf = np; renderSpotifast(); }
    if (action === "volume-up" || action === "volume-down" || action === "mute") {
      setTimeout(async () => {
        const fresh = await call("spotifast_status");
        if (fresh) { state.sf = fresh; renderSpotifast(); }
      }, 250);
    }
  }

  function renderResults() {
    const grid = $("sf-results");
    const label = $("sf-results-label");
    if (!grid || !label) return;
    const sf = state.sf || {};
    const playerLabel = sf.player_name || "Música";
    if (sf.available && !sf.supports_search) {
      label.textContent = "Búsqueda no disponible";
      grid.innerHTML = "";
      const empty = document.createElement("div");
      empty.className = "results-empty";
      empty.textContent = `Este reproductor (${playerLabel}) no permite búsqueda desde la consola.`;
      grid.appendChild(empty);
      return;
    }
    const q = state.sfResultsQuery;
    label.textContent = q ? `Resultados para «${q}»` : "Escuchado recientemente";
    grid.innerHTML = "";
    if (!state.sfResults.length) {
      const empty = document.createElement("div");
      empty.className = "results-empty";
      empty.textContent = q
        ? `Sin coincidencias. Prueba otro término o abre ${playerLabel}.`
        : "No hay historial todavía. Usa el buscador para encontrar canciones.";
      grid.appendChild(empty);
      return;
    }
    for (const item of state.sfResults) {
      const btn = document.createElement("button");
      btn.className = "result-card";
      btn.setAttribute("role", "listitem");
      const artSrc = imgUrl(item.art_url);
      const artEl = document.createElement(artSrc ? "img" : "div");
      artEl.className = "result-art";
      if (artSrc) { artEl.src = artSrc; artEl.alt = ""; artEl.loading = "lazy"; }
      const meta = document.createElement("div");
      meta.className = "result-meta";
      meta.innerHTML = "<strong></strong><span></span>";
      meta.querySelector("strong").textContent = item.title;
      meta.querySelector("span").textContent = (item.album ? `${item.artist} · ${item.album}` : item.artist) || state.sf?.player_name || "Música";
      const side = document.createElement("div");
      side.className = "result-side";
      side.innerHTML = `<small class="tabular-nums">${fmtTime(item.duration_sec)}</small><span class="result-badge">${item.source === "historial" ? "HISTORIAL" : "CATÁLOGO"}</span>`;
      btn.append(artEl, meta, side);
      btn.addEventListener("click", () => playCandidate(item));
      grid.appendChild(btn);
    }
  }

  async function searchTracks(query, focusFirst = true) {
    state.sfResultsLoaded = true;
    if (state.sf?.available && !state.sf?.supports_search) {
      state.sfResults = [];
      renderResults();
      return;
    }
    const q = (query || "").trim();
    state.sfResultsQuery = q;
    if ($("sf-results-label") && q) $("sf-results-label").textContent = `Buscando «${q}»...`;
    const results = await call("spotifast_search", { query: q, limit: 8 });
    state.sfResults = Array.isArray(results) ? results : [];
    renderResults();
    if (focusFirst && state.tab === "music" && !state.overlayOpen) {
      requestAnimationFrame(() => {
        const first = document.querySelector("#sf-results .result-card");
        if (first) focus(first);
      });
    }
  }

  async function playCandidate(item) {
    if (!item) return;
    toast(`Reproduciendo: ${item.title}`);
    const np = item.uri
      ? await call("spotifast_play_uri", { uri: item.uri })
      : await call("spotifast_play_search", {
          query: `${item.artist ? item.artist + " " : ""}${item.title}`.trim(),
          kind: "track",
        });
    if (np) { state.sf = np; renderSpotifast(); }
    for (const ms of [400, 1200]) {
      setTimeout(async () => {
        const fresh = await call("spotifast_status");
        if (fresh) { state.sf = fresh; renderSpotifast(); }
      }, ms);
    }
  }

  function bindEvents() {
    document.querySelectorAll("[data-sf]").forEach((b) =>
      b.addEventListener("click", () => {
        const action = b.dataset.sf;
        if (action === "volume-up" || action === "volume-down") sfCmd(action, "5");
        else sfCmd(action);
      })
    );
    $("sf-search-btn")?.addEventListener("click", () => searchTracks($("sf-query").value, true));
    $("sf-query")?.addEventListener("keydown", (e) => {
      if (e.key === "Enter") searchTracks($("sf-query").value, true);
    });
    $("sf-osk-btn")?.addEventListener("click", () => osk?.show?.($("sf-query"), $("sf-query").value));
  }

  return { renderSpotifast, sfCmd, renderResults, searchTracks, playCandidate, bindEvents };
}
