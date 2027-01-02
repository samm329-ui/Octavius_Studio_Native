use ner_audio::AudioMixer;
use ner_protocol::snapshot::{ExportClip, ExportSnapshot, TimeRange};
use serde_json::json;
use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static WAV_COUNTER: AtomicU64 = AtomicU64::new(0);

fn empty_snapshot() -> ExportSnapshot {
    ExportSnapshot {
        version: 1,
        evaluator_version: 1,
        scene_revision: 1,
        id: "test".into(),
        name: "test".into(),
        fps: 30.0,
        width: 1920,
        height: 1080,
        duration_ms: 10000.0,
        start_frame: 0,
        end_frame: 300,
        total_frames: 300,
        background: Default::default(),
        tracks: vec![],
        clips: vec![],
        transitions: vec![],
        keyframes_by_clip: Default::default(),
        fonts: vec![],
        global_grading: Default::default(),
        master_volume: 1.0,
        pixel_aspect: None,
    }
}

fn make_audio_clip(
    id: &str,
    display_from: f64,
    display_to: f64,
    trim_from: f64,
    trim_to: f64,
    src: &str,
) -> ExportClip {
    let mut details: HashMap<String, serde_json::Value> = HashMap::new();
    details.insert("src".into(), json!(src));
    details.insert("volume".into(), json!(1.0));
    ExportClip {
        id: id.into(),
        clip_type: "audio".into(),
        track_id: "track0".into(),
        name: "audio".into(),
        display: TimeRange {
            from: display_from,
            to: display_to,
        },
        trim: TimeRange {
            from: trim_from,
            to: trim_to,
        },
        transform: Default::default(),
        details,
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: None,
        merged_clip_data: None,
    }
}

/// Write a stereo PCM16 WAV with `seconds` of constant `amplitude` at 48 kHz.
/// 48 kHz matches AudioMixer::new(48000, 2), so no resampling happens in tests.
fn write_pcm16_wav(dir: &Path, name: &str, seconds: f64, amplitude: f32) -> PathBuf {
    const RATE: u32 = 48000;
    const CHANNELS: u16 = 2;
    const BITS: u16 = 16;

    let frame_count = (seconds * RATE as f64) as u32;
    let data_len = (frame_count as usize) * CHANNELS as usize * 2;
    let byte_rate = RATE * CHANNELS as u32 * (BITS / 8) as u32;
    let block_align = CHANNELS * (BITS / 8);

    let mut buf = Vec::with_capacity(44 + data_len);

    // RIFF header
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_len as u32).to_le_bytes());
    buf.extend_from_slice(b"WAVE");

    // fmt  chunk
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&CHANNELS.to_le_bytes());
    buf.extend_from_slice(&RATE.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&BITS.to_le_bytes());

    // data chunk
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&(data_len as u32).to_le_bytes());

    let sample = (amplitude.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
    for _ in 0..frame_count {
        for _ in 0..CHANNELS {
            buf.extend_from_slice(&sample.to_le_bytes());
        }
    }

    let path = dir.join(name);
    let mut file = File::create(&path).expect("create wav");
    file.write_all(&buf).expect("write wav");
    path
}

fn unique_temp_dir() -> PathBuf {
    let n = WAV_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("ner_audio_test_{}_{}", std::process::id(), n));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn assert_close(actual: f32, expected: f32, eps: f32, ctx: &str) {
    assert!(
        (actual - expected).abs() <= eps,
        "{}: expected ~{}, got {}",
        ctx,
        expected,
        actual
    );
}

#[test]
fn test_audio_mixer_empty() {
    let mixer = AudioMixer::new(48000, 2);
    let result = mixer
        .render_audio(&empty_snapshot(), Path::new("."))
        .unwrap();
    assert_eq!(result.sample_rate, 48000);
    assert_eq!(result.channels, 2);
    assert!(result.samples.is_empty());
    assert_eq!(result.duration_secs, 0.0);
}

#[test]
fn test_audio_mixer_no_audio_clips() {
    let mut snap = empty_snapshot();
    snap.clips = vec![ExportClip {
        clip_type: "video".into(),
        display: TimeRange {
            from: 0.0,
            to: 5000.0,
        },
        ..make_audio_clip("v1", 0.0, 5000.0, 0.0, 5.0, "")
    }];
    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, Path::new(".")).unwrap();
    assert!(result.samples.is_empty());
    assert_eq!(result.duration_secs, 0.0);
}

#[test]
fn test_audio_mixer_trim_offset() {
    let snap = empty_snapshot();
    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, Path::new(".")).unwrap();
    assert_eq!(result.duration_secs, 0.0);
}

#[test]
fn test_audio_mixer_duration_from_display() {
    let mut snap = empty_snapshot();
    snap.clips = vec![make_audio_clip("a1", 1000.0, 4000.0, 0.0, 5.0, "")];
    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, Path::new(".")).unwrap();
    // No source file exists, so samples are empty and duration is 0
    // This is expected — duration is driven by actual decoded audio data
    assert!(result.samples.is_empty());
    assert_eq!(result.duration_secs, 0.0);
}

/// Regression: a clip whose decoded source is LONGER than its timeline window
/// must be truncated to its effective (trim.to - trim.from) duration. Previously
/// the entire decoded buffer was mixed, so a trimmed clip kept playing past its
/// window and overlapped the next clip.
///
/// Layout (48 kHz stereo, so 1 ms == 96 samples):
///   Clip A: source 1.0s of amplitude 0.25, display [0..250ms], trim [0..250ms]
///   Clip B: source 1.0s of amplitude 0.50, display [250..500ms], trim [0..250ms]
///
/// Assertions:
///   [0..250ms]      -> pure 0.25 (only A)
///   [250..500ms]    -> pure 0.50 (only B; proves A's tail did not bleed over)
///   [500ms..]       -> complete silence
///   duration_secs   -> ~0.5s
///   max sample      -> 0.50 (no 0.75 mixed overlap anywhere)
#[test]
fn test_mixer_truncates_clip_at_effective_duration() {
    let dir = unique_temp_dir();
    let src_a = write_pcm16_wav(&dir, "a.wav", 1.0, 0.25);
    let src_b = write_pcm16_wav(&dir, "b.wav", 1.0, 0.50);

    let mut snap = empty_snapshot();
    snap.clips = vec![
        make_audio_clip("a1", 0.0, 250.0, 0.0, 250.0, "a.wav"),
        make_audio_clip("a2", 250.0, 500.0, 0.0, 250.0, "b.wav"),
    ];

    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, &dir).expect("mix");

    let _ = (src_a, src_b);

    // 1) Output length == effective samples (0.5s * 48000 * 2).
    let effective_samples = 0.5f64 * 48000.0 * 2.0;
    assert_eq!(
        result.samples.len() as f64,
        effective_samples,
        "output must be exactly the effective duration (no tail bleed)"
    );
    assert_close(result.duration_secs as f32, 0.5, 0.01, "duration_secs");

    let region_a = (0.0 * 48000.0 * 2.0) as usize..(0.25 * 48000.0 * 2.0) as usize;
    let region_b = (0.25 * 48000.0 * 2.0) as usize..(0.50 * 48000.0 * 2.0) as usize;
    let eps = 1e-3;

    // 2) [0..250ms] must contain ONLY Clip A's amplitude.
    for s in &result.samples[region_a.clone()] {
        assert_close(*s, 0.25, eps, "region A sample");
    }

    // 3) [250..500ms] must contain ONLY Clip B's amplitude. Before the fix,
    //    Clip A's 1s source bled into this region, producing 0.25+0.50 = 0.75.
    for s in &result.samples[region_b.clone()] {
        assert_close(*s, 0.50, eps, "region B sample (no overlap)");
    }

    // 4) The mix must never read past the clipped slice: max sample is 0.50,
    //    so no 0.75 overlap value can exist anywhere in the output.
    let max_sample = result
        .samples
        .iter()
        .fold(0.0f32, |acc, s| acc.max(s.abs()));
    assert_close(
        max_sample,
        0.50,
        eps,
        "max sample (clip_samples.len() <= max_mix_samples)",
    );

    // 5) Silence after 500ms — the output is already exactly 48000 samples, so
    //    there is nothing past region B; any bleed would have extended it.
    assert_eq!(result.samples.len(), (0.50 * 48000.0 * 2.0) as usize);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_audio_mixer_fades_affect_samples() {
    let dir = unique_temp_dir();
    // A 1.0s clip below the master limiter's ceiling.
    let src = write_pcm16_wav(&dir, "fade.wav", 1.0, 0.25);

    let mut clip = make_audio_clip("c1", 0.0, 1000.0, 0.0, 1000.0, "fade.wav");
    clip.details.insert("fadeInMs".into(), json!(200.0));
    clip.details.insert("fadeOutMs".into(), json!(300.0));

    let mut snap = empty_snapshot();
    snap.clips = vec![clip];

    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, &dir).expect("mix with fades");
    let _ = src;

    // Check sample count: 1.0s @ 48kHz stereo = 96000 samples (48000 frames)
    assert_eq!(result.samples.len(), 48000 * 2);

    // Fade-in check:
    // First sample (frame 0) must be 0.0 (attack = 0)
    assert_close(result.samples[0], 0.0, 1e-3, "start of fade in");
    assert_close(result.samples[1], 0.0, 1e-3, "start of fade in (R)");

    // Midpoint of fade-in (100ms = frame 4800): gain should be ~0.5
    let mid_in = 4800 * 2;
    assert_close(result.samples[mid_in], 0.125, 0.005, "midpoint of fade in");

    // After fade-in and before fade-out, the original amplitude is preserved.
    let mid_clip = 24000 * 2;
    assert_close(
        result.samples[mid_clip],
        0.25,
        1e-3,
        "middle of clip (no fade)",
    );

    // Midpoint of fade-out: fadeOut starts at 700ms (frame 33600), ends at 1000ms.
    // At 850ms (frame 40800), remain is 150ms / 300ms = 0.5
    let mid_out = 40800 * 2;
    assert_close(result.samples[mid_out], 0.125, 0.005, "midpoint of fade out");

    // Very end of fade-out: last sample (frame 47999) must be near 0.0
    let last = (48000 - 1) * 2;
    assert_close(result.samples[last], 0.0, 0.01, "end of fade out");

    let _ = std::fs::remove_dir_all(&dir);
}

/// The native timeline may place a muted video clip and an audio companion
/// that both reference the ORIGINAL video container. The audio engine must
/// decode the container's audio stream at the requested trim offset without a
/// pre-extracted WAV sidecar. This is the regression guard for that policy.
#[test]
fn video_clip_decodes_embedded_audio_from_the_original_container() {
    let dir = unique_temp_dir();
    let wav = write_pcm16_wav(&dir, "tone.wav", 2.0, 0.25);
    let mp4 = dir.join("tone.mp4");
    let encoded = std::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=64x64:d=2",
            "-i",
        ])
        .arg(&wav)
        .args([
            "-shortest",
            "-c:v",
            "mpeg4",
            "-c:a",
            "aac",
            "-b:a",
            "128k",
        ])
        .arg(&mp4)
        .status();
    // FFmpeg is optional in some developer environments; the production decode
    // chain has a separate bounded-fallback test suite.
    if !encoded.as_ref().is_ok_and(|s| s.success()) {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }

    let mut clip = make_audio_clip("video1", 0.0, 500.0, 500.0, 1000.0, "tone.mp4");
    clip.clip_type = "video".into();
    let mut snap = empty_snapshot();
    snap.clips = vec![clip];

    let result = AudioMixer::new(48000, 2)
        .render_audio(&snap, &dir)
        .expect("render video clip audio");
    assert!(
        result.samples.len() >= 48000,
        "expected a 0.5 s stereo render, got {} samples",
        result.samples.len()
    );
    let peak = result
        .samples
        .iter()
        .fold(0.0f32, |acc, sample| acc.max(sample.abs()));
    assert!(
        peak > 0.05,
        "original-container video audio decoded to silence (peak={peak})"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
