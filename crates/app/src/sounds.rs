//! Original synthesized notification tones for RustChart. No external audio files or codecs required.

use std::f32::consts::TAU;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy, Debug)]
pub enum SoundKind {
    PriceAlert,
    DrawingAlert,
    OrderFilled,
    TakeProfit,
    StopLoss,
    PositionClosed,
}

static NEXT_FILE: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy)]
struct SoundPreferences {
    enabled: bool,
    volume: f32,
}

impl Default for SoundPreferences {
    fn default() -> Self {
        Self { enabled: true, volume: 0.65 }
    }
}

static PREFERENCES: std::sync::OnceLock<std::sync::Mutex<SoundPreferences>> =
    std::sync::OnceLock::new();

fn preferences() -> &'static std::sync::Mutex<SoundPreferences> {
    PREFERENCES.get_or_init(|| {
        let mut prefs = SoundPreferences::default();
        let path = rchart_data::config_dir().join("sound-settings.txt");
        if let Ok(raw) = std::fs::read_to_string(path) {
            let mut lines = raw.lines();
            prefs.enabled = lines.next().and_then(|v| v.parse().ok()).unwrap_or(true);
            prefs.volume = lines.next().and_then(|v| v.parse::<f32>().ok())
                .filter(|v| v.is_finite()).unwrap_or(0.65).clamp(0.0, 1.0);
        }
        std::sync::Mutex::new(prefs)
    })
}

/// Read the current notification sound preferences.
pub fn get_preferences() -> (bool, f32) {
    let prefs = preferences().lock().unwrap_or_else(|e| e.into_inner());
    (prefs.enabled, prefs.volume)
}

/// Update and persist notification sound preferences.
pub fn set_preferences(enabled: bool, volume: f32) {
    let volume = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 0.65 };
    {
        let mut prefs = preferences().lock().unwrap_or_else(|e| e.into_inner());
        *prefs = SoundPreferences { enabled, volume };
    }
    let path = rchart_data::config_dir().join("sound-settings.txt");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, format!("{enabled}\n{volume:.3}\n"));
}

fn notes(kind: SoundKind) -> &'static [(f32, u32)] {
    match kind {
        SoundKind::PriceAlert => &[(880.0, 105), (1174.7, 145)],
        SoundKind::DrawingAlert => &[(988.0, 135)],
        SoundKind::OrderFilled => &[(660.0, 85), (880.0, 105)],
        SoundKind::TakeProfit => &[(784.0, 90), (988.0, 100), (1318.5, 190)],
        SoundKind::StopLoss => &[(440.0, 130), (330.0, 160), (220.0, 230)],
        SoundKind::PositionClosed => &[(740.0, 95), (587.3, 135)],
    }
}

fn wav_bytes(kind: SoundKind, volume: f32) -> Vec<u8> {
    const RATE: u32 = 44_100;
    let mut pcm = Vec::<i16>::new();
    for (frequency, millis) in notes(kind) {
        let count = RATE as usize * *millis as usize / 1000;
        for i in 0..count {
            let t = i as f32 / RATE as f32;
            let edge = (i as f32 / (RATE as f32 * 0.008)).min(1.0)
                * ((count - i) as f32 / (RATE as f32 * 0.025)).min(1.0);
            let fundamental = (TAU * *frequency * t).sin();
            let overtone = (TAU * *frequency * 2.01 * t).sin() * 0.18;
            let sample = ((fundamental + overtone) * edge * 0.28 * volume * i16::MAX as f32)
                .clamp(i16::MIN as f32, i16::MAX as f32) as i16;
            pcm.push(sample);
        }
        // A short silent gap separates notes clearly.
        pcm.extend(std::iter::repeat(0).take(RATE as usize / 35));
    }
    let data_len = (pcm.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for sample in pcm {
        out.extend_from_slice(&sample.to_le_bytes());
    }
    out
}

/// Play a short, distinct event tone without blocking the UI or market-data thread.
/// Linux uses paplay/aplay/ffplay; macOS uses afplay; Windows uses PowerShell SoundPlayer.
pub fn play(kind: SoundKind) {
    play_internal(kind, false);
}

/// Preview ignores the master mute switch but still respects the chosen volume.
pub fn preview(kind: SoundKind) {
    play_internal(kind, true);
}

fn play_internal(kind: SoundKind, preview: bool) {
    let (enabled, volume) = get_preferences();
    if (!enabled && !preview) || volume <= 0.0 { return; }
    std::thread::spawn(move || {
        let id = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("rustchart-notice-{id}.wav"));
        if std::fs::write(&path, wav_bytes(kind, volume)).is_err() {
            return;
        }
        #[cfg(target_os = "linux")]
        let players: &[(&str, &[&str])] = &[
            ("pw-play", &[]),
            ("paplay", &[]),
            ("aplay", &[]),
            ("ffplay", &["-nodisp", "-autoexit", "-loglevel", "quiet"]),
        ];
        #[cfg(target_os = "macos")]
        let players: &[(&str, &[&str])] = &[("afplay", &[])];
        #[cfg(not(target_os = "windows"))]
        for (program, args) in players {
            let mut command = Command::new(program);
            command.args(*args).arg(&path).stdout(Stdio::null()).stderr(Stdio::null());
            if let Ok(mut child) = command.spawn() {
                if child.wait().is_ok_and(|status| status.success()) {
                    break;
                }
                // An installed player can still fail (e.g. unavailable audio
                // backend); try the next supported player before giving up.
            }
        }
        #[cfg(target_os = "windows")]
        {
            let escaped = path.to_string_lossy().replace('\'', "''");
            let script = format!("(New-Object Media.SoundPlayer '{}').PlaySync()", escaped);
            let _ = Command::new("powershell")
                .args(["-NoProfile", "-Command", &script])
                .stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok();
        }
        let _ = std::fs::remove_file(path);
    });
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_audio_has_a_valid_pcm_wav_header() {
        let wav = wav_bytes(SoundKind::PriceAlert, 0.65);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u16::from_le_bytes([wav[20], wav[21]]), 1); // PCM
        assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 1); // mono
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 44_100);
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(wav.len(), 44 + u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize);
    }

    #[test]
    fn event_sounds_are_distinct_and_volume_is_applied() {
        let price = wav_bytes(SoundKind::PriceAlert, 1.0);
        let stop = wav_bytes(SoundKind::StopLoss, 1.0);
        let quiet = wav_bytes(SoundKind::PriceAlert, 0.25);
        let muted = wav_bytes(SoundKind::PriceAlert, 0.0);
        assert_ne!(price, stop);
        assert_ne!(price, quiet);
        assert!(muted[44..].iter().all(|byte| *byte == 0));
    }
}
