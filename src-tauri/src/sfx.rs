use std::f32::consts::PI;
use std::fs;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const SAMPLE_RATE: u32 = 44_100;
const MOVE_DEBOUNCE: Duration = Duration::from_millis(45);

static SFX_MUTED: AtomicBool = AtomicBool::new(false);
static SFX_DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
static LAST_MOVE: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();

pub fn set_muted(muted: bool) {
    SFX_MUTED.store(muted, Ordering::SeqCst);
}

pub fn is_muted() -> bool {
    SFX_MUTED.load(Ordering::SeqCst)
}

fn sfx_dir_path() -> PathBuf {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("sane-console-sfx")
}

fn wave_sample(phase: f32, triangle: bool) -> f32 {
    if triangle {
        let p = (phase / (2.0 * PI)).rem_euclid(1.0);
        if p < 0.5 {
            4.0 * p - 1.0
        } else {
            3.0 - 4.0 * p
        }
    } else {
        phase.sin()
    }
}

fn encode_wav_pcm16(samples: &[f32]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let file_len = 36 + data_len;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&file_len.to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes()); // PCM chunk size
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM format
    out.extend_from_slice(&1u16.to_le_bytes()); // Mono
    out.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
    out.extend_from_slice(&(SAMPLE_RATE * 2).to_le_bytes()); // Byte rate
    out.extend_from_slice(&2u16.to_le_bytes()); // Block align
    out.extend_from_slice(&16u16.to_le_bytes()); // Bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());

    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn synth_sweep(f_start: f32, f_end: f32, duration_ms: u32, amp: f32, triangle: bool) -> Vec<u8> {
    let total = ((SAMPLE_RATE as u64 * duration_ms as u64) / 1000) as usize;
    let fade = ((SAMPLE_RATE * 2) / 1000) as usize; // 2 ms fade-in/out
    let mut samples = Vec::with_capacity(total);
    let mut phase = 0.0f32;
    for i in 0..total {
        let t = i as f32 / total.max(1) as f32;
        let freq = f_start * (f_end / f_start).powf(t);
        phase += 2.0 * PI * freq / SAMPLE_RATE as f32;
        let env_exp = (1.0 - t).powf(1.8);
        let fade_in = if i < fade { i as f32 / fade as f32 } else { 1.0 };
        let fade_out = if total - i <= fade {
            (total - i) as f32 / fade as f32
        } else {
            1.0
        };
        samples.push(wave_sample(phase, triangle) * amp * env_exp * fade_in * fade_out);
    }
    encode_wav_pcm16(&samples)
}

fn synth_step(f1: f32, d1_ms: u32, f2: f32, d2_ms: u32, amp: f32, triangle: bool) -> Vec<u8> {
    let n1 = ((SAMPLE_RATE as u64 * d1_ms as u64) / 1000) as usize;
    let n2 = ((SAMPLE_RATE as u64 * d2_ms as u64) / 1000) as usize;
    let total = n1 + n2;
    let fade = ((SAMPLE_RATE * 2) / 1000) as usize;
    let mut samples = Vec::with_capacity(total);
    let mut phase = 0.0f32;
    for i in 0..total {
        let t = i as f32 / total.max(1) as f32;
        let freq = if i < n1 { f1 } else { f2 };
        phase += 2.0 * PI * freq / SAMPLE_RATE as f32;
        let env_exp = (1.0 - t).powf(1.5);
        let fade_in = if i < fade { i as f32 / fade as f32 } else { 1.0 };
        let fade_out = if total - i <= fade {
            (total - i) as f32 / fade as f32
        } else {
            1.0
        };
        samples.push(wave_sample(phase, triangle) * amp * env_exp * fade_in * fade_out);
    }
    encode_wav_pcm16(&samples)
}

fn synth_chord(freqs: &[f32], duration_ms: u32, amp: f32, triangle: bool) -> Vec<u8> {
    let total = ((SAMPLE_RATE as u64 * duration_ms as u64) / 1000) as usize;
    let fade = ((SAMPLE_RATE * 2) / 1000) as usize;
    let mut samples = Vec::with_capacity(total);
    let norm = amp / freqs.len().max(1) as f32;
    for i in 0..total {
        let t = i as f32 / total.max(1) as f32;
        let secs = i as f32 / SAMPLE_RATE as f32;
        let mut sum = 0.0f32;
        for &f in freqs {
            sum += wave_sample(2.0 * PI * f * secs, triangle);
        }
        let env_exp = (1.0 - t).powf(1.7);
        let fade_in = if i < fade { i as f32 / fade as f32 } else { 1.0 };
        let fade_out = if total - i <= fade {
            (total - i) as f32 / fade as f32
        } else {
            1.0
        };
        samples.push(sum * norm * env_exp * fade_in * fade_out);
    }
    encode_wav_pcm16(&samples)
}

pub fn build_wav_bytes(kind: &str) -> Option<Vec<u8>> {
    match kind {
        "move" => Some(synth_sweep(680.0, 440.0, 28, 0.20, false)),
        "confirm" => Some(synth_step(523.25, 40, 783.99, 55, 0.24, true)),
        "back" => Some(synth_sweep(400.0, 220.0, 75, 0.22, false)),
        "open" => Some(synth_chord(&[392.0, 587.0], 110, 0.22, true)),
        "close" => Some(synth_chord(&[523.0, 349.0], 95, 0.20, false)),
        _ => None,
    }
}

fn ensure_wavs() -> Option<PathBuf> {
    SFX_DIR
        .get_or_init(|| {
            let dir = sfx_dir_path();
            if fs::create_dir_all(&dir).is_err() {
                return None;
            }
            for kind in ["move", "confirm", "back", "open", "close"] {
                if let Some(wav) = build_wav_bytes(kind) {
                    let _ = fs::write(dir.join(format!("{kind}.wav")), wav);
                }
            }
            Some(dir)
        })
        .clone()
}

pub fn play(kind: &str) {
    if is_muted() {
        return;
    }
    if !matches!(kind, "move" | "confirm" | "back" | "open" | "close") {
        return;
    }
    if kind == "move" {
        let slot = LAST_MOVE.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = slot.lock() {
            let now = Instant::now();
            if let Some(prev) = *guard {
                if now.saturating_duration_since(prev) < MOVE_DEBOUNCE {
                    return;
                }
            }
            *guard = Some(now);
        }
    }
    let Some(dir) = ensure_wavs() else {
        return;
    };
    let wav = dir.join(format!("{kind}.wav"));
    if !wav.is_file() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("sane-sfx".to_string())
        .spawn(move || {
            let ok = std::process::Command::new("pw-play")
                .arg(&wav)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !ok {
                let _ = std::process::Command::new("paplay")
                    .arg(&wav)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesizes_valid_riff_wav_for_all_sfx() {
        for kind in ["move", "confirm", "back", "open", "close"] {
            let bytes = build_wav_bytes(kind).expect("kind válido debe sintetizar WAV");
            assert!(bytes.len() > 44, "WAV vacío para {kind}");
            assert_eq!(&bytes[0..4], b"RIFF");
            assert_eq!(&bytes[8..12], b"WAVE");
            assert_eq!(&bytes[36..40], b"data");
        }
        assert!(build_wav_bytes("unknown").is_none());
    }
}
