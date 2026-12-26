// SaneConsoleBridge — Preload bridge for sane-console (Vesktop v1.7.x)
(() => {
  try {
    if (globalThis.__SANE_CONSOLE_BRIDGE_PRELOAD__) return;
    globalThis.__SANE_CONSOLE_BRIDGE_PRELOAD__ = true;

    const host = typeof location !== "undefined" ? String(location.hostname || "") : "";
    if (!host.endsWith("discord.com")) return;

    const { contextBridge, ipcRenderer } = require("electron/renderer");
    const bridge = {
      sendState(state) {
        try {
          ipcRenderer.send("SANE_BRIDGE_STATE", state);
        } catch {
          // ignorar
        }
      },
      onCommand(cb) {
        if (typeof cb !== "function") return;
        ipcRenderer.on("SANE_BRIDGE_CMD", (_ev, cmd) => {
          try {
            cb(cmd);
          } catch (err) {
            console.error("[sane-bridge-preload] cb error:", err);
          }
        });
      },
      reply(id, res) {
        try {
          ipcRenderer.send("SANE_BRIDGE_REPLY_" + id, res);
        } catch {
          // ignorar
        }
      },
    };

    contextBridge.exposeInMainWorld("SaneConsoleBridge", bridge);
  } catch (err) {
    console.error("[sane-bridge-preload]", err);
  }
})();
