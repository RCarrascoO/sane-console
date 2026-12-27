#!/usr/bin/env bash
# Conexión Bluetooth nativa (hid_playstation) para clones DualShock 4 con chip RDA5876 en Linux/BlueZ.
#
# Causa raíz:
#   El firmware RDA5876 responde L2CAP MTU=0 en el canal SDP (PSM 1) y se congela 23 s ante
#   SDP 0x0100, impidiendo que BlueZ guarde [ServiceRecords]. Este script:
#     1. Pre-cachea los ServiceRecords estándar del DS4 (054C:09CC, HID 0x1124 + PnP 0x1200)
#        y un archivo `info` limpio (sin LinkKey vieja) en /var/lib/bluetooth/<ADAPTER>/.
#     2. Reinicia bluetooth.service para cargar el caché SDP.
#     3. Empareja vía `btmgmt pair -c 3 -t 0` (Bonding con store_hint=1 SIN disparar SDP).
#     4. Conecta vía `bluetoothctl connect`, saltando PSM 1 y abriendo PSM 17/19 -> hid_playstation.

set -euo pipefail
export PATH="/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"

RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m'

log_info()  { echo -e "${GREEN}[INFO]${NC} $*"; }
log_warn()  { echo -e "${YELLOW}[WARN]${NC} $*"; }
log_error() { echo -e "${RED}[ERROR]${NC} $*" >&2; }

DRY_RUN=0
ADAPTER=""
MAC=""
RETRIES=10

usage() {
    cat <<EOF
Uso: $0 [-n] [-a <ADAPTER_MAC>] [-r <INTENTOS>] <CONTROLLER_MAC>

Opciones:
  -n              Modo dry-run (muestra los pasos sin modificar BlueZ)
  -a <MAC>        MAC del adaptador Bluetooth local (autodetecta hci0 si se omite)
  -r <INTENTOS>   Intentos de btmgmt pair mientras esperas Share+PS (default: 10)
  -h              Muestra esta ayuda

Ejemplo:
  $0 8C:41:F2:0E:C4:D0
EOF
}

while getopts "hna:r:" opt; do
    case "$opt" in
        h) usage; exit 0 ;;
        n) DRY_RUN=1 ;;
        a) ADAPTER="${OPTARG^^}" ;;
        r) RETRIES="$OPTARG" ;;
        \?) usage >&2; exit 1 ;;
    esac
done
shift $((OPTIND - 1))

if [[ $# -lt 1 ]]; then
    log_error "Falta la MAC del mando DualShock 4."
    usage >&2
    exit 1
fi

MAC="${1^^}"
if [[ ! "$MAC" =~ ^([0-9A-F]{2}:){5}[0-9A-F]{2}$ ]]; then
    log_error "MAC inválida: $MAC (esperado formato AA:BB:CC:DD:EE:FF)"
    exit 1
fi

if [[ -n "$ADAPTER" && ! "$ADAPTER" =~ ^([0-9A-F]{2}:){5}[0-9A-F]{2}$ ]]; then
    log_error "MAC de adaptador inválida: $ADAPTER"
    exit 1
fi

if [[ ! "$RETRIES" =~ ^[1-9][0-9]?$ ]]; then
    log_error "Número de intentos inválido: $RETRIES (esperado 1..99)"
    exit 1
fi

for cmd in bluetoothctl btmgmt systemctl; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
        log_error "Dependencia requerida no encontrada: $cmd"
        exit 1
    fi
done

if [[ -z "$ADAPTER" ]]; then
    ADAPTER="$(bluetoothctl list | awk '/Controller/ {print toupper($2); exit}')"
    if [[ -z "$ADAPTER" ]]; then
        log_error "No se detectó ningún adaptador Bluetooth activo."
        exit 1
    fi
fi

# Registros SDP estándar DualShock 4 v2 (054C:09CC):
#   0x00010001 = HID (UUID 0x1124, PSM 17 Control / PSM 19 Interrupt + HID Report Descriptor)
#   0x00010002 = PnP Information (UUID 0x1200, Vendor 0x054C, Product 0x09CC, Version 0x0100)
SDP_HID_RECORD="3601590900000A000100010900013503191124090004350D350619010009001135031900110900053503191002090006350909656E09006A0901000900093508350619112409010009000D350F350D350619010009001335031900110901002513576972656C65737320436F6E74726F6C6C65720902000901000902010901110902020808090203082109020428010902052801090206359C359A0822259605010905A10185010930093109320935150026FF007508950481020939150025073500463B016514750495018142650005091901290E150025017501950E81020600FF0920750695018102050109330934150026FF007508950281020600FF851109217508954D810209229102850209239525B102850509249529B102851209259510B10285F109269540B10285F209279510B102C009020735083506090409090100090209280109020A280109020C090C8009020D280009020E2800"
SDP_PNP_RECORD="35330900000A00010002090001350319120009020009010309020109054C0902020909CC0902030901000902042801090205090002"

run_root() {
    if [[ $EUID -eq 0 ]]; then
        "$@"
    else
        sudo "$@"
    fi
}

seed_bluez_cache() {
    local base="/var/lib/bluetooth/$ADAPTER"
    if [[ $DRY_RUN -eq 1 ]]; then
        log_warn "[DRY-RUN] Escribiría $base/cache/$MAC y $base/$MAC/info y reiniciaría bluetooth.service"
        return 0
    fi

    log_info "Pre-cacheando ServiceRecords DS4 (054C:09CC) en $base para $MAC..."
    run_root install -d -m 700 "$base/cache" "$base/$MAC"

    run_root tee "$base/cache/$MAC" >/dev/null <<EOF
[General]
Name=Wireless Controller

[ServiceRecords]
0x00010001=$SDP_HID_RECORD
0x00010002=$SDP_PNP_RECORD
EOF

    run_root tee "$base/$MAC/info" >/dev/null <<EOF
[General]
Name=Wireless Controller
Class=0x002508
SupportedTechnologies=BR/EDR;
Trusted=true
Blocked=false
CablePairing=false
WakeAllowed=true
Services=00001124-0000-1000-8000-00805f9b34fb;00001200-0000-1000-8000-00805f9b34fb;

[DeviceID]
Source=2
Vendor=1356
Product=2508
Version=256
EOF

    run_root chmod 600 "$base/cache/$MAC" "$base/$MAC/info"
    log_info "Reiniciando bluetooth.service..."
    run_root systemctl restart bluetooth.service
    sleep 1
}

main() {
    log_info "Adaptador: $ADAPTER · Mando: $MAC"
    seed_bluez_cache

    if [[ $DRY_RUN -eq 1 ]]; then
        log_warn "[DRY-RUN] Activaría power/pairable/bondable, ejecutaría btmgmt pair -c 3 -t 0 $MAC y bluetoothctl connect $MAC"
        exit 0
    fi

    bluetoothctl power on >/dev/null 2>&1 || true
    bluetoothctl pairable on >/dev/null 2>&1 || true
    run_root btmgmt connectable on >/dev/null 2>&1 || true
    run_root btmgmt bondable on >/dev/null 2>&1 || true

    log_info "Pon el mando en modo emparejamiento (Share + PS hasta doble destello rápido)..."

    local paired=0
    for ((i = 1; i <= RETRIES; i++)); do
        bluetoothctl pairable on >/dev/null 2>&1 || true
        run_root btmgmt bondable on >/dev/null 2>&1 || true
        log_info "Intento $i/$RETRIES: btmgmt pair -c 3 -t 0 $MAC..."
        if run_root timeout 6 btmgmt pair -c 3 -t 0 "$MAC" | tee /dev/stderr | grep -q "Paired with"; then
            paired=1
            break
        fi
        sleep 0.4
    done

    if [[ $paired -ne 1 ]]; then
        log_error "No se pudo emparejar $MAC tras $RETRIES intentos."
        exit 1
    fi

    log_info "Bonding completado (store_hint=1, sin SDP). Conectando perfil HID..."
    sleep 0.8
    local connected=0
    for attempt in 1 2; do
        if timeout 10 bluetoothctl connect "$MAC"; then
            connected=1
            break
        fi
        log_warn "Reintentando bluetoothctl connect ($attempt/2)..."
        sleep 0.8
    done

    sleep 1
    if [[ $connected -eq 1 ]] && bluetoothctl info "$MAC" | grep -q "Connected: yes"; then
        log_info "¡Mando conectado nativamente! Dispositivos detectados:"
        ls -1d /dev/input/js* /sys/class/power_supply/ps-controller-battery-* 2>/dev/null || true
    else
        log_warn "bluetoothctl connect terminó, pero Connected != yes. Revisa 'journalctl -u bluetooth -n 20'."
        exit 1
    fi
}

main "$@"
