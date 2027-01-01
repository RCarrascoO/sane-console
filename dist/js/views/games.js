/**
 * sane-console - views/games.js
 * Vista Juegos: Home (estantería + hero), grilla 2D, favoritos, lanzamiento,
 * Proton, Gamescope, widgets de Home y pantalla de carga.
 */

import { sortGamesList } from "../state.js";
import {
  $,
  call,
  toast,
  isTauri,
  imgUrl,
  setArtSlot,
  captureFocus,
  restoreFocus,
} from "../ipc.js";

const ALL_GAMES_ICON =
  '<svg class="all-games-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/></svg>';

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

function fallbackMakeAvatarChip(member, small = false) {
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

export function createGamesController(deps = {}) {
  const { state, sfx, osk, nav, getWizard, getViews } = deps;

  let launching = false;
  let launchTimer = null;
  let launchHideTimer = null;
  let launchStartedAt = 0;
  let goptPending = "";
  let goptTimer = null;

  let heroSide = "a";
  if (typeof document !== "undefined") {
    const aEl = $("hero-bg-a");
    const bEl = $("hero-bg-b");
    if (aEl && bEl && !aEl.classList.contains("active") && bEl.classList.contains("active")) {
      heroSide = "b";
    }
  }
  let activeHeroUrl = "";

  function focusWithNav(el) {
    if (!el) return;
    if (nav && typeof nav.focusEl === "function") {
      nav.focusEl(el);
      return;
    }
    try {
      el.focus({ preventScroll: true });
    } catch {
      try {
        el.focus();
      } catch {}
    }
  }

  function restoreFocusSafe(container, captured, fallbacks = []) {
    if (!container || !captured) return;
    const focusFn = nav && typeof nav.focusEl === "function" ? nav.focusEl : undefined;
    restoreFocus(container, captured, null, fallbacks, focusFn);
  }

  function featuredGames() {
    const games = Array.isArray(state.games) ? state.games : [];
    const favorites = [];
    const rest = [];
    for (const g of games) {
      if (isFavorite(g)) favorites.push(g);
      else rest.push(g);
    }
    const cmp = (a, b) => {
      const diff = (Number(b.last_played) || 0) - (Number(a.last_played) || 0);
      if (diff !== 0) return diff;
      const titleCmp = String(a.title || "").toLowerCase().localeCompare(String(b.title || "").toLowerCase());
      if (titleCmp !== 0) return titleCmp;
      return String(a.id || "").localeCompare(String(b.id || ""));
    };
    favorites.sort(cmp);
    rest.sort(cmp);
    return [...favorites, ...rest].slice(0, 14);
  }

  function selectedGame() {
    return state.games.find((g) => g.id === state.selectedId) || null;
  }

  function isFavorite(g) {
    if (!g) return false;
    const favs = state.favoriteIds;
    if (favs instanceof Set) return favs.has(g.id) || g.favorite === true;
    return g.favorite === true;
  }

  function ensureFavoriteSet() {
    if (!(state.favoriteIds instanceof Set)) {
      state.favoriteIds = new Set(Array.isArray(state.favoriteIds) ? state.favoriteIds : []);
    }
    return state.favoriteIds;
  }

  function syncFavoriteUi() {
    const g = selectedGame();
    const fav = g ? isFavorite(g) : false;
    const btn = $("btn-favorite");
    if (btn) btn.setAttribute("aria-pressed", String(fav));
    const txt = $("txt-favorite");
    if (txt) txt.textContent = fav ? "Quitar favorito" : "Favorito";
    const goptFav = $("gopt-favorite");
    if (goptFav) {
      const span = goptFav.querySelector("span") || goptFav;
      span.textContent = fav ? "Quitar de favoritos" : "Fijar en favoritos";
    }
    const badge = $("hero-fav-badge");
    if (badge) {
      badge.classList.toggle("hidden", !fav);
      if (fav) badge.textContent = "Favorito";
    }
  }

  function initFavorites() {
    const set = new Set();
    const games = Array.isArray(state.games) ? state.games : [];
    for (const g of games) {
      if (g && g.favorite === true) set.add(g.id);
    }
    if (!isTauri) {
      try {
        const raw = localStorage.getItem("sane-favorites");
        if (raw !== null) {
          const parsed = JSON.parse(raw);
          if (Array.isArray(parsed)) {
            set.clear();
            for (const id of parsed) {
              if (typeof id === "string") set.add(id);
            }
          }
        }
      } catch {}
    }
    state.favoriteIds = set;
    for (const g of games) {
      if (g) g.favorite = set.has(g.id);
    }
    const ordered = featuredGames();
    if (ordered.length > 0) {
      state.selectedId = ordered[0].id;
    } else if (games.length > 0) {
      state.selectedId = games[0].id;
    }
  }

  function makeFallbackTile(g) {
    const fb = document.createElement("div");
    fb.className = "game-tile-fallback";
    const src = document.createElement("span");
    src.textContent = g.source || "";
    const strong = document.createElement("strong");
    strong.textContent = g.title || "";
    fb.appendChild(src);
    fb.appendChild(strong);
    return fb;
  }

  function appendTileChrome(btn, g, showCap = true) {
    if (isFavorite(g)) {
      const badge = document.createElement("span");
      badge.className = "tile-fav-badge";
      badge.textContent = "★";
      btn.appendChild(badge);
    }
    if (!g.installed) {
      const badge = document.createElement("span");
      badge.className = "tile-badge";
      badge.textContent = "FALTA";
      btn.appendChild(badge);
    }
    if (!showCap) return;
    const cap = document.createElement("div");
    cap.className = "game-tile-cap";
    const capTitle = document.createElement("div");
    capTitle.textContent = g.title || "";
    const capSource = document.createElement("small");
    capSource.textContent = g.source || "";
    cap.appendChild(capTitle);
    cap.appendChild(capSource);
    btn.appendChild(cap);
  }

  function renderHero() {
    const g = selectedGame();
    const a = $("hero-bg-a");
    const b = $("hero-bg-b");

    if (!g) {
      const title = $("hero-title");
      if (title) title.textContent = "Sin juegos";
      const source = $("hero-source");
      if (source) source.textContent = "LIBRERÍA";
      const heroState = $("hero-state");
      if (heroState) {
        heroState.textContent = "Vacía";
        heroState.classList.remove("missing");
      }
      const play = $("btn-play");
      if (play) play.disabled = true;
      if (a) {
        a.style.backgroundImage = "";
        a.classList.remove("active");
      }
      if (b) {
        b.style.backgroundImage = "";
        b.classList.remove("active");
      }
      activeHeroUrl = "";
      syncFavoriteUi();
      return;
    }

    const isSteam = g.source === "steam" && Boolean(g.app_id);
    const source = $("hero-source");
    if (source) source.textContent = String(g.source || "").toUpperCase();
    const heroState = $("hero-state");
    if (heroState) {
      heroState.textContent = g.installed ? "Instalado" : "No instalado";
      heroState.classList.toggle("missing", !g.installed);
    }
    const title = $("hero-title");
    if (title) title.textContent = g.title || "";
    const play = $("btn-play");
    if (play) {
      play.disabled = !g.installed;
      const playSpan = play.querySelector("span");
      if (playSpan) playSpan.textContent = state.session?.id === g.id ? "Volver al juego" : "Jugar";
    }

    const gsVal = $("gopt-gs-val");
    const txtGs = $("txt-gs");
    if (isSteam && isTauri) {
      const gsCached = state.gamescopeByApp[g.app_id];
      if (gsCached === undefined) {
        if (txtGs) txtGs.textContent = "...";
        if (gsVal) gsVal.textContent = "...";
        refreshAppGamescope(g.app_id);
      } else {
        state.gamescope = Boolean(gsCached);
        if (txtGs) txtGs.textContent = gsCached ? "ON" : "OFF";
        if (gsVal) gsVal.textContent = gsCached ? "ON" : "OFF";
      }
    } else {
      const on = Boolean(g.use_gamescope ?? state.gamescope);
      state.gamescope = on;
      if (txtGs) txtGs.textContent = on ? "ON" : "OFF";
      if (gsVal) gsVal.textContent = on ? "ON" : "OFF";
    }

    const pBtn = $("btn-proton");
    const pTxt = $("txt-proton");
    const goptProtonVal = $("gopt-proton-val");
    if (pBtn) pBtn.classList.toggle("hidden", !isSteam);
    if (isSteam) {
      if (!isTauri) {
        if (pTxt) pTxt.textContent = "Auto";
        if (goptProtonVal) goptProtonVal.textContent = "Auto";
      } else {
        const curId = state.protonByApp[g.app_id];
        if (curId === undefined) {
          if (pTxt) pTxt.textContent = "...";
          if (goptProtonVal) goptProtonVal.textContent = "...";
          refreshAppProton(g.app_id);
        } else {
          const lbl = protonLabelFor(curId);
          if (pTxt) pTxt.textContent = lbl;
          if (goptProtonVal) goptProtonVal.textContent = lbl;
        }
      }
    }

    syncFavoriteUi();

    const art = imgUrl(g.hero || g.cover);
    if (!art) {
      if (a) {
        a.style.backgroundImage = "";
        a.classList.remove("active");
      }
      if (b) {
        b.style.backgroundImage = "";
        b.classList.remove("active");
      }
      activeHeroUrl = "";
      return;
    }
    if (art === activeHeroUrl) return;

    const incoming = heroSide === "a" ? b : a;
    const outgoing = heroSide === "a" ? a : b;
    if (incoming) {
      incoming.style.backgroundImage = `url("${art}")`;
      incoming.classList.add("active");
    }
    if (outgoing) outgoing.classList.remove("active");
    heroSide = heroSide === "a" ? "b" : "a";
    activeHeroUrl = art;
  }

  function updateShelfChrome() {
    const shelf = $("games-shelf");
    const frame = $("games-shelf-frame");
    const counter = $("shelf-counter");
    const list = featuredGames();
    if (counter) {
      if (list.length === 0) {
        counter.textContent = "0 / 0";
      } else {
        const idx = list.findIndex((g) => g.id === state.selectedId);
        counter.textContent = `${idx >= 0 ? idx + 1 : 1} / ${list.length}`;
      }
    }
    if (shelf && frame) {
      const maxScroll = Math.max(0, shelf.scrollWidth - shelf.clientWidth);
      frame.classList.toggle("has-left", shelf.scrollLeft > 8);
      frame.classList.toggle("has-right", maxScroll - shelf.scrollLeft > 8);
    }
  }

  function renderShelf() {
    const shelf = $("games-shelf");
    if (!shelf) {
      updateShelfChrome();
      return;
    }
    const captured = captureFocus(shelf);
    shelf.innerHTML = "";

    const list = featuredGames();
    if (list.length === 0) {
      const empty = document.createElement("div");
      empty.className = "games-empty";
      empty.style.cssText = "display:flex;align-items:center;gap:0.9rem;flex-wrap:wrap;padding:1rem 0.4rem;color:var(--text-muted);";
      const msg = document.createElement("span");
      msg.textContent = "Aún no hay juegos en la biblioteca.";
      const addBtn = document.createElement("button");
      addBtn.type = "button";
      addBtn.className = "cta-primary";
      addBtn.textContent = "+ Añadir juego";
      addBtn.addEventListener("click", () => getWizard?.()?.openAddGameModal?.());
      empty.appendChild(msg);
      empty.appendChild(addBtn);
      shelf.appendChild(empty);
      updateShelfChrome();
      restoreFocusSafe(shelf, captured, [addBtn]);
      if (typeof requestAnimationFrame === "function") requestAnimationFrame(updateShelfChrome);
      return;
    }

    for (const g of list) {
      const btn = document.createElement("button");
      btn.type = "button";
      const cover = imgUrl(g.cover);
      btn.className = `game-tile${g.id === state.selectedId ? " selected" : ""}${cover ? "" : " no-cover"}`;
      btn.dataset.id = g.id;
      btn.dataset.navKey = g.id;
      btn.setAttribute("role", "option");
      btn.setAttribute("aria-selected", String(g.id === state.selectedId));

      if (cover) {
        const img = document.createElement("img");
        img.src = cover;
        img.alt = g.title || "";
        img.loading = "lazy";
        btn.appendChild(img);
      } else {
        btn.appendChild(makeFallbackTile(g));
      }
      appendTileChrome(btn, g, Boolean(cover));

      btn.addEventListener("mouseenter", () => {
        if (Date.now() - (Number(state.lastInputAt) || 0) < 1500) return;
        if (state.selectedId !== g.id) selectGame(g.id, false);
      });
      btn.addEventListener("focus", () => selectGame(g.id, false));
      btn.addEventListener("click", () => {
        if (state.selectedId === g.id) launchSelected();
        else selectGame(g.id, true);
      });
      shelf.appendChild(btn);
    }

    const allTile = document.createElement("button");
    allTile.type = "button";
    allTile.className = "game-tile all-games-tile";
    allTile.dataset.navKey = "all-games";
    allTile.setAttribute("role", "option");
    allTile.setAttribute("aria-selected", "false");
    allTile.innerHTML = ALL_GAMES_ICON;
    const allLabel = document.createElement("strong");
    allLabel.className = "all-games-label";
    allLabel.textContent = "Todos los juegos";
    const allCount = document.createElement("span");
    allCount.className = "all-games-count";
    allCount.textContent = String(Array.isArray(state.games) ? state.games.length : 0);
    allTile.appendChild(allLabel);
    allTile.appendChild(allCount);
    allTile.addEventListener("click", () => openAllGames());
    shelf.appendChild(allTile);

    updateShelfChrome();
    const selectedTile = list
      .map((g) => shelf.querySelector(`.game-tile[data-id="${cssAttr(g.id)}"]`))
      .find(Boolean);
    restoreFocusSafe(shelf, captured, [selectedTile, shelf.querySelector(".game-tile")].filter(Boolean));
    if (typeof requestAnimationFrame === "function") requestAnimationFrame(updateShelfChrome);
  }

  function cssAttr(value) {
    return String(value ?? "").replace(/["\\]/g, "\\$&");
  }

  function selectGame(id, scroll = false) {
    const g = state.games.find((x) => x.id === id);
    if (!g) return;
    const changed = state.selectedId !== id;
    state.selectedId = id;
    if (changed) sfx?.move?.();
    if (g.source === "steam" && g.app_id && state.gamescopeByApp[g.app_id] !== undefined) {
      state.gamescope = Boolean(state.gamescopeByApp[g.app_id]);
    } else {
      state.gamescope = Boolean(g.use_gamescope);
    }
    renderHero();
    document.querySelectorAll(".game-tile[data-id], .grid-game-tile[data-id]").forEach((el) => {
      const sel = el.dataset.id === id;
      el.classList.toggle("selected", sel);
      el.setAttribute("aria-selected", String(sel));
      if (sel && scroll && typeof el.scrollIntoView === "function") {
        try {
          el.scrollIntoView({ behavior: "smooth", inline: "center", block: "nearest" });
        } catch {}
      }
    });
    updateShelfChrome();
  }

  function openAllGames() {
    state.gamesView = "all";
    document.body.dataset.gamesView = "all";
    $("games-home-view")?.classList.add("hidden");
    $("games-all-view")?.classList.remove("hidden");
    document.querySelectorAll("#view-games [data-filter]").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.filter === (state.filter || "all"));
    });
    const sort = state.gamesSort || "favorites";
    document.querySelectorAll("#view-games [data-games-sort]").forEach((btn) => {
      btn.classList.toggle("active", btn.dataset.gamesSort === sort);
    });
    const input = $("games-search-input");
    if (input) input.value = String(state.gamesSearch || "");
    renderAllGamesGrid();
    const focusTarget = () => {
      const grid = $("games-all-grid");
      const tiles = grid ? Array.from(grid.querySelectorAll(".grid-game-tile")) : [];
      const selectedEl = tiles.find((el) => el.dataset.id === String(state.selectedId)) || null;
      focusWithNav(selectedEl || tiles[0] || $("btn-games-back"));
    };
    if (typeof requestAnimationFrame === "function") requestAnimationFrame(focusTarget);
    else focusTarget();
  }

  function closeAllGames(restoreFocus = true) {
    state.gamesView = "home";
    document.body.dataset.gamesView = "home";
    $("games-all-view")?.classList.add("hidden");
    $("games-home-view")?.classList.remove("hidden");
    renderShelf();
    renderHero();
    if (!restoreFocus) return;
    const shelf = $("games-shelf");
    const tiles = shelf ? Array.from(shelf.querySelectorAll(".game-tile[data-id]")) : [];
    const selectedEl = tiles.find((el) => el.dataset.id === String(state.selectedId)) || null;
    if (selectedEl) focusWithNav(selectedEl);
    else if (nav && typeof nav.focusPrimaryForTab === "function") nav.focusPrimaryForTab();
  }

  function sortGridGames(list) {
    const sort = state.gamesSort || "favorites";
    const cmpTitle = (a, b) =>
      String(a.title || "").toLowerCase().localeCompare(String(b.title || "").toLowerCase()) ||
      String(a.id || "").localeCompare(String(b.id || ""));
    list.sort((a, b) => {
      if (sort === "favorites") {
        const favA = isFavorite(a) ? 0 : 1;
        const favB = isFavorite(b) ? 0 : 1;
        if (favA !== favB) return favA - favB;
        const diff = (Number(b.last_played) || 0) - (Number(a.last_played) || 0);
        if (diff !== 0) return diff;
        return cmpTitle(a, b);
      }
      if (sort === "alpha") return cmpTitle(a, b);
      const diff = (Number(b.last_played) || 0) - (Number(a.last_played) || 0);
      if (diff !== 0) return diff;
      return cmpTitle(a, b);
    });
    return list;
  }

  function renderAllGamesGrid() {
    const grid = $("games-all-grid");
    if (!grid) return;
    const captured = captureFocus(grid);
    const sourceFilter = state.filter || "all";
    const query = String(state.gamesSearch || "").trim().toLowerCase();
    const games = Array.isArray(state.games) ? state.games : [];

    const filtered = games.filter((g) => {
      if (sourceFilter !== "all" && g.source !== sourceFilter) return false;
      if (!query) return true;
      return (
        String(g.title || "").toLowerCase().includes(query) ||
        String(g.source || "").toLowerCase().includes(query)
      );
    });
    const list = sortGridGames(filtered);

    grid.innerHTML = "";
    for (const g of list) {
      const btn = document.createElement("button");
      btn.type = "button";
      const cover = imgUrl(g.cover);
      const selected = g.id === state.selectedId;
      btn.className = `grid-game-tile${selected ? " selected" : ""}${cover ? "" : " no-cover"}`;
      btn.dataset.id = g.id;
      btn.dataset.navKey = g.id;
      btn.setAttribute("role", "option");
      btn.setAttribute("aria-selected", String(selected));
      if (cover) {
        const img = document.createElement("img");
        img.src = cover;
        img.alt = g.title || "";
        img.loading = "lazy";
        btn.appendChild(img);
      } else {
        btn.appendChild(makeFallbackTile(g));
      }
      appendTileChrome(btn, g, Boolean(cover));

      btn.addEventListener("focus", () => selectGame(g.id, false));
      btn.addEventListener("click", () => {
        selectGame(g.id, false);
        launchSelected();
      });
      grid.appendChild(btn);
    }

    if (list.length === 0) {
      const empty = document.createElement("div");
      empty.className = "games-empty";
      empty.style.cssText = "grid-column:1/-1;padding:1.5rem 0.4rem;color:var(--text-muted);";
      empty.textContent = games.length === 0
        ? "No hay juegos en la biblioteca."
        : "No hay juegos que coincidan con el filtro.";
      grid.appendChild(empty);
    }

    const counter = $("games-all-counter");
    if (counter) counter.textContent = `${list.length} / ${games.length}`;
    const clearBtn = $("btn-games-search-clear");
    if (clearBtn) clearBtn.classList.toggle("hidden", !Boolean(state.gamesSearch));

    if (captured) {
      const tiles = Array.from(grid.querySelectorAll(".grid-game-tile"));
      const selectedEl = tiles.find((el) => el.dataset.id === String(state.selectedId)) || null;
      restoreFocusSafe(grid, captured, [selectedEl, tiles[0]].filter(Boolean));
    }
  }

  function openGamesSearchOsk() {
    const input = $("games-search-input");
    if (!input) return;
    try {
      input.focus({ preventScroll: true });
    } catch {
      try {
        input.focus();
      } catch {}
    }
    osk?.show?.(input, input.value, { submitLabel: "Filtrar" });
  }

  async function toggleFavorite(id = state.selectedId) {
    if (!id) return;
    const favs = ensureFavoriteSet();
    if (isTauri) {
      const res = await call("toggle_favorite_game", { id });
      if (!Array.isArray(res)) return;
      state.favoriteIds = new Set(res);
    } else {
      if (favs.has(id)) favs.delete(id);
      else favs.add(id);
      try {
        localStorage.setItem("sane-favorites", JSON.stringify([...favs]));
      } catch {}
    }
    const set = state.favoriteIds;
    for (const g of Array.isArray(state.games) ? state.games : []) {
      if (g) g.favorite = set.has(g.id);
    }
    syncFavoriteUi();
    renderShelf();
    renderAllGamesGrid();
    toast(set.has(id) ? "Fijado en favoritos" : "Quitado de favoritos");
  }

  function activeRemoteFallback() {
    const v = state.vesktop || {};
    const list = Array.isArray(v.voice_channels) ? v.voice_channels : [];
    return list.find((c) => Number(c.member_count || 0) > 0 && c.id !== v.channel_id) || null;
  }

  function renderHomeWidgets() {
    const sf = state.sf || {};
    const ambientMusic = $("ambient-music");
    const showMusic = state.tab === "games" && state.gamesView !== "all" && Boolean(sf.available && sf.title);
    if (ambientMusic) {
      ambientMusic.classList.toggle("hidden", !showMusic);
      if (showMusic) {
        if ($("ambient-music-title")) $("ambient-music-title").textContent = sf.title || "Música";
        if ($("ambient-music-sub")) $("ambient-music-sub").textContent = sf.artist || sf.player_name || "Reproduciendo";
        setArtSlot($("ambient-music-art"), imgUrl(sf.art_url), sf.title || "Portada", "hw-art");
      }
    }

    const voiceView = getViews?.()?.voice;
    const makeChip = (member, small) =>
      typeof voiceView?.makeAvatarChip === "function"
        ? voiceView.makeAvatarChip(member, small)
        : fallbackMakeAvatarChip(member, small);
    const activeRemote =
      typeof voiceView?.activeRemoteVoiceChannel === "function"
        ? () => voiceView.activeRemoteVoiceChannel()
        : activeRemoteFallback;

    const v = state.vesktop || {};
    const ambientVoice = $("ambient-voice");
    const liveCh = !v.in_voice ? activeRemote() : null;
    const showVoice = state.tab === "games" && state.gamesView !== "all" && Boolean(v.in_voice || liveCh);
    if (ambientVoice) {
      ambientVoice.classList.toggle("hidden", !showVoice);
      if (showVoice) {
        const avBox = $("ambient-voice-avatars");
        if (avBox) avBox.innerHTML = "";
        if (v.in_voice) {
          if ($("ambient-voice-title")) $("ambient-voice-title").textContent = v.channel_name || "En voz";
          if ($("ambient-voice-sub")) $("ambient-voice-sub").textContent = v.self_mute ? "Silenciado" : (v.guild_name || "En llamada");
          if (avBox) (v.members || []).slice(0, 3).forEach((m) => avBox.appendChild(makeChip(m, true)));
        } else if (liveCh) {
          if ($("ambient-voice-title")) $("ambient-voice-title").textContent = liveCh.name;
          if ($("ambient-voice-sub")) $("ambient-voice-sub").textContent = `${liveCh.member_count} en voz`;
          if (avBox) (liveCh.members || []).slice(0, 3).forEach((m) => avBox.appendChild(makeChip(m, true)));
        }
      }
    }

    $("dock-dot-voice")?.classList.toggle("hidden", !Boolean(v.in_voice || liveCh));
    $("dock-dot-music")?.classList.toggle("hidden", !Boolean(sf.available && sf.playing));
    syncActivityPill(state);
  }

  function clearGoptConfirm() {
    clearTimeout(goptTimer);
    goptTimer = null;
    if (!goptPending) return;
    const btn = $(goptPending);
    if (btn && btn.dataset.origLabel) {
      const span = btn.querySelector("span") || btn;
      span.textContent = btn.dataset.origLabel;
    }
    goptPending = "";
  }

  const PEPOMOTE_PREF_LABELS = {
    auto: "Auto",
    always: "Siempre PepoMote",
    physical: "Solo mando físico",
  };
  const PEPOMOTE_PREF_CYCLE = ["auto", "always", "physical"];

  function syncGameOptionsModal() {
    const g = selectedGame();
    if (!g) return;
    const isSteam = g.source === "steam" && Boolean(g.app_id);
    const isDolphin = g.source === "dolphin";
    if ($("gopt-title")) $("gopt-title").textContent = g.title || "Opciones";
    if ($("gopt-meta")) {
      const src = String(g.source || "").toUpperCase();
      const plat = isDolphin ? ` · ${(g.platform || "wii").toUpperCase()}` : "";
      $("gopt-meta").textContent = `${src}${plat} · ${g.installed ? "Instalado" : "No instalado"}`;
    }
    const fav = isFavorite(g);
    const favSpan = $("gopt-favorite")?.querySelector("span");
    if (favSpan) favSpan.textContent = fav ? "Quitar de favoritos" : "Fijar en favoritos";
    $("gopt-close-session")?.classList.toggle("hidden", !Boolean(state.session));
    if ($("gopt-gs-val")) $("gopt-gs-val").textContent = state.gamescope ? "ON" : "OFF";
    $("gopt-proton")?.classList.toggle("hidden", !isSteam);
    if (isSteam && $("gopt-proton-val")) {
      $("gopt-proton-val").textContent = protonLabelFor(state.protonByApp[g.app_id] ?? "");
    }
    $("gopt-pepomote")?.classList.toggle("hidden", !isDolphin);
    if (isDolphin && $("gopt-pepomote-val")) {
      const pref = state.pepomotePrefs?.[g.id] || "auto";
      $("gopt-pepomote-val").textContent = PEPOMOTE_PREF_LABELS[pref] || "Auto";
    }
    $("gopt-fetch-cover")?.classList.toggle("hidden", !(g.source !== "steam" || !g.cover));
    if ($("gopt-cover-val")) $("gopt-cover-val").textContent = g.cover ? "Actualizar" : "Buscar";
    $("gopt-validate")?.classList.toggle("hidden", !(isSteam && g.installed));
    $("gopt-uninstall")?.classList.toggle("hidden", !(isSteam && g.installed));
    $("gopt-remove-custom")?.classList.toggle("hidden", g.source !== "custom");
  }

  function applyArtworkUpdate(upd) {
    if (!upd?.id) return;
    const item = state.games?.find((x) => x.id === upd.id);
    if (!item) return;
    const selectedId = state.selectedId;
    const active = document.activeElement;
    const activeKey = active?.dataset?.navKey || active?.dataset?.id || "";
    if (upd.cover) item.cover = upd.cover;
    if (upd.hero) item.hero = upd.hero;
    renderShelf();
    renderHero();
    if (state.gamesView === "all") renderAllGamesGrid();
    state.selectedId = selectedId;
    if (active && document.activeElement !== active) {
      let target = null;
      if (active.isConnected) target = active;
      else if (activeKey) {
        const container = state.gamesView === "all" ? $("games-all-grid") : $("games-shelf");
        target = container?.querySelector(`[data-nav-key="${cssAttr(activeKey)}"]`) || null;
      } else if (active.id) target = document.getElementById(active.id);
      if (target) focusWithNav(target);
    }
  }

  function openGameOptionsModal() {
    const g = selectedGame();
    const modal = $("game-options-modal");
    if (!g || !modal) return;
    clearGoptConfirm();
    syncGameOptionsModal();
    state.gameOptionsModalOpen = true;
    modal.classList.remove("hidden");
    sfx?.overlayOpen?.();
    const focusFirst = () => focusWithNav($("gopt-favorite"));
    if (typeof requestAnimationFrame === "function") requestAnimationFrame(focusFirst);
    else focusFirst();
  }

  function closeGameOptionsModal(restore = true) {
    if (!state.gameOptionsModalOpen) return;
    clearGoptConfirm();
    state.gameOptionsModalOpen = false;
    $("game-options-modal")?.classList.add("hidden");
    sfx?.overlayClose?.();
    if (!restore) return;
    const focusBack = () => {
      if (state.gamesView === "all") {
        const sel = document.querySelector(`#games-all-grid .grid-game-tile[data-id="${cssAttr(state.selectedId)}"]`);
        focusWithNav(sel || $("btn-games-back"));
      } else {
        focusWithNav($("btn-game-options"));
      }
    };
    if (typeof requestAnimationFrame === "function") requestAnimationFrame(focusBack);
    else focusBack();
  }

  async function refreshAppGamescope(appId) {
    if (!isTauri || !appId) return;
    const on = await call("get_app_gamescope", { appId });
    state.gamescopeByApp[appId] = Boolean(on);
    const g = selectedGame();
    if (g && g.app_id === appId) {
      state.gamescope = Boolean(on);
      if ($("txt-gs")) $("txt-gs").textContent = on ? "ON" : "OFF";
      if ($("gopt-gs-val")) $("gopt-gs-val").textContent = on ? "ON" : "OFF";
    }
  }

  async function toggleGamescopeForSelected() {
    const g = selectedGame();
    if (!g) return;
    const next = !state.gamescope;
    if (g.source === "steam" && g.app_id) {
      if ($("txt-gs")) $("txt-gs").textContent = "...";
      if ($("gopt-gs-val")) $("gopt-gs-val").textContent = "...";
      toast(`${next ? "Activando" : "Desactivando"} Gamescope en ${g.title}...`, 3200);
      const applied = await call("set_app_gamescope", { appId: g.app_id, enable: next });
      if (applied !== null) {
        state.gamescopeByApp[g.app_id] = Boolean(applied);
        state.gamescope = Boolean(applied);
        if ($("txt-gs")) $("txt-gs").textContent = applied ? "ON" : "OFF";
        if ($("gopt-gs-val")) $("gopt-gs-val").textContent = applied ? "ON" : "OFF";
        toast(`Gamescope en ${g.title}: ${applied ? "ON" : "OFF"}`);
      } else {
        if ($("txt-gs")) $("txt-gs").textContent = state.gamescope ? "ON" : "OFF";
        if ($("gopt-gs-val")) $("gopt-gs-val").textContent = state.gamescope ? "ON" : "OFF";
      }
      return;
    }
    state.gamescope = next;
    g.use_gamescope = next;
    if ($("txt-gs")) $("txt-gs").textContent = next ? "ON" : "OFF";
    if ($("gopt-gs-val")) $("gopt-gs-val").textContent = next ? "ON" : "OFF";
  }

  function protonLabelFor(toolId) {
    if (!toolId) return "Auto";
    const found = state.protonTools.find((t) => t.id === toolId);
    return found ? found.label : toolId.replace(/-x86_64$/, "");
  }

  async function refreshAppProton(appId) {
    if (!isTauri || !appId) return;
    const cur = await call("get_app_proton", { appId });
    state.protonByApp[appId] = typeof cur === "string" ? cur : "";
    const g = selectedGame();
    if (g && g.app_id === appId) {
      const lbl = protonLabelFor(state.protonByApp[appId]);
      if ($("txt-proton")) $("txt-proton").textContent = lbl;
      if ($("gopt-proton-val")) $("gopt-proton-val").textContent = lbl;
    }
  }

  function openProtonModal() {
    const g = selectedGame();
    if (!g || g.source !== "steam" || !g.app_id || state.protonBusy) return;
    const modal = $("proton-modal");
    const listEl = $("proton-list");
    if (!modal || !listEl) return;

    const modalTitle = $("proton-modal-title");
    if (modalTitle) modalTitle.textContent = `Proton · ${g.title}`;
    const curId = state.protonByApp[g.app_id] ?? "";
    const tools = state.protonTools.length ? state.protonTools : [{ id: "", label: "Auto" }];

    listEl.innerHTML = "";
    let activeBtn = null;
    for (const tool of tools) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = `proton-opt${tool.id === curId ? " active" : ""}`;
      btn.setAttribute("role", "option");
      btn.setAttribute("aria-selected", String(tool.id === curId));
      const nameSpan = document.createElement("span");
      nameSpan.textContent = tool.label;
      btn.appendChild(nameSpan);
      if (tool.id === curId) {
        const tag = document.createElement("small");
        tag.textContent = "ACTIVO";
        btn.appendChild(tag);
        activeBtn = btn;
      }
      btn.addEventListener("click", () => selectProton(tool));
      listEl.appendChild(btn);
    }

    state.protonModalOpen = true;
    modal.classList.remove("hidden");
    sfx?.overlayOpen?.();
    if (typeof requestAnimationFrame === "function") {
      requestAnimationFrame(() => focusWithNav(activeBtn || listEl.querySelector(".proton-opt")));
    } else {
      focusWithNav(activeBtn || listEl.querySelector(".proton-opt"));
    }
  }

  function closeProtonModal(restoreFocusFlag = true) {
    if (!state.protonModalOpen) return;
    state.protonModalOpen = false;
    $("proton-modal")?.classList.add("hidden");
    sfx?.overlayClose?.();
    if (restoreFocusFlag) {
      const target = state.gameOptionsModalOpen ? $("gopt-proton") : $("btn-game-options");
      const focusBtn = () => focusWithNav(target);
      if (typeof requestAnimationFrame === "function") requestAnimationFrame(focusBtn);
      else focusBtn();
    }
  }

  async function selectProton(tool) {
    const g = selectedGame();
    closeProtonModal(true);
    if (!g || g.source !== "steam" || !g.app_id || state.protonBusy) return;
    const curId = state.protonByApp[g.app_id] ?? "";
    if (tool.id === curId) return;

    state.protonBusy = true;
    if ($("txt-proton")) $("txt-proton").textContent = `${tool.label}…`;
    if ($("gopt-proton-val")) $("gopt-proton-val").textContent = `${tool.label}…`;
    toast(`Aplicando ${tool.label} a ${g.title}...`, 3500);
    try {
      const applied = await call("set_app_proton", { appId: g.app_id, toolId: tool.id });
      if (applied !== null) {
        state.protonByApp[g.app_id] = applied;
        const lbl = protonLabelFor(applied);
        if ($("txt-proton")) $("txt-proton").textContent = lbl;
        if ($("gopt-proton-val")) $("gopt-proton-val").textContent = lbl;
        toast(`Compatibilidad: ${lbl}`);
      }
    } finally {
      state.protonBusy = false;
    }
  }

  function isLaunchScreenOpen() {
    const el = $("launch-screen");
    return Boolean(el && !el.classList.contains("hidden"));
  }

  function showLaunchScreen(title, coverPath, phaseText = "Preparando lanzamiento...") {
    const el = $("launch-screen");
    if (!el) return;
    clearTimeout(launchHideTimer);
    const titleEl = $("launch-title");
    if (titleEl) titleEl.textContent = `Iniciando ${title}`;
    updateLaunchPhase(phaseText);
    const cover = imgUrl(coverPath);
    const bg = $("launch-bg");
    if (bg) bg.style.backgroundImage = cover ? `url("${cover}")` : "none";
    setArtSlot($("launch-cover-slot"), cover, title || "", "launch-cover");
    launchStartedAt = Date.now();
    const elapsed = $("launch-elapsed");
    if (elapsed) elapsed.textContent = "0s";
    clearInterval(launchTimer);
    launchTimer = setInterval(() => {
      const secs = Math.max(0, Math.floor((Date.now() - launchStartedAt) / 1000));
      const elElapsed = $("launch-elapsed");
      if (elElapsed) elElapsed.textContent = `${secs}s`;
    }, 500);
    el.classList.remove("hidden");
    const focusHide = () => focusWithNav($("launch-hide-btn"));
    if (typeof requestAnimationFrame === "function") requestAnimationFrame(focusHide);
    else focusHide();
  }

  function updateLaunchPhase(phaseText) {
    const el = $("launch-phase");
    if (el) el.textContent = phaseText;
  }

  function hideLaunchScreen() {
    clearInterval(launchTimer);
    launchTimer = null;
    clearTimeout(launchHideTimer);
    launchHideTimer = null;
    $("launch-screen")?.classList.add("hidden");
    if (nav && typeof nav.focusPrimaryForTab === "function") nav.focusPrimaryForTab();
  }

  function renderSession() {
    const active = Boolean(state.session);
    $("hero-session")?.classList.toggle("hidden", !active);
    $("btn-close-session")?.classList.toggle("hidden", !active);
    $("ov-close-session")?.classList.toggle("hidden", !active);
    if (active) {
      const heroSession = $("hero-session");
      if (heroSession) heroSession.textContent = `Activo: ${state.session.title}`;
    }
  }

  async function launchGameDirect(g, pepomoteOverride = null) {
    if (!g || !g.installed || launching || state.overlayOpen) return;
    if (state.session) {
      if (state.session.id === g.id) {
        call("focus_game");
      } else {
        toast(`Ya hay un juego abierto: ${state.session.title}`);
      }
      return;
    }
    sfx?.launch?.();
    launching = true;
    showLaunchScreen(g.title, g.cover || g.hero, "Iniciando proceso...");
    try {
      const args = {
        id: g.id,
        gamescope: g.source === "steam" ? false : state.gamescope,
      };
      if (pepomoteOverride) args.pepomoteOverride = pepomoteOverride;
      const session = await call("launch_game", args);
      if (session) {
        const maxPlayed = state.games.reduce((m, item) => Math.max(m, Number(item.last_played) || 0), 0);
        g.last_played = Math.max(Math.floor(Date.now() / 1000), maxPlayed + 1);
        sortGamesList(state.games);
        state.selectedId = g.id;
        renderShelf();
        renderHero();
        const shelf = $("games-shelf");
        if (shelf) shelf.scrollLeft = 0;
        updateShelfChrome();
        state.session = session;
        renderSession();
        updateLaunchPhase("Esperando ventana del juego...");
      } else {
        hideLaunchScreen();
      }
    } finally {
      setTimeout(() => {
        launching = false;
      }, 800);
    }
  }

  async function launchSelected() {
    const g = selectedGame();
    if (!g || !g.installed || launching || state.overlayOpen) return;
    if (state.session) {
      if (state.session.id === g.id) call("focus_game");
      else toast(`Ya hay un juego abierto: ${state.session.title}`);
      return;
    }
    if (g.source === "dolphin" && (g.platform || "wii") === "wii") {
      const pref = state.pepomotePrefs?.[g.id] || "auto";
      if (pref !== "physical") {
        const st = await call("pepomote_status");
        const hasPlayers = Array.isArray(st?.players) && st.players.length > 0;
        if (!hasPlayers && typeof deps.getViews?.()?.pepomote?.open === "function") {
          deps.getViews().pepomote.open({ prelaunchGame: g });
          return;
        }
      }
    }
    await launchGameDirect(g, null);
  }

  async function launchMedia(id, title) {
    sfx?.launch?.();
    showLaunchScreen(title, "", "Abriendo aplicación...");
    const session = await call("launch_media", { id });
    if (session) {
      state.session = session;
      renderSession();
      updateLaunchPhase("Esperando ventana...");
    } else {
      hideLaunchScreen();
    }
  }

  async function closeSession() {
    hideLaunchScreen();
    await call("close_active_session");
    state.session = null;
    renderSession();
    toast("Sesión cerrada");
  }

  async function handleGamesUpdated(cfg) {
    if (isTauri) {
      const games = await call("list_games");
      if (Array.isArray(games)) {
        state.games = games;
        if (!state.games.some((g) => g.id === state.selectedId)) {
          state.selectedId = state.games[0]?.id || null;
        }
        initFavorites();
        renderShelf();
        renderHero();
        renderAllGamesGrid();
      }
      return;
    }
    const custom = Array.isArray(cfg?.custom_games) ? cfg.custom_games : [];
    const base = state.games.filter((g) => g.source !== "custom");
    const mapped = custom.map((item) => ({
      id: item.id,
      title: item.title,
      source: "custom",
      exec: item.exec,
      args: Array.isArray(item.args) ? item.args : [],
      cover: item.cover || null,
      hero: null,
      installed: true,
      use_gamescope: Boolean(item.use_gamescope),
      app_id: null,
      rom_path: null,
    }));
    state.games = [...base, ...mapped];
    if (!state.games.some((g) => g.id === state.selectedId)) {
      state.selectedId = state.games[0]?.id || null;
    }
    initFavorites();
    renderShelf();
    renderHero();
    renderAllGamesGrid();
  }

  function sfCmd(action, value) {
    const fn = getViews?.()?.music?.sfCmd;
    if (typeof fn === "function") return fn(action, value);
  }

  function vesktopCmd(action, extra = {}) {
    const fn = getViews?.()?.voice?.vesktopCmd;
    if (typeof fn === "function") return fn(action, extra);
  }

  function openTab(tab) {
    const views = getViews?.();
    const setter = views?.shell?.setTab || views?.setTab;
    if (typeof setter === "function") {
      setter(tab);
      return;
    }
    document.querySelector(`.tab[data-tab="${tab}"]`)?.click();
  }

  function bindEvents() {
    $("btn-play")?.addEventListener("click", () => launchSelected());
    $("btn-game-options")?.addEventListener("click", () => openGameOptionsModal());
    document.querySelectorAll('[data-action="close-game-options"]').forEach((el) => {
      el.addEventListener("click", () => closeGameOptionsModal(true));
    });
    $("gopt-favorite")?.addEventListener("click", () => {
      toggleFavorite();
      syncGameOptionsModal();
    });
    $("gopt-close-session")?.addEventListener("click", () => {
      closeGameOptionsModal(false);
      closeSession();
    });
    $("gopt-gamescope")?.addEventListener("click", () => toggleGamescopeForSelected());
    $("gopt-fetch-cover")?.addEventListener("click", async () => {
      const g = selectedGame();
      if (!g) return;
      toast("Buscando carátula…");
      const res = await call("artwork_fetch_game", { id: g.id, force: true });
      if (res && (res.cover || res.hero)) {
        applyArtworkUpdate(res);
        syncGameOptionsModal();
        toast("Carátula actualizada");
      } else {
        toast("No se encontró carátula para este juego");
      }
    });
    $("gopt-proton")?.addEventListener("click", () => openProtonModal());
    $("gopt-pepomote")?.addEventListener("click", async () => {
      const g = selectedGame();
      if (!g || g.source !== "dolphin") return;
      const cur = state.pepomotePrefs?.[g.id] || "auto";
      const next = PEPOMOTE_PREF_CYCLE[(PEPOMOTE_PREF_CYCLE.indexOf(cur) + 1) % PEPOMOTE_PREF_CYCLE.length];
      const updated = await call("pepomote_set_game_pref", { gameId: g.id, pref: next });
      if (updated && typeof updated === "object") state.pepomotePrefs = updated;
      else state.pepomotePrefs = { ...(state.pepomotePrefs || {}), [g.id]: next };
      syncGameOptionsModal();
      toast(`PepoMote: ${PEPOMOTE_PREF_LABELS[next]}`);
    });
    $("gopt-validate")?.addEventListener("click", () => {
      const g = selectedGame();
      if (!g?.app_id) return;
      closeGameOptionsModal(true);
      toast(`Verificando ${g.title} en Steam…`, 3500);
      call("trigger_steam_validate", { appId: g.app_id });
    });
    $("gopt-uninstall")?.addEventListener("click", () => {
      const g = selectedGame();
      if (!g?.app_id) return;
      if (goptPending !== "gopt-uninstall") {
        clearGoptConfirm();
        const btn = $("gopt-uninstall");
        const span = btn?.querySelector("span") || btn;
        if (btn && span) {
          btn.dataset.origLabel = span.textContent;
          span.textContent = "¿Confirmar desinstalación?";
        }
        goptPending = "gopt-uninstall";
        goptTimer = setTimeout(clearGoptConfirm, 3500);
        return;
      }
      clearGoptConfirm();
      closeGameOptionsModal(true);
      toast(`Abriendo desinstalación de ${g.title}…`, 3500);
      call("trigger_steam_uninstall", { appId: g.app_id });
    });
    $("gopt-remove-custom")?.addEventListener("click", async () => {
      const g = selectedGame();
      if (!g || g.source !== "custom") return;
      if (goptPending !== "gopt-remove-custom") {
        clearGoptConfirm();
        const btn = $("gopt-remove-custom");
        const span = btn?.querySelector("span") || btn;
        if (btn && span) {
          btn.dataset.origLabel = span.textContent;
          span.textContent = "¿Confirmar eliminación?";
        }
        goptPending = "gopt-remove-custom";
        goptTimer = setTimeout(clearGoptConfirm, 3500);
        return;
      }
      clearGoptConfirm();
      const res = await call("remove_custom_game", { id: g.id });
      if (res) {
        handleGamesUpdated(res);
        toast("Juego quitado de la biblioteca");
      }
      closeGameOptionsModal(true);
    });
    window.addEventListener("focusin", (e) => {
      if (!goptPending) return;
      const t = e.target;
      if (!(t instanceof Element) || t.closest(`#${goptPending}`) === null) {
        clearGoptConfirm();
      }
    });

    $("ambient-voice")?.addEventListener("click", () => openTab("voice"));
    $("ambient-music")?.addEventListener("click", () => openTab("music"));

    $("btn-favorite")?.addEventListener("click", () => toggleFavorite());
    $("btn-gamescope")?.addEventListener("click", () => toggleGamescopeForSelected());
    $("btn-proton")?.addEventListener("click", () => {
      sfx?.confirm?.();
      openProtonModal();
    });
    document.querySelectorAll('[data-action="close-proton"]').forEach((el) => {
      el.addEventListener("click", () => closeProtonModal(true));
    });
    $("btn-close-session")?.addEventListener("click", () => closeSession());
    $("btn-games-back")?.addEventListener("click", () => closeAllGames(true));
    $("launch-hide-btn")?.addEventListener("click", () => hideLaunchScreen());
    $("launch-cancel-btn")?.addEventListener("click", () => closeSession());

    $("games-search-input")?.addEventListener("input", (e) => {
      state.gamesSearch = e.target?.value || "";
      renderAllGamesGrid();
    });
    $("btn-games-search-osk")?.addEventListener("click", () => openGamesSearchOsk());
    $("btn-games-search-clear")?.addEventListener("click", () => {
      state.gamesSearch = "";
      const input = $("games-search-input");
      if (input) input.value = "";
      renderAllGamesGrid();
      if (input) {
        try {
          input.focus({ preventScroll: true });
        } catch {}
      }
    });

    document.querySelectorAll("#view-games [data-filter]").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.filter = btn.dataset.filter || "all";
        document.querySelectorAll("#view-games [data-filter]").forEach((x) => {
          x.classList.toggle("active", x === btn);
        });
        renderAllGamesGrid();
      });
    });
    document.querySelectorAll("#view-games [data-games-sort]").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.gamesSort = btn.dataset.gamesSort || "favorites";
        document.querySelectorAll("#view-games [data-games-sort]").forEach((x) => {
          x.classList.toggle("active", x === btn);
        });
        renderAllGamesGrid();
      });
    });

    $("games-shelf")?.addEventListener("scroll", updateShelfChrome, { passive: true });
    if (typeof window !== "undefined") {
      window.addEventListener("resize", updateShelfChrome, { passive: true });
    }

    document.querySelectorAll('[data-action="open-voice"]').forEach((el) => {
      el.addEventListener("click", () => openTab("voice"));
    });
    document.querySelectorAll('[data-action="open-music"]').forEach((el) => {
      el.addEventListener("click", () => openTab("music"));
    });
    document.querySelectorAll("[data-hw-sf]").forEach((b) => {
      b.addEventListener("click", (e) => {
        e.stopPropagation();
        sfCmd(b.dataset.hwSf);
      });
    });
    $("hw-vk-mute")?.addEventListener("click", (e) => {
      e.stopPropagation();
      vesktopCmd("toggle_mute");
    });
    $("hw-vk-deaf")?.addEventListener("click", (e) => {
      e.stopPropagation();
      vesktopCmd("toggle_deafen");
    });
    $("hw-vk-main")?.addEventListener("click", (e) => {
      e.stopPropagation();
      const ch = e.currentTarget?.dataset?.ch;
      if (ch) vesktopCmd("join_voice", { channelId: ch });
      else vesktopCmd("disconnect");
    });
  }

  return {
    initFavorites,
    selectedGame,
    renderHero,
    renderShelf,
    updateShelfChrome,
    selectGame,
    openAllGames,
    closeAllGames,
    renderAllGamesGrid,
    openGamesSearchOsk,
    toggleFavorite,
    renderHomeWidgets,
    refreshAppGamescope,
    toggleGamescopeForSelected,
    refreshAppProton,
    openProtonModal,
    closeProtonModal,
    selectProton,
    openGameOptionsModal,
    closeGameOptionsModal,
    applyArtworkUpdate,
    launchSelected,
    launchGameDirect,
    launchMedia,
    closeSession,
    showLaunchScreen,
    updateLaunchPhase,
    hideLaunchScreen,
    isLaunchScreenOpen,
    renderSession,
    handleGamesUpdated,
    bindEvents,
  };
}
