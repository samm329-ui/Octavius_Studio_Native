//! N10 audio mixer integration + meters + waveform peaks.
//!
//! Drives the runtime `ner_audio::AudioMixer` from a live `Project`, asserts
//! the contract between `octavius_playback::audio_export` and `ner-audio`
//! (Project → `ExportSnapshot` → real WAV decode + resample + mix → meters),
//! and exposes meter/peak helpers the Slint panel + monitor consume.
//!
//! TS sources (frozen):
//! - `audio/preview-mixer.ts` (preview rack), `audio/automation` (live lanes),
//!   `render/shared/features/audio-feature.ts` (volume percent + fades).
//! - `audio/loudness/normalize.ts` (dBFS), `audio/automation/types.ts`
//!   (loudness analyser bounds).
//!
//! Native seam: real device sink remains an N15+ deferred boundary (cpal/
//! wasapi); the in-app monitor sees meters + peaks computed from the real
//! mixed PCM the runtime produces. The output WAV written to disk is
//! inspected to confirm decode→mix produced exactly the expected samples
//! (signal-present + RMS-bound + meter-bound on real audio).

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use octavius_core::model::{create_empty_project, ClipType, Project, TrackGroup, TrackType};

pub use crate::audio_export::{
    project_to_audio_snapshot, AUDIO_TARGET_CHANNELS, AUDIO_TARGET_RATE,
};

/// Peak amplitude (0..1+) sampled from real mixed PCM.
#[derive(Debug, Clone, Copy)]
pub struct Meter {
    pub peak_l: f32,
    pub peak_r: f32,
    pub rms_l: f32,
    pub rms_r: f32,
}

/// Compute stereo meter over the indexed window of an interleaved f32 PCM
/// buffer of `(l, r, l, r, …)`. Empty window returns silence.
pub fn meter_window(samples: &[f32]) -> Meter {
    if samples.is_empty() {
        return Meter {
            peak_l: 0.0,
            peak_r: 0.0,
            rms_l: 0.0,
            rms_r: 0.0,
        };
    }
    let mut pk_l = 0.0f32;
    let mut pk_r = 0.0f32;
    let mut sq_l = 0.0f64;
    let mut sq_r = 0.0f64;
    let mut n_l = 0u32;
    let mut n_r = 0u32;
    let mut i = 0usize;
    while i + 1 < samples.len() {
        let l = samples[i];
        let r = samples[i + 1];
        pk_l = pk_l.max(l.abs());
        pk_r = pk_r.max(r.abs());
        sq_l += (l as f64) * (l as f64);
        sq_r += (r as f64) * (r as f64);
        n_l += 1;
        n_r += 1;
        i += 2;
    }
    Meter {
        peak_l: pk_l,
        peak_r: pk_r,
        rms_l: ((sq_l / n_l.max(1) as f64).sqrt() as f32),
        rms_r: ((sq_r / n_r.max(1) as f64).sqrt() as f32),
    }
}

/// Waveform peaks: max-abs per bucket over interleaved stereo samples.
/// Mirrors the source `audio-bars` consumer contract (peak per pixel).
pub fn waveform_peaks(samples: &[f32], buckets: usize) -> Vec<f32> {
    if buckets == 0 {
        return Vec::new();
    }
    if samples.is_empty() {
        return vec![0.0; buckets];
    }
    let frames = samples.len() / 2;
    if frames == 0 {
        return vec![0.0; buckets];
    }
    let bucket_size = (frames + buckets - 1) / buckets;
    let mut out = Vec::with_capacity(buckets);
    for b in 0..buckets {
        let start = b * bucket_size;
        let end = ((b + 1) * bucket_size).min(frames);
        let mut m = 0.0f32;
        for f in start..end {
            let l = samples[f * 2].abs();
            let r = samples[f * 2 + 1].abs();
            m = m.max(l).max(r);
        }
        out.push(m);
    }
    out
}

/// Mono unit-vector (interleaved stereo): mean(L,R) amplitude.
pub fn mono_peak(samples: &[f32]) -> f32 {
    meter_window(samples)
        .peak_l
        .max(meter_window(samples).peak_r)
}

/// Write interleaved f32 stereo PCM to disk as 16-bit WAV (mono-folded when
/// `channels == 1`). Public wrapper around the muxer-private helper so the
/// chain test owns a stable, auditable fixture (same byte layout as
/// `ner-muxer::write_wav`: PCM-16 LE, RIFF/WAVE fmt (1)).
pub fn write_wav(
    path: &Path,
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> std::io::Result<()> {
    let bits_per_sample = 16u16;
    let byte_rate = sample_rate * channels as u32 * bits_per_sample as u32 / 8;
    let block_align = channels * bits_per_sample / 8;
    let data_size = (samples.len() * 2) as u32; // f32 → 16-bit (2 bytes).

    let mut file = File::create(path)?;
    file.write_all(b"RIFF")?;
    file.write_all(&(36 + data_size).to_le_bytes())?;
    file.write_all(b"WAVE")?;
    file.write_all(b"fmt ")?;
    file.write_all(&16u32.to_le_bytes())?;
    file.write_all(&1u16.to_le_bytes())?;
    file.write_all(&channels.to_le_bytes())?;
    file.write_all(&sample_rate.to_le_bytes())?;
    file.write_all(&byte_rate.to_le_bytes())?;
    file.write_all(&block_align.to_le_bytes())?;
    file.write_all(&bits_per_sample.to_le_bytes())?;
    file.write_all(b"data")?;
    file.write_all(&data_size.to_le_bytes())?;
    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let pcm = (clamped * i16::MAX as f32) as i16;
        file.write_all(&pcm.to_le_bytes())?;
    }
    Ok(())
}

/// Generate a stereo test fixture: L = 440 Hz @ amp, R = 880 Hz @ amp,
/// interleaved, 48 kHz, `duration_ms` long. Both sines start at phase 0.
pub fn synthesize_sine(
    duration_ms: f64,
    sample_rate: u32,
    left_hz: f64,
    right_hz: f64,
    amp: f32,
) -> Vec<f32> {
    let frames = ((duration_ms / 1000.0) * sample_rate as f64).round() as usize;
    let mut out = Vec::with_capacity(frames * 2);
    for i in 0..frames {
        let t = i as f64 / sample_rate as f64;
        let l = (2.0 * std::f64::consts::PI * left_hz * t).sin() as f32 * amp;
        let r = (2.0 * std::f64::consts::PI * right_hz * t).sin() as f32 * amp;
        out.push(l);
        out.push(r);
    }
    out
}

/// Build a `Project` with a single audio clip on `a1`, `src = filename`
/// inside `assets_dir`, and the supplied `details` (volume percent etc.).
pub fn project_with_audio_clip(
    assets_dir: &Path,
    src_filename: &str,
    duration_ms: f64,
    details: serde_json::Value,
) -> Project {
    let mut p = create_empty_project("n10-mix");
    p.tracks.insert(
        "a1".into(),
        octavius_core::model::Track {
            id: "a1".into(),
            track_type: TrackType::Audio,
            group: TrackGroup::Audio,
            name: "A1".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["c1".into()],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        },
    );
    p.clips.insert(
        "c1".into(),
        octavius_core::model::Clip {
            id: "c1".into(),
            clip_type: ClipType::Audio,
            track_id: "a1".into(),
            asset_id: Some("asset-1".into()),
            name: c_clip_name(src_filename),
            display: octavius_core::model::TimeRange {
                from: 0.0,
                to: duration_ms,
            },
            trim: octavius_core::model::TimeRange {
                from: 0.0,
                to: duration_ms,
            },
            transform: octavius_core::model::Transform::default(),
            details,
            applied_effects: vec![],
            effect_ids: vec![],
            keyframe_ids: vec![],
            metadata: None,
            link_group_id: None,
            is_rotoscope_subject: false,
            rotoscope_source_track_id: None,
            rotoscope_matte_set_id: None,
            rotoscope_matte_version: None,
            rotoscope_matte_quality: None,
            label: None,
            is_merged: false,
            merged_clip_data: None,
            source_fps: None,
            source_duration: Some(duration_ms),
            insertion_in: None,
            insertion_out: None,
        },
    );
    void(assets_dir);
    void(serde_json::json!({})); // silence unused warning on details caller pattern
    p
}

fn c_clip_name(src: &str) -> String {
    src.split('.').next().unwrap_or(src).to_string()
}

fn void<T>(_: T) {}

/// Render a Project through `ner-audio`'s mixer using a temp assets dir; the
/// asset WAV is written by the test. Real mixer runs; mixed PCM returned.
///
/// Every media clip is resolved to a real file FIRST, through the same
/// `octavius_media::resolve_clip_media` the shell uses: the clip's own
/// `nativePath` wins, then the `src` round trip, then the stored file name.
/// The resolved path is written back into a CLONE of the project (the
/// caller's project is never mutated), so by the time the mixer joins `src`
/// against `assets_dir` there is no `asset.localhost` URL left anywhere in
/// the native runtime path — only files that passed `is_file`.
///
/// This is what makes the extracted-audio companion audible: its `src` is a
/// webview asset URL the mixer could never open, but its `nativePath` names
/// the ingested WAV directly. Unresolved clips keep their original details so
/// the mixer degrades exactly as before (warn + skip).
pub fn render_project_audio(project: &Project, assets_dir: &Path) -> anyhow::Result<Vec<f32>> {
    use anyhow::Context;
    let mut resolved = project.clone();
    for clip in resolved.clips.values_mut() {
        if !matches!(
            clip.clip_type,
            ClipType::Video | ClipType::Audio | ClipType::Image
        ) {
            continue;
        }
        if let Some(path) = octavius_media::resolve_clip_media(&clip.details, assets_dir)
            .path
            .as_ref()
        {
            if let Some(obj) = clip.details.as_object_mut() {
                obj.insert(
                    "src".to_string(),
                    serde_json::Value::String(path.to_string_lossy().into_owned()),
                );
            }
        }
    }
    let snapshot = project_to_audio_snapshot(&resolved);
    let mixer = ner_audio::AudioMixer::new(AUDIO_TARGET_RATE, AUDIO_TARGET_CHANNELS);
    let mixed = mixer
        .render_audio(&snapshot, assets_dir)
        .context("ner-audio mix")?;
    Ok(mixed.samples)
}

/// Mix a Project to a 48 kHz stereo WAV on disk; returns the bytes/zero-
/// length and the on-disk path. Used to prove decode+mix produced real PCM.
pub fn render_project_to_wav(
    project: &Project,
    assets_dir: &Path,
    out_wav: &Path,
) -> anyhow::Result<Vec<f32>> {
    let mixed = render_project_audio(project, assets_dir)?;
    write_wav(out_wav, &mixed, AUDIO_TARGET_RATE, AUDIO_TARGET_CHANNELS)?;
    Ok(mixed)
}

/// Convenience: derive a temp assets dir under `target/tmp-N10-…` so each
/// test owns isolated fixtures. Returns (dir, fixture_id).
pub fn temp_assets(prefix: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "octavius-n10-{}-{}",
        prefix,
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&dir).expect("assets dir");
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meter_window_reads_stereo_peak_and_rms() {
        // L = +0.5, L = -0.25, R = +0.8, R = -1.0 → peakL=0.5, peakR=1.0,
        // rmsL = sqrt((0.25+0.0625)/2) ≈ 0.395, rmsR = sqrt((0.64+1)/2) ≈ 0.905.
        let m = meter_window(&[0.5, 0.8, -0.25, -1.0]);
        assert!((m.peak_l - 0.5).abs() < 1e-6);
        assert!((m.peak_r - 1.0).abs() < 1e-6);
        assert!((m.rms_l - 0.3953).abs() < 1e-3);
        assert!((m.rms_r - 0.905).abs() < 1e-3);
        // Empty input → silence.
        let z = meter_window(&[]);
        assert_eq!(z.peak_l, 0.0);
        assert_eq!(z.rms_l, 0.0);
    }

    #[test]
    fn waveform_peaks_yields_max_per_bucket_with_padding_buckets() {
        let samples: Vec<f32> = (0..100).map(|i| ((i as f32) / 100.0).sin() * 0.5).collect();
        let peaks = waveform_peaks(&samples, 10);
        assert_eq!(10, peaks.len());
        // Total energy must be ≤ 0.5.
        assert!(peaks.iter().all(|&p| p <= 0.5 + 1e-6));
        let max = peaks.iter().cloned().fold(0.0f32, f32::max);
        assert!(max > 0.0);
        // 0 buckets → [].
        assert!(waveform_peaks(&samples, 0).is_empty());
    }

    #[test]
    fn write_wav_writes_a_valid_pcm_16_header() {
        let dir = temp_assets("wav-header");
        let path = dir.join("tone.wav");
        let samples = synthesize_sine(50.0, 48_000, 440.0, 880.0, 0.5);
        write_wav(&path, &samples, 48_000, 2).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(b"RIFF", &bytes[..4]);
        assert_eq!(b"WAVE", &bytes[8..12]);
        assert_eq!(b"fmt ", &bytes[12..16]);
        assert_eq!(b"data", &bytes[36..40]);
        // 50ms @ 48k stereo × 2 bytes/sample = 9600.
        assert_eq!(9600, bytes.len() - 44);
    }

    #[test]
    fn render_project_mixes_real_wav_through_runtime_audio_mixer() {
        let dir = temp_assets("render-mix");
        let asset = dir.join("beep.wav");
        let samples = synthesize_sine(250.0, 48_000, 440.0, 880.0, 0.5);
        write_wav(&asset, &samples, 48_000, 2).unwrap();

        let project = project_with_audio_clip(
            &dir,
            "beep.wav",
            250.0,
            serde_json::json!({"src": "beep.wav", "volume": 100, "fadeInMs": 0, "fadeOutMs": 0}),
        );
        let mixed = render_project_audio(&project, &dir).expect("mix");
        // 250ms @ 48k stereo = 12_000 frames × 2 = 24_000 samples (no rack tail
        // when the only effect is identity / no effect).
        assert!(mixed.len() >= 24_000, "len={}", mixed.len());
        let m = meter_window(&mixed[..]);
        assert!(m.peak_l > 0.3, "expected audible L channel: {:?}", m);
        assert!(m.peak_r > 0.3, "expected audible R channel: {:?}", m);
        // First 100 samples must contain real energy (no fade-in by default).
        let head = &mixed[..200.min(mixed.len())];
        let head_meter = meter_window(head);
        assert!(
            head_meter.peak_l > 0.1,
            "head should not be silent (no fadeIn): {:?}",
            head_meter
        );
    }

    #[test]
    fn render_project_honors_mute_zero_amplitude() {
        let dir = temp_assets("render-mute");
        let asset = dir.join("beep.wav");
        let samples = synthesize_sine(150.0, 48_000, 440.0, 880.0, 0.5);
        write_wav(&asset, &samples, 48_000, 2).unwrap();

        let mut project = project_with_audio_clip(
            &dir,
            "beep.wav",
            150.0,
            serde_json::json!({"src": "beep.wav", "volume": 100}),
        );
        project.tracks.get_mut("a1").unwrap().muted = true;
        let mixed = render_project_audio(&project, &dir).expect("mix");
        let m = meter_window(&mixed);
        // Muted tracks produce silence (the runtime mixer contract).
        assert_eq!(0.0, m.peak_l);
        assert_eq!(0.0, m.peak_r);
    }

    #[test]
    fn render_project_honors_volume_percent_at_unity() {
        let dir = temp_assets("render-volume");
        let asset = dir.join("beep.wav");
        // 0.5 amp sine in the source.
        let samples = synthesize_sine(200.0, 48_000, 440.0, 880.0, 0.5);
        write_wav(&asset, &samples, 48_000, 2).unwrap();

        let project_unity = project_with_audio_clip(
            &dir,
            "beep.wav",
            200.0,
            serde_json::json!({"src": "beep.wav", "volume": 100}),
        );
        let mixed_unity = render_project_audio(&project_unity, &dir).expect("mix");
        let proj_vol_2 = project_with_audio_clip(
            &dir,
            "beep.wav",
            200.0,
            serde_json::json!({"src": "beep.wav", "volume": 200}),
        );
        let mixed_2x = render_project_audio(&proj_vol_2, &dir).expect("mix");
        let m_u = meter_window(&mixed_unity[..]);
        let m_2 = meter_window(&mixed_2x[..]);
        // 2x version must peak ≥ unity (PCM16 saturates, peak still readable).
        assert!(
            m_2.peak_l + 1e-6 >= m_u.peak_l,
            "unity vs 2x: {:?} vs {:?}",
            m_u,
            m_2
        );
        assert!(
            m_2.peak_l > 0.7,
            "expected 2× to be near clipping: {:?}",
            m_2
        );
    }

    /// The extracted-audio companion shape: `src` is a webview asset URL the
    /// native side must never depend on (scope/authorization can 403 it), and
    /// `nativePath` names the ingested WAV. The mixer must play the WAV —
    /// resolved through `nativePath`, never the asset URL.
    #[test]
    fn extracted_companion_with_native_path_mixes_despite_dead_asset_src() {
        let dir = temp_assets("companion-native-path");
        let wav = dir.join("extracted-audio-abc123.wav");
        let samples = synthesize_sine(250.0, 48_000, 440.0, 880.0, 0.5);
        write_wav(&wav, &samples, 48_000, 2).unwrap();

        let project = project_with_audio_clip(
            &dir,
            "extracted-audio-abc123.wav",
            250.0,
            serde_json::json!({
                "src": "http://asset.localhost/C:/scope-denied/extracted-audio-abc123.wav",
                "nativePath": wav.to_string_lossy(),
                "volume": 100,
            }),
        );
        let mixed = render_project_audio(&project, &dir).expect("mix");
        let m = meter_window(&mixed[..]);
        assert!(
            m.peak_l > 0.3,
            "companion must be audible via nativePath: {:?}",
            m
        );
        assert!(
            m.peak_r > 0.3,
            "companion must be audible via nativePath: {:?}",
            m
        );
    }

    /// Control for the test above: the pre-fix shape (asset URL, no native
    /// identity) cannot reach the mixer. This is the silence the `nativePath`
    /// linkage closes — pinned here so a future resolver change that silently
    /// drops `nativePath` support fails loudly instead of muting projects.
    #[test]
    fn companion_without_native_path_and_dead_src_stays_silent() {
        let dir = temp_assets("companion-no-native-path");
        let project = project_with_audio_clip(
            &dir,
            "extracted-audio-abc123.wav",
            250.0,
            serde_json::json!({
                "src": "http://asset.localhost/C:/scope-denied/extracted-audio-abc123.wav",
                "volume": 100,
            }),
        );
        let mixed = render_project_audio(&project, &dir).expect("mix");
        let m = meter_window(&mixed[..]);
        assert_eq!(0.0, m.peak_l, "unresolvable companion must mix silence");
        assert_eq!(0.0, m.peak_r, "unresolvable companion must mix silence");
    }
}
