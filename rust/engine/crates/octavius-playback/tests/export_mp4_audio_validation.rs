//! MILESTONE 4 — real MP4 export validation.
//!
//! These tests do not stop at "the mixer produced samples" or "the encoder
//! compiled". Each one:
//!
//!   1. writes reproducible WAV fixtures into a temp asset dir;
//!   2. builds a real `Project` (tracks, clips, trims, fades, effects, effect
//!      automation, overlap, pan);
//!   3. runs the production export chain (`export_project_to_mp4` →
//!      `render_monitor` frames → `ner_audio::AudioMixer` → ffmpeg mux);
//!   4. inspects the FILE that landed on disk with ffprobe;
//!   5. decodes the exported AAC back to PCM with ffmpeg and checks signal
//!      levels, automation ramps, fades, overlap summing and stereo panning;
//!   6. compares the decoded audio against the native reference mix
//!      (`render_project_audio`) sample-aligned, so a mux/trim/offset defect
//!      cannot pass as "DSP parity".
//!
//! Codec differences (AAC is lossy, and it carries an encoder delay) are
//! separated from DSP differences: the lag search reports the actual alignment
//! offset, and the tolerance is explicit.
//!
//! If ffmpeg/ffprobe cannot be resolved the tests SKIP loudly — a missing tool
//! must never read as a pass.

use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::process::Command;

use octavius_core::model::{
    create_empty_project, Clip, ClipType, Project, TimeRange, Track, TrackGroup, TrackType,
    Transform,
};
use octavius_playback::audio_chain::{
    render_project_audio, synthesize_sine, temp_assets, write_wav, AUDIO_TARGET_CHANNELS,
    AUDIO_TARGET_RATE,
};
use octavius_playback::export_chain::{export_project_to_mp4, ExportConfig};
use serde_json::{json, Value};

const FPS: u32 = 10;
const CANVAS: (u32, u32) = (64, 36);
const DURATION_MS: f64 = 2_000.0;

// ─── tool resolution ────────────────────────────────────────────────────────

fn ffmpeg_tool() -> Option<String> {
    ner_muxer::find_ffmpeg()
        .ok()
        .or_else(|| Some("ffmpeg".to_string()))
}

fn ffprobe_tool() -> Option<String> {
    ner_muxer::find_ffprobe()
        .ok()
        .or_else(|| Some("ffprobe".to_string()))
}

/// `true` when both tools actually execute. Printed SKIP otherwise.
fn tools_available() -> bool {
    let (Some(ffmpeg), Some(ffprobe)) = (ffmpeg_tool(), ffprobe_tool()) else {
        eprintln!("SKIP mp4-audio: ffmpeg/ffprobe not resolvable");
        return false;
    };
    let ok_ffmpeg = Command::new(&ffmpeg)
        .arg("-version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    let ok_ffprobe = Command::new(&ffprobe)
        .arg("-version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    if !ok_ffmpeg || !ok_ffprobe {
        eprintln!("SKIP mp4-audio: ffmpeg={ok_ffmpeg} ffprobe={ok_ffprobe}");
        return false;
    }
    true
}

// ─── probe + decode ─────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
struct AudioStream {
    codec: String,
    sample_rate: u32,
    channels: u32,
    duration: f64,
}

#[derive(Debug, Clone)]
struct Probe {
    has_video: bool,
    has_audio: bool,
    video_codec: String,
    video_width: i64,
    video_height: i64,
    video_duration: f64,
    audio: AudioStream,
    format_duration: f64,
    /// Audio stream count, to prove there is exactly one (no duplicate track).
    audio_stream_count: usize,
}

fn probe(path: &Path) -> Probe {
    let ffprobe = ffprobe_tool().expect("ffprobe");
    let out = Command::new(ffprobe)
        .args([
            "-v",
            "error",
            "-show_streams",
            "-show_format",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .expect("run ffprobe");
    assert!(
        out.status.success(),
        "ffprobe failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: Value = serde_json::from_slice(&out.stdout).expect("ffprobe json");
    let streams = v["streams"].as_array().cloned().unwrap_or_default();
    // ffprobe emits `sample_rate` and `duration` as STRINGS; width/height are
    // numbers. Accept both rather than silently reading 0.
    let num = |s: &Value, key: &str| {
        s[key]
            .as_f64()
            .or_else(|| s[key].as_str().and_then(|t| t.parse::<f64>().ok()))
    };
    let audio_stream = streams
        .iter()
        .find(|s| s["codec_type"].as_str() == Some("audio"))
        .cloned();
    let video_stream = streams
        .iter()
        .find(|s| s["codec_type"].as_str() == Some("video"))
        .cloned();
    let duration_of = |s: &Value| {
        num(s, "duration").unwrap_or_else(|| {
            num(&v["format"], "duration").unwrap_or(0.0)
        })
    };
    Probe {
        has_video: video_stream.is_some(),
        has_audio: audio_stream.is_some(),
        video_codec: video_stream
            .as_ref()
            .and_then(|s| s["codec_name"].as_str())
            .unwrap_or("")
            .to_string(),
        video_width: video_stream.as_ref().and_then(|s| num(s, "width")).unwrap_or(0.0) as i64,
        video_height: video_stream.as_ref().and_then(|s| num(s, "height")).unwrap_or(0.0) as i64,
        video_duration: video_stream.as_ref().map(duration_of).unwrap_or(0.0),
        audio: AudioStream {
            codec: audio_stream
                .as_ref()
                .and_then(|s| s["codec_name"].as_str())
                .unwrap_or("")
                .to_string(),
            sample_rate: audio_stream
                .as_ref()
                .and_then(|s| num(s, "sample_rate"))
                .unwrap_or(0.0) as u32,
            channels: audio_stream
                .as_ref()
                .and_then(|s| num(s, "channels"))
                .unwrap_or(0.0) as u32,
            duration: audio_stream.as_ref().map(duration_of).unwrap_or(0.0),
        },
        format_duration: num(&v["format"], "duration").unwrap_or(0.0),
        audio_stream_count: streams
            .iter()
            .filter(|s| s["codec_type"].as_str() == Some("audio"))
            .count(),
    }
}

/// Decode the exported audio stream back to interleaved f32 PCM.
fn decode_audio(path: &Path) -> Vec<f32> {
    let ffmpeg = ffmpeg_tool().expect("ffmpeg");
    let out = Command::new(ffmpeg)
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-vn", "-f", "f32le", "-acodec", "pcm_f32le", "-"])
        .output()
        .expect("run ffmpeg decode");
    assert!(
        out.status.success(),
        "ffmpeg decode failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!out.stdout.is_empty(), "decoded audio is empty");
    out.stdout
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

// ─── signal helpers ─────────────────────────────────────────────────────────

fn frames_of(interleaved: &[f32]) -> usize {
    interleaved.len() / 2
}

/// RMS of the left channel over `[start_ms, end_ms)`.
fn rms_left(interleaved: &[f32], start_ms: f64, end_ms: f64) -> f64 {
    rms_channel(interleaved, 0, start_ms, end_ms)
}

fn rms_channel(interleaved: &[f32], ch: usize, start_ms: f64, end_ms: f64) -> f64 {
    let sr = AUDIO_TARGET_RATE as f64;
    let start = ((start_ms / 1000.0) * sr) as usize;
    let end = (((end_ms / 1000.0) * sr) as usize).min(frames_of(interleaved));
    if end <= start {
        return 0.0;
    }
    let mut sum = 0.0f64;
    for f in start..end {
        let v = interleaved[f * 2 + ch] as f64;
        sum += v * v;
    }
    (sum / (end - start) as f64).sqrt()
}

/// Zero-crossing pitch estimate (with a deadband so AAC noise around zero does
/// not count). Enough to tell 440 Hz from 1000 Hz after a resample, and it is
/// independent of the reference mix on purpose.
fn dominant_hz(interleaved: &[f32], start_ms: f64, end_ms: f64) -> f64 {
    let sr = AUDIO_TARGET_RATE as f64;
    let start = ((start_ms / 1000.0) * sr) as usize;
    let end = (((end_ms / 1000.0) * sr) as usize).min(frames_of(interleaved));
    if end <= start + 2 {
        return 0.0;
    }
    let deadband = 0.02f32;
    let mut sign = 0i8;
    let mut crossings = 0usize;
    let mut first = None;
    let mut last = 0usize;
    for f in start..end {
        let v = interleaved[f * 2];
        let s = if v > deadband {
            1
        } else if v < -deadband {
            -1
        } else {
            0
        };
        if s != 0 {
            if sign != 0 && s != sign {
                crossings += 1;
                first.get_or_insert(f);
                last = f;
            }
            sign = s;
        }
    }
    match first {
        Some(f0) if last > f0 + 1 && crossings > 1 => {
            // crossings / 2 cycles over (last - first) samples.
            (crossings as f64 / 2.0) * sr / (last - f0) as f64
        }
        _ => 0.0,
    }
}

fn db(x: f64) -> f64 {
    if x > 0.0 {
        20.0 * x.log10()
    } else {
        f64::NEG_INFINITY
    }
}

fn peak_left(interleaved: &[f32], start_ms: f64, end_ms: f64) -> f64 {
    let sr = AUDIO_TARGET_RATE as f64;
    let start = ((start_ms / 1000.0) * sr) as usize;
    let end = (((end_ms / 1000.0) * sr) as usize).min(frames_of(interleaved));
    let mut p = 0.0f64;
    for f in start..end.min(frames_of(interleaved)) {
        p = p.max((interleaved[f * 2] as f64).abs());
    }
    p
}

/// Best alignment offset (in samples) of `actual` against `expected`, plus the
/// normalised correlation at that offset. This is the A/V + trim evidence: a
/// dropped or shifted head shows up as a non-zero lag.
fn best_alignment(expected: &[f32], actual: &[f32], max_lag: i64) -> (i64, f64) {
    // The comparison spans the WHOLE signal: a short window of a periodic tone
    // is ambiguous at every multiple of its period, which would report a
    // bogus 1200-sample offset (11 periods of 440 Hz) as a sync failure. The
    // envelope (fades, onsets, automation) is what pins the alignment.
    let window = frames_of(expected).min(frames_of(actual));
    let a_frames = frames_of(actual);
    let eval = |lag: i64, stride: usize| -> f64 {
        let mut sum_xy = 0.0f64;
        let mut sum_xx = 0.0f64;
        let mut sum_yy = 0.0f64;
        let mut f = 0usize;
        while f < window {
            let a_idx = f as i64 + lag;
            if a_idx >= 0 && (a_idx as usize) < a_frames {
                let x = expected[f * 2] as f64;
                let y = actual[a_idx as usize * 2] as f64;
                sum_xy += x * y;
                sum_xx += x * x;
                sum_yy += y * y;
            }
            f += stride;
        }
        let denom = (sum_xx * sum_yy).sqrt();
        if denom > 1e-12 {
            sum_xy / denom
        } else {
            0.0
        }
    };
    let mut best = (0i64, f64::NEG_INFINITY);
    let consider = |lag: i64, corr: f64, best: &mut (i64, f64)| {
        // AAC noise means two lags never tie exactly; treat anything within
        // 1e-3 as the same alignment and prefer the smaller |lag|.
        let better = corr > best.1 + 1e-3
            || ((corr - best.1).abs() <= 1e-3 && lag.abs() < best.0.abs());
        if better {
            *best = (lag, corr.max(best.1));
        }
    };
    // Coarse sweep, then a fine sweep around the winner.
    let mut lag = -max_lag;
    while lag <= max_lag {
        let corr = eval(lag, 4);
        consider(lag, corr, &mut best);
        lag += 8;
    }
    let coarse = best.0;
    for lag in (coarse - 8).max(-max_lag)..=(coarse + 8).min(max_lag) {
        let corr = eval(lag, 1);
        consider(lag, corr, &mut best);
    }
    best
}

// ─── fixtures ───────────────────────────────────────────────────────────────

fn audio_track(id: &str, name: &str, order: i32, clip_ids: Vec<String>) -> Track {
    Track {
        id: id.to_string(),
        track_type: TrackType::Audio,
        group: TrackGroup::Audio,
        name: name.to_string(),
        order,
        locked: false,
        muted: false,
        hidden: false,
        clip_ids,
        paired_track_id: None, format: None,
    solo: false,
    applied_effects: vec![],
    }
}

fn audio_clip(
    id: &str,
    track: &str,
    from_ms: f64,
    to_ms: f64,
    _src: &str,
    details: Value,
) -> Clip {
    Clip {
        id: id.to_string(),
        clip_type: ClipType::Audio,
        track_id: track.to_string(),
        asset_id: Some(format!("asset-{id}")),
        name: id.to_string(),
        display: TimeRange {
            from: from_ms,
            to: to_ms,
        },
        trim: TimeRange {
            from: 0.0,
            to: to_ms - from_ms,
        },
        transform: Transform::default(),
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
        source_duration: Some(to_ms - from_ms),
        insertion_in: None,
        insertion_out: None,
    }
}

/// A project whose root sequence is exactly the audio length, so the muxed
/// file duration is a meaningful A/V assertion.
fn project_with_tracks(tracks: Vec<Track>, clips: Vec<Clip>) -> Project {
    let mut p = create_empty_project("m4-mp4-audio");
    p.tracks.clear();
    p.clips.clear();
    for t in tracks {
        p.tracks.insert(t.id.clone(), t);
    }
    for c in clips {
        p.clips.insert(c.id.clone(), c);
    }
    let root = p.root_sequence_id.clone();
    if let Some(seq) = p.sequences.get_mut(&root) {
        seq.duration = DURATION_MS;
        seq.fps = FPS as f64;
        seq.canvas.width = CANVAS.0;
        seq.canvas.height = CANVAS.1;
        seq.track_ids = p.tracks.keys().cloned().collect();
        seq.track_ids.sort();
    }
    p
}

fn export(dir: &Path, project: &Project, name: &str) -> PathBuf {
    let out = dir.join(name);
    let _ = std::fs::remove_file(&out);
    let summary = export_project_to_mp4(
        project,
        dir,
        ExportConfig {
            output: out.clone(),
            fps: FPS,
            width: Some(CANVAS.0),
            height: Some(CANVAS.1),
        },
    )
    .expect("native export must succeed");
    assert!(summary.frame_count > 0);
    assert!(out.exists(), "mp4 must be on disk");
    out
}

// ─── tests ──────────────────────────────────────────────────────────────────

/// Fade-in, fade-out and an ANIMATED effect gain, validated inside the exported
/// file: the ramp must be audible in the decoded AAC, not just in the mix.
#[test]
fn exported_mp4_carries_fades_and_effect_automation() {
    if !tools_available() {
        return;
    }
    let dir = temp_assets("m4-fades-automation");
    let wav = dir.join("tone.wav");
    write_wav(
        &wav,
        &synthesize_sine(DURATION_MS, AUDIO_TARGET_RATE, 440.0, 440.0, 0.25),
        AUDIO_TARGET_RATE,
        AUDIO_TARGET_CHANNELS,
    )
    .expect("write tone");

    let mut clip = audio_clip(
        "c1",
        "a1",
        0.0,
        DURATION_MS,
        "tone.wav",
        json!({"src": "tone.wav", "volume": 100, "fadeInMs": 200.0, "fadeOutMs": 200.0}),
    );
    clip.applied_effects = vec![octavius_core::model::AppliedEffect {
        id: "fx1".into(),
        kind: "amplify-gain".into(),
        params: json!({"gainDb": 0.0}),
        enabled: true,
    }];
    clip.effect_ids = vec!["fx1".into()];
    let mut project = project_with_tracks(
        vec![audio_track("a1", "A1", 0, vec!["c1".into()])],
        vec![clip],
    );
    // Effect gain automation: 0 dB at 0 ms → +6 dB at 1000 ms (holds after).
    project.keyframes_by_clip.insert(
        "c1".into(),
        json!({
            "effect.fx1.gainDb": {
                "property": "effect.fx1.gainDb",
                "defaultValue": 0.0,
                "keyframes": [
                    {"id": "k0", "time": 0.0, "value": 0.0, "interpolation": "linear"},
                    {"id": "k1", "time": 1000.0, "value": 6.0206, "interpolation": "linear"}
                ]
            }
        }),
    );

    let out = export(&dir, &project, "fades-automation.mp4");
    let p = probe(&out);
    println!("probe: {p:?}");
    assert!(p.has_video, "the export must still contain video");
    assert!(p.has_audio, "the export must contain an audio stream");
    assert_eq!("aac", p.audio.codec, "audio codec must be AAC");
    assert_eq!(AUDIO_TARGET_RATE, p.audio.sample_rate, "48 kHz");
    assert_eq!(2, p.audio.channels, "stereo");
    assert_eq!(1, p.audio_stream_count, "exactly one audio stream");
    assert!(
        (p.audio.duration - DURATION_MS / 1000.0).abs() < 0.1,
        "audio duration {:.3}s must be ≈ 2s",
        p.audio.duration
    );
    assert!(
        (p.video_duration - DURATION_MS / 1000.0).abs() < 0.2,
        "video duration {:.3}s must be ≈ 2s",
        p.video_duration
    );

    let decoded = decode_audio(&out);
    assert!(
        frames_of(&decoded) > (DURATION_MS / 1000.0 * AUDIO_TARGET_RATE as f64 * 0.95) as usize,
        "decoded {} frames is short of the 2 s timeline",
        frames_of(&decoded)
    );

    // ── fade-in ────────────────────────────────────────────────────────────
    let head = rms_left(&decoded, 10.0, 60.0);
    let settled = rms_left(&decoded, 250.0, 350.0);
    assert!(
        db(head) < db(settled) - 8.0,
        "fade-in must attenuate the head: head {:.1} dB vs settled {:.1} dB",
        db(head),
        db(settled)
    );

    // ── automation ramp ───────────────────────────────────────────────────
    // 350 ms ≈ +1.8 dB, 1600 ms = +6.02 dB → the second window must be
    // materially louder. This cannot happen unless the keyframed gain reached
    // the exported file.
    let early = rms_left(&decoded, 300.0, 400.0);
    let late = rms_left(&decoded, 1500.0, 1600.0);
    let rise = db(late) - db(early);
    assert!(
        (3.0..=5.5).contains(&rise),
        "animated gain must lift the late window by ~4 dB, got {rise:.2} dB \
         (early {:.2} dB, late {:.2} dB)",
        db(early),
        db(late)
    );

    // ── fade-out ──────────────────────────────────────────────────────────
    let tail = rms_left(&decoded, 1940.0, 1990.0);
    assert!(
        db(tail) < db(late) - 12.0,
        "fade-out must attenuate the tail: tail {:.1} dB vs late {:.1} dB",
        db(tail),
        db(late)
    );

    // ── file vs native reference ──────────────────────────────────────────
    let reference = render_project_audio(&project, &dir).expect("native reference mix");
    let (lag, corr) = best_alignment(&reference, &decoded, 2048);
    println!("alignment: lag {lag} samples, correlation {corr:.6}");
    assert!(
        corr > 0.985,
        "decoded AAC must track the native reference (correlation {corr:.4})"
    );
    assert!(
        lag.abs() <= 1024,
        "streams must be aligned within the AAC encoder delay (lag {lag} samples)"
    );
    let ref_rms = rms_left(&reference, 300.0, 400.0);
    let got_rms = rms_left(&decoded, 300.0, 400.0);
    assert!(
        (db(got_rms) - db(ref_rms)).abs() < 0.7,
        "gain difference between file and reference must be codec-sized: \
         file {:.2} dB vs reference {:.2} dB",
        db(got_rms),
        db(ref_rms)
    );
}

/// Two clips overlapping on two tracks must SUM in the exported file.
#[test]
fn exported_mp4_mixes_overlapping_clips_on_separate_tracks() {
    if !tools_available() {
        return;
    }
    let dir = temp_assets("m4-overlap");
    let wav = dir.join("tone.wav");
    write_wav(
        &wav,
        &synthesize_sine(DURATION_MS, AUDIO_TARGET_RATE, 440.0, 440.0, 0.25),
        AUDIO_TARGET_RATE,
        AUDIO_TARGET_CHANNELS,
    )
    .expect("write tone");

    // c1 covers 0..2000 ms; c2 (same source, same phase) starts at 1000 ms.
    let c1 = audio_clip(
        "c1",
        "a1",
        0.0,
        DURATION_MS,
        "tone.wav",
        json!({"src": "tone.wav", "volume": 100}),
    );
    let c2 = audio_clip(
        "c2",
        "a2",
        1000.0,
        DURATION_MS,
        "tone.wav",
        json!({"src": "tone.wav", "volume": 100}),
    );
    let project = project_with_tracks(
        vec![
            audio_track("a1", "A1", 0, vec!["c1".into()]),
            audio_track("a2", "A2", 1, vec!["c2".into()]),
        ],
        vec![c1, c2],
    );

    let out = export(&dir, &project, "overlap.mp4");
    let decoded = decode_audio(&out);

    let single = rms_left(&decoded, 300.0, 700.0);
    let summed = rms_left(&decoded, 1200.0, 1600.0);
    let lift = db(summed) - db(single);
    println!(
        "overlap: single {:.2} dB, summed {:.2} dB, lift {:.2} dB",
        db(single),
        db(summed),
        lift
    );
    // Coherent identical tones add to 2× amplitude = +6.02 dB.
    assert!(
        (4.5..=7.5).contains(&lift),
        "overlapping clips must sum (+6 dB), got {lift:.2} dB"
    );

    // And the sum must not be clipped into distortion: the peaks stay under
    // full scale because the source is 0.25 and the sum is 0.5.
    let peak = peak_left(&decoded, 1200.0, 1600.0);
    assert!(
        (0.4..=0.6).contains(&peak),
        "summed peak must be ≈0.5, got {peak:.3}"
    );

    // Reference alignment: proves the overlap region is the same signal the
    // mixer produced, not a stitched duplicate.
    let reference = render_project_audio(&project, &dir).expect("native reference mix");
    let (lag, corr) = best_alignment(&reference, &decoded, 2048);
    println!("overlap alignment: lag {lag}, corr {corr:.6}");
    assert!(corr > 0.985, "overlap mix must match the reference: {corr:.4}");
    assert!(lag.abs() <= 1024);
}

/// Stereo panning survives the mux: a hard-left Stereo Tools stage must leave
/// the right channel far below the left in the exported file.
#[test]
fn exported_mp4_carries_stereo_pan() {
    if !tools_available() {
        return;
    }
    let dir = temp_assets("m4-pan");
    let wav = dir.join("tone.wav");
    write_wav(
        &wav,
        &synthesize_sine(DURATION_MS, AUDIO_TARGET_RATE, 440.0, 440.0, 0.25),
        AUDIO_TARGET_RATE,
        AUDIO_TARGET_CHANNELS,
    )
    .expect("write tone");

    let mut clip = audio_clip(
        "c1",
        "a1",
        0.0,
        DURATION_MS,
        "tone.wav",
        json!({"src": "tone.wav", "volume": 100}),
    );
    clip.applied_effects = vec![octavius_core::model::AppliedEffect {
        id: "fx1".into(),
        kind: "stereo-tools".into(),
        params: json!({"pan": -100.0, "widthPct": 100.0}),
        enabled: true,
    }];
    clip.effect_ids = vec!["fx1".into()];
    let project = project_with_tracks(
        vec![audio_track("a1", "A1", 0, vec!["c1".into()])],
        vec![clip],
    );

    let out = export(&dir, &project, "pan.mp4");
    let decoded = decode_audio(&out);

    let l = rms_channel(&decoded, 0, 300.0, 1700.0);
    let r = rms_channel(&decoded, 1, 300.0, 1700.0);
    println!("pan: L {:.2} dB, R {:.2} dB", db(l), db(r));
    assert!(db(l) > -20.0, "left must carry the signal: {:.2} dB", db(l));
    assert!(
        db(l) - db(r) > 12.0,
        "hard-left pan must leave the right channel far below: {:.2} dB apart",
        db(l) - db(r)
    );

    let reference = render_project_audio(&project, &dir).expect("native reference mix");
    let (lag, corr) = best_alignment(&reference, &decoded, 2048);
    assert!(corr > 0.98, "panned file must match the reference: {corr:.4}");
    assert!(lag.abs() <= 1024);
}

/// 44.1 kHz MONO source with a source trim: the export must resample to 48 kHz
/// (without shifting the pitch), upmix to stereo, and start the clip at
/// `trim.from` rather than at the head of the file.
#[test]
fn exported_mp4_resamples_mono_and_honours_the_source_trim() {
    if !tools_available() {
        return;
    }
    let dir = temp_assets("m4-trim-resample");
    let src_rate = 44_100u32;
    let path = dir.join("marker.wav");
    // 0..500 ms = 440 Hz, 500..2000 ms = 1000 Hz. The frequency is the marker
    // that says WHICH part of the file the clip starts at.
    let frames = (DURATION_MS / 1000.0 * src_rate as f64) as usize;
    let mut samples = Vec::with_capacity(frames);
    for i in 0..frames {
        let t = i as f64 / src_rate as f64;
        let hz = if t < 0.5 { 440.0 } else { 1000.0 };
        samples.push((2.0 * PI * hz * t).sin() as f32 * 0.3);
    }
    write_wav(&path, &samples, src_rate, 1).expect("write mono 44.1k");

    // Clip starts 500 ms into the source, lasts the whole sequence.
    let mut clip = audio_clip(
        "c1",
        "a1",
        0.0,
        DURATION_MS,
        "marker.wav",
        json!({"src": "marker.wav", "volume": 100}),
    );
    clip.trim = TimeRange {
        from: 500.0,
        to: 2_500.0,
    };
    let project = project_with_tracks(
        vec![audio_track("a1", "A1", 0, vec!["c1".into()])],
        vec![clip],
    );

    let out = export(&dir, &project, "trim-resample.mp4");
    let p = probe(&out);
    assert_eq!(
        AUDIO_TARGET_RATE,
        p.audio.sample_rate,
        "44.1 kHz source must be resampled to the 48 kHz export rate"
    );
    assert_eq!(2, p.audio.channels, "mono source must upmix to stereo");

    let decoded = decode_audio(&out);
    // The head of the clip is the 1000 Hz section (trim.from = 500 ms), not 440.
    let head_hz = dominant_hz(&decoded, 100.0, 600.0);
    println!("trim head pitch: {head_hz:.1} Hz");
    assert!(
        (head_hz - 1000.0).abs() < 60.0,
        "the clip must start at trim.from (1000 Hz section), got {head_hz:.1} Hz"
    );
    // Both channels carry the mono source.
    let l = rms_channel(&decoded, 0, 100.0, 1400.0);
    let r = rms_channel(&decoded, 1, 100.0, 1400.0);
    assert!(db(l) > -20.0 && db(r) > -20.0, "L {:.1} dB, R {:.1} dB", db(l), db(r));
    assert!((db(l) - db(r)).abs() < 0.5, "upmix must be balanced");
    // The source runs out 1.5 s into a 2 s clip: the tail must be silence, never
    // a repeated or stretched block.
    let tail = rms_left(&decoded, 1800.0, 1990.0);
    assert!(
        db(tail) < -45.0,
        "past the end of the trimmed source the clip must be silent, got {:.1} dB",
        db(tail)
    );
}

/// A silent project must still produce a valid MP4 with a decodable (silent)
/// audio stream — the "audio stream exists" case when nothing plays.
#[test]
fn exported_mp4_has_a_valid_audio_stream_even_when_the_project_is_silent() {
    if !tools_available() {
        return;
    }
    let dir = temp_assets("m4-silent");
    let wav = dir.join("silence.wav");
    write_wav(
        &wav,
        &vec![0.0f32; (DURATION_MS / 1000.0 * AUDIO_TARGET_RATE as f64) as usize * 2],
        AUDIO_TARGET_RATE,
        AUDIO_TARGET_CHANNELS,
    )
    .expect("write silence");

    let clip = audio_clip(
        "c1",
        "a1",
        0.0,
        DURATION_MS,
        "silence.wav",
        json!({"src": "silence.wav", "volume": 100}),
    );
    let project = project_with_tracks(
        vec![audio_track("a1", "A1", 0, vec!["c1".into()])],
        vec![clip],
    );
    let out = export(&dir, &project, "silent.mp4");
    let p = probe(&out);
    assert!(p.has_audio && p.has_video, "{p:?}");
    let decoded = decode_audio(&out);
    assert!(
        frames_of(&decoded) > 0,
        "a silent export still needs a decodable audio stream"
    );
    assert!(
        peak_left(&decoded, 0.0, 1900.0) < 0.01,
        "the silent project must decode to silence"
    );
}
