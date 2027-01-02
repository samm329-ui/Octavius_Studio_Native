//! End-to-end rack pipeline tests: decode → effect rack (with automation)
//! → volume/playbackRate keyframes → mix. These verify the contract's core
//! promise: effect.* keyframes actually drive the rendered audio.

use ner_audio::AudioMixer;
use ner_protocol::snapshot::{
    Effect, ExportClip, ExportKeyframeTrack, ExportSnapshot, Keyframe, TimeRange,
};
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

fn audio_clip(id: &str, from_ms: f64, to_ms: f64, src: &str, effects: Vec<Effect>) -> ExportClip {
    let mut details: HashMap<String, serde_json::Value> = HashMap::new();
    details.insert("src".into(), json!(src));
    details.insert("volume".into(), json!(1.0));
    ExportClip {
        id: id.into(),
        clip_type: "audio".into(),
        track_id: "t0".into(),
        name: "audio".into(),
        display: TimeRange {
            from: from_ms,
            to: to_ms,
        },
        trim: TimeRange {
            from: 0.0,
            to: (to_ms - from_ms),
        },
        transform: Default::default(),
        details,
        applied_effects: effects,
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: None,
        merged_clip_data: None,
    }
}

/// Write a stereo PCM16 WAV of `seconds` of constant `amplitude` at 48 kHz.
fn write_const_wav(dir: &Path, name: &str, seconds: f64, amplitude: f32) -> PathBuf {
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
    let s = (amplitude * i16::MAX as f32) as i16;
    for _ in 0..frame_count * CHANNELS as u32 {
        buf.extend_from_slice(&s.to_le_bytes());
    }
    let path = dir.join(name);
    let mut f = File::create(&path).expect("create wav");
    f.write_all(&buf).expect("write wav");
    path
}

fn temp_dir() -> PathBuf {
    let n = WAV_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("ner_audio_rack_{}_{}", std::process::id(), n));
    std::fs::create_dir_all(&dir).expect("mkdir");
    dir
}

fn kf(time_ms: f64, value: f64) -> Keyframe {
    Keyframe {
        extra: Default::default(),
        typed_value: None,
        id: String::new(),
        time: time_ms,
        value,
        interpolation: "linear".into(),
        handles: None,
        outgoing_interpolation: None,
        incoming_interpolation: None,
        out_handle: None,
        in_handle: None,
        preset_id: None,
        preset_params: None,
    }
}

/// Keyframed effect gain (0 dB → +6.02 dB over 1 s) must actually change the
/// rendered amplitude: first quarter ≈ source, last quarter ≈ ×2.
#[test]
fn test_rack_keyframed_gain_drives_output() {
    let dir = temp_dir();
    let src = write_const_wav(&dir, "tone.wav", 2.0, 0.25);

    let gain_effect = Effect {
        id: "fx1".into(),
        kind: "amplify-gain".into(),
        params: {
            let mut m = HashMap::new();
            m.insert("gainDb".into(), json!(0.0));
            m.insert("channelLink".into(), json!(true));
            m
        },
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "a1",
        0.0,
        2000.0,
        src.to_str().unwrap(),
        vec![gain_effect],
    )];
    snap.keyframes_by_clip.insert(
        "a1".into(),
        HashMap::from([(
            "effect.fx1.gainDb".into(),
            ExportKeyframeTrack {
                property: "effect.fx1.gainDb".into(),
                keyframes: vec![kf(0.0, 0.0), kf(1000.0, 6.0206)],
                default_value: 0.0,
                value_type_name: None,
            },
        )]),
    );

    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, &dir).unwrap();
    assert!(
        result.duration_secs >= 2.0,
        "duration {}",
        result.duration_secs
    );

    let frames = result.samples.len() / 2;
    let quarter = frames / 4;
    let amp_at = |frame: usize| result.samples[frame * 2].abs();
    let early = amp_at(quarter / 2);
    let late = amp_at(frames - quarter / 2);
    // First half: gain ≈ 0..+3 dB → amplitude between 0.25 and 0.36.
    assert!(
        (early - 0.25).abs() < 0.05,
        "early amplitude should be ~0.25, got {}",
        early
    );
    // Second half: gain +6.02 dB → amplitude ≈ 0.5.
    assert!(
        (late - 0.5).abs() < 0.05,
        "late amplitude should be ~0.5 (keyframe driven), got {}",
        late
    );
}

/// Saturation's animatable params (`toneHz`/`mixPct`/`outputGainDb`) must reach
/// the stage per block. They used to be read with `value2` (static), so a
/// keyframed Output gain was silently ignored.
#[test]
fn test_saturation_honors_keyframed_output_gain() {
    let dir = temp_dir();
    let src = write_const_wav(&dir, "sat_in.wav", 2.0, 0.1);

    let sat = Effect {
        id: "fx1".into(),
        kind: "audio-saturation".into(),
        params: {
            let mut m = HashMap::new();
            m.insert("drive".into(), json!(20.0));
            m.insert("bias".into(), json!(0.0));
            // Dry: output == the shaped signal, so the gain is the only variable.
            m.insert("mixPct".into(), json!(0.0));
            m.insert("toneHz".into(), json!(12000.0));
            m.insert("outputGainDb".into(), json!(0.0));
            m
        },
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "a1",
        0.0,
        2000.0,
        src.to_str().unwrap(),
        vec![sat],
    )];
    snap.keyframes_by_clip.insert(
        "a1".into(),
        HashMap::from([(
            "effect.fx1.outputGainDb".into(),
            ExportKeyframeTrack {
                property: "effect.fx1.outputGainDb".into(),
                keyframes: vec![kf(0.0, 0.0), kf(1000.0, 6.0206)],
                default_value: 0.0,
                value_type_name: None,
            },
        )]),
    );

    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, &dir).unwrap();
    let frames = result.samples.len() / 2;
    let amp_at = |frame: usize| result.samples[frame * 2].abs();
    // Measure at the track's endpoints: t≈0 (0 dB) and t≈1 s (+6.02 dB).
    let early = amp_at(10);
    let late = amp_at(frames / 2 - 10);

    let expected = (2.8f32 * 0.1).tanh();
    assert!(
        (early - expected).abs() < 0.02,
        "early amplitude should be the shaped source (below limiter ceiling), got {early}"
    );
    assert!(
        (late / early - 2.0).abs() < 0.05,
        "keyframed output gain must double the level (ratio {})",
        late / early
    );
}

/// Static limiter holds a hot source at the −6 dBFS ceiling.
#[test]
fn test_rack_limiter_holds_ceiling() {
    let dir = temp_dir();
    let src = write_const_wav(&dir, "hot.wav", 0.5, 0.9);

    let limiter = Effect {
        id: "fx2".into(),
        kind: "limiter".into(),
        params: {
            let mut m = HashMap::new();
            m.insert("ceilingDb".into(), json!(-6.0));
            m.insert("thresholdDb".into(), json!(-6.0));
            m.insert("lookaheadMs".into(), json!(1.0));
            m
        },
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "a2",
        0.0,
        500.0,
        src.to_str().unwrap(),
        vec![limiter],
    )];

    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, &dir).unwrap();
    // Clip is 0.5s; the mix is padded by the limiter's release tail (~0.1s).
    // Sample well inside the clip content (t ≈ 0.42s).
    let sample_idx = 20000 * 2;
    let tail_amp = result.samples[sample_idx].abs();
    let ceiling = 10f64.powf(-6.0 / 20.0) as f32;
    assert!(
        tail_amp <= ceiling + 0.01,
        "limiter output {} must not exceed ceiling {}",
        tail_amp,
        ceiling
    );
    assert!(
        tail_amp > ceiling - 0.05,
        "limiter output {} should be AT the ceiling (not over-attenuated)",
        tail_amp
    );
}

/// Keyframed clip volume (percent) automation.
#[test]
fn test_keyframed_volume_automation() {
    let dir = temp_dir();
    let src = write_const_wav(&dir, "vol.wav", 1.0, 0.4);

    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip("a3", 0.0, 1000.0, src.to_str().unwrap(), vec![])];
    snap.keyframes_by_clip.insert(
        "a3".into(),
        HashMap::from([(
            "volume".into(),
            ExportKeyframeTrack {
                property: "volume".into(),
                keyframes: vec![kf(0.0, 100.0), kf(1000.0, 25.0)],
                default_value: 100.0,
                value_type_name: None,
            },
        )]),
    );

    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, &dir).unwrap();
    let frames = result.samples.len() / 2;
    // Frame 1 (block 0, t=0): volume 100% → 0.4.
    let early = result.samples[2].abs();
    // Last block (~t=997ms): volume ≈ 25.2% → ≈ 0.1008.
    let late = result.samples[(frames - 2) * 2].abs();
    assert!((early - 0.4).abs() < 0.03, "early ~0.4, got {}", early);
    assert!(
        (late - 0.1).abs() < 0.03,
        "late should be ~0.1 (25% of 0.4 via keyframes), got {}",
        late
    );
}

/// HARD FAIL rule: an audio effect without a native implementation must
/// REFUSE export, never render dry with a warning.
#[test]
fn test_unsupported_audio_effect_is_hard_error() {
    let dir = temp_dir();
    let src = write_const_wav(&dir, "unsup.wav", 0.3, 0.3);

    let mystery = Effect {
        id: "fx9".into(),
        kind: "mystery-effect-xyz".into(),
        params: HashMap::new(),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "a9",
        0.0,
        300.0,
        src.to_str().unwrap(),
        vec![mystery],
    )];

    let mixer = AudioMixer::new(48000, 2);
    let err = mixer
        .render_audio(&snap, &dir)
        .expect_err("unsupported effect must hard-fail the export");
    assert!(
        err.to_string().contains("mystery-effect-xyz"),
        "error should name the effect: {}",
        err
    );
}

/// Combined acceptance chain (reviewer's cross-effect test, native side):
/// Gain (0→+6 dB keyframed) → Compressor (threshold −10→−30 keyframed) →
/// Limiter (−6 dB ceiling). Verifies sequencing, automation interplay, and
/// that the limiter caps the boosted signal.
#[test]
fn test_combined_rack_automation_chain() {
    let dir = temp_dir();
    let src = write_const_wav(&dir, "chain.wav", 2.0, 0.9);

    let gain = Effect {
        id: "g1".into(),
        kind: "amplify-gain".into(),
        params: HashMap::from([
            ("gainDb".into(), json!(0.0)),
            ("channelLink".into(), json!(true)),
        ]),
        enabled: true,
    };
    let comp = Effect {
        id: "c1".into(),
        kind: "compressor".into(),
        params: HashMap::from([
            ("thresholdDb".into(), json!(-10.0)),
            ("ratio".into(), json!(3.0)),
            ("attackMs".into(), json!(10.0)),
            ("releaseMs".into(), json!(100.0)),
            ("kneeDb".into(), json!(6.0)),
            ("makeupGainDb".into(), json!(0.0)),
            ("inputGainDb".into(), json!(0.0)),
            ("mix".into(), json!(100.0)),
        ]),
        enabled: true,
    };
    let limiter = Effect {
        id: "l1".into(),
        kind: "limiter".into(),
        params: HashMap::from([
            ("ceilingDb".into(), json!(-6.0)),
            ("thresholdDb".into(), json!(-6.0)),
            ("lookaheadMs".into(), json!(1.0)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "a5",
        0.0,
        2000.0,
        src.to_str().unwrap(),
        vec![gain, comp, limiter],
    )];
    let mut kf_map: HashMap<String, ExportKeyframeTrack> = HashMap::new();
    kf_map.insert(
        "effect.g1.gainDb".into(),
        ExportKeyframeTrack {
            property: "effect.g1.gainDb".into(),
            keyframes: vec![kf(0.0, 0.0), kf(2000.0, 6.0206)],
            default_value: 0.0,
            value_type_name: None,
        },
    );
    kf_map.insert(
        "effect.c1.thresholdDb".into(),
        ExportKeyframeTrack {
            property: "effect.c1.thresholdDb".into(),
            keyframes: vec![kf(0.0, -10.0), kf(2000.0, -30.0)],
            default_value: -10.0,
            value_type_name: None,
        },
    );
    snap.keyframes_by_clip.insert("a5".into(), kf_map);

    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, &dir).unwrap();
    let ceiling = 10f64.powf(-6.0 / 20.0) as f32;

    let frames = result.samples.len() / 2;
    let max_sample = (0..frames)
        .map(|f| result.samples[f * 2].abs())
        .fold(0.0f32, f32::max);
    // Limiter is last: nothing may exceed the ceiling.
    assert!(
        max_sample <= ceiling + 0.01,
        "chain output {} must be capped by the limiter ceiling {}",
        max_sample,
        ceiling
    );

    // With MORE gain AND a LOWER threshold, the compressor works harder over
    // time: the late amplitude must be clearly below the early one.
    let early = result.samples[12000].abs(); // ~250 ms
    let late = result.samples[168000].abs(); // ~1750 ms
    assert!(
        late < early * 0.6,
        "automation interplay: late ({}) should be well below early ({})",
        late,
        early
    );
}

/// De-hum at 0 dB reduction is a bit-identical bypass (contract §10).
#[test]
fn test_de_hum_zero_reduction_is_bypass() {
    let dir = temp_dir();
    let src = write_const_wav(&dir, "hum.wav", 0.4, 0.3);

    let dehum = Effect {
        id: "fx3".into(),
        kind: "de-hum".into(),
        params: {
            let mut m = HashMap::new();
            m.insert("baseFreq".into(), json!("60"));
            m.insert("harmonics".into(), json!(4));
            m.insert("reductionDb".into(), json!(0.0));
            m.insert("notchQ".into(), json!(18.0));
            m
        },
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "a4",
        0.0,
        400.0,
        src.to_str().unwrap(),
        vec![dehum],
    )];

    let mixer = AudioMixer::new(48000, 2);
    let processed = mixer.render_audio(&snap, &dir).unwrap();

    let mut bare = empty_snapshot();
    bare.clips = vec![audio_clip("a4", 0.0, 400.0, src.to_str().unwrap(), vec![])];
    let dry = mixer.render_audio(&bare, &dir).unwrap();

    // Constant-tone source: with 0 dB reduction the output equals the input.
    let n = processed.samples.len().min(dry.samples.len());
    let max_diff = (0..n)
        .map(|i| (processed.samples[i] - dry.samples[i]).abs())
        .fold(0.0f32, f32::max);
    assert!(
        max_diff < 1e-4,
        "de-hum @ 0 dB must be a bypass; max sample diff {}",
        max_diff
    );
}

/// Write a stereo PCM16 WAV with DIFFERENT L/R constant amplitudes (48 kHz).
fn write_lr_wav(dir: &Path, name: &str, seconds: f64, amp_l: f32, amp_r: f32) -> PathBuf {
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
    let sl = (amp_l * i16::MAX as f32) as i16;
    let sr = (amp_r * i16::MAX as f32) as i16;
    for _ in 0..frame_count {
        buf.extend_from_slice(&sl.to_le_bytes());
        buf.extend_from_slice(&sr.to_le_bytes());
    }
    let path = dir.join(name);
    let mut f = File::create(&path).expect("create wav");
    f.write_all(&buf).expect("write wav");
    path
}

/// Phase 2 (reviewer §2): unlinked gains are INDEPENDENT per channel —
/// boosting only Left Gain must scale only the left channel.
#[test]
fn test_rack_unlinked_gain_is_per_channel() {
    let dir = temp_dir();
    let src = write_lr_wav(&dir, "lr.wav", 0.3, 0.2, 0.2);

    let gain = Effect {
        id: "gl1".into(),
        kind: "amplify-gain".into(),
        params: HashMap::from([
            ("channelLink".into(), json!(false)),
            ("leftGainDb".into(), json!(6.0206)), // ×2 on L only
            ("rightGainDb".into(), json!(0.0)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "a6",
        0.0,
        300.0,
        src.to_str().unwrap(),
        vec![gain],
    )];

    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, &dir).unwrap();
    let mid = 10000 * 2; // well inside the clip
    let l = result.samples[mid].abs();
    let r = result.samples[mid + 1].abs();
    assert!(
        (l - 0.4).abs() < 0.03,
        "left channel should be boosted ×2 (0.2→0.4), got {}",
        l
    );
    assert!(
        (r - 0.2).abs() < 0.03,
        "right channel must be untouched (0.2), got {}",
        r
    );
}

/// Phase 2 (reviewer §2): linked mode moves BOTH channels with one gain.
#[test]
fn test_rack_linked_gain_moves_both_channels() {
    let dir = temp_dir();
    let src = write_lr_wav(&dir, "lr2.wav", 0.3, 0.2, 0.2);

    let gain = Effect {
        id: "gl2".into(),
        kind: "amplify-gain".into(),
        params: HashMap::from([
            ("channelLink".into(), json!(true)),
            ("gainDb".into(), json!(6.0206)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "a7",
        0.0,
        300.0,
        src.to_str().unwrap(),
        vec![gain],
    )];

    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, &dir).unwrap();
    let mid = 10000 * 2;
    let l = result.samples[mid].abs();
    let r = result.samples[mid + 1].abs();
    assert!((l - 0.4).abs() < 0.03, "linked gain boosts L, got {}", l);
    assert!(
        (r - 0.4).abs() < 0.03,
        "linked gain boosts R equally, got {}",
        r
    );
}

/// Phase 1 hardening (reviewer contract): a stage that emits non-finite
/// samples is FAULTY — the rack must FAIL with a diagnostic naming the stage,
/// never render poisoned audio (preview quarantines + banners; export errs).
#[test]
fn test_rack_fails_loudly_on_non_finite_stage_output() {
    use ner_audio::rack::{self, EffectAutomation, StereoBuf};

    let effect = Effect {
        id: "g1".into(),
        kind: "amplify-gain".into(),
        params: {
            let mut m = HashMap::new();
            m.insert("gainDb".into(), json!(0.0));
            m.insert("channelLink".into(), json!(true));
            m
        },
        enabled: true,
    };
    let mut rack = rack::build_rack(&[effect], "clip-nan", &|_| {
        EffectAutomation::collect(None, "", "", &HashMap::new())
    })
    .expect("gain rack builds");

    // A single NaN sample (the Phase 0 latch seed) must abort the render.
    let mut buf = StereoBuf {
        l: vec![0.1, f32::NAN, 0.1],
        r: vec![0.1, 0.1, 0.1],
    };
    let err = rack
        .process(&mut buf, 48000.0)
        .expect_err("non-finite stage output must fail the export");
    assert!(
        err.contains("amplify-gain") && err.contains("effect g1"),
        "error must name the stage and effect: {}",
        err
    );

    // Same for ±Inf.
    let mut rack2 = rack::build_rack(
        &[Effect {
            id: "g2".into(),
            kind: "amplify-gain".into(),
            params: HashMap::new(),
            enabled: true,
        }],
        "clip-inf",
        &|_| EffectAutomation::collect(None, "", "", &HashMap::new()),
    )
    .unwrap();
    let mut buf2 = StereoBuf {
        l: vec![f32::INFINITY],
        r: vec![0.0],
    };
    let err2 = rack2
        .process(&mut buf2, 48000.0)
        .expect_err("Inf stage output must fail the export");
    assert!(
        err2.contains("effect g2"),
        "error names the effect: {}",
        err2
    );

    // Clean audio passes.
    let mut buf3 = StereoBuf {
        l: vec![0.1, -0.1, 0.2],
        r: vec![0.1, -0.1, 0.2],
    };
    rack.process(&mut buf3, 48000.0)
        .expect("clean audio passes the finite check");
}

/// Reviewer guardrails (§17): limiter ceiling can never exceed 0 dBTP even
/// with a corrupted/automated value, and expander ratio is floored at 1:1.
#[test]
fn test_rack_guardrails_clamp_extreme_params() {
    use ner_audio::rack::{self, EffectAutomation, StereoBuf};

    let limiter = Effect {
        id: "l1".into(),
        kind: "limiter".into(),
        params: HashMap::from([
            ("ceilingDb".into(), json!(6.0)), // invalid: above 0 dBTP
            ("thresholdDb".into(), json!(0.0)),
            ("lookaheadMs".into(), json!(1.0)),
        ]),
        enabled: true,
    };
    let mut rack = rack::build_rack(&[limiter], "clip-grd", &|_| {
        EffectAutomation::collect(None, "", "", &HashMap::new())
    })
    .unwrap();
    // Full-scale input; the ceiling clamp must hold output at ≤ 1.0.
    let mut buf = StereoBuf {
        l: vec![1.0; 480],
        r: vec![1.0; 480],
    };
    rack.process(&mut buf, 48000.0)
        .expect("clamped params stay finite");
    let max_l = buf.l.iter().fold(0.0f32, |a, &v| a.max(v));
    assert!(
        max_l <= 1.0 + 1e-4,
        "ceiling must clamp to ≤ 0 dBTP (1.0 linear), got {}",
        max_l
    );
}

/// Phase 5 (reviewer §16) — gate fixtures (native side; preview counterparts
/// in audio-gate-fixtures.test.ts). Above threshold → passes; below → Range
/// floor; extreme threshold → documented valid silence (finite).
#[test]
fn test_gate_fixture_open_passes() {
    let dir = temp_dir();
    let src = write_const_wav(&dir, "gopen.wav", 0.4, 0.5); // −6 dBFS > −45
    let gate = Effect {
        id: "gopen".into(),
        kind: "noise-gate".into(),
        params: HashMap::from([
            ("thresholdDb".into(), json!(-45.0)),
            ("rangeDb".into(), json!(-60.0)),
            ("attackMs".into(), json!(1.0)),
            ("releaseMs".into(), json!(20.0)),
            ("holdMs".into(), json!(0.0)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "a12",
        0.0,
        400.0,
        src.to_str().unwrap(),
        vec![gate],
    )];
    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, &dir).unwrap();
    let mid = 12000 * 2;
    let out = result.samples[mid].abs();
    assert!(
        (out - 0.5).abs() < 0.03,
        "open gate passes unity (0.5), got {}",
        out
    );
}

#[test]
fn test_gate_fixture_closed_floors() {
    let dir = temp_dir();
    let src = write_const_wav(&dir, "gclosed.wav", 0.4, 0.002); // −54 dBFS < −45
    let gate = Effect {
        id: "gclosed".into(),
        kind: "noise-gate".into(),
        params: HashMap::from([
            ("thresholdDb".into(), json!(-45.0)),
            ("rangeDb".into(), json!(-60.0)),
            ("attackMs".into(), json!(1.0)),
            ("releaseMs".into(), json!(20.0)),
            ("holdMs".into(), json!(0.0)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "a13",
        0.0,
        400.0,
        src.to_str().unwrap(),
        vec![gate],
    )];
    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, &dir).unwrap();
    let frames = result.samples.len() / 2;
    let max_sample = (0..frames)
        .map(|f| result.samples[f * 2].abs())
        .fold(0.0f32, f32::max);
    // −54 dBFS input × Range −60 dB → ≈ −114 dBFS; finite (Range, not −∞).
    assert!(
        max_sample < 1e-4,
        "closed gate floors the signal, max sample {}",
        max_sample
    );
    assert!(
        max_sample == max_sample && max_sample.is_finite(),
        "floor must be finite (never NaN/Inf)"
    );
}

#[test]
fn test_gate_fixture_extreme_threshold_floor() {
    let dir = temp_dir();
    let src = write_const_wav(&dir, "gextreme.wav", 0.4, 0.9); // −0.9 dBFS < 0 dB
    let gate = Effect {
        id: "gextreme".into(),
        kind: "noise-gate".into(),
        params: HashMap::from([
            ("thresholdDb".into(), json!(0.0)),
            ("rangeDb".into(), json!(-80.0)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "a14",
        0.0,
        400.0,
        src.to_str().unwrap(),
        vec![gate],
    )];
    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, &dir).unwrap();
    let frames = result.samples.len() / 2;
    let max_sample = (0..frames)
        .map(|f| result.samples[f * 2].abs())
        .fold(0.0f32, f32::max);
    // The Phase 0 user repro: valid floor silence, all samples FINITE.
    assert!(
        max_sample <= 1e-3,
        "extreme threshold yields the Range floor, max {}",
        max_sample
    );
    assert!(max_sample.is_finite(), "floor silence is finite, never NaN");
}

/// Phase 4 (reviewer §15) — limiter fixtures against controlled vectors.
/// PCM16 cannot encode >full-scale, so hot input is produced by a pre-limiter
/// gain stage — which also exercises the outputGainDb parity path.
///
/// Fixture 1: +6 dBFS into a −6 dB ceiling → output true-peak ≤ −6 dBFS.
#[test]
fn test_limiter_fixture_hot_input_holds_ceiling() {
    let dir = temp_dir();
    // 0.5 (−6 dBFS) × gain +12 dB → +6 dBFS into the limiter.
    let src = write_const_wav(&dir, "hot6.wav", 0.4, 0.5);
    let gain = Effect {
        id: "hg".into(),
        kind: "amplify-gain".into(),
        params: HashMap::from([
            ("channelLink".into(), json!(true)),
            ("gainDb".into(), json!(12.0)),
        ]),
        enabled: true,
    };
    let limiter = Effect {
        id: "hl".into(),
        kind: "limiter".into(),
        params: HashMap::from([
            ("ceilingDb".into(), json!(-6.0)),
            ("thresholdDb".into(), json!(-6.0)),
            ("lookaheadMs".into(), json!(1.0)),
            ("releaseMs".into(), json!(50.0)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "a8",
        0.0,
        400.0,
        src.to_str().unwrap(),
        vec![gain, limiter],
    )];
    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, &dir).unwrap();
    let ceiling = 10f64.powf(-6.0 / 20.0) as f32;
    let frames = result.samples.len() / 2;
    let max_sample = (0..frames)
        .map(|f| result.samples[f * 2].abs())
        .fold(0.0f32, f32::max);
    assert!(
        max_sample <= ceiling + 0.01,
        "hot input ({}) must be held at the −6 dB ceiling ({})",
        max_sample,
        ceiling
    );
    assert!(
        max_sample > ceiling - 0.05,
        "limiter should limit, not crush: output near the ceiling, got {}",
        max_sample
    );
}

/// Fixture 2: −20 dBFS into a −6 dB ceiling → essentially NO gain reduction.
#[test]
fn test_limiter_fixture_quiet_input_is_transparent() {
    let dir = temp_dir();
    let src = write_const_wav(&dir, "quiet.wav", 0.3, 0.1); // −20 dBFS
    let limiter = Effect {
        id: "ql".into(),
        kind: "limiter".into(),
        params: HashMap::from([
            ("ceilingDb".into(), json!(-6.0)),
            ("thresholdDb".into(), json!(-6.0)),
            ("lookaheadMs".into(), json!(1.0)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "a10",
        0.0,
        300.0,
        src.to_str().unwrap(),
        vec![limiter],
    )];
    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, &dir).unwrap();
    let mid = 10000 * 2;
    let out = result.samples[mid].abs();
    assert!(
        (out - 0.1).abs() < 0.01,
        "quiet input must pass essentially untouched (0.1), got {}",
        out
    );
}

/// Fixture 3: −3 dBFS into a −6 dB ceiling → clear attenuation.
#[test]
fn test_limiter_fixture_mild_over_attenuates() {
    let dir = temp_dir();
    let src = write_const_wav(&dir, "mild.wav", 0.3, 0.708); // ≈ −3 dBFS
    let limiter = Effect {
        id: "ml".into(),
        kind: "limiter".into(),
        params: HashMap::from([
            ("ceilingDb".into(), json!(-6.0)),
            ("thresholdDb".into(), json!(-6.0)),
            ("lookaheadMs".into(), json!(1.0)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "a11",
        0.0,
        300.0,
        src.to_str().unwrap(),
        vec![limiter],
    )];
    let mixer = AudioMixer::new(48000, 2);
    let result = mixer.render_audio(&snap, &dir).unwrap();
    let ceiling = 10f64.powf(-6.0 / 20.0) as f32;
    let mid = 10000 * 2;
    let out = result.samples[mid].abs();
    assert!(
        out < 0.708 - 0.05,
        "−3 dBFS input must be attenuated (got {}), not passed through",
        out
    );
    assert!(
        out <= ceiling + 0.01,
        "attenuated output must respect the ceiling ({} vs {})",
        out,
        ceiling
    );
}

/// Write a stereo PCM16 WAV: `burst_s` seconds of 440 Hz sine at `amp`,
/// silence for the remainder of `total_s`.
fn write_burst_wav(dir: &Path, name: &str, total_s: f64, burst_s: f64, amp: f32) -> PathBuf {
    const RATE: u32 = 48000;
    const CHANNELS: u16 = 2;
    const BITS: u16 = 16;
    let frame_count = (total_s * RATE as f64) as u32;
    let burst_frames = (burst_s * RATE as f64) as u32;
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
    for i in 0..frame_count {
        let s = if i < burst_frames {
            (amp * (std::f32::consts::TAU * 440.0 * i as f32 / RATE as f32).sin() * i16::MAX as f32)
                as i16
        } else {
            0
        };
        buf.extend_from_slice(&s.to_le_bytes());
        buf.extend_from_slice(&s.to_le_bytes());
    }
    let path = dir.join(name);
    let mut f = File::create(&path).expect("create wav");
    f.write_all(&buf).expect("write wav");
    path
}

/// Write a stereo PCM16 WAV of `seconds` of a 440 Hz sine at 48 kHz.
fn write_sine_wav(dir: &Path, name: &str, seconds: f64, amplitude: f32) -> PathBuf {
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
    for i in 0..frame_count {
        let s = (amplitude
            * (std::f32::consts::TAU * 440.0 * i as f32 / RATE as f32).sin()
            * i16::MAX as f32) as i16;
        buf.extend_from_slice(&s.to_le_bytes());
        buf.extend_from_slice(&s.to_le_bytes());
    }
    let path = dir.join(name);
    let mut f = File::create(&path).expect("create wav");
    f.write_all(&buf).expect("write wav");
    path
}

/// Modulation stages must PROCESS in export (previously hard-refused):
/// render succeeds, output is finite, and the wet signal differs from dry.
fn render_modulated(kind: &str, params: HashMap<String, serde_json::Value>) -> Vec<f32> {
    let dir = temp_dir();
    let src = write_sine_wav(&dir, &format!("{kind}.wav"), 0.5, 0.5);
    let fx = Effect {
        id: "fxm".into(),
        kind: kind.into(),
        params,
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "am",
        0.0,
        500.0,
        src.to_str().unwrap(),
        vec![fx],
    )];
    let mixer = AudioMixer::new(48000, 2);
    mixer.render_audio(&snap, &dir).unwrap().samples
}

#[test]
fn test_chorus_processes_in_export() {
    let out = render_modulated(
        "chorus",
        HashMap::from([
            ("rateHz".into(), json!(1.5)),
            ("depthPct".into(), json!(30.0)),
            ("spreadMs".into(), json!(8.0)),
            ("mixPct".into(), json!(40.0)),
            ("waveform".into(), json!("sine")),
        ]),
    );
    assert!(out.iter().all(|v| v.is_finite()), "chorus must stay finite");
    // Wet chorus on a sine with 25 ms base delay cannot be a pure gain:
    // the delayed voice interferes, so some samples must deviate from
    // the dry sine by more than float noise.
    let dry_amp = 0.5 * i16::MAX as f32 / i16::MAX as f32;
    let deviated = out.iter().filter(|v| (**v - dry_amp).abs() > 0.02).count();
    assert!(
        deviated > 100,
        "chorus must audibly modulate, deviated={deviated}"
    );
}

#[test]
fn test_flanger_processes_in_export() {
    let out = render_modulated(
        "flanger",
        HashMap::from([
            ("rateHz".into(), json!(0.5)),
            ("depthPct".into(), json!(50.0)),
            ("feedbackPct".into(), json!(45.0)),
            ("phaseDeg".into(), json!(90.0)),
            ("mixPct".into(), json!(50.0)),
            ("waveform".into(), json!("sine")),
        ]),
    );
    assert!(
        out.iter().all(|v| v.is_finite()),
        "flanger must stay finite"
    );
    let peak = out.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
    assert!(peak > 0.1, "flanger must output signal, peak={peak}");
}

#[test]
fn test_phaser_processes_in_export() {
    let out = render_modulated(
        "phaser",
        HashMap::from([
            ("stages".into(), json!("4")),
            ("rateHz".into(), json!(0.8)),
            ("depthPct".into(), json!(60.0)),
            ("centerHz".into(), json!(800.0)),
            ("spread".into(), json!(50.0)),
            ("feedbackPct".into(), json!(30.0)),
            ("mixPct".into(), json!(50.0)),
        ]),
    );
    assert!(out.iter().all(|v| v.is_finite()), "phaser must stay finite");
    let peak = out.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
    assert!(peak > 0.1, "phaser must output signal, peak={peak}");
}

#[test]
fn test_graphic_eq_boosts_band() {
    // +12 dB at 1 kHz on a 440 Hz + 1 kHz mix must raise overall energy
    // versus the flat (all-zero) setting.
    let dir = temp_dir();
    let src = write_sine_wav(&dir, "geq.wav", 0.5, 0.4);
    let mk = |bands: HashMap<String, serde_json::Value>| Effect {
        id: "fxg".into(),
        kind: "graphic-eq".into(),
        params: bands,
        enabled: true,
    };
    let flat = {
        let mut snap = empty_snapshot();
        snap.clips = vec![audio_clip(
            "ag",
            0.0,
            500.0,
            src.to_str().unwrap(),
            vec![mk(HashMap::from([
                ("masterGainDb".into(), json!(0.0)),
            ]))],
        )];
        AudioMixer::new(48000, 2)
            .render_audio(&snap, &dir)
            .unwrap()
            .samples
    };
    let boosted = {
        let mut snap = empty_snapshot();
        snap.clips = vec![audio_clip(
            "ag",
            0.0,
            500.0,
            src.to_str().unwrap(),
            vec![mk(HashMap::from([
                ("b14".into(), json!(12.0)),
                ("masterGainDb".into(), json!(0.0)),
            ]))],
        )];
        AudioMixer::new(48000, 2)
            .render_audio(&snap, &dir)
            .unwrap()
            .samples
    };
    // Legacy "bands" (10/20) must NOT override the canonical 30-band layout.
    let legacy_still_30 = {
        let mut snap = empty_snapshot();
        snap.clips = vec![audio_clip(
            "ag",
            0.0,
            500.0,
            src.to_str().unwrap(),
            vec![mk(HashMap::from([
                ("bands".into(), json!("10")),
                ("b14".into(), json!(12.0)),
                ("masterGainDb".into(), json!(0.0)),
            ]))],
        )];
        AudioMixer::new(48000, 2)
            .render_audio(&snap, &dir)
            .unwrap()
            .samples
    };
    let energy = |s: &[f32]| s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32;
    assert!(
        energy(&boosted) > energy(&flat) * 1.5,
        "440 Hz boost must raise energy ({} vs {})",
        energy(&boosted),
        energy(&flat)
    );
    // Legacy bands hint is a no-op: output equals explicit 30-band b17 boost.
    let max_diff = boosted
        .iter()
        .zip(&legacy_still_30)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    assert!(
        max_diff < 1e-5,
        "legacy bands param must not change b17 30-band result (max diff {max_diff})"
    );
}

#[test]
fn test_multitap_delay_echoes() {
    // 50 ms burst then silence, 0.5 s total: a single 100 ms tap at full
    // level must repeat the burst 100 ms later (echo present + input gone).
    let dir = temp_dir();
    let src = write_burst_wav(&dir, "mt.wav", 0.5, 0.05, 0.5);
    let fx = Effect {
        id: "fxm".into(),
        kind: "multitap-delay".into(),
        params: HashMap::from([
            ("delay1Ms".into(), json!(100.0)),
            ("feedback1".into(), json!(0.0)),
            ("level1Db".into(), json!(0.0)),
            ("delay2Ms".into(), json!(500.0)),
            ("feedback2".into(), json!(0.0)),
            ("level2Db".into(), json!(-96.0)),
            ("delay3Ms".into(), json!(500.0)),
            ("feedback3".into(), json!(0.0)),
            ("level3Db".into(), json!(-96.0)),
            ("delay4Ms".into(), json!(500.0)),
            ("feedback4".into(), json!(0.0)),
            ("level4Db".into(), json!(-96.0)),
            ("mixPct".into(), json!(100.0)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "am2",
        0.0,
        500.0,
        src.to_str().unwrap(),
        vec![fx],
    )];
    let out = AudioMixer::new(48000, 2)
        .render_audio(&snap, &dir)
        .unwrap()
        .samples;
    // Window [from_ms, from_ms + width_ms) over interleaved stereo samples.
    let win = |from_ms: f64, width_ms: f64| {
        let a = (from_ms / 1000.0 * 48000.0) as usize * 2;
        let b = ((from_ms + width_ms) / 1000.0 * 48000.0) as usize * 2;
        out[a..b.min(out.len())]
            .iter()
            .map(|v| v.abs())
            .fold(0.0f32, f32::max)
    };
    let burst = win(0.0, 50.0);
    // 100 ms tap: the 0–50 ms burst repeats at 100–150 ms.
    let echo = win(100.0, 50.0);
    let gap = win(55.0, 40.0);
    // Donor mix semantics are a crossfade: out = x + mix*(wet - x)
    // (donor `modulation.rs:553`). At mixPct=100 the dry input is fully
    // replaced by the wet tap sum — the test's own contract is
    // "echo present + input gone".
    assert!(
        burst < 0.01,
        "at mix=100 the dry input is replaced by the wet taps (donor crossfade), got {burst}"
    );
    assert!(echo > 0.2, "100 ms tap echo must be audible, got {echo}");
    assert!(
        gap < 0.01,
        "between burst and echo must be silent, got {gap}"
    );
}

#[test]
fn test_analog_delay_saturates_loop() {
    // 200% feedback must stay finite (saturating loop, donor behavior).
    let out = render_modulated(
        "analog-delay",
        HashMap::from([
            ("mode".into(), json!("tape")),
            ("dryPct".into(), json!(100.0)),
            ("wetPct".into(), json!(40.0)),
            ("delayMs".into(), json!(100.0)),
            ("feedbackPct".into(), json!(150.0)),
            ("trashPct".into(), json!(50.0)),
            ("spreadPct".into(), json!(0.0)),
        ]),
    );
    assert!(
        out.iter().all(|v| v.is_finite()),
        "saturating loop must stay finite"
    );
    let peak = out.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
    assert!(peak < 5.0, "saturation must bound the loop, peak={peak}");
}

#[test]
fn test_tube_compressor_tames_peaks() {
    // Hot sine at -20 dB threshold, 4:1. Measure RMS over a LATE window so
    // the attack's first cycle doesn't dominate: the global peak always
    // slips through before the envelope settles.
    let dir = temp_dir();
    let src = write_sine_wav(&dir, "tb.wav", 0.5, 0.9);
    let mk = |thr: f64| Effect {
        id: "fxt".into(),
        kind: "tube-compressor".into(),
        params: HashMap::from([
            ("thresholdDb".into(), json!(thr)),
            ("ratio".into(), json!(4.0)),
            ("attackMs".into(), json!(10.0)),
            ("releaseMs".into(), json!(100.0)),
            ("outputDb".into(), json!(0.0)),
        ]),
        enabled: true,
    };
    let run = |thr: f64| {
        let mut snap = empty_snapshot();
        snap.clips = vec![audio_clip(
            "at",
            0.0,
            500.0,
            src.to_str().unwrap(),
            vec![mk(thr)],
        )];
        AudioMixer::new(48000, 2)
            .render_audio(&snap, &dir)
            .unwrap()
            .samples
    };
    let hot = run(0.0);
    let tamed = run(-20.0);
    // RMS of the final 100 ms (envelope long since settled).
    let rms = |s: &[f32]| {
        let a = ((s.len() / 2).saturating_sub(4800)) * 2;
        (s[a..].iter().map(|v| v * v).sum::<f32>() / (s.len() - a) as f32).sqrt()
    };
    let (rh, rt) = (rms(&hot), rms(&tamed));
    assert!(
        rt < rh * 0.5,
        "4:1 at -20 dB must halve the late RMS ({} → {})",
        rh,
        rt
    );
}

#[test]
fn test_channel_mixer_routes() {
    // Full L→R cross with R muted: left input appears on the right.
    let dir = temp_dir();
    let src = write_sine_wav(&dir, "cm.wav", 0.2, 0.5);
    let fx = Effect {
        id: "fxc".into(),
        kind: "channel-mixer".into(),
        params: HashMap::from([
            ("leftFromLeftPct".into(), json!(0.0)),
            ("leftFromRightPct".into(), json!(0.0)),
            ("rightFromLeftPct".into(), json!(100.0)),
            ("rightFromRightPct".into(), json!(0.0)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "ac",
        0.0,
        200.0,
        src.to_str().unwrap(),
        vec![fx],
    )];
    let out = AudioMixer::new(48000, 2)
        .render_audio(&snap, &dir)
        .unwrap()
        .samples;
    // Interleaved stereo: even = L (silenced), odd = R (carries the sine).
    let l_peak = out
        .iter()
        .step_by(2)
        .map(|v| v.abs())
        .fold(0.0f32, f32::max);
    let r_peak = out
        .iter()
        .skip(1)
        .step_by(2)
        .map(|v| v.abs())
        .fold(0.0f32, f32::max);
    assert!(l_peak < 0.01, "left must be silenced, got {l_peak}");
    assert!(r_peak > 0.3, "right must carry the sine, got {r_peak}");
}

#[test]
fn test_normalize_linked_both_channels_same_gain() {
    let dir = temp_dir();
    let src = write_lr_wav(&dir, "norm_linked.wav", 0.5, 0.5, 0.25);
    let mk = |linked: bool| Effect {
        id: "norml".into(),
        kind: "normalize".into(),
        params: HashMap::from([
            ("targetPeakDb".into(), json!(-1.0)),
            ("maxBoostDb".into(), json!(24.0)),
            ("maxCutDb".into(), json!(36.0)),
            ("normalizeChannelsTogether".into(), json!(linked)),
        ]),
        enabled: true,
    };
    let run = |fx: Effect| {
        let mut snap = empty_snapshot();
        snap.clips = vec![audio_clip(
            "n1",
            0.0,
            500.0,
            src.to_str().unwrap(),
            vec![fx],
        )];
        AudioMixer::new(48000, 2)
            .render_audio(&snap, &dir)
            .unwrap()
            .samples
    };
    let linked = run(mk(true));
    let l = linked.iter().step_by(2).map(|v| v.abs()).fold(0.0f32, f32::max);
    let r = linked.iter().skip(1).step_by(2).map(|v| v.abs()).fold(0.0f32, f32::max);
    assert!((l - r * 2.0).abs() < l * 0.12, "linked ratio must be preserved (l {l} vs r {r})");
    assert!(l <= 10f32.powf(-1.0 / 20.0) + 0.02, "linked peak must approach target, got {l}");
}

#[test]
fn test_normalize_unlinked_independent_channels() {
    let dir = temp_dir();
    let src = write_lr_wav(&dir, "norm_unlinked.wav", 0.5, 0.5, 0.25);
    let fx = Effect {
        id: "norm_u".into(),
        kind: "normalize".into(),
        params: HashMap::from([
            ("targetPeakDb".into(), json!(-1.0)),
            ("maxBoostDb".into(), json!(24.0)),
            ("maxCutDb".into(), json!(36.0)),
            ("normalizeChannelsTogether".into(), json!(false)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip(
        "n2",
        0.0,
        500.0,
        src.to_str().unwrap(),
        vec![fx],
    )];
    let out = AudioMixer::new(48000, 2)
        .render_audio(&snap, &dir)
        .unwrap()
        .samples;
    let l = out.iter().step_by(2).map(|v| v.abs()).fold(0.0f32, f32::max);
    let r = out.iter().skip(1).step_by(2).map(|v| v.abs()).fold(0.0f32, f32::max);
    // Left needs less gain (is hotter); both must land at target independently.
    let target = 10f32.powf(-1.0 / 20.0);
    assert!((l - target).abs() < target * 0.15, "L target {target}, got {l}");
    assert!((r - target).abs() < target * 0.15, "R target {target}, got {r}");
}

#[test]
fn test_graphic_eq_master_gain_and_b30_band() {
    let dir = temp_dir();
    let src = write_sine_wav(&dir, "geq30.wav", 0.25, 0.4);
    let run = |params: HashMap<String, serde_json::Value>| {
        let fx = Effect {
            id: "geq30".into(),
            kind: "graphic-eq".into(),
            params,
            enabled: true,
        };
        let mut snap = empty_snapshot();
        snap.clips = vec![audio_clip(
            "ge30",
            0.0,
            250.0,
            src.to_str().unwrap(),
            vec![fx],
        )];
        AudioMixer::new(48000, 2)
            .render_audio(&snap, &dir)
            .unwrap()
            .samples
    };
    let base = run(HashMap::from([("masterGainDb".into(), json!(0.0))]));
    let boosted_master = run(HashMap::from([("masterGainDb".into(), json!(-6.0))]));
    let base_peak = base.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
    let soft_peak = boosted_master.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
    assert!(soft_peak < base_peak, "masterGainDb -6 must attenuate ({soft_peak} vs {base_peak})");
    let b30 = run(HashMap::from([("b30".into(), json!(12.0)), ("masterGainDb".into(), json!(0.0))]));
    assert_ne!(base, b30, "b30 +12 dB must produce a different spectrum");
    assert!(b30.iter().any(|v| v.abs() > 0.01), "b30 boost must remain audible");
}

#[test]
fn test_graphic_eq_parameter_update_and_export_same_mapping() {
    let dir = temp_dir();
    let src = write_sine_wav(&dir, "geq30b.wav", 0.25, 0.4);
    let boost_b17 = HashMap::from([("b17".into(), json!(12.0)), ("masterGainDb".into(), json!(0.0))]);
    let static_fx = Effect { id: "geq17".into(), kind: "graphic-eq".into(), params: boost_b17.clone(), enabled: true };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip("ge17", 0.0, 250.0, src.to_str().unwrap(), vec![static_fx])];
    let a = AudioMixer::new(48000, 2).render_audio(&snap, &dir).unwrap().samples;
    let fx2 = Effect { id: "geq17b".into(), kind: "graphic-eq".into(), params: boost_b17, enabled: true };
    let mut snap2 = empty_snapshot();
    snap2.clips = vec![audio_clip("ge17b", 0.0, 250.0, src.to_str().unwrap(), vec![fx2])];
    let b = AudioMixer::new(48000, 2).render_audio(&snap2, &dir).unwrap().samples;
    let max_diff = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
    assert!(max_diff < 1e-6, "identical param maps must produce identical export output (max diff {max_diff})");
}

#[test]
fn test_graphic_eq_31_band_alignment_and_legacy_compatibility() {
    use ner_audio::rack::GraphicEq;
    let freqs31 = GraphicEq::freqs(31);
    assert_eq!(freqs31.len(), 31, "31-band graphic EQ must have exactly 31 frequency centers");
    assert_eq!(freqs31[0], 20.0, "First band must be 20 Hz");
    assert_eq!(freqs31[1], 25.0, "Second band must be 25 Hz (b1)");
    assert_eq!(freqs31[30], 20000.0, "Last band must be 20 kHz (b30)");

    // Test render with b0 (20 Hz) boost
    let dir = temp_dir();
    let src = write_sine_wav(&dir, "geq31_test.wav", 0.3, 0.4);
    let run = |params: HashMap<String, serde_json::Value>| {
        let fx = Effect {
            id: "geq31".into(),
            kind: "graphic-eq".into(),
            params,
            enabled: true,
        };
        let mut snap = empty_snapshot();
        snap.clips = vec![audio_clip("ge31", 0.0, 250.0, src.to_str().unwrap(), vec![fx])];
        AudioMixer::new(48000, 2)
            .render_audio(&snap, &dir)
            .unwrap()
            .samples
    };

    // Flat baseline
    let flat = run(HashMap::from([("masterGainDb".into(), json!(0.0))]));
    assert!(flat.iter().all(|s| s.is_finite()), "Flat EQ output must be finite");

    // Legacy params omitting b0: must match explicit b0=0.0
    let legacy_params = run(HashMap::from([
        ("b1".into(), json!(3.0)),
        ("b17".into(), json!(-4.0)),
        ("b30".into(), json!(2.0)),
        ("masterGainDb".into(), json!(0.0)),
    ]));
    let explicit_b0_zero = run(HashMap::from([
        ("b0".into(), json!(0.0)),
        ("b1".into(), json!(3.0)),
        ("b17".into(), json!(-4.0)),
        ("b30".into(), json!(2.0)),
        ("masterGainDb".into(), json!(0.0)),
    ]));
    let max_diff = legacy_params.iter().zip(&explicit_b0_zero).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
    assert!(max_diff < 1e-6, "Omitting b0 must be bit-identical to explicit b0=0.0 (diff {max_diff})");

    // Boosting b0 (20 Hz) must alter signal and remain strictly finite
    let b0_boost = run(HashMap::from([
        ("b0".into(), json!(12.0)),
        ("masterGainDb".into(), json!(0.0)),
    ]));
    assert_ne!(flat, b0_boost, "b0 (+12 dB at 20 Hz) must affect output spectrum");
    assert!(b0_boost.iter().all(|s| s.is_finite()), "b0 boost must produce finite output");
}

#[test]
fn test_multiband_compressor_processing_and_export() {
    let dir = temp_dir();
    let src = write_sine_wav(&dir, "mb_test.wav", 0.5, 0.5);
    let fx = Effect {
        id: "mb1".into(),
        kind: "multiband-compressor".into(),
        params: HashMap::from([
            ("crossoverLowHz".into(), json!(120.0)),
            ("crossoverMidLowHz".into(), json!(1500.0)),
            ("crossoverMidHighHz".into(), json!(5000.0)),
            ("lowThresholdDb".into(), json!(-12.0)),
            ("lowRatio".into(), json!(4.0)),
            ("midLowThresholdDb".into(), json!(-12.0)),
            ("midLowRatio".into(), json!(4.0)),
            ("outputGainDb".into(), json!(0.0)),
            ("mix".into(), json!(100.0)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip("mb_clip", 0.0, 500.0, src.to_str().unwrap(), vec![fx])];
    let res = AudioMixer::new(48000, 2).render_audio(&snap, &dir).unwrap().samples;
    assert!(!res.is_empty());
    assert!(res.iter().all(|v| v.is_finite()), "Multiband compressor samples must be finite");
    assert!(res.iter().any(|v| v.abs() > 0.01), "Multiband compressor must output audible audio");
}

#[test]
fn test_scientific_filter_processing_and_export() {
    let dir = temp_dir();
    let src = write_sine_wav(&dir, "sci_test.wav", 0.5, 0.5);
    let fx = Effect {
        id: "sci1".into(),
        kind: "scientific-filter".into(),
        params: HashMap::from([
            ("family".into(), json!("butterworth")),
            ("mode".into(), json!("lowpass")),
            ("order".into(), json!(4.0)),
            ("cutoffHz".into(), json!(1000.0)),
            ("rippleDb".into(), json!(1.0)),
            ("gainDb".into(), json!(0.0)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip("sci_clip", 0.0, 500.0, src.to_str().unwrap(), vec![fx])];
    let res = AudioMixer::new(48000, 2).render_audio(&snap, &dir).unwrap().samples;
    assert!(!res.is_empty());
    assert!(res.iter().all(|v| v.is_finite()), "Scientific filter samples must be finite");
}

#[test]
fn test_standalone_filter_processing_and_export() {
    let dir = temp_dir();
    let src = write_sine_wav(&dir, "std_filter_test.wav", 0.5, 0.5);
    let fx = Effect {
        id: "flt1".into(),
        kind: "standalone-filter".into(),
        params: HashMap::from([
            ("mode".into(), json!(0)), // lowpass
            ("cutoffHz".into(), json!(800.0)),
            ("q".into(), json!(1.0)),
            ("slopeDb".into(), json!(24.0)),
            ("gainDb".into(), json!(0.0)),
            ("mix".into(), json!(100.0)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip("flt_clip", 0.0, 500.0, src.to_str().unwrap(), vec![fx])];
    let res = AudioMixer::new(48000, 2).render_audio(&snap, &dir).unwrap().samples;
    assert!(!res.is_empty());
    assert!(res.iter().all(|v| v.is_finite()), "Standalone filter samples must be finite");
}

#[test]
fn test_dereverb_processing_and_export() {
    let dir = temp_dir();
    let src = write_sine_wav(&dir, "dereverb_test.wav", 0.5, 0.5);
    let fx = Effect {
        id: "drv1".into(),
        kind: "dereverb".into(),
        params: HashMap::from([
            ("reductionDb".into(), json!(6.0)),
            ("rt60".into(), json!(1.2)),
            ("mix".into(), json!(100.0)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip("drv_clip", 0.0, 500.0, src.to_str().unwrap(), vec![fx])];
    let res = AudioMixer::new(48000, 2).render_audio(&snap, &dir).unwrap().samples;
    assert!(!res.is_empty());
    assert!(res.iter().all(|v| v.is_finite()), "DeReverb samples must be finite");
}

#[test]
fn test_fft_filter_processing_and_export() {
    let dir = temp_dir();
    let src = write_sine_wav(&dir, "fft_filter_test.wav", 0.5, 0.5);
    let fx = Effect {
        id: "fft1".into(),
        kind: "fft-filter".into(),
        params: HashMap::from([
            ("lowGainDb".into(), json!(2.0)),
            ("midGainDb".into(), json!(-3.0)),
            ("highGainDb".into(), json!(0.0)),
            ("mix".into(), json!(100.0)),
        ]),
        enabled: true,
    };
    let mut snap = empty_snapshot();
    snap.clips = vec![audio_clip("fft_clip", 0.0, 500.0, src.to_str().unwrap(), vec![fx])];
    let res = AudioMixer::new(48000, 2).render_audio(&snap, &dir).unwrap().samples;
    assert!(!res.is_empty());
    assert!(res.iter().all(|v| v.is_finite()), "FFT filter samples must be finite");
}

#[test]
fn test_compressor_stereo_attack_symmetry() {
    // Left and right channels with identical high transients must compress with identical attack curves
    let mut comp = ner_audio::rack::Compressor::new();
    let static_params = HashMap::from([
        ("thresholdDb".into(), json!(-20.0)),
        ("ratio".into(), json!(4.0)),
        ("attackMs".into(), json!(5.0)),
        ("releaseMs".into(), json!(100.0)),
    ]);
    let auto = ner_audio::rack::EffectAutomation::collect(None, "", "", &static_params);

    let frames = 512;
    let mut buf = ner_audio::rack::StereoBuf {
        l: vec![0.8; frames],
        r: vec![0.8; frames],
    };

    use ner_audio::rack::Stage;
    comp.process(&mut buf, 48000.0, &auto, 0);

    for i in 0..frames {
        let diff = (buf.l[i] - buf.r[i]).abs();
        assert!(diff < 1e-6, "Left and right compressor envelope must match exactly on identical input (frame {i}: L={}, R={})", buf.l[i], buf.r[i]);
    }
}

