use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal: u8,
    pub security: String,
    pub in_use: bool,
    pub known: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct NetworkState {
    pub backend: String, // "nmcli" | "iwctl" | "none"
    pub wifi_available: bool,
    pub wifi_enabled: bool,
    pub ethernet_connected: bool,
    pub active_ssid: Option<String>,
    pub active_signal: Option<u8>,
    pub networks: Vec<WifiNetwork>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct SystemIndicators {
    pub battery_available: bool,
    pub battery_pct: Option<u8>,
    pub battery_charging: bool,
    pub brightness_available: bool,
    pub brightness_pct: Option<u8>,
}

fn unescape_nmcli(s: &str) -> String {
    let mut res = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next_c) = chars.next() {
                res.push(next_c);
            } else {
                res.push('\\');
            }
        } else {
            res.push(c);
        }
    }
    res
}

fn split_nmcli_terse(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut escaped = false;
    for c in line.chars() {
        if escaped {
            current.push('\\');
            current.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == ':' {
            fields.push(current);
            current = String::new();
        } else {
            current.push(c);
        }
    }
    if escaped {
        current.push('\\');
    }
    fields.push(current);
    fields
}

fn parse_nmcli_wifi_list(
    output: &str,
    known_ssids: &HashSet<String>,
    active_ssid: &mut Option<String>,
    active_signal: &mut Option<u8>,
    raw_networks: &mut Vec<WifiNetwork>,
) {
    for line in output.lines() {
        let parts = split_nmcli_terse(line);
        if parts.len() >= 4 {
            let active_flag = parts[0].trim();
            let ssid = unescape_nmcli(&parts[1]);
            let signal_str = parts[2].trim();
            let security = unescape_nmcli(&parts[3]);

            if ssid.is_empty() {
                continue;
            }

            let signal = signal_str.parse::<u8>().unwrap_or(0);
            let in_use = active_flag == "yes";
            let known = known_ssids.contains(&ssid);

            if in_use {
                *active_ssid = Some(ssid.clone());
                *active_signal = Some(signal);
            }

            raw_networks.push(WifiNetwork {
                ssid,
                signal,
                security,
                in_use,
                known,
            });
        }
    }
}

fn deduplicate_and_sort_networks(raw: Vec<WifiNetwork>) -> Vec<WifiNetwork> {
    let mut map: HashMap<String, WifiNetwork> = HashMap::new();
    for net in raw {
        match map.get_mut(&net.ssid) {
            Some(existing) => {
                existing.in_use |= net.in_use;
                existing.known |= net.known;
                if net.signal > existing.signal {
                    existing.signal = net.signal;
                }
                if existing.security.is_empty() && !net.security.is_empty() {
                    existing.security = net.security;
                }
            }
            None => {
                map.insert(net.ssid.clone(), net);
            }
        }
    }
    let mut list: Vec<WifiNetwork> = map.into_values().collect();
    list.sort_by(|a, b| {
        b.in_use
            .cmp(&a.in_use)
            .then_with(|| b.signal.cmp(&a.signal))
            .then_with(|| a.ssid.cmp(&b.ssid))
    });
    list
}

pub async fn get_wifi_state(rescan: bool) -> NetworkState {
    if let Ok(state) = get_nmcli_state(rescan).await {
        return state;
    }
    if let Ok(state) = get_iwctl_state().await {
        return state;
    }
    NetworkState {
        backend: "none".to_string(),
        ..Default::default()
    }
}

async fn get_nmcli_state(rescan: bool) -> Result<NetworkState, String> {
    let status_output = Command::new("nmcli")
        .args(["-t", "-f", "DEVICE,TYPE,STATE", "device", "status"])
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if !status_output.status.success() {
        return Err("nmcli device status failed".to_string());
    }

    let mut wifi_available = false;
    let mut ethernet_connected = false;
    for line in String::from_utf8_lossy(&status_output.stdout).lines() {
        let parts = split_nmcli_terse(line);
        if parts.len() >= 3 {
            let dev_type = parts[1].trim();
            let state = parts[2].trim();
            if dev_type == "wifi" && state != "unmanaged" {
                wifi_available = true;
            }
            if dev_type == "ethernet" && state == "connected" {
                ethernet_connected = true;
            }
        }
    }

    let radio_output = Command::new("nmcli")
        .args(["radio", "wifi"])
        .output()
        .await
        .map_err(|e| e.to_string())?;
    let wifi_enabled = String::from_utf8_lossy(&radio_output.stdout).trim() == "enabled";

    let mut known_ssids = HashSet::new();
    if let Ok(conn_output) = Command::new("nmcli")
        .args(["-t", "-f", "NAME,TYPE", "connection", "show"])
        .output()
        .await
    {
        if conn_output.status.success() {
            for line in String::from_utf8_lossy(&conn_output.stdout).lines() {
                let parts = split_nmcli_terse(line);
                if parts.len() >= 2 && parts[1].trim() == "802-11-wireless" {
                    known_ssids.insert(unescape_nmcli(&parts[0]));
                }
            }
        }
    }

    let mut active_ssid = None;
    let mut active_signal = None;
    let mut raw_networks = Vec::new();

    if wifi_available && wifi_enabled {
        let rescan_arg = if rescan { "yes" } else { "no" };
        if let Ok(w_out) = Command::new("nmcli")
            .args([
                "-t",
                "-f",
                "ACTIVE,SSID,SIGNAL,SECURITY",
                "device",
                "wifi",
                "list",
                "--rescan",
                rescan_arg,
            ])
            .output()
            .await
        {
            if w_out.status.success() {
                parse_nmcli_wifi_list(
                    &String::from_utf8_lossy(&w_out.stdout),
                    &known_ssids,
                    &mut active_ssid,
                    &mut active_signal,
                    &mut raw_networks,
                );
            }
        }
    }

    let networks = deduplicate_and_sort_networks(raw_networks);
    Ok(NetworkState {
        backend: "nmcli".to_string(),
        wifi_available,
        wifi_enabled,
        ethernet_connected,
        active_ssid,
        active_signal,
        networks,
    })
}

async fn get_iwctl_state() -> Result<NetworkState, String> {
    let station_output = Command::new("iwctl")
        .args(["station", "list"])
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if !station_output.status.success() {
        return Err("iwctl station list failed".to_string());
    }

    let mut wifi_available = false;
    let mut active_ssid = None;
    let mut networks = Vec::new();

    for line in String::from_utf8_lossy(&station_output.stdout).lines() {
        if line.contains("station") || line.contains("---") || line.trim().is_empty() {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() >= 2 {
            wifi_available = true;
            if parts.len() >= 3 && parts[1] == "connected" {
                let ssid = parts[2].to_string();
                active_ssid = Some(ssid.clone());
                networks.push(WifiNetwork {
                    ssid,
                    signal: 80,
                    security: "WPA2".to_string(),
                    in_use: true,
                    known: true,
                });
            }
        }
    }

    Ok(NetworkState {
        backend: "iwctl".to_string(),
        wifi_available,
        wifi_enabled: wifi_available,
        ethernet_connected: false,
        active_ssid: active_ssid.clone(),
        active_signal: active_ssid.map(|_| 80),
        networks,
    })
}

pub async fn set_wifi_enabled(on: bool) -> Result<NetworkState, String> {
    let arg = if on { "on" } else { "off" };
    let status = Command::new("nmcli")
        .args(["radio", "wifi", arg])
        .status()
        .await
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!("No se pudo cambiar Wi-Fi a {}", arg));
    }
    Ok(get_wifi_state(false).await)
}

pub async fn wifi_connect(ssid: String, password: Option<String>) -> Result<NetworkState, String> {
    let ssid = ssid.trim().to_string();
    if ssid.is_empty() {
        return Err("SSID vacío".to_string());
    }

    let mut args = vec!["device", "wifi", "connect", &ssid];
    let pw_str;
    if let Some(ref p) = password {
        if !p.is_empty() {
            pw_str = p.clone();
            args.push("password");
            args.push(&pw_str);
        }
    }

    let output = Command::new("nmcli")
        .args(&args)
        .output()
        .await
        .map_err(|e| e.to_string())?;

    if !output.status.success() {
        let up_output = Command::new("nmcli")
            .args(["connection", "up", &ssid])
            .output()
            .await
            .map_err(|e| e.to_string())?;
        if !up_output.status.success() {
            let err_msg = String::from_utf8_lossy(&output.stderr);
            return Err(format!("Error al conectar a {}: {}", ssid, err_msg.trim()));
        }
    }

    Ok(get_wifi_state(false).await)
}

pub async fn wifi_disconnect() -> Result<NetworkState, String> {
    let status_output = Command::new("nmcli")
        .args(["-t", "-f", "DEVICE,TYPE,STATE", "device", "status"])
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if !status_output.status.success() {
        return Err("No se pudo consultar dispositivos de red".to_string());
    }

    let wifi_dev = String::from_utf8_lossy(&status_output.stdout)
        .lines()
        .find_map(|line| {
            let parts = split_nmcli_terse(line);
            (parts.len() >= 3 && parts[1].trim() == "wifi").then(|| parts[0].trim().to_string())
        })
        .ok_or_else(|| "Sin adaptador Wi-Fi".to_string())?;

    let output = Command::new("nmcli")
        .args(["device", "disconnect", &wifi_dev])
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        let err_msg = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Error al desconectar Wi-Fi: {}", err_msg.trim()));
    }

    Ok(get_wifi_state(false).await)
}

pub async fn wifi_forget(ssid: String) -> Result<NetworkState, String> {
    let ssid = ssid.trim().to_string();
    if ssid.is_empty() {
        return Err("SSID vacío".to_string());
    }

    let output = Command::new("nmcli")
        .args(["connection", "delete", "id", &ssid])
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        let err_msg = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Error al olvidar {}: {}", ssid, err_msg.trim()));
    }

    Ok(get_wifi_state(false).await)
}

pub fn read_system_indicators() -> SystemIndicators {
    read_system_indicators_from_roots(
        Path::new("/sys/class/power_supply"),
        Path::new("/sys/class/backlight"),
    )
}

pub fn read_system_indicators_from_roots(
    power_root: &Path,
    backlight_root: &Path,
) -> SystemIndicators {
    let mut battery_available = false;
    let mut battery_pct = None;
    let mut battery_charging = false;

    if let Ok(entries) = std::fs::read_dir(power_root) {
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if !name.starts_with("BAT") {
                continue;
            }
            let supply_type = std::fs::read_to_string(path.join("type")).unwrap_or_default();
            if supply_type.trim() != "Battery" {
                continue;
            }
            let scope = std::fs::read_to_string(path.join("scope")).unwrap_or_default();
            if scope.trim() == "Device" {
                continue;
            }

            battery_available = true;
            battery_pct = std::fs::read_to_string(path.join("capacity"))
                .ok()
                .and_then(|s| s.trim().parse::<u8>().ok())
                .map(|v| v.min(100));
            battery_charging = std::fs::read_to_string(path.join("status"))
                .map(|s| s.trim().eq_ignore_ascii_case("Charging"))
                .unwrap_or(false);
            break;
        }
    }

    let mut brightness_available = false;
    let mut brightness_pct = None;

    if let Ok(entries) = std::fs::read_dir(backlight_root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if let (Ok(b_str), Ok(max_str)) = (
                std::fs::read_to_string(path.join("brightness")),
                std::fs::read_to_string(path.join("max_brightness")),
            ) {
                if let (Ok(b), Ok(max_b)) = (
                    b_str.trim().parse::<u64>(),
                    max_str.trim().parse::<u64>(),
                ) {
                    if max_b > 0 {
                        brightness_available = true;
                        let pct = ((b as f64 / max_b as f64) * 100.0)
                            .round()
                            .clamp(0.0, 100.0) as u8;
                        brightness_pct = Some(pct);
                        break;
                    }
                }
            }
        }
    }

    SystemIndicators {
        battery_available,
        battery_pct,
        battery_charging,
        brightness_available,
        brightness_pct,
    }
}

pub fn set_brightness(pct: u8) -> Result<u8, String> {
    let clamped = pct.clamp(5, 100);
    if let Ok(s) = std::process::Command::new("brightnessctl")
        .args(["set", &format!("{}%", clamped)])
        .status()
    {
        if s.success() {
            return Ok(clamped);
        }
    }

    if let Ok(entries) = std::fs::read_dir(Path::new("/sys/class/backlight")) {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Ok(max_str) = std::fs::read_to_string(path.join("max_brightness")) {
                if let Ok(max_b) = max_str.trim().parse::<u64>() {
                    if max_b > 0 {
                        let target = ((clamped as f64 / 100.0) * max_b as f64).round() as u64;
                        return std::fs::write(path.join("brightness"), target.to_string())
                            .map(|_| clamped)
                            .map_err(|e| format!("Sin permisos para brillo: {}", e));
                    }
                }
            }
        }
    }

    Err("Sin dispositivo de brillo disponible".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("sane-console-{}-{}", tag, nanos));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_unescape_and_split_nmcli() {
        let line = r"yes:Home\:WiFi:80:WPA2";
        let parts = split_nmcli_terse(line);
        assert_eq!(parts, vec!["yes", r"Home\:WiFi", "80", "WPA2"]);
        assert_eq!(unescape_nmcli(&parts[1]), "Home:WiFi");
        assert_eq!(unescape_nmcli(r"foo\\bar"), r"foo\bar");
    }

    #[test]
    fn test_parse_and_deduplicate_wifi_list() {
        let output = "yes:MyHome:75:WPA2\nno:GuestNet:50:Open\nno:GuestNet:85:WPA2\nno::100:WPA2\n";
        let mut known = HashSet::new();
        known.insert("MyHome".to_string());

        let mut active_ssid = None;
        let mut active_signal = None;
        let mut raw = Vec::new();
        parse_nmcli_wifi_list(
            output,
            &known,
            &mut active_ssid,
            &mut active_signal,
            &mut raw,
        );

        assert_eq!(active_ssid, Some("MyHome".to_string()));
        assert_eq!(active_signal, Some(75));

        let sorted = deduplicate_and_sort_networks(raw);
        assert_eq!(sorted.len(), 2);
        assert_eq!(sorted[0].ssid, "MyHome");
        assert!(sorted[0].in_use);
        assert!(sorted[0].known);
        assert_eq!(sorted[1].ssid, "GuestNet");
        assert_eq!(sorted[1].signal, 85);
    }

    #[test]
    fn test_read_system_indicators_from_roots() {
        let tmp = make_temp_dir("indicators");
        let power_root = tmp.join("power_supply");
        let backlight_root = tmp.join("backlight");
        fs::create_dir_all(&power_root).unwrap();
        fs::create_dir_all(&backlight_root).unwrap();

        let desktop = read_system_indicators_from_roots(&power_root, &backlight_root);
        assert!(!desktop.battery_available);
        assert!(!desktop.brightness_available);

        let dev_bat = power_root.join("BAT_controller");
        fs::create_dir_all(&dev_bat).unwrap();
        fs::write(dev_bat.join("type"), "Battery").unwrap();
        fs::write(dev_bat.join("scope"), "Device").unwrap();
        fs::write(dev_bat.join("capacity"), "50").unwrap();
        assert!(!read_system_indicators_from_roots(&power_root, &backlight_root).battery_available);

        let bat0 = power_root.join("BAT0");
        fs::create_dir_all(&bat0).unwrap();
        fs::write(bat0.join("type"), "Battery").unwrap();
        fs::write(bat0.join("scope"), "System").unwrap();
        fs::write(bat0.join("capacity"), "80").unwrap();
        fs::write(bat0.join("status"), "Charging").unwrap();

        let bl = backlight_root.join("intel_backlight");
        fs::create_dir_all(&bl).unwrap();
        fs::write(bl.join("brightness"), "50").unwrap();
        fs::write(bl.join("max_brightness"), "100").unwrap();

        let laptop = read_system_indicators_from_roots(&power_root, &backlight_root);
        assert!(laptop.battery_available);
        assert_eq!(laptop.battery_pct, Some(80));
        assert!(laptop.battery_charging);
        assert!(laptop.brightness_available);
        assert_eq!(laptop.brightness_pct, Some(50));

        let _ = fs::remove_dir_all(&tmp);
    }
}
