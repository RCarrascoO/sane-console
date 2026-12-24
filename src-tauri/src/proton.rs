use crate::config::expand_tilde;
use serde::Serialize;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct ProtonTool {
    pub id: String,
    pub label: String,
}

fn config_vdf_path() -> PathBuf {
    expand_tilde("~/.local/share/Steam/config/config.vdf")
}

fn parse_compat_vdf_tool(content: &str, fallback_dir_name: &str) -> ProtonTool {
    let mut display = None;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("\"display_name\"") {
            let parts: Vec<&str> = trimmed.split('"').collect();
            if parts.len() >= 4 && !parts[3].trim().is_empty() {
                display = Some(parts[3].trim().to_string());
                break;
            }
        }
    }
    let id = fallback_dir_name.to_string();
    let raw_label = display.unwrap_or_else(|| id.clone());
    let label = raw_label
        .trim_end_matches("-x86_64")
        .to_string();
    ProtonTool { id, label }
}

fn map_builtin_proton(dir_name: &str) -> Option<ProtonTool> {
    let lower = dir_name.to_ascii_lowercase();
    if !lower.starts_with("proton") {
        return None;
    }
    if lower.contains("experimental") {
        return Some(ProtonTool {
            id: "proton_experimental".to_string(),
            label: "Proton Experimental".to_string(),
        });
    }
    if lower.contains("hotfix") {
        return Some(ProtonTool {
            id: "proton_hotfix".to_string(),
            label: "Proton Hotfix".to_string(),
        });
    }
    // Ej. "Proton 10.0", "Proton 11.0", "Proton 9.0 (Beta)" -> "proton_10", "proton_11", "proton_9"
    let major = dir_name
        .split_whitespace()
        .nth(1)
        .and_then(|v| v.split('.').next())
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))?;
    Some(ProtonTool {
        id: format!("proton_{major}"),
        label: format!("Proton {major}"),
    })
}

/// Lista los Protons instalados (Auto + custom compatibilitytools.d + Steam builtin).
pub fn list_proton_tools() -> Vec<ProtonTool> {
    let mut tools = vec![ProtonTool {
        id: String::new(),
        label: "Auto".to_string(),
    }];
    let mut seen = HashSet::new();
    seen.insert(String::new());

    // 1) Herramientas custom (GE-Proton, Proton-CachyOS, etc.)
    for base in [
        expand_tilde("~/.local/share/Steam/compatibilitytools.d"),
        PathBuf::from("/usr/share/steam/compatibilitytools.d"),
    ] {
        let Ok(entries) = fs::read_dir(base) else {
            continue;
        };
        let mut custom = Vec::new();
        for entry in entries.filter_map(Result::ok) {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let Some(name) = dir.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let vdf = dir.join("compatibilitytool.vdf");
            if let Ok(content) = fs::read_to_string(vdf) {
                custom.push(parse_compat_vdf_tool(&content, name));
            }
        }
        custom.sort_by(|a, b| b.label.cmp(&a.label));
        for t in custom {
            if seen.insert(t.id.clone()) {
                tools.push(t);
            }
        }
    }

    // 2) Protons oficiales instalados en Steam
    let mut builtins = Vec::new();
    for common in [
        expand_tilde("~/.local/share/Steam/steamapps/common"),
        PathBuf::from("/mnt/BigCabezon/SteamLibrary/steamapps/common"),
    ] {
        let Ok(entries) = fs::read_dir(common) else {
            continue;
        };
        for entry in entries.filter_map(Result::ok) {
            if let Some(name) = entry.file_name().to_str() {
                if let Some(tool) = map_builtin_proton(name) {
                    builtins.push(tool);
                }
            }
        }
    }
    builtins.sort_by(|a, b| b.label.cmp(&a.label));
    for t in builtins {
        if seen.insert(t.id.clone()) {
            tools.push(t);
        }
    }

    tools
}

fn find_block_range(content: &str, key: &str, start_offset: usize) -> Option<(usize, usize, usize)> {
    let needle = format!("\"{key}\"");
    let rel = content[start_offset..].find(&needle)?;
    let key_start = start_offset + rel;
    let after_key = key_start + needle.len();
    let brace_rel = content[after_key..].find('{')?;
    let brace_open = after_key + brace_rel;

    // Verificar que entre la clave y '{' solo haya espacios/saltos de línea.
    if !content[after_key..brace_open].trim().is_empty() {
        return None;
    }

    let bytes = content.as_bytes();
    let mut depth = 0usize;
    let mut in_quotes = false;
    let mut i = brace_open;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => in_quotes = !in_quotes,
            b'{' if !in_quotes => depth += 1,
            b'}' if !in_quotes => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some((key_start, brace_open, i));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

/// Obtiene el `name` de Proton configurado para `app_id` en `CompatToolMapping` ("" si Auto).
pub fn get_app_proton_from_vdf(vdf: &str, app_id: &str) -> String {
    let Some((_, map_open, map_close)) = find_block_range(vdf, "CompatToolMapping", 0) else {
        return String::new();
    };
    let map_slice = &vdf[map_open + 1..map_close];
    let Some((_, app_open, app_close)) = find_block_range(map_slice, app_id, 0) else {
        return String::new();
    };
    let app_slice = &map_slice[app_open + 1..app_close];
    for line in app_slice.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("\"name\"") {
            let parts: Vec<&str> = trimmed.split('"').collect();
            if parts.len() >= 4 {
                return parts[3].trim().to_string();
            }
        }
    }
    String::new()
}

pub fn get_app_proton(app_id: &str) -> String {
    let Ok(vdf) = fs::read_to_string(config_vdf_path()) else {
        return String::new();
    };
    get_app_proton_from_vdf(&vdf, app_id)
}

/// Parchea `CompatToolMapping` en `config.vdf` para fijar o quitar (`tool_id == ""`) el Proton de un `app_id`.
pub fn patch_compat_tool_mapping(vdf: &str, app_id: &str, tool_id: &str) -> Result<String, String> {
    if app_id.is_empty() || !app_id.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("app_id inválido: {app_id}"));
    }
    if tool_id.contains('"') || tool_id.contains('\n') || tool_id.contains('{') || tool_id.contains('}') {
        return Err(format!("tool_id inválido: {tool_id}"));
    }

    let Some((_, map_open, map_close)) = find_block_range(vdf, "CompatToolMapping", 0) else {
        return Err("No se encontró CompatToolMapping en config.vdf".to_string());
    };
    let map_inner = &vdf[map_open + 1..map_close];

    if let Some((rel_key_start, rel_app_open, rel_app_close)) = find_block_range(map_inner, app_id, 0) {
        let abs_key_start = map_open + 1 + rel_key_start;
        let abs_app_open = map_open + 1 + rel_app_open;
        let abs_app_close = map_open + 1 + rel_app_close;

        if tool_id.is_empty() {
            // Eliminar bloque entero del app_id (incluida indentación previa y salto posterior).
            let line_start = vdf[..abs_key_start]
                .rfind('\n')
                .map(|p| p + 1)
                .unwrap_or(abs_key_start);
            let mut after = abs_app_close + 1;
            if vdf.as_bytes().get(after) == Some(&b'\r') {
                after += 1;
            }
            if vdf.as_bytes().get(after) == Some(&b'\n') {
                after += 1;
            }
            let mut out = String::with_capacity(vdf.len());
            out.push_str(&vdf[..line_start]);
            out.push_str(&vdf[after..]);
            return Ok(out);
        }

        // Reemplazar solo la línea "name" dentro del bloque existente.
        let app_body = &vdf[abs_app_open + 1..abs_app_close];
        let mut replaced = false;
        let new_body: String = app_body
            .split_inclusive('\n')
            .map(|line| {
                if !replaced && line.trim_start().starts_with("\"name\"") {
                    replaced = true;
                    let indent: String = line.chars().take_while(|c| *c == ' ' || *c == '\t').collect();
                    format!("{indent}\"name\"\t\t\"{tool_id}\"\n")
                } else {
                    line.to_string()
                }
            })
            .collect();
        let mut out = String::with_capacity(vdf.len() + 32);
        out.push_str(&vdf[..abs_app_open + 1]);
        out.push_str(&new_body);
        out.push_str(&vdf[abs_app_close..]);
        return Ok(out);
    }

    if tool_id.is_empty() {
        return Ok(vdf.to_string());
    }

    // Insertar nuevo bloque antes del cierre de CompatToolMapping.
    let entry = format!(
        "\t\t\t\t\t\"{app_id}\"\n\t\t\t\t\t{{\n\t\t\t\t\t\t\"name\"\t\t\"{tool_id}\"\n\t\t\t\t\t\t\"config\"\t\t\"\"\n\t\t\t\t\t\t\"priority\"\t\t\"250\"\n\t\t\t\t\t}}\n"
    );
    let close_line_start = vdf[..map_close]
        .rfind('\n')
        .map(|p| p + 1)
        .unwrap_or(map_close);
    let mut out = String::with_capacity(vdf.len() + entry.len());
    out.push_str(&vdf[..close_line_start]);
    out.push_str(&entry);
    out.push_str(&vdf[close_line_start..]);
    Ok(out)
}

async fn is_steam_running() -> bool {
    Command::new("pgrep")
        .args(["-x", "steam"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Cambia la versión de Proton de un juego de Steam en `config.vdf` (reiniciando Steam en silencio si corría).
pub async fn set_app_proton(app_id: &str, tool_id: &str) -> Result<String, String> {
    let path = config_vdf_path();
    if !path.is_file() {
        return Err(format!("No se encontró {}", path.display()));
    }

    let steam_was_running = is_steam_running().await;
    if steam_was_running {
        let _ = Command::new("steam")
            .arg("-shutdown")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
        for _ in 0..24 {
            tokio::time::sleep(Duration::from_millis(250)).await;
            if !is_steam_running().await {
                break;
            }
        }
    }

    let backup = Path::new(&format!("{}.bak-sane", path.display())).to_path_buf();
    if !backup.exists() {
        let _ = tokio::fs::copy(&path, &backup).await;
    }

    let raw = tokio::fs::read_to_string(&path)
        .await
        .map_err(|e| format!("No se pudo leer config.vdf: {e}"))?;
    let updated = patch_compat_tool_mapping(&raw, app_id, tool_id)?;
    let tmp = PathBuf::from(format!("{}.tmp", path.display()));
    tokio::fs::write(&tmp, updated)
        .await
        .map_err(|e| format!("No se pudo escribir config.vdf.tmp: {e}"))?;
    tokio::fs::rename(&tmp, &path)
        .await
        .map_err(|e| format!("No se pudo reemplazar config.vdf: {e}"))?;

    if steam_was_running {
        let _ = std::process::Command::new("setsid")
            .args(["-f", "steam", "-silent"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }

    Ok(tool_id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_VDF: &str = r#""InstallConfigStore"
{
	"Software"
	{
		"Valve"
		{
			"Steam"
			{
				"CompatToolMapping"
				{
					"0"
					{
						"name"		"proton_10"
						"config"		""
						"priority"		"75"
					}
					"584400"
					{
						"name"		"proton_9"
						"config"		""
						"priority"		"250"
					}
				}
				"depots"
				{
					"228988"
					{
						"DecryptionKey"		"abc"
					}
				}
			}
		}
	}
}
"#;

    #[test]
    fn reads_updates_inserts_and_removes_proton_mapping() {
        assert_eq!(get_app_proton_from_vdf(SAMPLE_VDF, "584400"), "proton_9");
        assert_eq!(get_app_proton_from_vdf(SAMPLE_VDF, "1091500"), "");

        // Actualizar existente
        let updated = patch_compat_tool_mapping(SAMPLE_VDF, "584400", "GE-Proton11-19-x86_64").unwrap();
        assert_eq!(get_app_proton_from_vdf(&updated, "584400"), "GE-Proton11-19-x86_64");
        assert!(updated.contains("\"DecryptionKey\"\t\t\"abc\""));

        // Insertar nuevo app_id
        let inserted = patch_compat_tool_mapping(&updated, "1091500", "proton_11").unwrap();
        assert_eq!(get_app_proton_from_vdf(&inserted, "1091500"), "proton_11");
        assert_eq!(get_app_proton_from_vdf(&inserted, "584400"), "GE-Proton11-19-x86_64");

        // Quitar (Auto)
        let removed = patch_compat_tool_mapping(&inserted, "584400", "").unwrap();
        assert_eq!(get_app_proton_from_vdf(&removed, "584400"), "");
        assert_eq!(get_app_proton_from_vdf(&removed, "1091500"), "proton_11");
        assert_eq!(get_app_proton_from_vdf(&removed, "0"), "proton_10");
    }

    #[test]
    fn rejects_invalid_ids() {
        assert!(patch_compat_tool_mapping(SAMPLE_VDF, "abc", "proton_10").is_err());
        assert!(patch_compat_tool_mapping(SAMPLE_VDF, "584400", "bad\"id").is_err());
    }
}
