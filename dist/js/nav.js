/**
 * sane-console - nav.js
 * Navegación espacial por zonas, gamepad, teclado, glifos y retroceso de modales.
 */

import { $ } from "./ipc.js";

const svgCircle = (text, fill, stroke, textColor = "#fff") =>
  `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="${fill}" stroke="${stroke}" stroke-width="1.5"/><text x="12" y="16" text-anchor="middle" font-family="system-ui,sans-serif" font-size="11.5" font-weight="800" fill="${textColor}">${text}</text></svg>`;

const svgBumper = (label) =>
  `<svg class="g-svg wide" viewBox="0 0 38 24" aria-hidden="true"><rect x="1" y="3" width="36" height="18" rx="6" fill="#272430" stroke="#534C63" stroke-width="1.4"/><text x="19" y="15.8" text-anchor="middle" font-family="system-ui,sans-serif" font-size="10.5" font-weight="800" fill="#F2EDE4">${label}</text></svg>`;

const GLYPH_SVGS = {
  ps: {
    ok: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="#1E1C24" stroke="#4D475C" stroke-width="1.4"/><path d="M8.5 8.5l7 7M15.5 8.5l-7 7" stroke="#7EB6FF" stroke-width="2.3" stroke-linecap="round"/></svg>`,
    back: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="#1E1C24" stroke="#4D475C" stroke-width="1.4"/><circle cx="12" cy="12" r="4.6" fill="none" stroke="#F27D84" stroke-width="2.2"/></svg>`,
    tab: `${svgBumper("L1")}<span class="g-sep">/</span>${svgBumper("R1")}`,
    fav: svgCircle("△", "#1E1C24", "#4D475C", "#7EE0A6"),
    opt: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="#1E1C24" stroke="#4D475C" stroke-width="1.4"/><rect x="7.8" y="7.8" width="8.4" height="8.4" rx="1.2" fill="none" stroke="#E599DC" stroke-width="2.1"/></svg>`,
    gs: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="#1E1C24" stroke="#4D475C" stroke-width="1.4"/><rect x="7.8" y="7.8" width="8.4" height="8.4" rx="1.2" fill="none" stroke="#E599DC" stroke-width="2.1"/></svg>`,
    clip: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><rect x="6" y="4" width="12" height="16" rx="5.5" fill="#1E1C24" stroke="#534C63" stroke-width="1.4"/><path d="M9.5 10l2.5-2.5L14.5 10M12 7.5v6" stroke="#C9A9F0" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" fill="none"/></svg><span class="g-plus">+</span>${svgBumper("L1")}`,
    menu: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="#1E1C24" stroke="#6E3EA1" stroke-width="1.5"/><text x="12" y="15.5" text-anchor="middle" font-family="system-ui,sans-serif" font-size="8.8" font-weight="800" fill="#F2EDE4">PS</text></svg>`,
  },
  xbox: {
    ok: svgCircle("A", "#214029", "#6BD47E", "#D6F6DC"),
    back: svgCircle("B", "#472227", "#EB6B73", "#FDE0E3"),
    tab: `${svgBumper("LB")}<span class="g-sep">/</span>${svgBumper("RB")}`,
    fav: svgCircle("Y", "#4A3410", "#F0B42A", "#FFE7A1"),
    opt: svgCircle("X", "#1D314B", "#68AEFF", "#DCEBFF"),
    gs: svgCircle("X", "#1D314B", "#68AEFF", "#DCEBFF"),
    clip: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="#1E1C24" stroke="#534C63" stroke-width="1.4"/><rect x="7" y="7.5" width="7" height="6" rx="1" fill="none" stroke="#F2EDE4" stroke-width="1.4"/><path d="M10 15.5h7v-6" fill="none" stroke="#F2EDE4" stroke-width="1.4" stroke-linecap="round"/></svg><span class="g-plus">+</span>${svgBumper("LB")}`,
    menu: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="#1E1C24" stroke="#6BD47E" stroke-width="1.5"/><path d="M8 7.5c2 1.8 4 4.2 4 9M16 7.5c-2 1.8-4 4.2-4 9" stroke="#F2EDE4" stroke-width="1.7" stroke-linecap="round" fill="none"/></svg>`,
  },
  switch: {
    ok: svgCircle("A", "#2A2535", "#F2EDE4", "#F2EDE4"),
    back: svgCircle("B", "#2A2535", "#B3ACBE", "#F2EDE4"),
    tab: `${svgBumper("L")}<span class="g-sep">/</span>${svgBumper("R")}`,
    fav: svgCircle("X", "#2A2535", "#B3ACBE", "#F2EDE4"),
    opt: svgCircle("Y", "#2A2535", "#B3ACBE", "#F2EDE4"),
    gs: svgCircle("Y", "#2A2535", "#B3ACBE", "#F2EDE4"),
    clip: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="4" fill="#1E1C24" stroke="#534C63" stroke-width="1.5"/><circle cx="12" cy="12" r="4.5" fill="#B3ACBE"/></svg><span class="g-plus">+</span>${svgBumper("L")}`,
    menu: `<svg class="g-svg" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5" fill="#1E1C24" stroke="#534C63" stroke-width="1.5"/><path d="M7.5 12.2L12 8.2l4.5 4V16h-9v-3.8z" fill="#F2EDE4"/></svg>`,
  },
  pc: {
    ok: `<kbd class="g-key">Enter</kbd>`,
    back: `<kbd class="g-key">Esc</kbd>`,
    tab: `<kbd class="g-key">Tab</kbd>`,
    fav: `<kbd class="g-key">F</kbd>`,
    opt: `<kbd class="g-key">O</kbd>`,
    gs: `<kbd class="g-key">X</kbd>`,
    clip: `<kbd class="g-key">F10</kbd>`,
    menu: `<kbd class="g-key">F12</kbd>`,
  },
};

const rectWidth = (r) => {
  if (Number.isFinite(r.width)) return r.width;
  return Math.max(0, (Number(r.right) || 0) - (Number(r.left) || 0));
};
const rectHeight = (r) => {
  if (Number.isFinite(r.height)) return r.height;
  return Math.max(0, (Number(r.bottom) || 0) - (Number(r.top) || 0));
};
const rectCenterX = (r) => r.left + rectWidth(r) / 2;
const rectCenterY = (r) => r.top + rectHeight(r) / 2;

function intervalGap(aStart, aEnd, bStart, bEnd) {
  return Math.max(0, Math.max(aStart, bStart) - Math.min(aEnd, bEnd));
}

export function createNavController(deps = {}) {
  const { state, sfx, osk } = deps;
  const lastFocusedByZone = new Map();

  function isModalOpenById(id) {
    const el = $(id);
    return Boolean(el && !el.classList.contains("hidden"));
  }

  function anyExtraModalOpen() {
    return isModalOpenById("wizard-modal") || isModalOpenById("add-game-modal") || Boolean(state.pepomoteModalOpen);
  }

  function anyModalOpen() {
    return (
      anyExtraModalOpen() ||
      Boolean(state.updateModalOpen) ||
      Boolean(state.dlGameModalOpen) ||
      Boolean(state.clipModalOpen) ||
      Boolean(state.clipSettingsModalOpen) ||
      Boolean(state.protonModalOpen) ||
      Boolean(state.gameOptionsModalOpen) ||
      Boolean(state.controllersModalOpen) ||
      Boolean(state.wifiPassModalOpen)
    );
  }

  function isLaunchScreenOpen() {
    if (typeof deps.isLaunchScreenOpen === "function") return Boolean(deps.isLaunchScreenOpen());
    const el = $("launch-screen");
    return Boolean(el && !el.classList.contains("hidden"));
  }

  function activeRoot() {
    if (isModalOpenById("wizard-modal")) return $("wizard-modal");
    if (isModalOpenById("add-game-modal")) return $("add-game-modal");
    if (state.updateModalOpen) return $("update-modal");
    if (state.dlGameModalOpen) return $("dl-game-modal");
    if (state.clipModalOpen) return $("clip-modal");
    if (state.clipSettingsModalOpen) return $("clip-settings-modal");
    if (state.pepomoteModalOpen) return $("pepomote-modal");
    if (state.protonModalOpen) return $("proton-modal");
    if (state.gameOptionsModalOpen) return $("game-options-modal");
    if (state.controllersModalOpen) return $("controllers-modal");
    if (state.wifiPassModalOpen) return $("wifi-pass-modal");
    const launch = $("launch-screen");
    if (launch && !launch.classList.contains("hidden")) return launch;
    if (state.overlayOpen) return $("overlay");
    return document.querySelector(".view.active");
  }

  function spatialCandidates(root) {
    if (!root) return [];
    return Array.from(root.querySelectorAll("button, input, [tabindex]")).filter(
      (el) =>
        !el.disabled &&
        !el.classList.contains("hidden") &&
        !el.closest(".hidden") &&
        el.offsetParent !== null &&
        el.tabIndex >= 0
    );
  }

  function focusEl(el) {
    if (!el) return;
    document.querySelectorAll(".is-focused").forEach((x) => x.classList.remove("is-focused"));
    el.classList.add("is-focused");
    try {
      el.focus({ preventScroll: true });
    } catch {
      try {
        el.focus();
      } catch {}
    }
    if (typeof el.scrollIntoView === "function") {
      try {
        el.scrollIntoView({ block: "nearest", inline: "nearest" });
      } catch {}
    }
    const zone = el.closest?.("[data-nav-zone]");
    if (zone) {
      const active = activeRoot();
      const root = active && active.contains?.(el)
        ? active
        : el.closest?.(".view, #overlay, #launch-screen, [role='dialog']") || document.body;
      const rootKey = root.id || root.dataset?.view || "root";
      lastFocusedByZone.set(`${rootKey}::${zone.dataset.navZone}`, el);
    }
    if (el.dataset?.id && (
      el.classList.contains("game-tile") ||
      el.classList.contains("grid-game-tile") ||
      el.classList.contains("all-games-tile")
    )) {
      deps.onSelectGame?.(el.dataset.id, true);
    }
  }

  function primaryForTab(tab = state.tab) {
    if (tab === "games") {
      if (state.gamesView === "all") {
        const allTiles = Array.from(
          document.querySelectorAll(
            "#games-all-grid .grid-game-tile, #games-all-grid .game-tile, .grid-game-tile"
          )
        );
        const selected = state.selectedId != null
          ? allTiles.find((el) => el.dataset.id === String(state.selectedId))
          : null;
        const tile = selected || allTiles[0] || document.querySelector(".all-games-tile");
        if (tile) return tile;
        return $("btn-games-back");
      }
      const tiles = Array.from(document.querySelectorAll(".game-tile"));
      const selected = state.selectedId != null
        ? tiles.find((el) => el.dataset.id === String(state.selectedId))
        : null;
      const tile = selected || tiles[0];
      if (tile) return tile;
      const play = $("btn-play");
      if (play && !play.disabled) return play;
      return (
        document.querySelector("#view-games .filter-row .chip.active") ||
        document.querySelector(".tab.active")
      );
    }
    if (tab === "clips") return $("btn-rec-save");
    if (tab === "voice") return $("btn-vk-mute");
    if (tab === "media") return document.querySelector("#view-media .media-tile");
    if (tab === "music") return $("sf-play-btn");
    if (tab === "downloads") {
      return document.querySelector("#view-downloads [data-dl-pane].active") || $("btn-open-steam-dl");
    }
    if (tab === "system") {
      return document.querySelector(".settings-nav-item.active") || document.querySelector(".settings-nav-item");
    }
    return null;
  }

  function primaryForRoot(root) {
    if (!root) return null;
    const id = root.id;
    if (id === "wizard-modal") {
      return (
        root.querySelector(".wizard-step:not(.hidden) button:not(:disabled), .wizard-step:not(.hidden) input:not(:disabled)") ||
        $("btn-wizard-next")
      );
    }
    if (id === "add-game-modal") {
      return (
        root.querySelector("#add-game-candidates button:not(:disabled)") ||
        $("add-game-title") ||
        $("btn-add-game-rescan")
      );
    }
    if (id === "update-modal") {
      return state.updateNeedsSudo ? $("upd-pass-input") : $("btn-upd-start");
    }
    if (id === "dl-game-modal") return $("dl-game-play");
    if (id === "clip-modal") return $("clip-btn-play");
    if (id === "clip-settings-modal") return $("btn-rec-replay");
    if (id === "proton-modal") return root.querySelector(".proton-opt");
    if (id === "game-options-modal") return $("gopt-favorite");
    if (id === "controllers-modal") {
      const first = spatialCandidates($("controllers-grid"))[0];
      return first || $("btn-connect-bt-pad");
    }
    if (id === "wifi-pass-modal") {
      return $("wifi-pass-input") || $("btn-wifi-pass-connect");
    }
    if (id === "launch-screen") return $("launch-hide-btn");
    if (id === "overlay") return root.querySelector(".ov-item");
    if (root.classList?.contains("view")) return primaryForTab();
    return spatialCandidates(root)[0] || null;
  }

  function focusPrimaryForTab() {
    if (anyModalOpen() || state.overlayOpen || isLaunchScreenOpen()) return;
    focusEl(primaryForTab());
  }

  function groupVisualRows(els, threshold = 16) {
    const rows = [];
    const entries = Array.from(els || [])
      .map((el) => ({ el, r: el.getBoundingClientRect() }))
      .filter(({ r }) => rectWidth(r) > 0 && rectHeight(r) > 0)
      .sort((a, b) => a.r.top - b.r.top || a.r.left - b.r.left);
    for (const entry of entries) {
      const lastRow = rows[rows.length - 1];
      if (lastRow && Math.abs(lastRow[0].r.top - entry.r.top) <= threshold) {
        lastRow.push(entry);
      } else {
        rows.push([entry]);
      }
    }
    rows.forEach((row) => row.sort((a, b) => a.r.left - b.r.left));
    return rows;
  }

  function visibleZoneRect(zone, root) {
    const zr = zone.getBoundingClientRect();
    let top = zr.top;
    let bottom = zr.bottom;
    let left = zr.left;
    let right = zr.right;
    let anc = zone.parentElement;
    while (anc && anc !== root && anc !== document.body) {
      const ov = getComputedStyle(anc).overflowY;
      if (ov === "auto" || ov === "scroll") {
        const ar = anc.getBoundingClientRect();
        top = Math.max(top, ar.top);
        bottom = Math.min(bottom, ar.bottom);
        left = Math.max(left, ar.left);
        right = Math.min(right, ar.right);
      }
      anc = anc.parentElement;
    }
    if (bottom < top) bottom = top;
    if (right < left) right = left;
    return { top, bottom, left, right, width: right - left, height: bottom - top };
  }

  function findAdjacentZoneTarget(root, curZone, curRect, dir) {
    if (!root || !curZone) return null;
    if (dir !== "up" && dir !== "down") return null;

    const curZoneRect = visibleZoneRect(curZone, root);
    const zones = Array.from(root.querySelectorAll("[data-nav-zone]"))
      .filter((z) => {
        if (z === curZone) return false;
        if (z.contains(curZone) || curZone.contains(z)) return false;
        if (z.classList.contains("hidden") || z.closest(".hidden") || z.offsetParent === null) return false;
        return spatialCandidates(z).length > 0;
      })
      .map((z) => ({ zone: z, rect: visibleZoneRect(z, root) }));

    const curCenterY = rectCenterY(curZoneRect);
    const inDirection = (z) => {
      if (dir === "up") {
        if (z.rect.bottom <= curZoneRect.top + 8) return true;
        return rectCenterY(z.rect) < curCenterY;
      }
      if (z.rect.top >= curZoneRect.bottom - 8) return true;
      return rectCenterY(z.rect) > curCenterY;
    };

    let candidates = zones.filter(inDirection);
    const primary = dir === "up"
      ? zones.filter((z) => z.rect.bottom <= curZoneRect.top + 8)
      : zones.filter((z) => z.rect.top >= curZoneRect.bottom - 8);
    if (primary.length) candidates = primary;
    if (!candidates.length) return null;

    candidates.sort((a, b) =>
      dir === "up"
        ? b.rect.bottom - a.rect.bottom
        : a.rect.top - b.rect.top
    );

    const targetZone = candidates[0].zone;
    const targetCandidates = spatialCandidates(targetZone);

    const zoneName = targetZone.dataset.navZone;
    if (zoneName) {
      const rootKey = root.id || root.dataset?.view || "root";
      const remembered = lastFocusedByZone.get(`${rootKey}::${zoneName}`);
      if (remembered && remembered.isConnected && targetZone.contains(remembered) && targetCandidates.includes(remembered)) {
        return remembered;
      }
    }

    const rows = groupVisualRows(targetCandidates, 16);
    if (!rows.length) return targetCandidates[0] || null;
    const entryRow = dir === "up" ? rows[rows.length - 1] : rows[0];
    const curCx = rectCenterX(curRect);
    let best = null;
    let bestDist = Infinity;
    for (const entry of entryRow) {
      const dist = Math.abs(rectCenterX(entry.r) - curCx);
      if (dist < bestDist) {
        bestDist = dist;
        best = entry.el;
      }
    }
    return best;
  }

  function findGeometricTarget(candidates, cur, cr, dir, strictOnly = false) {
    if (!candidates.length) return null;
    const cx = rectCenterX(cr);
    const cy = rectCenterY(cr);
    const isHoriz = dir === "left" || dir === "right";
    let best = null;
    let bestScore = Infinity;

    for (const el of candidates) {
      if (!el || el === cur) continue;
      const r = el.getBoundingClientRect();
      if (rectWidth(r) === 0 && rectHeight(r) === 0) continue;
      const dx = rectCenterX(r) - cx;
      const dy = rectCenterY(r) - cy;

      if (isHoriz) {
        if (intervalGap(cr.top, cr.bottom, r.top, r.bottom) > 0) continue;
        if (dir === "right" && !(r.left >= cr.right - 8 || dx > 6)) continue;
        if (dir === "left" && !(r.right <= cr.left + 8 || dx < -6)) continue;
        const edgeDist = dir === "right" ? Math.max(0, r.left - cr.right) : Math.max(0, cr.left - r.right);
        const score = edgeDist + 0.25 * Math.abs(dy);
        if (score < bestScore) { bestScore = score; best = el; }
      } else {
        if (intervalGap(cr.left, cr.right, r.left, r.right) > 0) continue;
        if (dir === "down" && !(r.top >= cr.bottom - 8 || dy > 6)) continue;
        if (dir === "up" && !(r.bottom <= cr.top + 8 || dy < -6)) continue;
        const edgeDist = dir === "down" ? Math.max(0, r.top - cr.bottom) : Math.max(0, cr.top - r.bottom);
        const score = edgeDist + 0.25 * Math.abs(dx);
        if (score < bestScore) { bestScore = score; best = el; }
      }
    }

    if (strictOnly) return best;
    if (!best) {
      bestScore = Infinity;
      for (const el of candidates) {
        if (!el || el === cur) continue;
        const r = el.getBoundingClientRect();
        if (rectWidth(r) === 0 && rectHeight(r) === 0) continue;
        const dx = rectCenterX(r) - cx;
        const dy = rectCenterY(r) - cy;
        let score;
        if (dir === "right") {
          if (dx <= 6) continue;
          const gapY = intervalGap(cr.top, cr.bottom, r.top, r.bottom);
          if (gapY > Math.abs(dx) * 0.75) continue;
          score = dx + gapY * 2.0;
        } else if (dir === "left") {
          if (dx >= -6) continue;
          const gapY = intervalGap(cr.top, cr.bottom, r.top, r.bottom);
          if (gapY > Math.abs(dx) * 0.75) continue;
          score = -dx + gapY * 2.0;
        } else if (dir === "down") {
          if (dy <= 6) continue;
          const gapX = intervalGap(cr.left, cr.right, r.left, r.right);
          if (gapX > Math.abs(dy) * 0.85) continue;
          score = dy * 2.2 + gapX;
        } else if (dir === "up") {
          if (dy >= -6) continue;
          const gapX = intervalGap(cr.left, cr.right, r.left, r.right);
          if (gapX > Math.abs(dy) * 0.85) continue;
          score = -dy * 2.2 + gapX;
        } else {
          continue;
        }
        if (score < bestScore) { bestScore = score; best = el; }
      }
    }
    return best;
  }

  function locateInRows(rows, cur) {
    for (let r = 0; r < rows.length; r++) {
      const c = rows[r].findIndex((entry) => entry.el === cur);
      if (c >= 0) return { r, c };
    }
    return null;
  }

  function moveSpatial(dir) {
    const root = activeRoot();
    if (!root) return;
    const items = spatialCandidates(root);
    if (!items.length) return;

    const cur = document.activeElement;
    if (!cur || !items.includes(cur)) {
      const primary = primaryForRoot(root);
      const target = primary && items.includes(primary) ? primary : items[0];
      if (target && target !== cur) {
        sfx?.move?.();
        focusEl(target);
      }
      return;
    }

    const curRect = cur.getBoundingClientRect();
    const moveTo = (target) => {
      if (!target || target === cur) return false;
      sfx?.move?.();
      focusEl(target);
      return true;
    };

    const curZoneRaw = cur.closest("[data-nav-zone]");
    const curZone = curZoneRaw && root.contains(curZoneRaw) ? curZoneRaw : null;
    if (!curZone) {
      const target = findGeometricTarget(items, cur, curRect, dir);
      moveTo(target);
      return;
    }

    const layout = curZone.dataset.navLayout || "row";
    const zoneItems = spatialCandidates(curZone);

    const outsideItems = () => items.filter((el) => !curZone.contains(el));

    const exitZone = () => {
      let scroller = curZone.parentElement;
      while (scroller && scroller !== root && scroller !== document.body) {
        const ov = getComputedStyle(scroller).overflowY;
        if (ov === "auto" || ov === "scroll") break;
        scroller = scroller.parentElement;
      }
      if (scroller === root || scroller === document.body) scroller = null;

      const adjacent = findAdjacentZoneTarget(root, curZone, curRect, dir);
      if (dir === "up" && !adjacent && scroller && scroller.scrollTop > 2) {
        scroller.scrollTo({ top: 0, behavior: "smooth" });
        return;
      }
      if (
        dir === "down" &&
        adjacent &&
        scroller &&
        (curZone.id === "wizard-step-4" || adjacent.closest("[data-nav-zone='wizard-actions']"))
      ) {
        scroller.scrollTo({ top: scroller.scrollHeight, behavior: "smooth" });
      }
      if (moveTo(adjacent)) return;
      const outside = outsideItems();
      if (!outside.length) return;
      const target = findGeometricTarget(outside, cur, curRect, dir);
      moveTo(target);
    };

    const exitHorizontal = () => {
      const outside = outsideItems();
      if (outside.length) {
        const target = findGeometricTarget(outside, cur, curRect, dir, true);
        if (moveTo(target)) return;
      }
      moveTo(findGeometricTarget(zoneItems, cur, curRect, dir, true));
    };

    if (!["row", "grid", "columns"].includes(layout)) {
      moveTo(findGeometricTarget(items, cur, curRect, dir));
      return;
    }

    if (layout === "columns") {
      const curColRaw = cur.closest("[data-nav-col]");
      const curCol = curColRaw && curZone.contains(curColRaw) ? curColRaw : null;
      const cols = Array.from(curZone.querySelectorAll("[data-nav-col]"))
        .filter((col) => !col.classList.contains("hidden") && !col.closest(".hidden") && col.offsetParent !== null)
        .sort((a, b) => a.getBoundingClientRect().left - b.getBoundingClientRect().left);

      if (!curCol || !cols.includes(curCol)) {
        moveTo(findGeometricTarget(items, cur, curRect, dir));
        return;
      }

      const colItems = spatialCandidates(curCol);
      const rows = groupVisualRows(colItems, 16);
      const pos = locateInRows(rows, cur);
      if (!pos) {
        moveTo(findGeometricTarget(items, cur, curRect, dir));
        return;
      }

      if (dir === "up" || dir === "down") {
        if (dir === "up" && pos.r > 0) {
          const row = rows[pos.r - 1];
          moveTo(row[Math.min(pos.c, row.length - 1)]?.el);
        } else if (dir === "down" && pos.r < rows.length - 1) {
          const row = rows[pos.r + 1];
          moveTo(row[Math.min(pos.c, row.length - 1)]?.el);
        } else {
          exitZone();
        }
        return;
      }

      const curRow = rows[pos.r];
      if (dir === "right" && pos.c + 1 < curRow.length) {
        moveTo(curRow[pos.c + 1].el);
        return;
      }
      if (dir === "left" && pos.c > 0) {
        moveTo(curRow[pos.c - 1].el);
        return;
      }

      const colIdx = cols.indexOf(curCol);
      const nextCol = dir === "right" ? cols[colIdx + 1] : cols[colIdx - 1];
      if (!nextCol) {
        exitHorizontal();
        return;
      }
      const nextCandidates = spatialCandidates(nextCol);
      const nextRows = groupVisualRows(nextCandidates, 16);
      if (!nextRows.length) {
        exitHorizontal();
        return;
      }

      if (nextCol.matches('[role="tablist"]')) {
        const activeTab = nextCol.querySelector('[role="tab"][aria-selected="true"], .settings-nav-item.active');
        if (activeTab && nextCandidates.includes(activeTab)) {
          moveTo(activeTab);
          return;
        }
      }
      if (curCol.matches('[role="tablist"]') && dir === "right") {
        moveTo(nextRows[0][0]?.el);
        return;
      }

      const cy = rectCenterY(curRect);
      let bestRow = nextRows[0];
      let bestDist = Infinity;
      for (const row of nextRows) {
        const rowCy = row.reduce((sum, entry) => sum + rectCenterY(entry.r), 0) / row.length;
        const dist = Math.abs(rowCy - cy);
        if (dist < bestDist) {
          bestDist = dist;
          bestRow = row;
        }
      }
      const entry = dir === "right" ? bestRow[0] : bestRow[bestRow.length - 1];
      moveTo(entry?.el);
      return;
    }

    const rows = groupVisualRows(zoneItems, 16);
    const pos = locateInRows(rows, cur);
    if (!pos) {
      moveTo(findGeometricTarget(items, cur, curRect, dir));
      return;
    }

    if (layout === "grid") {
      if (dir === "left" || dir === "right") {
        const row = rows[pos.r];
        const next = dir === "left" ? row[pos.c - 1] : row[pos.c + 1];
        if (next?.el) moveTo(next.el);
        else exitHorizontal();
        return;
      }
      if (dir === "up" && pos.r > 0) {
        const row = rows[pos.r - 1];
        moveTo(row[Math.min(pos.c, row.length - 1)]?.el);
      } else if (dir === "down" && pos.r < rows.length - 1) {
        const row = rows[pos.r + 1];
        moveTo(row[Math.min(pos.c, row.length - 1)]?.el);
      } else {
        exitZone();
      }
      return;
    }

    // layout === "row"
    if (dir === "left" || dir === "right") {
      const row = rows[pos.r];
      const next = dir === "left" ? row[pos.c - 1] : row[pos.c + 1];
      if (next?.el) moveTo(next.el);
      else exitHorizontal();
      return;
    }
    if (dir === "up" && pos.r > 0) {
      const row = rows[pos.r - 1];
      moveTo(row[Math.min(pos.c, row.length - 1)]?.el);
    } else if (dir === "down" && pos.r < rows.length - 1) {
      const row = rows[pos.r + 1];
      moveTo(row[Math.min(pos.c, row.length - 1)]?.el);
    } else {
      exitZone();
    }
  }

  function updateGlyphs(layout) {
    const raw = String(layout || "").toLowerCase();
    const normalized = raw === "ps"
      ? "ps"
      : (raw === "xbox" || raw === "generic" || raw === "pepomote")
        ? "xbox"
        : raw === "switch"
          ? "switch"
          : "pc";
    state.inputLayout = normalized;
    if (document.body) document.body.dataset.input = normalized;
    const map = GLYPH_SVGS[normalized];
    document.querySelectorAll("[data-g]").forEach((el) => {
      const key = el.dataset.g;
      if (map[key]) el.innerHTML = map[key];
    });
  }

  function scheduleFocus(el) {
    const run = () => {
      const target = el && el.isConnected ? el : primaryForTab();
      if (target) focusEl(target);
    };
    if (typeof requestAnimationFrame === "function") requestAnimationFrame(run);
    else run();
  }

  function closeUpdateModal(restore = true) {
    const fn = deps.closeUpdateModal || deps.closeUpdate;
    if (typeof fn === "function") {
      fn(restore);
      return;
    }
    state.updateModalOpen = false;
    $("update-modal")?.classList.add("hidden");
    sfx?.overlayClose?.();
    if (restore) scheduleFocus($("btn-upd-launch"));
  }

  function closeDlGameModal(restore = true) {
    const fn = deps.closeDlGameModal || deps.closeDlGame;
    if (typeof fn === "function") {
      fn(restore);
      return;
    }
    state.dlGameModalOpen = false;
    state.activeDlGame = null;
    $("dl-game-modal")?.classList.add("hidden");
    sfx?.overlayClose?.();
    if (restore) scheduleFocus(primaryForTab());
  }

  function closeClipModal(restore = true) {
    const fn = deps.closeClipModal || deps.closeClip;
    if (typeof fn === "function") {
      fn(restore);
      return;
    }
    const video = $("clip-video");
    if (video) {
      try { video.pause?.(); } catch {}
      try { video.removeAttribute?.("src"); } catch {}
      try { video.load?.(); } catch {}
    }
    state.clipModalOpen = false;
    state.activeClip = null;
    $("clip-modal")?.classList.add("hidden");
    sfx?.overlayClose?.();
    if (restore) scheduleFocus(primaryForTab());
  }

  function closeProtonModal(restore = true) {
    const fn = deps.closeProtonModal || deps.closeProton;
    if (typeof fn === "function") {
      fn(restore);
      return;
    }
    state.protonModalOpen = false;
    $("proton-modal")?.classList.add("hidden");
    sfx?.overlayClose?.();
    if (restore) scheduleFocus(state.gameOptionsModalOpen ? $("gopt-proton") : $("btn-game-options"));
  }

  function closeControllersModal(restore = true) {
    const connectivity = deps.getConnectivity?.();
    if (connectivity?.closeControllersModal) {
      connectivity.closeControllersModal(restore);
      return;
    }
    state.controllersModalOpen = false;
    $("controllers-modal")?.classList.add("hidden");
    sfx?.overlayClose?.();
  }

  function closeWifiPassModal(restore = true) {
    const connectivity = deps.getConnectivity?.();
    if (connectivity?.closeWifiPassModal) {
      connectivity.closeWifiPassModal(restore);
      return;
    }
    state.wifiPassModalOpen = false;
    $("wifi-pass-modal")?.classList.add("hidden");
    sfx?.overlayClose?.();
  }

  function goBack() {
    sfx?.back?.();
    const wizard = deps.getWizard?.();
    if (wizard?.handleWizardBack?.()) return;
    if (state.pepomoteModalOpen) {
      const pepomote = deps.getViews?.()?.pepomote;
      if (pepomote?.isApkViewOpen?.()) {
        pepomote.showApkView(false);
      } else if (pepomote?.close) {
        pepomote.close(true);
      } else {
        state.pepomoteModalOpen = false;
        $("pepomote-modal")?.classList.add("hidden");
      }
      return;
    }
    if (state.updateModalOpen) {
      if (!state.updating) closeUpdateModal(true);
      return;
    }
    if (state.dlGameModalOpen) {
      closeDlGameModal(true);
      return;
    }
    if (state.clipModalOpen) {
      closeClipModal(true);
      return;
    }
    if (state.clipSettingsModalOpen) {
      if (typeof deps.closeClipSettingsModal === "function") deps.closeClipSettingsModal(true);
      else { state.clipSettingsModalOpen = false; $("clip-settings-modal")?.classList.add("hidden"); }
      return;
    }
    if (state.protonModalOpen) {
      closeProtonModal(true);
      return;
    }
    if (state.gameOptionsModalOpen) {
      if (typeof deps.closeGameOptionsModal === "function") deps.closeGameOptionsModal(true);
      else { state.gameOptionsModalOpen = false; $("game-options-modal")?.classList.add("hidden"); }
      return;
    }
    if (state.controllersModalOpen) {
      closeControllersModal(true);
      return;
    }
    if (state.wifiPassModalOpen) {
      closeWifiPassModal(true);
      return;
    }
    if (isLaunchScreenOpen()) {
      if (typeof deps.hideLaunchScreen === "function") deps.hideLaunchScreen();
      else $("launch-screen")?.classList.add("hidden");
      return;
    }
    if (state.overlayOpen) {
      if (typeof deps.resumeFromOverlay === "function") deps.resumeFromOverlay();
      else deps.setOverlay?.(false);
      return;
    }
    if (state.tab === "games" && state.gamesView === "all") {
      const views = deps.getViews?.();
      const closeAll =
        views?.games?.closeAllGames ||
        views?.closeAllGames ||
        views?.games?.closeAllGamesView ||
        views?.closeAllGamesView ||
        views?.games?.closeAll;
      if (typeof closeAll === "function") {
        closeAll(true);
      } else {
        state.gamesView = "home";
        $("games-all-view")?.classList.add("hidden");
        $("games-home-view")?.classList.remove("hidden");
      }
      return;
    }
    if (state.tab === "system") {
      const active = document.activeElement;
      if (active?.closest?.(".settings-panel")) {
        const navBtn = document.querySelector(".settings-nav-item.active") || document.querySelector(".settings-nav-item");
        if (navBtn) { focusEl(navBtn); return; }
      }
    }
    if (state.tab !== "games") {
      const origin = state.lastDockOrigin;
      deps.setTab?.("games");
      if (origin) {
        state.lastDockOrigin = null;
        scheduleFocus(document.querySelector(`#home-dock [data-dock="${origin}"]`));
      }
      return;
    }
    deps.setOverlay?.(true);
  }

  function adjustClipVolume(delta) {
    const next = Math.max(0, Math.min(1, Math.round(((Number(state.clipVolume) || 0) + delta) * 100) / 100));
    state.clipVolume = next;
    if (next > 0) state.clipMuted = false;
    try {
      localStorage.setItem("sane-clip-volume", String(next));
    } catch {}
    const muted = Boolean(state.clipMuted || state.clipVolume <= 0.001);
    const pct = muted ? 0 : Math.round(state.clipVolume * 100);
    const fill = $("clip-vol-fill");
    if (fill) fill.style.width = `${pct}%`;
    const pctEl = $("clip-vol-pct");
    if (pctEl) pctEl.textContent = `${pct}%`;
    const video = $("clip-video");
    if (video) {
      if (Math.abs(video.volume - 1) > 0.005) video.volume = 1;
      video.muted = muted;
    }
  }

  function handleGamepadAction(payload) {
    const { action, layout } = payload || {};
    if (layout) updateGlyphs(layout);
    if (osk?.isOpen) {
      osk.handleGamepadNav(action);
      return;
    }
    if (!action) return;

    if (action === "overlay") {
      if (!anyExtraModalOpen()) {
        state.lastInputAt = Date.now();
        deps.setOverlay?.(!state.overlayOpen);
      }
      return;
    }

    if (["up", "down", "left", "right"].includes(action)) {
      state.lastInputAt = Date.now();
      moveSpatial(action);
      return;
    }

    if (action === "lb" || action === "rb") {
      const delta = action === "lb" ? -1 : 1;
      if (state.clipModalOpen) {
        sfx?.move?.();
        const clips = deps.getViews?.()?.clips;
        if (typeof clips?.setClipVolume === "function") {
          clips.setClipVolume((Number(state.clipVolume) || 0) + delta * 0.1, true);
        } else {
          adjustClipVolume(delta * 0.1);
        }
        return;
      }
      if (state.overlayOpen && !anyExtraModalOpen()) {
        state.lastInputAt = Date.now();
        deps.getViews?.()?.overlay?.cycleTab?.(delta);
        return;
      }
      if (isModalOpenById("wizard-modal") && !isModalOpenById("add-game-modal")) {
        state.lastInputAt = Date.now();
        sfx?.move?.();
        deps.getWizard?.()?.stepBy?.(delta);
        return;
      }
      if (!state.overlayOpen && !isLaunchScreenOpen() && !anyModalOpen()) {
        state.lastInputAt = Date.now();
        if (state.tab === "games" || state.tab === "media") {
          deps.setTab?.(state.tab === "games" ? "media" : "games");
        } else if (state.tab === "downloads") {
          deps.getViews?.()?.downloads?.setDlPane?.(state.dlPane === "active" ? "install" : "active");
        }
      }
      return;
    }

    if (action === "y") {
      if (!state.cursor && state.tab === "games" && !state.overlayOpen && !isLaunchScreenOpen() && !anyModalOpen()) {
        state.lastInputAt = Date.now();
        deps.onToggleFavorite?.();
      }
      return;
    }

    if (action === "x") {
      if (state.tab === "games" && !state.overlayOpen && !isLaunchScreenOpen() && !anyModalOpen()) {
        state.lastInputAt = Date.now();
        if (state.gamesView === "all") deps.onOpenGamesSearch?.();
        else deps.onOpenGameOptions?.();
      }
      return;
    }

    if (action === "confirm") {
      state.lastInputAt = Date.now();
      const root = activeRoot();
      const el = document.activeElement;
      if (!root || !el || !root.contains(el)) return;

      if (el.closest("#wizard-modal, #add-game-modal") && el.tagName === "INPUT") {
        if (el.type === "checkbox") el.click();
        else deps.getWizard?.()?.openOskFor?.(el);
        return;
      }
      if (
        el.classList.contains("game-tile") ||
        el.classList.contains("grid-game-tile") ||
        el.classList.contains("all-games-tile")
      ) {
        if (el.dataset.id && el.dataset.id === state.selectedId) {
          if (typeof deps.onLaunchSelected === "function") deps.onLaunchSelected();
          else el.click();
        } else {
          el.click();
        }
        return;
      }
      if (el.id === "games-search-input" || el.id === "sf-query" || el.id === "dl-query") {
        osk?.show?.(el, el.value);
        return;
      }
      if (el.id === "upd-pass-input") {
        osk?.show?.(el, el.value, { mask: true, submitLabel: "Confirmar" });
        return;
      }
      if (el.id === "wifi-pass-input") {
        osk?.show?.(el, el.value, { mask: true, submitLabel: "Conectar" });
        return;
      }
      if (el.tagName === "BUTTON" || el.tagName === "INPUT") {
        el.click();
      }
      return;
    }

    if (action === "back") {
      state.lastInputAt = Date.now();
      goBack();
    }
  }

  function handleKeydown(e) {
    if (osk?.isOpen) return;
    const key = e.key;
    if (key === "Escape" && isLaunchScreenOpen()) {
      e.preventDefault();
      state.lastInputAt = Date.now();
      if (typeof deps.hideLaunchScreen === "function") deps.hideLaunchScreen();
      else $("launch-screen")?.classList.add("hidden");
      return;
    }

    const inInput = e.target?.tagName === "INPUT";
    if (inInput && !["Escape", "Tab", "F12", "F10", "ArrowUp", "ArrowDown"].includes(key)) return;

    updateGlyphs("pc");

    if (key === "F12") {
      e.preventDefault();
      state.lastInputAt = Date.now();
      deps.setOverlay?.(!state.overlayOpen);
      return;
    }
    if (key === "F10") {
      e.preventDefault();
      state.lastInputAt = Date.now();
      deps.onSaveClip?.();
      return;
    }
    if (key === "Escape") {
      e.preventDefault();
      state.lastInputAt = Date.now();
      goBack();
      return;
    }
    if (key === "Tab") {
      if (state.overlayOpen && !anyExtraModalOpen()) {
        e.preventDefault();
        state.lastInputAt = Date.now();
        deps.getViews?.()?.overlay?.cycleTab?.(e.shiftKey ? -1 : 1);
        return;
      }
      if (!state.overlayOpen && !isLaunchScreenOpen() && !anyModalOpen()) {
        e.preventDefault();
        state.lastInputAt = Date.now();
        if (state.tab === "games" || state.tab === "media") {
          deps.setTab?.(state.tab === "games" ? "media" : "games");
        } else if (state.tab === "downloads") {
          deps.getViews?.()?.downloads?.setDlPane?.(state.dlPane === "active" ? "install" : "active");
        }
      }
      return;
    }
    if ((key === "o" || key === "O") && state.tab === "games" && !state.overlayOpen && !isLaunchScreenOpen() && !anyModalOpen()) {
      e.preventDefault();
      state.lastInputAt = Date.now();
      deps.onOpenGameOptions?.();
      return;
    }
    if ((key === "x" || key === "X") && state.tab === "games" && !state.overlayOpen && !isLaunchScreenOpen() && !anyModalOpen()) {
      e.preventDefault();
      state.lastInputAt = Date.now();
      if (state.gamesView === "all") deps.onOpenGamesSearch?.();
      else deps.onOpenGameOptions?.();
      return;
    }
    if ((key === "f" || key === "F") && state.tab === "games" && !state.overlayOpen && !isLaunchScreenOpen() && !anyModalOpen()) {
      e.preventDefault();
      state.lastInputAt = Date.now();
      deps.onToggleFavorite?.();
      return;
    }
    if (["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(key)) {
      e.preventDefault();
      state.lastInputAt = Date.now();
      moveSpatial(key.slice(5).toLowerCase());
      return;
    }
    if (
      key === "Enter" &&
      document.activeElement === document.body &&
      state.tab === "games" &&
      !state.overlayOpen &&
      !isLaunchScreenOpen() &&
      !anyModalOpen()
    ) {
      state.lastInputAt = Date.now();
      deps.onLaunchSelected?.();
    }
  }

  return {
    activeRoot,
    spatialCandidates,
    focusEl,
    moveSpatial,
    primaryForTab,
    primaryForRoot,
    focusPrimaryForTab,
    updateGlyphs,
    goBack,
    handleGamepadAction,
    handleKeydown,
    anyModalOpen,
    anyExtraModalOpen,
    isModalOpenById,
    groupVisualRows,
    findAdjacentZoneTarget,
  };
}
