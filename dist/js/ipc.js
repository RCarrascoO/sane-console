/**
 * sane-console - ipc.js
 * Puente con Tauri, utilidades de formato y helpers de DOM/foco.
 */

import { sfx } from "../sfx.js";

const TAURI = typeof window !== "undefined" ? window.__TAURI__ : undefined;

export const invoke = TAURI?.core?.invoke;
export const listen = TAURI?.event?.listen;
export const convertFileSrc = TAURI?.core?.convertFileSrc || ((p) => p);
export const isTauri = Boolean(invoke);

export const imgUrl = (p) => {
  if (!p) return "";
  if (/^(https?:|file:|data:|asset:|\.?\/assets\/)/.test(p)) return p;
  return convertFileSrc(p);
};

export const fmtTime = (sec) => {
  const s = Math.max(0, Math.floor(sec || 0));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
};

export const fmtBytes = (bytes) => {
  const n = Number(bytes || 0);
  if (n >= 1073741824) return `${(n / 1073741824).toFixed(2)} GB`;
  if (n >= 1048576) return `${(n / 1048576).toFixed(1)} MB`;
  if (n >= 1024) return `${Math.round(n / 1024)} KB`;
  return `${n} B`;
};

export const fmtDate = (unix) => {
  if (!unix) return "";
  const locale = (typeof navigator !== "undefined" && navigator.language) || "es";
  const d = new Date(unix * 1000);
  return d.toLocaleString(locale, {
    day: "2-digit",
    month: "short",
    hour: "2-digit",
    minute: "2-digit",
  });
};

export const fmtGb = (value) => {
  const n = Number(value);
  if (!Number.isFinite(n)) return "0";
  return n >= 100 ? Math.round(n).toString() : n.toFixed(1).replace(/\.0$/, "");
};

export const fmtEta = (sec) => {
  if (!Number.isFinite(sec) || sec <= 0) return "";
  if (sec < 60) return `~${Math.round(sec)} s`;
  if (sec < 3600) return `~${Math.round(sec / 60)} min`;
  return `~${(sec / 3600).toFixed(1)} h`;
};

export const $ = (id) => document.getElementById(id);

let toastTimer = null;

export function toast(msg, ms = 2600) {
  const el = $("toast");
  if (!el) return;
  el.textContent = msg;
  el.classList.remove("hidden");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.add("hidden"), ms);
}

export async function call(cmd, args = {}) {
  if (!isTauri) {
    toast(`[preview] ${cmd}`);
    return null;
  }
  try {
    return await invoke(cmd, args);
  } catch (err) {
    toast(`Error: ${err}`, 4000);
    return null;
  }
}

let confirmSfxAt = -Infinity;

export function playConfirm() {
  const now = Date.now();
  if (now - confirmSfxAt < 70) return;
  confirmSfxAt = now;
  sfx.confirm();
}

export function setArtSlot(slotEl, url, alt = "", imgClass = "") {
  if (!slotEl) return;
  const fallbacks = slotEl.querySelectorAll(".hw-art-fb, .art-fallback");
  const showFallback = () => fallbacks.forEach((fb) => fb.classList.remove("hidden"));
  const hideFallback = () => fallbacks.forEach((fb) => fb.classList.add("hidden"));

  let img = slotEl.querySelector("img");
  if (!url) {
    if (img) img.remove();
    showFallback();
    return;
  }

  if (!img) {
    img = document.createElement("img");
    slotEl.appendChild(img);
  }
  img.className = imgClass;
  img.classList.remove("hidden");
  img.alt = alt;
  img.onerror = () => {
    img.remove();
    showFallback();
  };
  img.src = imgUrl(url);
  hideFallback();
}

export function captureFocus(container, keyFn) {
  if (!container) return null;
  const active = document.activeElement;
  if (!active || !container.contains(active)) return null;
  const key = typeof keyFn === "function"
    ? keyFn(active)
    : (active.dataset?.navKey || active.dataset?.ownerKey || active.id || null);
  return {
    key,
    owner: active.dataset?.ownerKey || "",
    id: active.id || "",
    hadFocus: true,
    element: active,
  };
}

function isUsableFallback(el) {
  if (!el) return false;
  if (el.disabled || el.hidden) return false;
  if (el.classList?.contains("hidden")) return false;
  if (el.closest?.(".hidden")) return false;
  if (el.style?.display === "none") return false;
  return true;
}

function toElementList(value) {
  if (!value) return [];
  return Array.isArray(value) ? value : [value];
}

function escapeAttr(value) {
  return String(value ?? "").replace(/["\\]/g, "\\$&");
}

export function restoreFocus(container, captured, arg3, arg4, arg5) {
  if (!container || !captured?.hadFocus) return;

  let selectorForKey = null;
  let fallbacks = [];
  let focusFn = null;

  if (typeof arg3 === "function") {
    selectorForKey = arg3;
    fallbacks = toElementList(arg4);
    if (typeof arg5 === "function") focusFn = arg5;
  } else if (typeof arg3 === "string") {
    selectorForKey = arg3;
    fallbacks = toElementList(arg4);
    if (typeof arg5 === "function") focusFn = arg5;
  } else {
    fallbacks = toElementList(arg3).concat(toElementList(arg4));
    if (typeof arg5 === "function") focusFn = arg5;
    else if (typeof arg4 === "function") focusFn = arg4;
  }

  let target = null;

  if (captured.key) {
    if (typeof selectorForKey === "function") {
      try {
        const result = selectorForKey(captured.key);
        if (result && result.nodeType === 1) {
          if (container.contains(result) && isUsableFallback(result)) target = result;
        } else if (typeof result === "string" && result) {
          const found = container.querySelector(result);
          if (isUsableFallback(found)) target = found;
        }
      } catch {}
    } else if (typeof selectorForKey === "string" && selectorForKey) {
      try {
        const found = container.querySelector(selectorForKey);
        if (isUsableFallback(found)) target = found;
      } catch {}
    }

    if (!target) {
      const key = escapeAttr(captured.key);
      try {
        const found = container.querySelector(`[data-nav-key="${key}"]`);
        if (isUsableFallback(found)) target = found;
      } catch {}
    }
  }

  if (!target && captured.owner) {
    const owner = escapeAttr(captured.owner);
    try {
      const found = container.querySelector(`[data-owner-key="${owner}"]`);
      if (isUsableFallback(found)) target = found;
    } catch {}
  }

  if (!target && captured.id) {
    const byId = document.getElementById(captured.id);
    if (byId && container.contains(byId) && isUsableFallback(byId)) target = byId;
  }

  if (
    !target &&
    captured.element &&
    captured.element.isConnected !== false &&
    container.contains?.(captured.element) &&
    isUsableFallback(captured.element)
  ) {
    target = captured.element;
  }

  if (!target) {
    for (const el of fallbacks) {
      if (isUsableFallback(el)) {
        target = el;
        break;
      }
    }
  }

  if (!target) {
    const first = container.querySelector?.("button, input");
    if (isUsableFallback(first)) target = first;
  }

  if (!target) return;
  if (typeof focusFn === "function") focusFn(target);
  else {
    try {
      target.focus({ preventScroll: true });
    } catch {
      try {
        target.focus();
      } catch {}
    }
  }
}
