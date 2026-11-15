//! Track-chain scope: post-mix per-track inserts, solo isolation, and
//! master-volume parity in the export mixer.
//!
//! The track chain runs AFTER every clip rack on the track has been mixed —
//! these tests lock that order in, plus the solo/mute isolation rules and
//! the `master_volume` multiply, all through the real `AudioMixer`.

use ner_audio::AudioMixer;
use ner_protocol::snapshot::{Effect, ExportClip, ExportTrack, ExportKeyframeTrack, Keyframe, TimeRange};
use serde_json::json;
use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static WAV_COUNTER: AtomicU64 = AtomicU64::new(0);

fn track(id: &str, order: u32, solo: bool, muted: bool, effects: Vec<Effect>) -> ExportTrack {
    ExportTrack {
        id: id.into(),
        track_type: "audio".into(),
        group: "audio".into(),
        name: id.into(),
        order,
        locked: false,
        muted,
        hidden: false,
        clip_ids: vec![],
        format: None,
        solo,
        effects,
    }
}

fn clip(id: &str, track_id: &str, src: &str) -> ExportClip {
    let mut details: HashMap<String, serde_json::Value> = HashMap::new();
    details.insert("src".into(), json!(src));
    details.insert("volume".into(), json!(1.0));
    ExportClip {
        id: id.into(),
        clip_type: "audio".into(),
        track_id: track_id.into(),
        name: "audio".into(),
        display: TimeRange { from: 0.0, to: 500.0 },
        trim: TimeRange { from: 0.0, to: 500.0 },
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

fn gain_effect(id: &str, gain_db: f64) -> Effect {
    let mut params = HashMap::new();
    params.insert("gainDb".into(), json!(gain_db));
    Effect {
        id: id.into(),
        kind: "amplify-gain".into(),
        params,
        enabled: true,
    }
}

fn write_pcm16_wav(dir: &Path, name: &str, seconds: f64, amplitude: f32) -> PathBuf {
    const RATE: u32 = 48000;
    const CHANNELS: u16 = 2;
    const BITS: u16 = 16;

    let frame_count = (seconds * RATE as f64) as u32;
    let data_len = (frame_count as usize) * CHANNELS as usize * 2;
    let byte_rate = RATE * CHANNELS as u32 * (BITS / 8) as u32;
    let block_align = CHANNELS * (BITS / 8);

    let mut buf = Vec::with_capacity(44 + data_len);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_len as u32).to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes());
    buf.extend_from_slice(&CHANNELS.to_le_bytes());
    buf.extend_from_slice(&RATE.to_le_bytes());
    buf.extend_from_slice(&byte_rate.to_le_bytes());
    buf.extend_from_slice(&block_align.to_le_bytes());
    buf.extend_from_slice(&BITS.to_le_bytes());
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
    let dir = std::env::temp_dir().join(format!("ner_track_chain_test_{}_{}", std::process::id(), n));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn base_snapshot(tracks: Vec<ExportTrack>, clips: Vec<ExportClip>) -> ner_protocol::snapshot::ExportSnapshot {
    ner_protocol::snapshot::ExportSnapshot {
        version: 2,
        evaluator_version: 2,
        scene_revision: 1,
        id: "t".into(),
        name: "t".into(),
        fps: 30.0,
        width: 64,
        height: 64,
        duration_ms: 500.0,
        start_frame: 0,
        end_frame: 15,
        total_frames: 15,
        background: Default::default(),
        tracks,
        clips,
        transitions: vec![],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: Default::default(),
        master_volume: 1.0,
    }
}

fn rms(samples: &[f32]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|s| (*s as f64) * (*s as f64)).sum();
    (sum / samples.len() as f64).sqrt()
}

#[test]
fn track_chain_boosts_only_its_track() {
    let dir = unique_temp_dir();
    let wav = write_pcm16_wav(&dir, "tone.wav", 0.4, 0.25);
    let src = wav.to_str().unwrap();

    let tracks = vec![
        track("a1", 0, true, false, vec![gain_effect("te-a1", 20.0)]),
        track("b1", 1, false, false, vec![]),
    ];
    let clips = vec![clip("ca1", "a1", src), clip("cb1", "b1", src)];
    let snapshot = base_snapshot(tracks, clips);

    let mix = AudioMixer::new(48000, 2)
        .render_audio(&snapshot, &dir)
        .expect("render");
    let with_chain = rms(&mix.samples);

    // Same render, chain removed — the boost must be gone entirely (both
    // tracks are audible under solo isolation only when soloed).
    let tracks_dry = vec![
        track("a1", 0, true, false, vec![]),
        track("b1", 1, false, false, vec![]),
    ];
    let clips = vec![clip("ca1", "a1", src), clip("cb1", "b1", src)];
    let dry = AudioMixer::new(48000, 2)
        .render_audio(&base_snapshot(tracks_dry, clips), &dir)
        .expect("render dry");
    let dry_rms = rms(&dry.samples);

    assert!(
        with_chain > dry_rms * 1.8,
        "track chain must boost the soloed track: with={with_chain} dry={dry_rms}"
    );
}

#[test]
fn solo_isolates_and_mute_wins_over_solo() {
    let dir = unique_temp_dir();
    let wav = write_pcm16_wav(&dir, "tone.wav", 0.4, 0.5);
    let src = wav.to_str().unwrap();

    // Both tracks play when nothing is soloed.
    let both = vec![
        track("a1", 0, false, false, vec![]),
        track("b1", 1, false, false, vec![]),
    ];
    let clips = vec![clip("ca1", "a1", src)];
    let both_mix = AudioMixer::new(48000, 2)
        .render_audio(&base_snapshot(both, clips.clone()), &dir)
        .expect("render both");
    assert!(rms(&both_mix.samples) > 0.01, "audible when no solos");

    // Soloing b1 renders b1 only; a1 contributes nothing.
    let solo_b1 = vec![
        track("a1", 0, false, false, vec![]),
        track("b1", 1, true, false, vec![]),
    ];
    let clips = vec![clip("ca1", "a1", src), clip("cb1", "b1", src)];
    let solo_mix = AudioMixer::new(48000, 2)
        .render_audio(&base_snapshot(solo_b1, clips.clone()), &dir)
        .expect("render solo");
    // Both clips play the same tone; only b1 audible → energy equals b1 alone.
    let solo_rms = rms(&solo_mix.samples);
    let a1_only = vec![
        track("a1", 0, true, false, vec![]),
        track("b1", 1, false, false, vec![]),
    ];
    let clips = vec![clip("ca1", "a1", src), clip("cb1", "b1", src)];
    let a1_mix = AudioMixer::new(48000, 2)
        .render_audio(&base_snapshot(a1_only, clips), &dir)
        .expect("render a1 solo");
    assert!(
        (solo_rms - rms(&a1_mix.samples)).abs() < solo_rms * 0.2,
        "soloing one of two identical tracks must equal a soloed single-track render (solo {solo_rms} vs a1 {b})",
        b = rms(&a1_mix.samples)
    );

    // Mute beats solo: soloed+muted a1 renders silence.
    let solo_mute = vec![
        track("a1", 0, true, true, vec![]),
        track("b1", 1, false, false, vec![]),
    ];
    let clips = vec![clip("ca1", "a1", src)];
    let muted_mix = AudioMixer::new(48000, 2)
        .render_audio(&base_snapshot(solo_mute, clips), &dir)
        .expect("render muted solo");
    assert!(
        rms(&muted_mix.samples) < 1e-4,
        "muted+soloed track must be silent, got {}",
        rms(&muted_mix.samples)
    );
}

#[test]
fn master_volume_scales_export_output() {
    let dir = unique_temp_dir();
    let wav = write_pcm16_wav(&dir, "tone.wav", 0.4, 0.5);
    let src = wav.to_str().unwrap();
    let clips = vec![clip("ca1", "a1", src)];

    let mut snap = base_snapshot(vec![track("a1", 0, false, false, vec![])], clips);
    snap.master_volume = 1.0;
    let full = AudioMixer::new(48000, 2).render_audio(&snap, &dir).expect("render full");
    snap.master_volume = 0.25;
    let quarter = AudioMixer::new(48000, 2).render_audio(&snap, &dir).expect("render quarter");

    let ratio = rms(&quarter.samples) / rms(&full.samples);
    assert!(
        (ratio - 0.25).abs() < 0.01,
        "master_volume 0.25 must quarter output, got ratio {ratio}"
    );
}

#[test]
fn track_chain_automation_param_evaluates_at_absolute_time() {
    let dir = unique_temp_dir();
    let wav = write_pcm16_wav(&dir, "tone.wav", 0.4, 0.25);
    let src = wav.to_str().unwrap();

    // Keyframed gainDb on the track chain: 0 dB → +20 dB linear over 400 ms.
    let mut keyframes = HashMap::new();
    keyframes.insert(
        "effect.te-auto.gainDb".to_string(),
        ExportKeyframeTrack {
            property: "effect.te-auto.gainDb".into(),
            keyframes: vec![
                Keyframe {
                    id: "k1".into(),
                    time: 0.0,
                    value: 0.0,
                    interpolation: "linear".into(),
                    handles: None,
                    outgoing_interpolation: None,
                    incoming_interpolation: None,
                    out_handle: None,
                    in_handle: None,
                    preset_id: None,
                    preset_params: None,
                },
                Keyframe {
                    id: "k2".into(),
                    time: 400.0,
                    value: 20.0,
                    interpolation: "linear".into(),
                    handles: None,
                    outgoing_interpolation: None,
                    incoming_interpolation: None,
                    out_handle: None,
                    in_handle: None,
                    preset_id: None,
                    preset_params: None,
                },
            ],
            default_value: 0.0,
            value_type_name: Some("number".into()),
        },
    );
    let mut by_clip = HashMap::new();
    by_clip.insert("track:a1".to_string(), keyframes);

    let mut snap = base_snapshot(
        vec![track("a1", 0, false, false, vec![gain_effect("te-auto", 0.0)])],
        vec![clip("ca1", "a1", src)],
    );
    snap.keyframes_by_clip = by_clip;

    let mix = AudioMixer::new(48000, 2)
        .render_audio(&snap, &dir)
        .expect("render automated track chain");
    // First fifth of the render must be quieter than the last fifth.
    let n = mix.samples.len() / 5;
    let early = rms(&mix.samples[..n]);
    let late = rms(&mix.samples[mix.samples.len() - n..]);
    assert!(
        late > early * 1.8,
        "track-chain automation must ramp the gain (early {early}, late {late})"
    );
}
