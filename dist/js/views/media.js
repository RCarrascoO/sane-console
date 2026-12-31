/**
 * sane-console - media.js
 * Vista Media: apps optimizadas para pantalla completa.
 */

import { $ } from "../ipc.js";

const MEDIA_EMBLEMS = {
  youtube: `
    <svg viewBox="0 0 96 96" fill="none" aria-hidden="true">
      <rect x="7" y="22" width="82" height="56" rx="18" fill="#ff2b2b"/>
      <polygon points="41,35 41,61 63,48" fill="#ffffff"/>
    </svg>`,
  crunchyroll: `
    <svg viewBox="0 0 96 96" fill="none" aria-hidden="true">
      <circle cx="48" cy="48" r="33" stroke="#f97316" stroke-width="10" stroke-linecap="round" stroke-dasharray="168 40" transform="rotate(-38 48 48)"/>
      <circle cx="48" cy="48" r="12" fill="#fb923c"/>
      <circle cx="43.5" cy="43.5" r="4" fill="#ffffff" fill-opacity=".9"/>
    </svg>`,
  netflix: `
    <svg viewBox="0 0 96 96" fill="none" aria-hidden="true">
      <path d="M25 16h13v64H25z" fill="#e50914"/>
      <path d="M58 16h13v64H58z" fill="#b20710"/>
      <path d="M25 16h13l33 64H58z" fill="#ff2d3f"/>
    </svg>`,
};

export function createMediaController({ state, onLaunchMedia }) {
  function renderMedia() {
    const grid = $("media-grid");
    if (!grid) return;
    grid.innerHTML = "";
    const badges = {
      youtube: "Sin anuncios · SponsorBlock · Joystick nativo",
      crunchyroll: {
        native: "Interfaz TV · Joystick nativo · Perfiles",
        web: "Web Kiosk · Cursor por mando automático",
      },
      netflix: {
        native: "Interfaz TV 1080p · Joystick nativo",
        web: "Web Kiosk · Cursor por mando automático",
      },
    };
    const badgeFor = (app) => {
      const badge = badges[app.id];
      if (badge && typeof badge === "object") return badge[app.kind] || app.exec;
      return badge || app.exec;
    };
    for (const app of state.media) {
      const btn = document.createElement("button");
      btn.className = "media-tile";
      btn.dataset.media = app.id;
      const emblem = MEDIA_EMBLEMS[app.id] || "";
      btn.innerHTML = `
      <span class="meta-tag">${app.kind === "native" ? "NATIVA" : "WEB KIOSK"}</span>
      ${emblem ? `<div class="media-emblem" aria-hidden="true">${emblem}</div>` : ""}
      <div><h2></h2><p></p></div>
    `;
      btn.querySelector("h2").textContent = app.title;
      btn.querySelector("p").textContent = badgeFor(app);
      btn.addEventListener("click", () => onLaunchMedia?.(app.id, app.title));
      grid.appendChild(btn);
    }
  }

  function bindEvents() {}

  return { renderMedia, bindEvents };
}
