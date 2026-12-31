# sane-console

Launcher / consola Linux para mando, con interfaz estilo consola (Tauri v2 + frontend HTML/CSS/JS). Reúne juegos (Steam, Epic, Dolphin, accesos directos), clips de `sane-rec`, voz (`Vesktop`), música (`Spotifast`/MPRIS), media, descargas de Steam y conmutación de modos del sistema sin salir del mando ni cortar sesiones de Sunshine/Moonlight.

## Compatibilidad

### Compositores / WM

| Compositor / WM | Modos | Tracking de ventanas | Menú rápido (QAM) |
|---|---|---|---|
| **Niri** | Completo (modos + `active-mode.kdl`, salidas) | Sí | Sí (`overlay/shell.qml`, `wlr-layer-shell`) |
| **Hyprland / Sway** | — | Sí | Sí |
| **KDE Plasma Wayland** | — | Fallback sin tracking de ventanas | Sí |
| **GNOME / X11** | — | Fallback | Modo seguro con overlay HTML integrado |

### Distribuciones

| Distro | Instalación |
|---|---|
| Arch / CachyOS | `PKGBUILD` (`sane-console-git`) con `makepkg -si` |
| Debian / Ubuntu | `apt` (dependencias base + Rust/Cargo para compilar) |
| Fedora | `dnf` (dependencias base + Rust/Cargo para compilar) |
| Flatpak | Apps Flatpak compatibles (Vesktop, clientes streaming) vía `flatpak run` |

## Dependencias

**Base** (enlazadas por el binario, verificadas con `readelf -d`): `webkit2gtk-4.1`, `gtk3`, `dbus`, `systemd-libs`. Para compilar: `rust`, `cargo`, `pkgconf`, `git`.

**Integraciones opcionales** (se habilitan al estar presentes):

- **Juegos:** Steam, Epic Games / Heroic, Dolphin, Gamescope, PepoMote.
- **Captura y vídeo:** `sane-rec`, PipeWire / WirePlumber, Sunshine, Tailscale.
- **Comunicación y música:** Vesktop, `Spotifast`, MPRIS, `libnotify`.
- **Media / streaming:** VacuumTube, VacuumFlix, Crunchy Deck (clientes web o Flatpak), navegador web.
- **Sistema:** Quickshell (QAM flotante), BlueZ (mandos Bluetooth), NetworkManager, `wl-clipboard` / `xclip` (portapapeles), `ydotool` (entrada en sesiones restringidas).

## Controles

| Acción | Mando | Teclado |
|---|---|---|
| Navegar | D-Pad / Stick izquierdo | Flechas |
| Confirmar / Atrás | `A` / `B` | `Enter` / `Escape` |
| Cambiar sección | `L1` / `R1` | `Tab` |
| Menú rápido (QAM) | `PS` o `Select+Start` | `F12` |
| Guardar clip con `sane-rec` | `Share+LB` o `Select+L1` | `F10` |
| Alternar Gamescope | `X` / `□` | `X` |

## Instalación

**Desde fuente:**

```bash
cargo build --release --manifest-path src-tauri/Cargo.toml
./src-tauri/target/release/sane-console
```

**Arch / CachyOS (PKGBUILD):**

```bash
makepkg -si
```

> Nota: mientras el repositorio sea privado, para compilar localmente desde tu clone reemplaza temporalmente `source=` por `source=("sane-console::git+file://$PWD")` en una copia del `PKGBUILD`.

Instala el binario en `/usr/bin/sane-console`, el panel QML en `/usr/share/sane-console/overlay/shell.qml`, la configuración de ejemplo, el helper DS4 y el archivo `.desktop` junto al icono SVG.

## Configuración y primer arranque

En el primer arranque se abre el **First-Run Wizard** para elegir perfil (`pc`, `tv`, `mobile`), salidas y rutas principales. La configuración del usuario vive en `~/.config/sane-console/config.toml`; nunca se crea ni modifica sin permiso. Como plantilla portable está [config.example.toml](config.example.toml), también instalada en `/usr/share/sane-console/config.example.toml`.

## Clones DualShock 4 (`RDA5876`)

Los clones DS4 con chip `RDA5876` (OUI `8C:41:F2`) suelen bloquearse en el emparejamiento Bluetooth por SDP. El script opcional [scripts/ds4-clone-connect.sh](scripts/ds4-clone-connect.sh) (instalado en `/usr/share/sane-console/scripts/ds4-clone-connect.sh`) realiza la conexión idempotente desde PC con `bluez`; detalles y permisos `sudoers` en [docs/HALLAZGO_DS4_CLONE_RDA5876.md](docs/HALLAZGO_DS4_CLONE_RDA5876.md).
