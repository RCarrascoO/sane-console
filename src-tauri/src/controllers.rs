use crate::types::GamepadInfo;
use std::fs;
use std::path::Path;

pub fn classify_bustype(bustype_hex: &str) -> &'static str {
    match bustype_hex.trim().to_ascii_lowercase().as_str() {
        "0003" => "usb",
        "0005" => "bluetooth",
        "0006" => "virtual",
        _ => "unknown",
    }
}

struct PowerSupplyInfo {
    dir_name: String,
    capacity: Option<u8>,
    charging: bool,
}

pub fn enrich_controllers(list: &mut [GamepadInfo]) {
    enrich_from_roots(
        list,
        Path::new("/sys/class/input"),
        Path::new("/sys/class/power_supply"),
    );
}

pub fn enrich_from_roots(list: &mut [GamepadInfo], input_root: &Path, power_root: &Path) {
    let mut power_supplies = Vec::new();
    if let Ok(entries) = fs::read_dir(power_root) {
        for entry in entries.flatten() {
            let path = entry.path();
            let dir_name = entry.file_name().to_string_lossy().to_string();
            let capacity = fs::read_to_string(path.join("capacity"))
                .ok()
                .and_then(|s| s.trim().parse::<u8>().ok())
                .map(|v| v.min(100));
            let status = fs::read_to_string(path.join("status"))
                .ok()
                .map(|s| s.trim().to_ascii_lowercase());
            let charging = matches!(status.as_deref(), Some("charging"));
            if capacity.is_some() || charging {
                power_supplies.push(PowerSupplyInfo {
                    dir_name,
                    capacity,
                    charging,
                });
            }
        }
    }

    if let Ok(entries) = fs::read_dir(input_root) {
        for entry in entries.flatten() {
            let file_name = entry.file_name();
            if !file_name.to_string_lossy().starts_with("event") {
                continue;
            }
            let device_path = entry.path().join("device");
            let Ok(dev_name) = fs::read_to_string(device_path.join("name")) else {
                continue;
            };
            let dev_name = dev_name.trim();
            if dev_name.is_empty() {
                continue;
            }

            let connection = fs::read_to_string(device_path.join("id/bustype"))
                .map(|s| classify_bustype(&s))
                .unwrap_or("unknown");
            let uniq = fs::read_to_string(device_path.join("uniq"))
                .ok()
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty());

            for gp in list.iter_mut() {
                let name_matches = gp.name.eq_ignore_ascii_case(dev_name)
                    || gp
                        .name
                        .to_ascii_lowercase()
                        .contains(&dev_name.to_ascii_lowercase())
                    || dev_name
                        .to_ascii_lowercase()
                        .contains(&gp.name.to_ascii_lowercase());
                if !name_matches {
                    continue;
                }

                if gp.connection.is_empty() || gp.connection == "unknown" {
                    gp.connection = connection.to_string();
                }
                if gp.address.is_none() && uniq.is_some() {
                    gp.address = uniq.clone();
                }

                // 1) Buscar power_supply enlazado en el nodo HID padre (../power_supply/*) o device/power_supply/*
                let mut matched: Option<&PowerSupplyInfo> = None;
                for candidate_dir in [
                    device_path.join("power_supply"),
                    device_path.join("../power_supply"),
                    device_path.join("../../power_supply"),
                ] {
                    if let Ok(ps_entries) = fs::read_dir(&candidate_dir) {
                        for pse in ps_entries.flatten() {
                            let ps_name = pse.file_name().to_string_lossy().to_string();
                            if let Some(ps) = power_supplies.iter().find(|p| p.dir_name == ps_name)
                            {
                                matched = Some(ps);
                                break;
                            }
                        }
                    }
                    if matched.is_some() {
                        break;
                    }
                }

                // 2) Cruzar por MAC (`uniq`) contra `/sys/class/power_supply/*`
                if matched.is_none() {
                    if let Some(ref u) = uniq {
                        let u_dash = u.replace(':', "-");
                        let u_colon = u.replace('-', ":");
                        matched = power_supplies.iter().find(|ps| {
                            let lower = ps.dir_name.to_ascii_lowercase();
                            lower.contains(u) || lower.contains(&u_dash) || lower.contains(&u_colon)
                        });
                    }
                }

                if let Some(ps) = matched {
                    if gp.battery_pct.is_none() {
                        gp.battery_pct = ps.capacity;
                    }
                    if !gp.charging {
                        gp.charging = ps.charging;
                    }
                }
            }
        }
    }

    for gp in list.iter_mut() {
        if gp.connection.is_empty() {
            gp.connection = "unknown".to_string();
        }
        if gp.name.to_ascii_lowercase().contains("pepomote") && gp.connection == "unknown" {
            gp.connection = "virtual".to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn test_classify_bustype() {
        assert_eq!(classify_bustype("0003"), "usb");
        assert_eq!(classify_bustype("0005"), "bluetooth");
        assert_eq!(classify_bustype("0006"), "virtual");
        assert_eq!(classify_bustype("0001"), "unknown");
        assert_eq!(classify_bustype("invalid"), "unknown");
    }

    #[test]
    fn test_enrich_from_roots_ds4_bt_and_pepomote() {
        let tmp = make_temp_dir("controllers");
        let input_root = tmp.join("input");
        let power_root = tmp.join("power");
        fs::create_dir_all(&input_root).unwrap();
        fs::create_dir_all(&power_root).unwrap();

        let ps_dir = power_root.join("ps-controller-battery-8c:41:f2:0e:c4:d0");
        fs::create_dir_all(&ps_dir).unwrap();
        fs::write(ps_dir.join("capacity"), "65\n").unwrap();
        fs::write(ps_dir.join("status"), "Charging\n").unwrap();

        let ds4_dev = input_root.join("event9/device");
        fs::create_dir_all(ds4_dev.join("id")).unwrap();
        fs::write(
            ds4_dev.join("name"),
            "Sony Interactive Entertainment Wireless Controller\n",
        )
        .unwrap();
        fs::write(ds4_dev.join("id/bustype"), "0003\n").unwrap();
        fs::write(ds4_dev.join("uniq"), "8c:41:f2:0e:c4:d0\n").unwrap();

        let bt_dev = input_root.join("event12/device");
        fs::create_dir_all(bt_dev.join("id")).unwrap();
        fs::write(bt_dev.join("name"), "Xbox Wireless Controller\n").unwrap();
        fs::write(bt_dev.join("id/bustype"), "0005\n").unwrap();
        fs::write(bt_dev.join("uniq"), "aa:bb:cc:dd:ee:ff\n").unwrap();

        let mut gamepads = vec![
            GamepadInfo {
                id: 0,
                name: "Sony Interactive Entertainment Wireless Controller".to_string(),
                layout: "ps".to_string(),
                connection: String::new(),
                battery_pct: None,
                charging: false,
                address: None,
            },
            GamepadInfo {
                id: 1,
                name: "Xbox Wireless Controller".to_string(),
                layout: "xbox".to_string(),
                connection: String::new(),
                battery_pct: None,
                charging: false,
                address: None,
            },
            GamepadInfo {
                id: 2,
                name: "PepoMote Virtual Gamepad".to_string(),
                layout: "pepomote".to_string(),
                connection: String::new(),
                battery_pct: None,
                charging: false,
                address: None,
            },
        ];

        enrich_from_roots(&mut gamepads, &input_root, &power_root);

        assert_eq!(gamepads[0].connection, "usb");
        assert_eq!(gamepads[0].battery_pct, Some(65));
        assert!(gamepads[0].charging);
        assert_eq!(gamepads[0].address.as_deref(), Some("8c:41:f2:0e:c4:d0"));

        assert_eq!(gamepads[1].connection, "bluetooth");
        assert_eq!(gamepads[1].address.as_deref(), Some("aa:bb:cc:dd:ee:ff"));

        assert_eq!(gamepads[2].connection, "virtual");

        let _ = fs::remove_dir_all(&tmp);
    }
}
