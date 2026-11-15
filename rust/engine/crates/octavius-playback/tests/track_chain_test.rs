//! Milestone: track-scope insert chains in the live native session.
//!
//! The track chain runs AFTER every clip rack on the track has been mixed.
//! These tests exercise the real `AudioSession` (Lane A / Lane B mix loop):
//! the chain must be audible, bypassable, solo-aware, and sample-identical
//! to the export mixer for a zero-latency chain.

use octavius_core::model::{
    create_empty_project, AppliedEffect, Clip, ClipType, Project, TimeRange, Track,
    TrackGroup, TrackType, Transform,
};
use octavius_playback::audio_chain::{render_project_audio, temp_assets, write_wav, synthesize_sine, AUDIO_TARGET_RATE};
use octavius_playback::audio_export::project_to_audio_snapshot;
use octavius_playback::audio_session::AudioSession;
use serde_json::json;
use std::path::PathBuf;

const DURATION_MS: f64 = 500.0;

fn tone_dir(prefix: &str) -> PathBuf {
    let dir = temp_assets(prefix);
    let samples = synthesize_sine(DURATION_MS, AUDIO_TARGET_RATE, 440.0, 440.0, 0.5);
    write_wav(&dir.join("tone.wav"), &samples, AUDIO_TARGET_RATE, 2).expect("write tone.wav");
    dir
}

fn audio_track(id: &str, order: i32) -> Track {
    Track {
        id: id.to_string(),
        track_type: TrackType::Audio,
        group: TrackGroup::Audio,
        name: id.to_string(),
        order,
        locked: false,
        muted: false,
        hidden: false,
        clip_ids: vec![],
        paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
    }
}

fn audio_clip(id: &str, track: &str, src: &str) -> Clip {
    Clip {
        id: id.to_string(),
        clip_type: ClipType::Audio,
        track_id: track.to_string(),
        asset_id: None,
        name: id.to_string(),
        display: TimeRange { from: 0.0, to: DURATION_MS },
        trim: TimeRange { from: 0.0, to: DURATION_MS },
        transform: Transform::default(),
        details: json!({ "src": src, "volume": 100.0 }),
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
        source_duration: Some(DURATION_MS),
        insertion_in: None,
        insertion_out: None,
    }
}

fn project_with_tone(dir: &std::path::Path, tracks: Vec<Track>, clips: Vec<Clip>) -> Project {
    let mut p = create_empty_project("track-chain");
    for t in tracks {
        p.tracks.insert(t.id.clone(), t);
    }
    for c in clips {
        p.tracks
            .get_mut(&c.track_id)
            .unwrap()
            .clip_ids
            .push(c.id.clone());
        p.clips.insert(c.id.clone(), c);
    }
    let _ = dir;
    p
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, &s| m.max(s.abs()))
}

fn rms(samples: &[f32]) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f64 = samples.iter().map(|s| (*s as f64) * (*s as f64)).sum();
    (sum / samples.len() as f64).sqrt()
}

#[test]
fn track_chain_applies_in_live_playback() {
    let dir = tone_dir("track-chain-live");
    let mut a1 = audio_track("a1", 0);
    a1.applied_effects = vec![AppliedEffect {
        id: "te1".into(),
        kind: "amplify-gain".into(),
        params: json!({ "gainDb": 20.0 }),
        enabled: true,
    }];
    let project = project_with_tone(&dir, vec![a1], vec![audio_clip("c1", "a1", "tone.wav")]);

    let mut boosted = AudioSession::create(&project, &dir).unwrap();
    boosted.play();
    let boosted_out = boosted.render_into(2, 24_000);
    assert!(
        peak(&boosted_out) > 1.5,
        "track chain must boost live output, got peak {}",
        peak(&boosted_out)
    );

    // The exact same chain, disabled: the session must stay at source level.
    let mut a1_off = audio_track("a1", 0);
    a1_off.applied_effects = vec![AppliedEffect {
        id: "te2".into(),
        kind: "amplify-gain".into(),
        params: json!({ "gainDb": 20.0 }),
        enabled: false,
    }];
    let dry = project_with_tone(&dir, vec![a1_off], vec![audio_clip("c1", "a1", "tone.wav")]);
    let mut plain = AudioSession::create(&dry, &dir).unwrap();
    plain.play();
    let plain_out = plain.render_into(2, 24_000);
    assert!(
        peak(&plain_out) < peak(&boosted_out) / 1.8,
        "disabled chain must not boost (boosted {} vs plain {})",
        peak(&boosted_out),
        peak(&plain_out)
    );
}

#[test]
fn track_chain_gain_only_is_bit_exact_with_export() {
    let dir = tone_dir("track-chain-parity");
    let mut a1 = audio_track("a1", 0);
    a1.applied_effects = vec![AppliedEffect {
        id: "te1".into(),
        kind: "amplify-gain".into(),
        params: json!({ "gainDb": 6.0 }),
        enabled: true,
    }];
    let project = project_with_tone(&dir, vec![a1], vec![audio_clip("c1", "a1", "tone.wav")]);

    let mut session = AudioSession::create(&project, &dir).unwrap();
    session.play();
    let session_out = session.render_into(2, 24_000);

    let mixed = render_project_audio(&project, &dir).expect("render audio");
    for (i, (a, b)) in mixed
        .iter()
        .zip(session_out.iter())
        .enumerate()
        .take(24_000 * 2)
    {
        assert!(
            (a - b).abs() <= 1e-6,
            "track chain parity sample {i}: {a} != {b}"
        );
    }
}

#[test]
fn solo_isolates_tracks_in_live_session() {
    let dir = tone_dir("track-chain-solo");
    let a1 = audio_track("a1", 0);
    let a2 = audio_track("a2", 1);
    let clips = vec![
        audio_clip("c1", "a1", "tone.wav"),
        audio_clip("c2", "a2", "tone.wav"),
    ];
    let both = project_with_tone(&dir, vec![a1, a2.clone()], clips.clone());
    let mut s_both = AudioSession::create(&both, &dir).unwrap();
    s_both.play();
    let both_out = s_both.render_into(2, 24_000);

    // Solo a2: c1 contributes nothing.
    let mut a1_s = audio_track("a1", 0);
    a1_s.solo = false;
    let mut a2_solo = audio_track("a2", 1);
    a2_solo.solo = true;
    let soloed = project_with_tone(&dir, vec![a1_s, a2_solo], clips);
    let mut s_solo = AudioSession::create(&soloed, &dir).unwrap();
    s_solo.play();
    let solo_out = s_solo.render_into(2, 24_000);

    let both_rms = rms(&both_out);
    let solo_rms = rms(&solo_out);
    assert!(
        both_rms > solo_rms * 1.5,
        "two audible identical tracks must out-energy one soloed track (both {both_rms:.4}, solo {solo_rms:.4})"
    );

    // Mute wins over solo: soloed but muted a2 → silence.
    let a1_m = audio_track("a1", 0);
    let mut a2_mute_solo = audio_track("a2", 1);
    a2_mute_solo.solo = true;
    a2_mute_solo.muted = true;
    let muted = project_with_tone(&dir, vec![a1_m, a2_mute_solo], vec![audio_clip("c1", "a1", "tone.wav")]);
    let mut s_muted = AudioSession::create(&muted, &dir).unwrap();
    s_muted.play();
    let muted_out = s_muted.render_into(2, 24_000);
    assert!(
        peak(&muted_out) < 1e-6,
        "a soloed but muted track must render silence"
    );
}

#[test]
fn track_chain_automation_ramps_live() {
    let dir = tone_dir("track-chain-auto");
    let mut a1 = audio_track("a1", 0);
    a1.applied_effects = vec![AppliedEffect {
        id: "te-auto".into(),
        kind: "amplify-gain".into(),
        params: json!({ "gainDb": 0.0 }),
        enabled: true,
    }];
    let mut project = project_with_tone(&dir, vec![a1], vec![audio_clip("c1", "a1", "tone.wav")]);
    project.keyframes_by_clip.insert(
        "track:a1".to_string(),
        json!({
            "effect.te-auto.gainDb": {
                "property": "effect.te-auto.gainDb",
                "defaultValue": 0.0,
                "keyframes": [
                    { "id": "k1", "time": 0.0, "value": 0.0, "interpolation": "linear" },
                    { "id": "k2", "time": 500.0, "value": 18.0, "interpolation": "linear" }
                ]
            }
        }),
    );

    let mut session = AudioSession::create(&project, &dir).unwrap();
    session.play();
    let out = session.render_into(2, 24_000);
    let n = out.len() / 5;
    let early = rms(&out[..n]);
    let late = rms(&out[out.len() - n..]);
    assert!(
        late > early * 1.8,
        "track-chain automation must ramp the live gain (early {early:.4}, late {late:.4})"
    );
}

#[test]
fn master_volume_scales_live_output() {
    let dir = tone_dir("master-vol");
    let a1 = audio_track("a1", 0);
    let clips = vec![audio_clip("c1", "a1", "tone.wav")];
    let mut project = project_with_tone(&dir, vec![a1], clips);
    project.master_volume = 1.0;
    let mut full = AudioSession::create(&project, &dir).unwrap();
    full.play();
    let full_out = full.render_into(2, 24_000);

    project.master_volume = 0.25;
    let mut quarter = AudioSession::create(&project, &dir).unwrap();
    quarter.play();
    let quarter_out = quarter.render_into(2, 24_000);

    let ratio = rms(&quarter_out) / rms(&full_out);
    assert!(
        (ratio - 0.25).abs() < 0.01,
        "master_volume 0.25 must quarter live output, got ratio {ratio}"
    );
}

#[test]
fn snapshot_effects_and_solo_round_trip() {
    let dir = tone_dir("track-chain-snapshot");
    let mut a1 = audio_track("a1", 0);
    a1.solo = true;
    a1.applied_effects = vec![AppliedEffect {
        id: "te1".into(),
        kind: "amplify-gain".into(),
        params: json!({ "gainDb": 3.0 }),
        enabled: true,
    }];
    let project = project_with_tone(&dir, vec![a1], vec![audio_clip("c1", "a1", "tone.wav")]);
    let snapshot = project_to_audio_snapshot(&project);
    let t = snapshot.tracks.iter().find(|t| t.id == "a1").unwrap();
    assert!(t.solo, "solo must flow into the session snapshot");
    assert_eq!(1, t.effects.len(), "track chain must flow into the session snapshot");
    assert_eq!("te1", t.effects[0].id);
}
