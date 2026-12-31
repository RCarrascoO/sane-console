# Hallazgo técnico: Clones DualShock 4 (`RDA5876`) por Bluetooth nativo en Linux / BlueZ 5.88

> **Fecha:** 2026-12-27  
> **Entorno:** CachyOS (Arch Linux x86_64) · Kernel `7.4.0-5-cachyos-eac` · BlueZ `5.88` · Driver `hid_playstation`  
> **Hardware investigado:**  
> - **Mando:** Clon DualShock 4 (`Wireless Controller`, USB/PnP `054C:09CC`, OUI `8C:41:F2` → **RDA Technologies Ltd.**, chip **RDA5876**, `hw_version=0x00006404`, `fw_version=0x00007008`)  
> - **Adaptador BT:** Realtek Semiconductor Corp. (`RTL8761B`, `Manufacturer: 0x005d`, `FC:22:1C:XX:XX:XX`, driver `btrtl`)

---

## 1. Resumen ejecutivo

Existe la creencia extendida de que los clones DualShock 4 basados en el chip **RDA5876** *"no funcionan por Bluetooth en Linux"* porque al emparejarlos con `bluetoothctl` / Blueman la luz queda blanca fija ~20 s y luego el mando se apaga sin crear `/dev/input/js*`.

El análisis paquete a paquete con `btmon` y sockets L2CAP directos demostró que **el hardware HID del clon funciona perfectamente en Linux** (negocia `MTU: 672`, cifrado E0 128-bit y transmite reportes DualShock 4 completos a **~250 Hz** con el driver nativo `hid_playstation`, incluyendo Touchpad, giroscopio/acelerómetro, LED azul de Jugador 1 y batería en `sysfs`).

El bloqueo proviene de **dos bugs distintos en el firmware del `RDA5876`**, uno **100% resoluble sin tocar `/etc/` ni relajar `ClassicBondedOnly=true`**, y un segundo bug acotado al encendido remoto con un solo botón `PS`.

---

## 2. Anatomía forense de los fallos (`btmon`)

### Hallazgo A — Colisión de radio en Realtek `btrtl` con `StartDiscovery` activo
Cuando un cliente D-Bus invoca `Device1.Pair()` mientras `Adapter1.StartDiscovery()` sigue activo en un dongle Realtek single-radio (`RTL8761B`), `bluetoothd` falla con:
```text
bluetoothd: src/device.c:search_cb() 8C:41:F2:XX:XX:XX: error updating services: Input/output error (5)
```
**Solución aplicada en `sane-console` (`src-tauri/src/bluetooth.rs`):**
1. Conexión D-Bus persistente (`OnceCell<zbus::Connection>`), ya que BlueZ cancela `StartDiscovery` en cuanto el cliente cierra su conexión.
2. Registro de agente nativo `org.bluez.Agent1` (`NoInputNoOutput` + `RequestDefaultAgent`) al iniciar la app, eliminando la dependencia de `blueman-applet` bajo compositores Wayland minimalistas (Niri).
3. Llamada automática a `Adapter1.StopDiscovery()` antes de `Pair()` / `Connect()`.

---

### Hallazgo B (Causa raíz principal) — Congelamiento del servidor SDP (`PSM 1`) por `MTU: 0`
Incluso con `StartDiscovery` detenido, `Device1.Pair()` siempre ejecuta `device_browse_sdp()` sobre L2CAP **PSM 1 (SDP)** tras completar el cifrado SSP. La captura `btmon` reveló el fallo exacto del firmware `RDA5876`:

```text
#147 Mando → PC: L2CAP Configure Response: MTU: 0   <-- ilegal según Bluetooth Core Spec
#148 Mando → PC: L2CAP Configure Request:  MTU: 0
#149 PC → Mando: L2CAP Configure Response: MTU: 672
#150 PC → Mando: SDP Service Search Attribute Request (L2CAP 0x0100)
... 23 segundos de silencio absoluto ...
#153 HCI Disconnect: Connection Timeout (0x08)
```

Al congelarse durante SDP, `/var/lib/bluetooth/<ADAPTER>/cache/<MAC>` queda vacío (sin `[ServiceRecords]`), por lo que el plugin `input-hid` de BlueZ nunca conoce el descriptor HID y jamás abre los canales `PSM 17` / `PSM 19`.

#### Validación directa por socket L2CAP (saltando SDP)
Abrir directamente `AF_BLUETOOTH / BTPROTO_L2CAP` hacia `PSM 17` (HID Control) y `PSM 19` (HID Interrupt) confirmó de inmediato que el canal HID del chip no tiene el bug de `MTU: 0`:
```text
OK PSM 17 connected in 1.38s! (L2CAP Configure: MTU 672)
OK PSM 19 connected in 0.03s! (L2CAP Configure: MTU 672)
HID REPORT #1 (11 bytes): a101808080800800000000   (~4 ms / 250 Hz)
```

---

### Hallazgo C — `ClassicBondedOnly=true` y `btmgmt bondable`
Al inyectar los `[ServiceRecords]` estándar del DS4 (`054C:09CC`, HID `0x1124` + PnP `0x1200`) en `/var/lib/bluetooth/<ADAPTER>/cache/<MAC>`:
1. BlueZ **se salta completamente `PSM 1 (SDP)`** y abre directamente `PSM 17` y `PSM 19` con cifrado E0 de 128 bits.
2. Si se intenta `bluetoothctl connect` sin bonding previo, el kernel negocia `Authentication: No Bonding (0x00)` (`store_hint=0`, `Bonded: no`), y BlueZ 5.88 rechaza el dispositivo en el último paso:
   ```text
   profiles/input/device.c:hidp_add_connection() Rejected connection from !bonded device
   ```
3. Si se empareja mediante **`btmgmt bondable on` + `btmgmt pair -c 3 -t 0 <MAC>`**, el kernel negocia `Dedicated Bonding (0x02)` y emite `MGMT Event: New Link Key` con **`store_hint=1`**, guardando `[LinkKey]` en disco (`Bonded: yes`) **sin disparar `SDP (PSM 1)`**.
4. Acto seguido, `bluetoothctl connect <MAC>` abre `PSM 17/19` sobre el dispositivo ya `Bonded: yes`, y el kernel registra el mando nativamente:
   ```text
   playstation 0005:054C:09CC.000C: hidraw5: BLUETOOTH HID v1.00 Gamepad [Wireless Controller] on fc:22:1c:xx:xx:xx
   input: Wireless Controller as /devices/virtual/misc/uhid/0005:054C:09CC.000C/input/input55
   input: Wireless Controller Motion Sensors as /devices/virtual/misc/uhid/0005:054C:09CC.000C/input/input56
   input: Wireless Controller Touchpad as /devices/virtual/misc/uhid/0005:054C:09CC.000C/input/input57
   playstation 0005:054C:09CC.000C: Registered DualShock4 controller hw_version=0x00006404 fw_version=0x00007008
   ```
   - Dispositivos creados: `/dev/input/js0`, `/dev/hidraw5`, Touchpad, Motion Sensors, LED azul fijo (Jugador 1) y batería en `/sys/class/power_supply/ps-controller-battery-8c:41:f2:xx:xx:xx` (`capacity`, `status`).
   - **Cero cambios en `/etc/bluetooth/input.conf`** (`ClassicBondedOnly=true` permanece intacto).

---

### Hallazgo D — Por qué el encendido remoto con 1 solo botón `PS` se detiene en el Role Switch
Se investigó también el flujo de reconexión autónoma al pulsar únicamente `PS` (sin `Share`):

1. **Cable pairing USB (`sixaxis` de BlueZ vs clones DS4):**
   - Leer `HIDIOCGFEATURE(0x12)` sobre USB devolvió `Controller MAC: 8C:41:F2:XX:XX:XX` y `Stored Host MAC: FC:22:1C:XX:XX:XX`.
   - El plugin `sixaxis` de BlueZ escribe `SET_FEATURE 0x13` con una `LinkKey` de **puros ceros** y omite el reporte de commit **`SET_FEATURE 0x14 (0x02)`**.
   - Al escribir por USB `SET_FEATURE 0x13` (23 B: `0x13` + MAC del adaptador en *little-endian* + `LinkKey` real de 16 B de BlueZ) seguido de `SET_FEATURE 0x14` (`14 02 ...`, 17 B) y bajar el intervalo de Page Scan con `btmgmt fast-conn on` (de `1280 ms` a `160 ms`), el mando **sí inició activamente la conexión al PC** al pulsar solo `PS`:
     ```text
     > HCI Event: Connect Request (0x04)         Address: 8C:41:F2:XX:XX:XX
     < HCI Command: Accept Connection Request    Role: Central (0x00)
     > HCI Event: Role Change (0x12)             Status: Success (0x00) · Role: Central (0x00)
     > HCI Event: Connect Complete (0x03)        Status: Connection Timeout (0x08)  [+21.6 s]
     ```
2. **Límite en BlueZ/Kernel:**
   - El servidor HID de BlueZ (`profiles/input/server.c`) configura `BT_IO_OPT_CENTRAL` (`l2cap_set_central`), lo cual obliga a `hci_conn_request_evt()` en el kernel a responder `Accept Connection Request (Role: Central 0x00)` forzando un **Role Switch** entrante.
   - Aunque el `Role Change` responde `Success`, la banda base del `RDA5876` + `RTL8761B` queda colgada tras cambiar de rol en una conexión iniciada por el mando y expira 21.6 s después (`0x08`).
   - Ni `/etc/bluetooth/input.conf` ni `HCISETLINKPOL` (desactivar `HCI_LP_RSWITCH`) evitan `Role: Central (0x00)` en `hci_conn_request_evt()`; evitarlo requeriría parchear/recompilar `bluez` (`profiles/input/server.c`) o el kernel (`HCI_QUIRK_BROKEN_ROLE_SWITCH`). Por doctrina `/ponytail`, se documenta el límite y se usa el flujo limpio iniciado desde el PC.

---

## 3. Solución reproducible (script idempotente)

Dos trampas detectadas al probar reconexiones repetidas:
- Ejecutar `btmgmt pair` cuando ya existe `[LinkKey]` previo falla inmediatamente con `status 0x13 (Already Paired)`.
- Ejecutar `btmgmt unpair` elimina el `LinkKey`, pero hace que `bluetoothd` borre también `[ServiceRecords]` de `cache/<MAC>`.

Por ello el script incluido en [`scripts/ds4-clone-connect.sh`](../scripts/ds4-clone-connect.sh) es **100% idempotente** (sirve tanto la 1.ª vez como en reconexiones futuras):
1. Reescribe `cache/<MAC>` (`[ServiceRecords]` DS4) e `info` (sin `[LinkKey]`) y reinicia `bluetooth.service`.
2. Activa `pairable on` + `btmgmt connectable on` + `btmgmt bondable on`.
3. Ejecuta `btmgmt pair -c 3 -t 0 <MAC>` (con el mando en **`Share + PS`**).
4. Ejecuta `bluetoothctl connect <MAC>` → `hid_playstation` levanta luz azul fija P1 + `/dev/input/js0` + batería.

### Uso manual (portable en cualquier PC Linux sin `sane-console`)
El script [`scripts/ds4-clone-connect.sh`](../scripts/ds4-clone-connect.sh) no depende de `sane-console` (solo usa `bash`, `bluetoothctl`, `btmgmt` y `systemctl`, incluidos en `bluez`):

```bash
chmod +x ds4-clone-connect.sh
./ds4-clone-connect.sh 8C:41:F2:XX:XX:XX
```
*(Admite `-n` para dry-run, `-r <N>` para reintentos y `-a <ADAPTER_MAC>` si hay más de un adaptador Bluetooth. Si no recuerdas la MAC en otro PC, obténla con `bluetoothctl --timeout 6 scan on` mientras el mando está en `Share + PS`).*

> **Nota práctica en dongles Realtek (`RTL8761B`):** si acabas de ejecutar `Olvidar` + `Escanear` activo, el primer intento tras reiniciar `bluetooth.service` puede chocar en banda base (`Input/output error (5)`) dejando el mando ya guardado como `EMPAREJADO`; basta repetir `Share + PS` + **Conectar** una vez (sin escaneo previo) para que enganche al instante. En uso diario (sin olvidar el mando), conecta a la primera en 1 clic.

---

## 4. Integración automática en `sane-console` (1 clic sin terminal)

Para conectar clones DS4 directamente desde la UI de `sane-console` (**Mandos → `+ Conectar mando Bluetooth`** o **Sistema → Conectividad → Conectar**, tanto desde cero tras **Olvidar** como en reconexiones):

1. **Instalación segura del helper (solo root puede editarlo):**
   ```bash
   sudo install -o root -g root -m 0755 scripts/ds4-clone-connect.sh /usr/local/bin/sane-ds4-clone-connect
   ```
2. **Regla `sudoers.d` acotada únicamente al helper** (validada con `visudo -cf`):
   ```sudoers
   # /etc/sudoers.d/sane-ds4-clone (permisos 0440, root:root)
   <usuario> ALL=(root) NOPASSWD: /usr/local/bin/sane-ds4-clone-connect
   ```
   El script fija `PATH` seguro y valida estrictamente con regex `MAC`, `ADAPTER` y `RETRIES`.
3. **Detección automática en `src-tauri/src/bluetooth.rs`:**
   - **Ruta rápida (clones RDA5876, OUI `8C:41:F2`):** al pulsar **Conectar**, invoca directamente `sudo -n /usr/local/bin/sane-ds4-clone-connect -r 6 <MAC>` sin que un `Connect()` normal bloquee el mando en luz blanca, y re-registra el agente D-Bus `org.bluez.Agent1` tras el reinicio de `bluetooth.service`.
   - **Fallback genérico (otros clones `Wireless Controller` / `054C:09CC`):** intenta primero `Pair() + Connect()` estándar (cero impacto en mandos Sony originales) y solo dispara el helper si falla el emparejamiento SDP.

