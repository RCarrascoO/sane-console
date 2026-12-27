use serde::{Deserialize, Serialize};
use std::time::Duration;
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AudioSink {
    pub name: String,
    pub description: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SystemAudioState {
    pub available: bool,
    pub volume_pct: u32,
    pub muted: bool,
    pub default_sink: String,
    pub default_sink_label: String,
    pub sinks: Vec<AudioSink>,
}

impl Default for SystemAudioState {
    fn default() -> Self {
        Self {
            available: false,
            volume_pct: 0,
            muted: false,
            default_sink: String::new(),
            default_sink_label: String::new(),
            sinks: Vec::new(),
        }
    }
}

async fn run_cmd(cmd: &str, args: &[&str]) -> Option<String> {
    let fut = Command::new(cmd).args(args).output();
    let out = tokio::time::timeout(Duration::from_millis(1500), fut)
        .await
        .ok()?
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn parse_wpctl_volume(output: &str) -> Option<(u32, bool)> {
    let line = output
        .lines()
        .find(|l| l.trim_start().starts_with("Volume:"))?;
    let rest = line.trim_start().trim_start_matches("Volume:").trim();
    let token = rest.split_whitespace().next()?;
    let value: f64 = token.parse().ok()?;
    let muted = rest.to_ascii_uppercase().contains("[MUTED]");
    let pct = (value * 100.0).round().clamp(0.0, 100.0) as u32;
    Some((pct, muted))
}

pub fn parse_pactl_volume(output: &str) -> Option<u32> {
    for token in output.split_whitespace() {
        if let Some(num) = token.strip_suffix('%') {
            if let Ok(value) = num.parse::<f64>() {
                return Some(value.round().clamp(0.0, 100.0) as u32);
            }
        }
    }
    None
}

fn push_sink(
    sinks: &mut Vec<AudioSink>,
    name: &mut Option<String>,
    desc: &mut Option<String>,
    default_sink: &str,
) {
    if let Some(n) = name.take() {
        let d = desc.take().unwrap_or_default();
        let description = if d.is_empty() { n.clone() } else { d };
        sinks.push(AudioSink {
            is_default: n == default_sink,
            name: n,
            description,
        });
    } else {
        desc.take();
    }
}

pub fn parse_pactl_sinks(output: &str, default_sink: &str) -> Vec<AudioSink> {
    let mut sinks = Vec::new();
    let mut name: Option<String> = None;
    let mut desc: Option<String> = None;

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("Sink #") {
            push_sink(&mut sinks, &mut name, &mut desc, default_sink);
        } else if let Some(value) = trimmed.strip_prefix("Name:") {
            if name.is_none() {
                name = Some(value.trim().to_string());
            }
        } else if let Some(value) = trimmed.strip_prefix("Description:") {
            if name.is_some() {
                desc = Some(value.trim().to_string());
            }
        }
    }
    push_sink(&mut sinks, &mut name, &mut desc, default_sink);
    sinks
}

pub fn next_sink_name(sinks: &[AudioSink], default_sink: &str) -> Option<String> {
    if sinks.len() < 2 {
        return None;
    }
    match sinks.iter().position(|s| s.name == default_sink) {
        Some(idx) => Some(sinks[(idx + 1) % sinks.len()].name.clone()),
        None => Some(sinks[0].name.clone()),
    }
}

pub async fn get_state() -> SystemAudioState {
    let mut available = false;
    let mut volume_pct = 0;
    let mut muted = false;

    if let Some(out) = run_cmd("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]).await {
        if let Some((pct, m)) = parse_wpctl_volume(&out) {
            available = true;
            volume_pct = pct;
            muted = m;
        }
    }
    if !available {
        if let Some(out) = run_cmd("pactl", &["get-sink-volume", "@DEFAULT_SINK@"]).await {
            if let Some(pct) = parse_pactl_volume(&out) {
                available = true;
                volume_pct = pct;
                if let Some(mout) =
                    run_cmd("pactl", &["get-sink-mute", "@DEFAULT_SINK@"]).await
                {
                    muted = mout.to_ascii_lowercase().contains("yes");
                }
            }
        }
    }

    let default_sink_out = run_cmd("pactl", &["get-default-sink"]).await;
    let sinks_out = run_cmd("pactl", &["list", "sinks"]).await;
    let default_sink = default_sink_out.unwrap_or_default();
    let mut sinks = Vec::new();
    if let Some(out) = sinks_out {
        sinks = parse_pactl_sinks(&out, &default_sink);
        available = true;
    }
    if !default_sink.is_empty() {
        available = true;
    }
    if !available {
        return SystemAudioState::default();
    }

    let default_sink_label = if default_sink.is_empty() {
        String::new()
    } else {
        sinks
            .iter()
            .find(|s| s.name == default_sink)
            .map(|s| s.description.clone())
            .unwrap_or_else(|| default_sink.clone())
    };

    SystemAudioState {
        available,
        volume_pct,
        muted,
        default_sink,
        default_sink_label,
        sinks,
    }
}

pub async fn change_volume(delta_pct: i32) -> Result<SystemAudioState, String> {
    let delta = delta_pct.clamp(-25, 25);
    if delta == 0 {
        return Ok(get_state().await);
    }
    let abs = delta.unsigned_abs();
    let sign = if delta > 0 { '+' } else { '-' };

    let wp_arg = format!("{abs}%{sign}");
    if run_cmd(
        "wpctl",
        &[
            "set-volume",
            "-l",
            "1.0",
            "@DEFAULT_AUDIO_SINK@",
            &wp_arg,
        ],
    )
    .await
    .is_some()
    {
        return Ok(get_state().await);
    }

    let pactl_arg = format!("{sign}{abs}%");
    if run_cmd(
        "pactl",
        &["set-sink-volume", "@DEFAULT_SINK@", &pactl_arg],
    )
    .await
    .is_some()
    {
        return Ok(get_state().await);
    }

    Err("no se pudo cambiar el volumen del sistema".to_string())
}

pub async fn toggle_mute() -> Result<SystemAudioState, String> {
    if run_cmd(
        "wpctl",
        &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"],
    )
    .await
    .is_some()
    {
        return Ok(get_state().await);
    }
    if run_cmd(
        "pactl",
        &["set-sink-mute", "@DEFAULT_SINK@", "toggle"],
    )
    .await
    .is_some()
    {
        return Ok(get_state().await);
    }
    Err("no se pudo alternar el silencio del sistema".to_string())
}

pub async fn cycle_sink() -> Result<SystemAudioState, String> {
    let st = get_state().await;
    if st.sinks.len() < 2 {
        return Ok(st);
    }
    let Some(next) = next_sink_name(&st.sinks, &st.default_sink) else {
        return Ok(st);
    };
    run_cmd("pactl", &["set-default-sink", &next])
        .await
        .ok_or_else(|| "no se pudo cambiar la salida de audio".to_string())?;
    Ok(get_state().await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wpctl_volume() {
        assert_eq!(parse_wpctl_volume("Volume: 0.40\n"), Some((40, false)));
        assert_eq!(
            parse_wpctl_volume("Volume: 0.40 [MUTED]"),
            Some((40, true))
        );
        assert_eq!(parse_wpctl_volume("Volume: 1.00"), Some((100, false)));
        assert_eq!(parse_wpctl_volume("basura"), None);
    }

    #[test]
    fn parses_pactl_volume() {
        let out = "Volume: front-left: 26214 /  40% / -23.88 dB,   front-right: 26214 /  40% / -23.88 dB\n        balance 0.00";
        assert_eq!(parse_pactl_volume(out), Some(40));
        assert_eq!(
            parse_pactl_volume("Volume: front-left: 65536 / 100% / 0.00 dB"),
            Some(100)
        );
        assert_eq!(parse_pactl_volume("sin volumen"), None);
    }

    #[test]
    fn parses_pactl_sinks() {
        let out = "Sink #0\n\tState: RUNNING\n\tName: alsa_output.hdmi\n\tDescription: HDMI Salida\n\tMute: no\nSink #1\n\tState: SUSPENDED\n\tName: alsa_output.analog\n\tDescription: \n\tMute: no\n";
        let sinks = parse_pactl_sinks(out, "alsa_output.analog");
        assert_eq!(
            sinks,
            vec![
                AudioSink {
                    name: "alsa_output.hdmi".to_string(),
                    description: "HDMI Salida".to_string(),
                    is_default: false,
                },
                AudioSink {
                    name: "alsa_output.analog".to_string(),
                    description: "alsa_output.analog".to_string(),
                    is_default: true,
                },
            ]
        );
    }

    #[test]
    fn next_sink_name_cycles() {
        let sinks = vec![
            AudioSink {
                name: "a".to_string(),
                description: "A".to_string(),
                is_default: true,
            },
            AudioSink {
                name: "b".to_string(),
                description: "B".to_string(),
                is_default: false,
            },
            AudioSink {
                name: "c".to_string(),
                description: "C".to_string(),
                is_default: false,
            },
        ];
        assert_eq!(next_sink_name(&sinks, "a").as_deref(), Some("b"));
        assert_eq!(next_sink_name(&sinks, "c").as_deref(), Some("a"));
        assert_eq!(next_sink_name(&sinks, "desconocido").as_deref(), Some("a"));
        assert_eq!(next_sink_name(&sinks[..1], "a"), None);
        assert_eq!(next_sink_name(&[], "a"), None);
    }
}
