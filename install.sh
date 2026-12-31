#!/usr/bin/env bash
set -euo pipefail

REPO="RCarrascoO/sane-console"
MINISIGN_PUBKEY="RWTAFZ7fSEKwezaP+Jya+awc010GqGwWAY5iKdbyyowx4wa9dT0LuCjU"

AUTO_YES=0
DRY_RUN=0
NO_EXTRAS=0
FROM_SOURCE=0
UNINSTALL=0
VERSION_TAG=""
TEMP_DIR=""

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
BLUE='\033[0;34m'
BOLD='\033[1m'
NC='\033[0m'

log_info() { echo -e "${GREEN}[INFO]${NC} $1"; }
log_warn() { echo -e "${YELLOW}[WARN]${NC} $1"; }
log_err()  { echo -e "${RED}[ERROR]${NC} $1" >&2; }
log_step() { echo -e "\n${BLUE}${BOLD}==>${NC} ${BOLD}$1${NC}"; }

cleanup() {
    if [[ -n "$TEMP_DIR" && -d "$TEMP_DIR" ]]; then
        rm -rf "$TEMP_DIR"
    fi
}
trap cleanup EXIT

run_cmd() {
    if [[ $DRY_RUN -eq 1 ]]; then
        log_warn "[DRY-RUN] $*"
    else
        "$@"
    fi
}

ask_yn() {
    local prompt="$1"
    local default="${2:-Y}"
    local hint="[S/n]"
    [[ "$default" == "N" ]] && hint="[s/N]"

    if [[ $AUTO_YES -eq 1 ]]; then
        [[ "$default" == "Y" ]]
        return
    fi

    local reply=""
    if [[ -r /dev/tty ]]; then
        read -r -p "$prompt $hint: " reply < /dev/tty || reply=""
    else
        [[ "$default" == "Y" ]]
        return
    fi

    reply="${reply:-$default}"
    case "$reply" in
        [SsYy]*) return 0 ;;
        *) return 1 ;;
    esac
}

usage() {
    cat <<'EOF'
Instalador interactivo de sane-console para Linux (x86_64)

Uso:
  install.sh [opciones]

Opciones:
  -y, --yes           Acepta las opciones recomendadas sin preguntar
  -n, --dry-run       Simula el proceso sin modificar el sistema
      --no-extras     Omite el menú de integraciones opcionales
      --from-source   Compila desde código fuente con cargo (--release --locked)
      --version TAG   Instala un tag específico (ej. v2.0.0) en lugar de latest
      --uninstall     Desinstala sane-console de ~/.local/
  -h, --help          Muestra esta ayuda
EOF
}

parse_args() {
    while [[ $# -gt 0 ]]; do
        case "$1" in
            -y|--yes) AUTO_YES=1 ;;
            -n|--dry-run) DRY_RUN=1 ;;
            --no-extras) NO_EXTRAS=1 ;;
            --from-source) FROM_SOURCE=1 ;;
            --uninstall) UNINSTALL=1 ;;
            --version)
                shift
                if [[ $# -eq 0 ]]; then
                    log_err "--version requiere un tag (ej. v2.0.0)."
                    exit 1
                fi
                VERSION_TAG="$1"
                ;;
            -h|--help)
                usage
                exit 0
                ;;
            *)
                log_err "Opción desconocida: $1"
                usage >&2
                exit 1
                ;;
        esac
        shift
    done
}

# Variables detectadas
DISTRO="unknown"
IS_OSTREE=0
DESKTOP="x11"
IS_LAPTOP=0
HAS_BACKLIGHT=0
BACKLIGHT_NEEDS_UDEV=0
IS_ASUS_OLED=0
DMI_LABEL=""

detect_environment() {
    local arch
    arch="$(uname -m)"
    if [[ "$arch" != "x86_64" ]]; then
        log_err "Arquitectura no soportada: $arch (solo x86_64)."
        exit 1
    fi

    local os_id="" os_like=""
    if [[ -r /etc/os-release ]]; then
        # shellcheck disable=SC1091
        source /etc/os-release
        os_id="${ID:-}"
        os_like="${ID_LIKE:-}"
    fi
    command -v rpm-ostree >/dev/null 2>&1 && IS_OSTREE=1

    if [[ "$os_id" == "arch" || "$os_id" == "cachyos" || "$os_id" == "endeavouros" || "$os_id" == "manjaro" || "$os_like" == *arch* ]] || command -v pacman >/dev/null 2>&1; then
        DISTRO="arch"
    elif [[ "$os_id" == "debian" || "$os_id" == "ubuntu" || "$os_id" == "linuxmint" || "$os_id" == "pop" || "$os_like" == *debian* || "$os_like" == *ubuntu* ]] || command -v apt-get >/dev/null 2>&1; then
        DISTRO="debian"
    elif [[ "$os_id" == "fedora" || "$os_id" == "nobara" || "$os_id" == "bazzite" || "$os_like" == *fedora* || "$os_like" == *rhel* ]] || command -v dnf5 >/dev/null 2>&1 || command -v dnf >/dev/null 2>&1; then
        DISTRO="fedora"
    elif [[ "$os_id" == *suse* || "$os_like" == *suse* ]] || command -v zypper >/dev/null 2>&1; then
        DISTRO="opensuse"
    fi

    local xdg_desk="${XDG_CURRENT_DESKTOP:-}"
    local xdg_lower="${xdg_desk,,}"
    if [[ -n "${NIRI_SOCKET:-}" || "$xdg_lower" == *niri* ]]; then
        DESKTOP="niri"
    elif [[ -n "${HYPRLAND_INSTANCE_SIGNATURE:-}" || "$xdg_lower" == *hyprland* ]]; then
        DESKTOP="hyprland"
    elif [[ -n "${SWAYSOCK:-}" || "$xdg_lower" == *sway* ]]; then
        DESKTOP="sway"
    elif [[ "$xdg_lower" == *gnome* || "$xdg_lower" == *ubuntu* ]]; then
        DESKTOP="gnome"
    elif [[ "$xdg_lower" == *kde* || "$xdg_lower" == *plasma* ]]; then
        DESKTOP="kde"
    elif [[ -n "${WAYLAND_DISPLAY:-}" ]]; then
        DESKTOP="wayland"
    else
        DESKTOP="x11"
    fi

    if compgen -G "/sys/class/power_supply/BAT*" >/dev/null 2>&1; then
        IS_LAPTOP=1
    fi

    for bl in /sys/class/backlight/*; do
        [[ -d "$bl" ]] || continue
        HAS_BACKLIGHT=1
        if [[ -e "$bl/brightness" && ! -w "$bl/brightness" ]]; then
            BACKLIGHT_NEEDS_UDEV=1
        fi
    done

    local vendor="" product=""
    [[ -r /sys/class/dmi/id/sys_vendor ]] && vendor="$(< /sys/class/dmi/id/sys_vendor)"
    [[ -r /sys/class/dmi/id/product_name ]] && product="$(< /sys/class/dmi/id/product_name)"
    DMI_LABEL="${vendor} ${product}"
    local dmi_lower="${DMI_LABEL,,}"
    if [[ "$dmi_lower" == *asus* || "$dmi_lower" == *zenbook* || "$dmi_lower" == *oled* ]]; then
        IS_ASUS_OLED=1
    fi

    local ostree_tag=""
    [[ $IS_OSTREE -eq 1 ]] && ostree_tag=" (ostree)"
    log_info "Sistema detectado: distro=${DISTRO}${ostree_tag} · escritorio=${DESKTOP} · portátil=$([[ $IS_LAPTOP -eq 1 ]] && echo sí || echo no)"
    if [[ -n "${DMI_LABEL// /}" ]]; then
        log_info "Equipo: ${DMI_LABEL}"
    fi
}

install_packages() {
    local -a pkgs=("$@")
    [[ ${#pkgs[@]} -eq 0 ]] && return 0

    if [[ $IS_OSTREE -eq 1 ]]; then
        log_warn "Sistema inmutable (rpm-ostree). Instala manualmente si lo deseas:"
        echo "  rpm-ostree install ${pkgs[*]}"
        return 0
    fi

    case "$DISTRO" in
        arch)
            run_cmd sudo pacman -S --needed --noconfirm "${pkgs[@]}"
            ;;
        debian)
            run_cmd sudo apt-get update
            run_cmd sudo apt-get install -y "${pkgs[@]}"
            ;;
        fedora)
            if command -v dnf5 >/dev/null 2>&1; then
                run_cmd sudo dnf5 install -y "${pkgs[@]}"
            else
                run_cmd sudo dnf install -y "${pkgs[@]}"
            fi
            ;;
        opensuse)
            run_cmd sudo zypper --non-interactive install "${pkgs[@]}"
            ;;
        *)
            log_warn "Distro no reconocida. Instala manualmente: ${pkgs[*]}"
            ;;
    esac
}

has_shared_lib() {
    local soname="$1"
    if [[ -n "$LDCONFIG_CACHE" ]]; then
        grep -Fq "$soname" <<< "$LDCONFIG_CACHE"
    else
        compgen -G "/usr/lib*/${soname}*" >/dev/null 2>&1 || compgen -G "/lib*/${soname}*" >/dev/null 2>&1
    fi
}

LDCONFIG_CACHE=""

check_base_deps() {
    log_step "Comprobando librerías base y herramientas"
    if command -v ldconfig >/dev/null 2>&1; then
        LDCONFIG_CACHE="$(ldconfig -p 2>/dev/null || true)"
    fi
    local missing=0
    for lib in libwebkit2gtk-4.1.so.0 libgtk-3.so.0 libdbus-1.so.3 libudev.so.1; do
        if ! has_shared_lib "$lib"; then
            log_warn "Falta librería: $lib"
            missing=1
        fi
    done
    for tool in curl tar sha256sum; do
        if ! command -v "$tool" >/dev/null 2>&1; then
            log_warn "Falta herramienta: $tool"
            missing=1
        fi
    done

    if [[ $missing -eq 0 ]]; then
        log_info "Todas las dependencias base están presentes."
        return 0
    fi

    local -a base_pkgs=()
    case "$DISTRO" in
        arch)     base_pkgs=(webkit2gtk-4.1 gtk3 dbus systemd-libs curl tar coreutils) ;;
        debian)   base_pkgs=(libwebkit2gtk-4.1-0 libgtk-3-0 libdbus-1-3 libudev1 curl tar coreutils) ;;
        fedora)   base_pkgs=(webkit2gtk4.1 gtk3 dbus-libs systemd-libs curl tar coreutils) ;;
        opensuse) base_pkgs=(libwebkit2gtk-4_1-0 libgtk-3-0 libdbus-1-3 libudev1 curl tar coreutils) ;;
        *)
            log_err "Instala manualmente webkit2gtk-4.1, gtk3, dbus, systemd-libs/libudev, curl y tar."
            return 1
            ;;
    esac

    echo "Paquetes base necesarios: ${base_pkgs[*]}"
    if ask_yn "¿Instalar dependencias base con sudo ahora?" "Y"; then
        install_packages "${base_pkgs[@]}"
    else
        log_warn "Continuando sin instalar dependencias base (sane-console podría no arrancar)."
    fi
}

install_extras() {
    log_step "Integraciones opcionales"

    # 1. Esenciales de consola (solo faltantes)
    local -a missing_essentials=()
    local clip_cmd="wl-copy" clip_pkg="wl-clipboard"
    if [[ "$DESKTOP" == "x11" ]]; then
        clip_cmd="xclip"
        clip_pkg="xclip"
    fi

    if ! command -v gamescope >/dev/null 2>&1; then
        missing_essentials+=(gamescope)
    fi
    if ! command -v bluetoothctl >/dev/null 2>&1; then
        if [[ "$DISTRO" == "arch" ]]; then
            missing_essentials+=(bluez bluez-utils)
        else
            missing_essentials+=(bluez)
        fi
    fi
    if ! command -v nmcli >/dev/null 2>&1; then
        case "$DISTRO" in
            arch) missing_essentials+=(networkmanager) ;;
            debian) missing_essentials+=(network-manager) ;;
            fedora|opensuse) missing_essentials+=(NetworkManager) ;;
        esac
    fi
    if ! command -v "$clip_cmd" >/dev/null 2>&1; then
        missing_essentials+=("$clip_pkg")
    fi
    if ! command -v notify-send >/dev/null 2>&1; then
        case "$DISTRO" in
            arch|fedora) missing_essentials+=(libnotify) ;;
            debian) missing_essentials+=(libnotify-bin) ;;
            opensuse) missing_essentials+=(libnotify-tools) ;;
        esac
    fi

    if [[ ${#missing_essentials[@]} -gt 0 ]]; then
        echo "Extras recomendados faltantes: ${missing_essentials[*]}"
        if ask_yn "¿Instalar estos extras de consola?" "Y"; then
            install_packages "${missing_essentials[@]}"
        fi
    else
        log_info "Extras esenciales ya instalados (gamescope, Bluetooth, red, portapapeles, notificaciones)."
    fi

    # 2. Menú rápido flotante (Quickshell)
    if [[ "$DESKTOP" == "gnome" || "$DESKTOP" == "x11" ]]; then
        log_info "Escritorio ${DESKTOP}: se usará el menú rápido HTML integrado (no hace falta quickshell)."
    elif ! command -v quickshell >/dev/null 2>&1; then
        if [[ "$DISTRO" == "arch" ]]; then
            if ask_yn "¿Instalar quickshell para el menú rápido flotante sobre juegos?" "Y"; then
                if pacman -Si quickshell >/dev/null 2>&1; then
                    run_cmd sudo pacman -S --needed --noconfirm quickshell
                elif command -v paru >/dev/null 2>&1; then
                    run_cmd paru -S --needed --noconfirm quickshell
                elif command -v yay >/dev/null 2>&1; then
                    run_cmd yay -S --needed --noconfirm quickshell
                else
                    log_warn "quickshell no está en los repos configurados; podrás usar el menú HTML integrado."
                fi
            fi
        else
            log_info "Opcional: instala 'quickshell' manualmente para activar el panel flotante sobre juegos."
        fi
    else
        log_info "quickshell ya está instalado."
    fi

    # 3. Brillo sin root para portátiles / OLED
    if [[ $HAS_BACKLIGHT -eq 1 && $BACKLIGHT_NEEDS_UDEV -eq 1 ]]; then
        echo "Se detectó control de brillo sin permiso de escritura para el usuario $USER."
        echo "Esto escribirá /etc/udev/rules.d/90-sane-backlight.rules y añadirá a $USER al grupo 'video'."
        local default_bl="N"
        [[ $IS_LAPTOP -eq 1 ]] && default_bl="Y"
        if ask_yn "¿Configurar control de brillo sin contraseña (udev + grupo video)?" "$default_bl"; then
            local rule='ACTION=="add", SUBSYSTEM=="backlight", RUN+="/bin/chgrp video /sys/class/backlight/%k/brightness", RUN+="/bin/chmod g+w /sys/class/backlight/%k/brightness"'
            if [[ $DRY_RUN -eq 1 ]]; then
                log_warn "[DRY-RUN] escribir /etc/udev/rules.d/90-sane-backlight.rules"
                log_warn "[DRY-RUN] sudo usermod -aG video $USER"
                log_warn "[DRY-RUN] sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=backlight"
            else
                printf '%s\n' "$rule" | sudo tee /etc/udev/rules.d/90-sane-backlight.rules >/dev/null
                sudo usermod -aG video "$USER"
                sudo udevadm control --reload-rules
                sudo udevadm trigger --subsystem-match=backlight || true
                log_info "Regla udev instalada. Cierra y reabre sesión para que aplique el grupo 'video'."
            fi
        fi
    fi

    if [[ $IS_ASUS_OLED -eq 1 ]]; then
        log_info "Equipo ASUS/OLED detectado: activa 'Modo OLED' en el asistente de sane-console para fondo negro puro."
        log_info "Opcional externo (no instalado): 'asusctl' / 'powerprofilesctl' y límite de carga al 80% cuidan la batería."
    fi

    # 4. Nota Niri
    if [[ "$DESKTOP" == "niri" ]]; then
        log_info "Niri detectado: este instalador no modifica ~/.config/niri/ y respeta tu configuración actual."
    fi

    # 5. Autostart opcional
    local autostart_file="$HOME/.config/autostart/sane-console.desktop"
    if ask_yn "¿Iniciar sane-console automáticamente al iniciar sesión?" "N"; then
        if [[ $DRY_RUN -eq 1 ]]; then
            log_warn "[DRY-RUN] crear $autostart_file"
        else
            mkdir -p "$HOME/.config/autostart"
            write_desktop_file "$autostart_file"
            log_info "Autostart activado en $autostart_file"
        fi
    fi

    # 6. Helper clones DS4 (opcional)
    if ask_yn "¿Instalar helper opcional para clones DualShock 4 (RDA5876, requiere sudoers)?" "N"; then
        install_ds4_helper
    fi
}

install_ds4_helper() {
    local src_helper="$HOME/.local/share/sane-console/scripts/ds4-clone-connect.sh"
    if [[ $DRY_RUN -eq 1 ]]; then
        log_warn "[DRY-RUN] sudo install -o root -g root -m 0755 $src_helper /usr/local/bin/sane-ds4-clone-connect"
        log_warn "[DRY-RUN] crear /etc/sudoers.d/sane-ds4-clone y validar con visudo -cf"
        return 0
    fi
    if [[ ! -f "$src_helper" ]]; then
        log_warn "No se encontró $src_helper; omitiendo helper DS4."
        return 0
    fi
    sudo install -o root -g root -m 0755 "$src_helper" /usr/local/bin/sane-ds4-clone-connect
    local sudoers_tmp
    sudoers_tmp="$(mktemp)"
    printf '%s ALL=(root) NOPASSWD: /usr/local/bin/sane-ds4-clone-connect\n' "$USER" > "$sudoers_tmp"
    if sudo visudo -cf "$sudoers_tmp" >/dev/null 2>&1; then
        sudo install -o root -g root -m 0440 "$sudoers_tmp" /etc/sudoers.d/sane-ds4-clone
        rm -f "$sudoers_tmp"
        log_info "Helper DS4 instalado y regla sudoers validada."
    else
        rm -f "$sudoers_tmp"
        log_err "Validación de sudoers fallida; no se creó /etc/sudoers.d/sane-ds4-clone."
    fi
}

write_desktop_file() {
    local dest="$1"
    cat > "$dest" <<EOF
[Desktop Entry]
Type=Application
Name=sane-console
Comment=Consola y lanzador de juegos para Linux operable con mando
Exec=${HOME}/.local/bin/sane-console
Icon=sane-console
Terminal=false
Categories=Game;Utility;
StartupWMClass=sane-console
EOF
}

atomic_copy() {
    local src="$1"
    local dest="$2"
    local mode="$3"
    if [[ $DRY_RUN -eq 1 ]]; then
        log_warn "[DRY-RUN] install -m $mode $src -> $dest"
        return 0
    fi
    mkdir -p "$(dirname "$dest")"
    local tmp="${dest}.new.$$"
    cp "$src" "$tmp"
    chmod "$mode" "$tmp"
    mv -f "$tmp" "$dest"
}

parse_manifest_field() {
    local file="$1"
    local field="$2"
    if command -v python3 >/dev/null 2>&1; then
        python3 - "$file" "$field" <<'PY'
import json, sys
with open(sys.argv[1], "r", encoding="utf-8") as f:
    data = json.load(f)
val = data.get(sys.argv[2], "")
print("" if val is None else val)
PY
    elif command -v jq >/dev/null 2>&1; then
        jq -r --arg k "$field" '.[$k] // ""' "$file"
    else
        log_err "Se requiere python3 o jq para leer latest.json."
        exit 1
    fi
}

install_from_release() {
    log_step "Descargando sane-console desde GitHub Releases"
    TEMP_DIR="$(mktemp -d)"

    local manifest_url
    if [[ -n "$VERSION_TAG" ]]; then
        manifest_url="https://github.com/${REPO}/releases/download/${VERSION_TAG}/latest.json"
    else
        manifest_url="https://github.com/${REPO}/releases/latest/download/latest.json"
    fi

    if [[ $DRY_RUN -eq 1 ]]; then
        log_warn "[DRY-RUN] curl -fsSL --proto =https --tlsv1.2 $manifest_url"
        log_warn "[DRY-RUN] verificar SHA-256 (y firma Minisign si 'minisign' está instalado)"
        log_warn "[DRY-RUN] instalar en $HOME/.local/bin/sane-console y $HOME/.local/share/sane-console/"
        return 0
    fi

    local manifest="$TEMP_DIR/latest.json"
    curl -fsSL --proto =https --tlsv1.2 -o "$manifest" "$manifest_url"

    local tag url expected_sha
    tag="$(parse_manifest_field "$manifest" tag)"
    url="$(parse_manifest_field "$manifest" url)"
    expected_sha="$(parse_manifest_field "$manifest" sha256)"

    local allowed="https://github.com/${REPO}/releases/download/"
    if [[ "$url" != "${allowed}"* || "$url" != *.tar.gz || "$url" == *".."* ]]; then
        log_err "URL de descarga inesperada en latest.json: $url"
        exit 1
    fi

    local tarball_name
    tarball_name="$(basename "$url")"
    local tarball="$TEMP_DIR/$tarball_name"
    local sums="$TEMP_DIR/SHA256SUMS.txt"
    local sums_url="${url%/*}/SHA256SUMS.txt"

    log_info "Descargando ${tag} (${tarball_name})…"
    curl -fsSL --proto =https --tlsv1.2 -o "$tarball" "$url"
    curl -fsSL --proto =https --tlsv1.2 -o "$sums" "$sums_url"

    log_info "Verificando SHA-256…"
    local actual_sha
    actual_sha="$(sha256sum "$tarball" | awk '{print tolower($1)}')"
    local sums_sha
    sums_sha="$(awk -v f="$tarball_name" '$2 == f || $2 == "*"f {print tolower($1); exit}' "$sums")"
    if [[ -z "$sums_sha" || "$actual_sha" != "$sums_sha" ]]; then
        log_err "Verificación SHA-256 fallida contra SHA256SUMS.txt."
        exit 1
    fi
    if [[ -n "$expected_sha" && "$actual_sha" != "${expected_sha,,}" ]]; then
        log_err "Verificación SHA-256 fallida contra latest.json."
        exit 1
    fi

    if command -v minisign >/dev/null 2>&1; then
        log_info "Verificando firma Minisign…"
        local sig="$TEMP_DIR/${tarball_name}.minisig"
        curl -fsSL --proto =https --tlsv1.2 -o "$sig" "${url}.minisig"
        minisign -Vm "$tarball" -x "$sig" -P "$MINISIGN_PUBKEY"
    fi

    # Validar entradas del tarball antes de extraer
    local entry norm
    while IFS= read -r entry; do
        [[ -z "$entry" ]] && continue
        if [[ "$entry" == /* ]]; then
            log_err "Ruta absoluta detectada en tarball: $entry"
            exit 1
        fi
        norm="${entry#./}"
        if [[ "$norm" == *".."* ]]; then
            log_err "Path traversal detectado en tarball: $entry"
            exit 1
        fi
    done < <(tar -tzf "$tarball")

    mkdir -p "$TEMP_DIR/extract"
    tar -xzf "$tarball" -C "$TEMP_DIR/extract" --no-same-owner --no-same-permissions

    install_tree "$TEMP_DIR/extract"
}

install_from_source() {
    log_step "Compilando sane-console desde fuente"
    local src_dir=""
    if [[ -f "./src-tauri/Cargo.toml" ]]; then
        src_dir="$(pwd)"
    else
        TEMP_DIR="$(mktemp -d)"
        src_dir="$TEMP_DIR/src"
        run_cmd git clone --depth 1 "https://github.com/${REPO}.git" "$src_dir"
    fi

    if ! command -v cargo >/dev/null 2>&1; then
        log_warn "No se encontró cargo/rustc."
        if ask_yn "¿Instalar dependencias de compilación?" "Y"; then
            case "$DISTRO" in
                arch) install_packages rust pkgconf git webkit2gtk-4.1 gtk3 dbus systemd-libs ;;
                debian) install_packages cargo rustc pkg-config git build-essential libwebkit2gtk-4.1-dev libgtk-3-dev libdbus-1-dev libudev-dev ;;
                fedora) install_packages cargo rust pkgconf git webkit2gtk4.1-devel gtk3-devel dbus-devel systemd-devel ;;
                opensuse) install_packages cargo rust pkg-config git webkit2gtk-4_1-devel gtk3-devel dbus-1-devel systemd-devel ;;
            esac
        else
            log_err "Se requiere cargo para compilar desde fuente."
            exit 1
        fi
    fi

    run_cmd cargo build --release --locked --manifest-path "${src_dir}/src-tauri/Cargo.toml"

    if [[ $DRY_RUN -eq 1 ]]; then
        log_warn "[DRY-RUN] instalar binario compilado y assets en $HOME/.local/"
        return 0
    fi

    local stage
    stage="$(mktemp -d)"
    TEMP_DIR="${TEMP_DIR:-$stage}"
    mkdir -p "$stage/bin" "$stage/share/sane-console/overlay" "$stage/share/sane-console/scripts" "$stage/share/icons/hicolor/scalable/apps"
    cp "${src_dir}/src-tauri/target/release/sane-console" "$stage/bin/sane-console"
    cp "${src_dir}/overlay/shell.qml" "$stage/share/sane-console/overlay/shell.qml"
    cp "${src_dir}/config.example.toml" "$stage/share/sane-console/config.example.toml"
    cp "${src_dir}/scripts/ds4-clone-connect.sh" "$stage/share/sane-console/scripts/ds4-clone-connect.sh"
    cp "${src_dir}/src-tauri/icons/sane-console.svg" "$stage/share/icons/hicolor/scalable/apps/sane-console.svg"
    install_tree "$stage"
    [[ "$stage" != "$TEMP_DIR" ]] && rm -rf "$stage"
}

install_tree() {
    local root="$1"
    atomic_copy "$root/share/sane-console/overlay/shell.qml" "$HOME/.local/share/sane-console/overlay/shell.qml" 0644
    atomic_copy "$root/share/sane-console/config.example.toml" "$HOME/.local/share/sane-console/config.example.toml" 0644
    atomic_copy "$root/share/sane-console/scripts/ds4-clone-connect.sh" "$HOME/.local/share/sane-console/scripts/ds4-clone-connect.sh" 0755
    atomic_copy "$root/share/icons/hicolor/scalable/apps/sane-console.svg" "$HOME/.local/share/icons/hicolor/scalable/apps/sane-console.svg" 0644
    atomic_copy "$root/bin/sane-console" "$HOME/.local/bin/sane-console" 0755

    mkdir -p "$HOME/.local/share/applications"
    local desktop_tmp="$HOME/.local/share/applications/sane-console.desktop.new.$$"
    write_desktop_file "$desktop_tmp"
    chmod 0644 "$desktop_tmp"
    mv -f "$desktop_tmp" "$HOME/.local/share/applications/sane-console.desktop"

    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "$HOME/.local/share/applications" >/dev/null 2>&1 || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1; then
        gtk-update-icon-cache -f -t "$HOME/.local/share/icons/hicolor" >/dev/null 2>&1 || true
    fi
    log_info "sane-console instalado en $HOME/.local/bin/sane-console"
}

print_summary() {
    log_step "Resumen"
    if [[ ":$PATH:" != *":$HOME/.local/bin:"* ]]; then
        log_warn "$HOME/.local/bin no está en tu PATH actual. Añádelo manualmente a tu shell o usa el lanzador de aplicaciones."
    fi

    local -a detected=()
    for app in steam heroic dolphin-emu vesktop sane-rec spotifast flatpak; do
        if command -v "$app" >/dev/null 2>&1; then
            detected+=("$app")
        fi
    done
    if [[ ${#detected[@]} -gt 0 ]]; then
        log_info "Apps detectadas: ${detected[*]}"
    else
        log_info "No se detectaron apps opcionales aún (Steam, Heroic, Dolphin, Vesktop, sane-rec, Spotifast, Flatpak)."
    fi

    if [[ $DRY_RUN -eq 0 && $AUTO_YES -eq 0 && ( -n "${WAYLAND_DISPLAY:-}" || -n "${DISPLAY:-}" ) ]]; then
        if ask_yn "¿Abrir sane-console ahora para completar el asistente inicial?" "Y"; then
            nohup "$HOME/.local/bin/sane-console" >/dev/null 2>&1 &
        fi
    fi
}

uninstall_app() {
    log_step "Desinstalando sane-console"
    local -a targets=(
        "$HOME/.local/bin/sane-console"
        "$HOME/.local/share/sane-console"
        "$HOME/.local/share/applications/sane-console.desktop"
        "$HOME/.local/share/icons/hicolor/scalable/apps/sane-console.svg"
        "$HOME/.config/autostart/sane-console.desktop"
        "$HOME/.local/state/sane-console/app-update-cache.json"
    )
    for t in "${targets[@]}"; do
        if [[ -e "$t" || -L "$t" ]]; then
            run_cmd rm -rf "$t"
            log_info "Eliminado: $t"
        fi
    done

    local cfg="$HOME/.config/sane-console/config.toml"
    if [[ -f "$cfg" ]]; then
        if ask_yn "¿Eliminar también tu configuración ($cfg)?" "N"; then
            run_cmd rm -f "$cfg"
            log_info "Eliminado: $cfg"
        else
            log_info "Configuración preservada: $cfg"
        fi
    fi
    log_info "Desinstalación completada."
}

main() {
    parse_args "$@"
    if [[ $UNINSTALL -eq 1 ]]; then
        uninstall_app
        exit 0
    fi

    detect_environment
    check_base_deps
    if [[ $FROM_SOURCE -eq 1 ]]; then
        install_from_source
    else
        install_from_release
    fi
    if [[ $NO_EXTRAS -eq 0 ]]; then
        install_extras
    fi
    print_summary
}

main "$@"
