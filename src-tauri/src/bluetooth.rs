use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;
use tokio::process::Command;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue};

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct BtDevice {
    pub address: String,
    pub name: String,
    pub icon: String,
    pub category: String, // "gamepad" | "audio" | "other"
    pub paired: bool,
    pub trusted: bool,
    pub connected: bool,
    pub rssi: Option<i16>,
    pub battery_pct: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct BluetoothState {
    pub available: bool,
    pub powered: bool,
    pub discovering: bool,
    pub blocked: bool,
    pub adapter_name: String,
    pub devices: Vec<BtDevice>,
}

const DBUS_TIMEOUT: Duration = Duration::from_secs(3);
const ACTION_TIMEOUT: Duration = Duration::from_secs(15);
const AGENT_PATH: &str = "/org/saneconsole/bt_agent";

struct ConsoleBtAgent;

#[zbus::interface(name = "org.bluez.Agent1")]
impl ConsoleBtAgent {
    async fn release(&self) {}

    async fn request_pin_code(&self, _device: ObjectPath<'_>) -> zbus::fdo::Result<String> {
        Ok("0000".to_string())
    }

    async fn display_pin_code(&self, _device: ObjectPath<'_>, _pincode: &str) {}

    async fn request_passkey(&self, _device: ObjectPath<'_>) -> zbus::fdo::Result<u32> {
        Ok(0)
    }

    async fn display_passkey(&self, _device: ObjectPath<'_>, _passkey: u32, _entered: u16) {}

    async fn request_confirmation(
        &self,
        _device: ObjectPath<'_>,
        _passkey: u32,
    ) -> zbus::fdo::Result<()> {
        Ok(())
    }

    async fn request_authorization(&self, _device: ObjectPath<'_>) -> zbus::fdo::Result<()> {
        Ok(())
    }

    async fn authorize_service(
        &self,
        _device: ObjectPath<'_>,
        _uuid: &str,
    ) -> zbus::fdo::Result<()> {
        Ok(())
    }

    async fn cancel(&self) {}
}

/// Conexión D-Bus persistente: BlueZ detiene `StartDiscovery` automáticamente
/// en cuanto el cliente que lo invocó cierra su conexión D-Bus, y además
/// mantiene vivo `ConsoleBtAgent` para `sixaxis` USB pairing y SSP "Just Works".
static SYSTEM_BUS: tokio::sync::OnceCell<zbus::Connection> = tokio::sync::OnceCell::const_new();
static AGENT_REGISTERED: tokio::sync::OnceCell<()> = tokio::sync::OnceCell::const_new();

async fn system_bus() -> Result<&'static zbus::Connection, String> {
    let conn = SYSTEM_BUS
        .get_or_try_init(|| async {
            tokio::time::timeout(DBUS_TIMEOUT, zbus::Connection::system())
                .await
                .map_err(|_| "Tiempo de espera agotado conectando a D-Bus".to_string())?
                .map_err(|e| e.to_string())
        })
        .await?;

    let _ = AGENT_REGISTERED
        .get_or_try_init(|| async {
            let _ = conn.object_server().at(AGENT_PATH, ConsoleBtAgent).await;
            if let Ok(mgr) = zbus::proxy::Proxy::new(
                conn,
                "org.bluez",
                "/org/bluez",
                "org.bluez.AgentManager1",
            )
            .await
            {
                if let Ok(path) = ObjectPath::try_from(AGENT_PATH) {
                    let _: Result<(), _> = mgr
                        .call("RegisterAgent", &(&path, "NoInputNoOutput"))
                        .await;
                    let _: Result<(), _> = mgr.call("RequestDefaultAgent", &(&path,)).await;
                }
            }
            Ok::<(), ()>(())
        })
        .await;

    Ok(conn)
}

pub async fn ensure_agent() {
    let _ = system_bus().await;
}

type ManagedObjects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

fn owned_string(value: &OwnedValue) -> Option<String> {
    String::try_from(value.try_clone().ok()?).ok()
}

fn owned_bool(value: &OwnedValue) -> Option<bool> {
    bool::try_from(value.try_clone().ok()?).ok()
}

fn owned_i16(value: &OwnedValue) -> Option<i16> {
    let clone = value.try_clone().ok()?;
    i16::try_from(clone.try_clone().ok()?)
        .ok()
        .or_else(|| i32::try_from(clone).ok().map(|v| v as i16))
}

fn owned_u8(value: &OwnedValue) -> Option<u8> {
    let clone = value.try_clone().ok()?;
    u8::try_from(clone.try_clone().ok()?)
        .ok()
        .or_else(|| u16::try_from(clone.try_clone().ok()?).ok().map(|v| v as u8))
        .or_else(|| i32::try_from(clone).ok().map(|v| v as u8))
}

fn owned_string_array(value: &OwnedValue) -> Option<Vec<String>> {
    let clone = value.try_clone().ok()?;
    let arr = Vec::<OwnedValue>::try_from(clone).ok()?;
    Some(arr.iter().filter_map(owned_string).collect())
}

pub fn classify_device(name: &str, icon: &str, uuids: &[String]) -> &'static str {
    let name_lower = name.to_ascii_lowercase();
    let icon_lower = icon.to_ascii_lowercase();

    let is_keyboard_mouse = name_lower.contains("keyboard")
        || name_lower.contains("teclado")
        || name_lower.contains("mouse")
        || name_lower.contains("ratón")
        || name_lower.contains("trackpad");

    let is_gamepad_icon = icon_lower.contains("input-gaming") || icon_lower.contains("joystick");
    let is_gamepad_name = name_lower.contains("controller")
        || name_lower.contains("gamepad")
        || name_lower.contains("dualshock")
        || name_lower.contains("dualsense")
        || name_lower.contains("xbox")
        || name_lower.contains("joy-con")
        || name_lower.contains("pro controller")
        || name_lower.contains("8bitdo");
    let is_hid_uuid = uuids.iter().any(|u| {
        let l = u.to_ascii_lowercase();
        l.starts_with("00001124-") || l.starts_with("00001812-")
    });

    if !is_keyboard_mouse && (is_gamepad_icon || is_gamepad_name || is_hid_uuid) {
        return "gamepad";
    }

    let is_audio_icon = icon_lower.contains("audio")
        || icon_lower.contains("headset")
        || icon_lower.contains("headphone")
        || icon_lower.contains("speaker");
    let is_audio_name = name_lower.contains("headset")
        || name_lower.contains("headphone")
        || name_lower.contains("audio")
        || name_lower.contains("earbuds")
        || name_lower.contains("speaker")
        || name_lower.contains("airpods")
        || name_lower.contains("buds")
        || name_lower.contains("qcy")
        || name_lower.contains("jbl");
    let is_audio_uuid = uuids.iter().any(|u| {
        let l = u.to_ascii_lowercase();
        l.starts_with("0000110b-")
            || l.starts_with("0000111e-")
            || l.starts_with("0000111f-")
            || l.starts_with("0000110a-")
    });

    if is_audio_icon || is_audio_name || is_audio_uuid {
        return "audio";
    }

    "other"
}

pub fn sort_devices(devices: &mut [BtDevice]) {
    devices.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.paired.cmp(&a.paired))
            .then_with(|| {
                let score = |cat: &str| match cat {
                    "gamepad" => 2,
                    "audio" => 1,
                    _ => 0,
                };
                score(&b.category).cmp(&score(&a.category))
            })
            .then_with(|| match (b.rssi, a.rssi) {
                (Some(rb), Some(ra)) => rb.cmp(&ra),
                (Some(_), None) => std::cmp::Ordering::Greater,
                (None, Some(_)) => std::cmp::Ordering::Less,
                (None, None) => std::cmp::Ordering::Equal,
            })
            .then_with(|| a.name.cmp(&b.name))
    });
}

pub fn is_useless_name(name: &str, address: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return true;
    }
    let clean_addr = address.replace([':', '-'], "").to_ascii_lowercase();
    let clean_name = trimmed.replace([':', '-'], "").to_ascii_lowercase();
    !clean_addr.is_empty() && clean_name == clean_addr
}

async fn get_managed_objects(conn: &zbus::Connection) -> Result<ManagedObjects, String> {
    let proxy = zbus::proxy::Proxy::new(
        conn,
        "org.bluez",
        "/",
        "org.freedesktop.DBus.ObjectManager",
    )
    .await
    .map_err(|e| e.to_string())?;

    proxy
        .call("GetManagedObjects", &())
        .await
        .map_err(|e| e.to_string())
}

async fn check_rfkill_blocked() -> bool {
    if let Ok(output) = Command::new("rfkill")
        .args(["-n", "-o", "TYPE,SOFT,HARD", "bluetooth"])
        .output()
        .await
    {
        if output.status.success() {
            for line in String::from_utf8_lossy(&output.stdout).lines() {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 3 {
                    let soft = parts[1].to_ascii_lowercase();
                    let hard = parts[2].to_ascii_lowercase();
                    if soft == "blocked" || soft == "1" || hard == "blocked" || hard == "1" {
                        return true;
                    }
                }
            }
        }
    }
    false
}

pub async fn get_state() -> BluetoothState {
    let conn = match system_bus().await {
        Ok(c) => c,
        Err(_) => return BluetoothState::default(),
    };
    let objects = match tokio::time::timeout(DBUS_TIMEOUT, get_managed_objects(conn)).await {
        Ok(Ok(o)) => o,
        _ => return BluetoothState::default(),
    };

    let mut adapter_path: Option<String> = None;
    let mut adapter_name = String::new();
    let mut powered = false;
    let mut discovering = false;
    let mut power_state_blocked = false;

    for (path, interfaces) in &objects {
        if let Some(adapter_props) = interfaces.get("org.bluez.Adapter1") {
            adapter_path = Some(path.to_string());
            adapter_name = adapter_props
                .get("Alias")
                .or_else(|| adapter_props.get("Name"))
                .and_then(owned_string)
                .unwrap_or_default();
            powered = adapter_props
                .get("Powered")
                .and_then(owned_bool)
                .unwrap_or(false);
            discovering = adapter_props
                .get("Discovering")
                .and_then(owned_bool)
                .unwrap_or(false);
            if let Some(ps) = adapter_props.get("PowerState").and_then(owned_string) {
                power_state_blocked = ps.contains("blocked");
            }
            break;
        }
    }

    let blocked = power_state_blocked || check_rfkill_blocked().await;
    let Some(a_path) = adapter_path else {
        return BluetoothState {
            available: false,
            blocked,
            ..Default::default()
        };
    };

    let mut devices = Vec::new();
    for (path, interfaces) in &objects {
        let p_str = path.to_string();
        if !p_str.starts_with(&a_path) {
            continue;
        }
        let Some(dev_props) = interfaces.get("org.bluez.Device1") else {
            continue;
        };

        let address = dev_props
            .get("Address")
            .and_then(owned_string)
            .unwrap_or_default();
        let name = dev_props
            .get("Alias")
            .or_else(|| dev_props.get("Name"))
            .and_then(owned_string)
            .unwrap_or_default();
        let icon = dev_props
            .get("Icon")
            .and_then(owned_string)
            .unwrap_or_default();
        let paired = dev_props
            .get("Paired")
            .and_then(owned_bool)
            .unwrap_or(false);
        let trusted = dev_props
            .get("Trusted")
            .and_then(owned_bool)
            .unwrap_or(false);
        let connected = dev_props
            .get("Connected")
            .and_then(owned_bool)
            .unwrap_or(false);
        let rssi = dev_props.get("RSSI").and_then(owned_i16);
        let uuids = dev_props
            .get("UUIDs")
            .and_then(owned_string_array)
            .unwrap_or_default();
        let battery_pct = interfaces
            .get("org.bluez.Battery1")
            .and_then(|b| b.get("Percentage"))
            .and_then(owned_u8);

        if is_useless_name(&name, &address) && !paired && !connected {
            continue;
        }

        let category = classify_device(&name, &icon, &uuids).to_string();
        devices.push(BtDevice {
            address,
            name,
            icon,
            category,
            paired,
            trusted,
            connected,
            rssi,
            battery_pct,
        });
    }

    sort_devices(&mut devices);

    BluetoothState {
        available: true,
        powered,
        discovering,
        blocked,
        adapter_name,
        devices,
    }
}

async fn find_adapter_path(conn: &zbus::Connection) -> Result<String, String> {
    let objects = get_managed_objects(conn).await?;
    for (path, interfaces) in objects {
        if interfaces.contains_key("org.bluez.Adapter1") {
            return Ok(path.to_string());
        }
    }
    Err("No se encontró adaptador Bluetooth".to_string())
}

async fn find_device_path(conn: &zbus::Connection, address: &str) -> Result<String, String> {
    let objects = get_managed_objects(conn).await?;
    let target = address.to_ascii_uppercase();
    for (path, interfaces) in objects {
        if let Some(dev_props) = interfaces.get("org.bluez.Device1") {
            if let Some(addr) = dev_props.get("Address").and_then(owned_string) {
                if addr.to_ascii_uppercase() == target {
                    return Ok(path.to_string());
                }
            }
        }
    }
    Err(format!("Dispositivo {} no encontrado", address))
}

pub async fn set_powered(on: bool) -> Result<BluetoothState, String> {
    if on {
        let _ = Command::new("rfkill")
            .args(["unblock", "bluetooth"])
            .status()
            .await;
        tokio::time::sleep(Duration::from_millis(150)).await;
    }

    let conn = system_bus().await?;
    let a_path = find_adapter_path(conn).await?;

    let props = zbus::proxy::Proxy::new(
        conn,
        "org.bluez",
        a_path.as_str(),
        "org.freedesktop.DBus.Properties",
    )
    .await
    .map_err(|e| e.to_string())?;

    let _: () = props
        .call(
            "Set",
            &(
                "org.bluez.Adapter1",
                "Powered",
                zbus::zvariant::Value::from(on),
            ),
        )
        .await
        .map_err(|e| format!("Error al cambiar estado de Bluetooth: {}", e))?;

    if on {
        let _: Result<(), _> = props
            .call(
                "Set",
                &(
                    "org.bluez.Adapter1",
                    "Pairable",
                    zbus::zvariant::Value::from(true),
                ),
            )
            .await;
    }

    tokio::time::sleep(Duration::from_millis(250)).await;
    Ok(get_state().await)
}

pub async fn set_discovery(on: bool) -> Result<BluetoothState, String> {
    let conn = system_bus().await?;
    let a_path = find_adapter_path(conn).await?;

    let adapter = zbus::proxy::Proxy::new(conn, "org.bluez", a_path.as_str(), "org.bluez.Adapter1")
        .await
        .map_err(|e| e.to_string())?;

    let method = if on {
        "StartDiscovery"
    } else {
        "StopDiscovery"
    };
    let res: Result<(), zbus::Error> = adapter.call(method, &()).await;
    if let Err(err) = res {
        let msg = err.to_string();
        if !msg.contains("InProgress") && !msg.contains("Failed") {
            return Err(format!("Error en escaneo Bluetooth: {}", msg));
        }
    }

    tokio::time::sleep(Duration::from_millis(200)).await;
    Ok(get_state().await)
}

pub async fn connect_device(address: String) -> Result<BluetoothState, String> {
    let conn = system_bus().await?;

    // Detener escaneo activo antes de Pair/Connect evita colisiones SDP en adaptadores Realtek.
    if let Ok(a_path) = find_adapter_path(conn).await {
        if let Ok(adapter) =
            zbus::proxy::Proxy::new(conn, "org.bluez", a_path.as_str(), "org.bluez.Adapter1").await
        {
            let _: Result<(), _> = adapter.call("StopDiscovery", &()).await;
        }
    }

    let dev_path = tokio::time::timeout(ACTION_TIMEOUT, find_device_path(conn, &address))
        .await
        .map_err(|_| "Tiempo de espera agotado buscando dispositivo".to_string())??;

    let dev = zbus::proxy::Proxy::new(conn, "org.bluez", dev_path.as_str(), "org.bluez.Device1")
        .await
        .map_err(|e| e.to_string())?;
    let props = zbus::proxy::Proxy::new(
        conn,
        "org.bluez",
        dev_path.as_str(),
        "org.freedesktop.DBus.Properties",
    )
    .await
    .map_err(|e| e.to_string())?;

    let _: Result<(), _> = props
        .call(
            "Set",
            &(
                "org.bluez.Device1",
                "Trusted",
                zbus::zvariant::Value::from(true),
            ),
        )
        .await;

    let is_paired = props
        .call::<_, _, OwnedValue>("Get", &("org.bluez.Device1", "Paired"))
        .await
        .ok()
        .and_then(|v| owned_bool(&v))
        .unwrap_or(false);

    if !is_paired {
        let pair_res: Result<(), zbus::Error> =
            tokio::time::timeout(ACTION_TIMEOUT, dev.call("Pair", &()))
                .await
                .map_err(|_| "Tiempo de espera agotado emparejando".to_string())?;
        if let Err(e) = pair_res {
            let msg = e.to_string();
            if !msg.contains("AlreadyExists") {
                return Err(format!("Error al emparejar: {}", msg));
            }
        }
    }

    let conn_res: Result<(), zbus::Error> =
        tokio::time::timeout(ACTION_TIMEOUT, dev.call("Connect", &()))
            .await
            .map_err(|_| "Tiempo de espera agotado conectando".to_string())?;
    if let Err(e) = conn_res {
        let msg = e.to_string();
        if !msg.contains("AlreadyConnected") {
            return Err(format!("Error al conectar: {}", msg));
        }
    }

    tokio::time::sleep(Duration::from_millis(400)).await;
    Ok(get_state().await)
}

pub async fn disconnect_device(address: String) -> Result<BluetoothState, String> {
    let conn = system_bus().await?;
    let dev_path = tokio::time::timeout(ACTION_TIMEOUT, find_device_path(conn, &address))
        .await
        .map_err(|_| "Tiempo de espera agotado buscando dispositivo".to_string())??;

    let dev = zbus::proxy::Proxy::new(conn, "org.bluez", dev_path.as_str(), "org.bluez.Device1")
        .await
        .map_err(|e| e.to_string())?;

    let res: Result<(), zbus::Error> =
        tokio::time::timeout(ACTION_TIMEOUT, dev.call("Disconnect", &()))
            .await
            .map_err(|_| "Tiempo de espera agotado desconectando".to_string())?;
    if let Err(e) = res {
        return Err(format!("Error al desconectar: {}", e));
    }

    tokio::time::sleep(Duration::from_millis(250)).await;
    Ok(get_state().await)
}

pub async fn remove_device(address: String) -> Result<BluetoothState, String> {
    let conn = system_bus().await?;
    let a_path = find_adapter_path(conn).await?;
    let d_path = find_device_path(conn, &address).await?;
    let obj_path = ObjectPath::try_from(d_path.as_str()).map_err(|e| e.to_string())?;

    let adapter = zbus::proxy::Proxy::new(conn, "org.bluez", a_path.as_str(), "org.bluez.Adapter1")
        .await
        .map_err(|e| e.to_string())?;

    let res: Result<(), zbus::Error> =
        tokio::time::timeout(ACTION_TIMEOUT, adapter.call("RemoveDevice", &(obj_path,)))
            .await
            .map_err(|_| "Tiempo de espera agotado eliminando dispositivo".to_string())?;
    if let Err(e) = res {
        return Err(format!("Error al olvidar dispositivo: {}", e));
    }

    tokio::time::sleep(Duration::from_millis(250)).await;
    Ok(get_state().await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_device() {
        assert_eq!(
            classify_device("Wireless Controller", "input-gaming", &[]),
            "gamepad"
        );
        assert_eq!(
            classify_device("DualSense Wireless Controller", "", &[]),
            "gamepad"
        );
        assert_eq!(
            classify_device("Xbox Wireless Controller", "", &[]),
            "gamepad"
        );
        assert_eq!(
            classify_device(
                "HID Pad",
                "",
                &["00001124-0000-1000-8000-00805f9b34fb".to_string()]
            ),
            "gamepad"
        );
        assert_eq!(classify_device("QCY H3 Lite", "audio-headset", &[]), "audio");
        assert_eq!(
            classify_device(
                "Headphones",
                "",
                &["0000110b-0000-1000-8000-00805f9b34fb".to_string()]
            ),
            "audio"
        );
        assert_eq!(
            classify_device("Logitech Bluetooth Mouse", "input-mouse", &[]),
            "other"
        );
        assert_eq!(classify_device("Unknown Device", "", &[]), "other");
    }

    #[test]
    fn test_sort_devices() {
        let mut devices = vec![
            BtDevice {
                address: "11:22:33:44:55:66".into(),
                name: "Z Audio".into(),
                category: "audio".into(),
                paired: true,
                rssi: Some(-70),
                ..Default::default()
            },
            BtDevice {
                address: "22:33:44:55:66:77".into(),
                name: "A Gamepad".into(),
                category: "gamepad".into(),
                paired: true,
                rssi: Some(-60),
                ..Default::default()
            },
            BtDevice {
                address: "33:44:55:66:77:88".into(),
                name: "Connected Pad".into(),
                category: "gamepad".into(),
                connected: true,
                paired: true,
                rssi: Some(-50),
                ..Default::default()
            },
            BtDevice {
                address: "44:55:66:77:88:99".into(),
                name: "Unpaired Audio".into(),
                category: "audio".into(),
                ..Default::default()
            },
        ];

        sort_devices(&mut devices);

        assert_eq!(devices[0].name, "Connected Pad");
        assert_eq!(devices[1].name, "A Gamepad");
        assert_eq!(devices[2].name, "Z Audio");
        assert_eq!(devices[3].name, "Unpaired Audio");
    }

    #[test]
    fn test_is_useless_name() {
        assert!(is_useless_name("", "11:22:33:44:55:66"));
        assert!(is_useless_name("11:22:33:44:55:66", "11:22:33:44:55:66"));
        assert!(is_useless_name("11-22-33-44-55-66", "11:22:33:44:55:66"));
        assert!(!is_useless_name("DualSense", "11:22:33:44:55:66"));
    }
}
