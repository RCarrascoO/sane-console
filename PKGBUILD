# Maintainer: RCarrascoO
pkgname=sane-console-git
pkgver=2.0.0
pkgrel=1
pkgdesc="Consola y lanzador de juegos para Linux operable con mando"
arch=('x86_64')
url="https://github.com/RCarrascoO/sane-console"
license=('MIT')
provides=('sane-console')
conflicts=('sane-console')
depends=('webkit2gtk-4.1' 'gtk3' 'dbus' 'systemd-libs')
makedepends=('rust' 'cargo' 'pkgconf' 'git')
optdepends=(
  'quickshell: panel flotante QAM sobre juegos (wlr-layer-shell)'
  'gamescope: sesiones de juego aisladas y escalado'
  'pipewire: captura de audio y vídeo para sane-rec'
  'wireplumber: enrutamiento de audio PipeWire'
  'bluez: emparejamiento y conexión de mandos Bluetooth'
  'networkmanager: gestión de Wi-Fi desde la consola'
  'wl-clipboard: portapapeles en Wayland'
  'xclip: portapapeles en X11'
  'libnotify: notificaciones de escritorio'
  'ydotool: inyección de entradas en sesiones restringidas'
  'sunshine: streaming de juegos a TV y móvil'
  'tailscale: acceso remoto a la red del equipo'
  'flatpak: lanzamiento de Vesktop y clientes streaming Flatpak'
  'spotifast: control de música y búsqueda desde la consola'
)
source=("git+${url}.git")
sha256sums=('SKIP')

pkgver() {
  cd "$srcdir/sane-console"
  if git describe --long --tags --abbrev=7 >/dev/null 2>&1; then
    git describe --long --tags --abbrev=7 | sed 's/^v//;s/\([^-]*-g\)/r\1/;s/-/./g'
  else
    printf "2.0.0.r%s.%s" "$(git rev-list --count HEAD)" "$(git rev-parse --short=7 HEAD)"
  fi
}

build() {
  cd "$srcdir/sane-console"
  cargo build --release --locked --manifest-path src-tauri/Cargo.toml
}

package() {
  cd "$srcdir/sane-console"

  install -Dm755 src-tauri/target/release/sane-console \
    "$pkgdir/usr/bin/sane-console"
  install -Dm644 overlay/shell.qml \
    "$pkgdir/usr/share/sane-console/overlay/shell.qml"
  install -Dm644 config.example.toml \
    "$pkgdir/usr/share/sane-console/config.example.toml"
  install -Dm755 scripts/ds4-clone-connect.sh \
    "$pkgdir/usr/share/sane-console/scripts/ds4-clone-connect.sh"
  install -Dm644 sane-console.desktop \
    "$pkgdir/usr/share/applications/sane-console.desktop"
  install -Dm644 src-tauri/icons/sane-console.svg \
    "$pkgdir/usr/share/icons/hicolor/scalable/apps/sane-console.svg"
  install -Dm644 LICENSE \
    "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
}
