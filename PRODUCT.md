# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Usuario Linux que juega con mando (local o por Sunshine/Moonlight) y alterna entre escritorio y modo consola en perfiles `Monitor`, `TV` y `Portátil` (incluyendo setups multi-monitor y portátiles OLED 16:10).

## Product Purpose

`sane-console` es el modo consola unificado para lanzar juegos (Steam, Dolphin, Epic, Custom), ver media, controlar música (`Spotifast`), guardar y revisar clips instantáneos (`sane-rec`), gestionar voz en llamadas (`Vesktop`), gestionar descargas de Steam y alternar modos de sistema sin salir del mando ni cortar Sunshine/Moonlight.

## Positioning

Shell de consola nativo ultraligero (Tauri v2 + Quickshell `wlr-layer-shell`) con soporte multi-compositor (`niri`, `Hyprland`, `Sway`, `KDE`, fallback `GNOME`/`X11`) e integración directa con `sane-rec`, `Spotifast`/MPRIS y `Vesktop`, sin depender de Steam Big Picture.

## Operating Context

- Ejecución bajo `niri` (Wayland) con integración directa vía `active-mode.kdl`.
- Instancia única protegida por socket Unix (`${XDG_RUNTIME_DIR}/sane-console.sock`).
- Control por teclado/ratón en perfil `PC` y por mando (`gilrs`) en `PC`, `TV` y `Móvil` (incluyendo Moonlight en TV/móvil).
- Menú rápido flotante (QAM) y HUDs sobre el juego en Quickshell (`WlrLayer.Overlay`), pausando únicamente `winedevice.exe` (`SIGSTOP`/`SIGCONT`) para aislar el mando en juegos Proton.
- `sane-rec` corre en bandeja/daemon escuchando `${XDG_RUNTIME_DIR}/sane-rec.sock`; `F9`/`F10` quedan reservados para `sane-rec` y el menú rápido usa `F12` o `PS` / `Share+Options`.
- `Vesktop v1.7.3` opera con fallback nativo `--run-shortcut` y puente opcional `SaneConsoleBridge` (`vencordDir`) vía `${XDG_RUNTIME_DIR}/sane-vesktop.sock`.
- Modo `Trabajo` queda en standby; `ALL` (`sane-shell`) es el entorno de escritorio por defecto.

## Capabilities and Constraints

- Vistas principales: **Juegos**, **Clips** (Álbum `sane-rec` estilo Switch 2), **Voz** (`Vesktop`), **Media**, **Música** (`Spotifast`), **Descargas** (`EXP`) y **Sistema**.
- Estabilidad RX 570 / Polaris 10: `clip-to-geometry false`, `geometry-corner-radius 0`, `opacity 1.0` en juegos y consola; no apagar `HDMI-A-1` por defecto en perfiles `TV`/`Móvil`.
- Gamescope real para Steam mediante parcheo atómico seguro de `LaunchOptions` en `localconfig.vdf` (preservando flags del usuario).
- Identidad visual **Sane Material Console** heredada de `sane-rec` v0.9.5 (`Fraunces` en display + tokens cálidos uva/marfil/menta/coral sobre `#151419`).
- Nunca matar `sunshine` ni modificar `sunshine.conf`, `sddm` o archivos en `~/.config/` sin consentimiento explícito del usuario.
- Idioma principal de la interfaz: español directo y conciso.

## Brand Commitments

- Nombre: `sane-console` (`v2.0.0`, autor `sane`).
- Voz: directa, limpia, sin jerga ni relleno promocional.
- Coherencia visual con `sane-rec` v0.9.5 (`Fraunces-Bold.ttf`, paleta Sane Material).

## Evidence on Hand

- Código fuente activo del proyecto (Tauri v2 Rust + HTML/CSS/JS + Quickshell QML).
- Sistema de diseño de referencia basado en `sane-rec` (`Fraunces-Bold.ttf` local incluido en `dist/fonts/`).
- Daemons/apps reales en la máquina: `sane-rec`, `spotifast`, `vesktop` v1.7.3, `niri`, `quickshell`, `gamescope`, `ffmpeg`/`ffprobe`, `wl-copy`.

## Product Principles

1. **Estabilidad sobre trucos:** nunca sacrificar el scanout de Polaris 10 ni matar sesiones vivas (Sunshine, Steam, Vesktop) por un efecto o cambio de perfil.
2. **Integrar en vez de duplicar:** reutilizar `sane-rec`, `Spotifast` y `Vesktop` por sus sockets/CLIs nativos.
3. **Legibilidad a distancia:** tipografía clara, foco inequívoco y controles directos pensados para mando, TV y móvil.
4. **Control no destructivo:** respaldos `.bak-sane`, escrituras atómicas y activación explícita de cualquier cambio en `~/.config/`.
