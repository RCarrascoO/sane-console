// SaneConsoleBridge — Main process IPC socket for sane-console (Vesktop v1.7.x)
(() => {
  try {
    if (globalThis.__SANE_CONSOLE_BRIDGE_MAIN__) return;
    globalThis.__SANE_CONSOLE_BRIDGE_MAIN__ = true;

    const net = require("net");
    const fs = require("fs");
    const path = require("path");
    const electron = require("electron");
    const { app, ipcMain, BrowserWindow } = electron;

    const runtimeDir = process.env.XDG_RUNTIME_DIR || "/tmp";
    const sockPath = path.join(runtimeDir, "sane-vesktop.sock");

    let latestState = {
      bridge_version: "2.2.0",
      in_voice: false,
      channel_id: null,
      channel_name: "",
      guild_name: "",
      self_mute: false,
      self_deaf: false,
      members: [],
      voice_channels: [],
      guilds: [],
    };
    let reqSeq = 0;

    ipcMain.on("SANE_BRIDGE_STATE", (_ev, st) => {
      if (st && typeof st === "object") {
        latestState = st;
      }
    });

    function findDiscordWindow() {
      const wins = BrowserWindow.getAllWindows();
      return (
        wins.find((w) => {
          try {
            const url = w.webContents?.getURL?.() || "";
            return url.includes("discord.com");
          } catch {
            return false;
          }
        }) || wins[0] || null
      );
    }

    function sendRendererCommand(req, done) {
      const win = findDiscordWindow();
      if (!win || win.isDestroyed()) {
        done({ ok: false, error: "Ventana de Discord no disponible" });
        return;
      }
      const id = ++reqSeq;
      const replyChannel = "SANE_BRIDGE_REPLY_" + id;
      let settled = false;
      const timer = setTimeout(() => {
        if (settled) return;
        settled = true;
        ipcMain.removeAllListeners(replyChannel);
        done({ ok: false, error: "Timeout esperando renderer de Vesktop" });
      }, 2000);

      ipcMain.once(replyChannel, (_ev, res) => {
        if (settled) return;
        settled = true;
        clearTimeout(timer);
        done(res && typeof res === "object" ? res : { ok: true, state: latestState });
      });

      try {
        win.webContents.send("SANE_BRIDGE_CMD", { ...req, id });
      } catch (err) {
        clearTimeout(timer);
        ipcMain.removeAllListeners(replyChannel);
        done({ ok: false, error: String(err) });
      }
    }

    function writeReply(socket, obj) {
      try {
        socket.write(JSON.stringify(obj) + "\n");
      } catch {
        // cliente desconectado
      }
    }

    function startServer() {
      try {
        if (fs.existsSync(sockPath)) fs.unlinkSync(sockPath);
      } catch {
        // ignorar si no existía o está en uso
      }

      const server = net.createServer((socket) => {
        let buf = "";
        socket.setEncoding("utf8");
        socket.on("data", (chunk) => {
          buf += chunk;
          const idx = buf.indexOf("\n");
          if (idx === -1) return;
          const line = buf.slice(0, idx).trim();
          buf = buf.slice(idx + 1);
          if (!line) return;

          let req;
          try {
            req = JSON.parse(line);
          } catch (err) {
            writeReply(socket, { ok: false, error: "JSON inválido: " + String(err) });
            socket.end();
            return;
          }

          const action = String(req.action || "");
          if (action === "status") {
            writeReply(socket, { ok: true, state: latestState });
            socket.end();
            return;
          }

          if (action === "focus_vesktop") {
            const win = findDiscordWindow();
            if (win && !win.isDestroyed()) {
              if (win.isMinimized()) win.restore();
              win.show();
              win.focus();
              writeReply(socket, { ok: true, state: latestState });
            } else {
              writeReply(socket, { ok: false, error: "Ventana no encontrada" });
            }
            socket.end();
            return;
          }

          if (
            action === "toggle_mute" ||
            action === "toggle_deafen" ||
            action === "disconnect" ||
            action === "join_voice" ||
            action === "set_user_volume"
          ) {
            sendRendererCommand(req, (res) => {
              writeReply(socket, { ...res, state: res.state || latestState });
              socket.end();
            });
            return;
          }

          writeReply(socket, { ok: false, error: "Acción desconocida: " + action });
          socket.end();
        });
        socket.on("error", () => {});
      });

      server.on("error", (err) => {
        console.error("[sane-bridge] socket error:", err);
      });

      server.listen(sockPath, () => {
        try {
          fs.chmodSync(sockPath, 0o600);
        } catch {
          // ignorar
        }
      });

      app.on("before-quit", () => {
        try {
          server.close();
        } catch {}
        try {
          if (fs.existsSync(sockPath)) fs.unlinkSync(sockPath);
        } catch {}
      });
    }

    if (app.isReady()) {
      startServer();
    } else {
      app.whenReady().then(startServer).catch(() => {});
    }
  } catch (err) {
    console.error("[sane-bridge-main]", err);
  }
})();
