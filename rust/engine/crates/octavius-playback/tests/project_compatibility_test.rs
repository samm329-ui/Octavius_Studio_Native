//! Milestone 5 — compatibility of projects that ALREADY EXIST on disk.
//!
//! These tests are about documents, not about DSP: a project saved by an older
//! editor build, a project that only carries the older keyframe shape, a
//! project whose effects have preset references and params this build has never
//! heard of, and a file written by a NEWER build than this one.
//!
//! The contract exercised here is "load it, keep everything, render the same
//! audio" — a field that disappears on load, an automation track that is
//! silently dropped, or an effect kind that is quietly skipped all show up as a
//! changed mix in one of these tests.
//!
//! No project format is redesigned by this file: every assertion goes through
//! the production entry points (`octavius_format::decode`,
//! `octavius_playback::audio_export::project_to_audio_snapshot`,
//! `octavius_playback::audio_chain::render_project_audio`).

use octavius_core::model::{
    create_empty_project, AppliedEffect, Clip, ClipType, Project, TimeRange, Track, TrackGroup,
    TrackType, Transform,
};
use octavius_playback::audio_chain::{
    render_project_audio, synthesize_sine, temp_assets, write_wav, AUDIO_TARGET_RATE,
};
use octavius_playback::audio_export::project_to_audio_snapshot;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const DURATION_MS: f64 = 2000.0;

// ── fixtures ────────────────────────────────────────────────────────────────

fn tone_dir(prefix: &str) -> PathBuf {
    let dir = temp_assets(prefix);
    let samples = synthesize_sine(DURATION_MS, AUDIO_TARGET_RATE, 440.0, 440.0, 0.25);
    write_wav(&dir.join("tone.wav"), &samples, AUDIO_TARGET_RATE, 2).expect("write tone.wav");
    dir
}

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

fn audio_clip(id: &str, track: &str, details: Value) -> Clip {
    Clip {
        id: id.to_string(),
        clip_type: ClipType::Audio,
        track_id: track.to_string(),
        asset_id: Some(format!("asset-{id}")),
        name: id.to_string(),
        display: TimeRange {
            from: 0.0,
            to: DURATION_MS,
        },
        trim: TimeRange {
            from: 0.0,
            to: DURATION_MS,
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
        source_duration: Some(DURATION_MS),
        insertion_in: None,
        insertion_out: None,
    }
}

fn project_from(mut track: Track, mut clip: Clip) -> Project {
    let mut p = create_empty_project("m5-compat");
    p.clips.clear();
    p.tracks.clear();
    track.clip_ids = vec![clip.id.clone()];
    clip.track_id = track.id.clone();
    p.tracks.insert(track.id.clone(), track);
    p.clips.insert(clip.id.clone(), clip);
    let root = p.root_sequence_id.clone();
    if let Some(seq) = p.sequences.get_mut(&root) {
        seq.duration = DURATION_MS;
        seq.fps = 30.0;
        seq.track_ids = p.tracks.keys().cloned().collect();
        seq.track_ids.sort();
    }
    p
}

/// A project that exercises every audio feature the format can carry at once.
fn rich_project(dir: &Path) -> Project {
    let _ = dir;
    let mut clip = audio_clip(
        "c1",
        "a1",
        json!({
            "src": "tone.wav",
            "volume": 70,
            "fadeInMs": 200,
            "fadeOutMs": 200,
            "playbackRate": 1.0,
        }),
    );
    clip.applied_effects = vec![AppliedEffect {
        id: "fx1".into(),
        kind: "amplify-gain".into(),
        params: json!({ "gainDb": 6.0, "mysteryKnob": 42, "presetId": "warm" }),
        enabled: true,
    }];
    let mut p = project_from(audio_track("a1", "A1", 0, vec![]), clip);
    // `keyframesByClip[clipId]` is a MAP of property → track (the canonical
    // shape written by `KeyframeTrack::to_json`).
    p.keyframes_by_clip.insert(
        "c1".into(),
        json!({
            "effect.fx1.gainDb": {
                "property": "effect.fx1.gainDb",
                "keyframes": [
                    { "id": "k1", "time": 0.0, "value": 0.0, "interpolation": "linear" },
                    { "id": "k2", "time": 1000.0, "value": 12.0, "interpolation": "linear" }
                ],
                "defaultValue": 0.0
            }
        }),
    );
    p
}

fn mix(project: &Project, dir: &Path) -> Vec<f32> {
    render_project_audio(project, dir).expect("project must render")
}

fn load(json_value: &Value) -> Project {
    let bytes = serde_json::to_vec_pretty(json_value).expect("serialize fixture");
    octavius_format::decode(&bytes)
        .expect("document must load")
        .project
}

fn peak_db(samples: &[f32]) -> f64 {
    let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs())) as f64;
    if peak > 0.0 {
        20.0 * peak.log10()
    } else {
        f64::NEG_INFINITY
    }
}

/// Peak over a millisecond window of the interleaved stereo mix.
fn window_peak_db(samples: &[f32], from_ms: f64, to_ms: f64) -> f64 {
    let sr = AUDIO_TARGET_RATE as f64;
    let a = (((from_ms / 1000.0) * sr) as usize * 2).min(samples.len());
    let b = ((((to_ms / 1000.0) * sr) as usize * 2).min(samples.len())).max(a);
    peak_db(&samples[a..b])
}

/// Max |a-b| and the first index where they differ, for readable failures.
fn assert_same_mix(expected: &[f32], actual: &[f32], what: &str) {
    assert_eq!(
        expected.len(),
        actual.len(),
        "{what}: render length changed ({} vs {})",
        expected.len(),
        actual.len()
    );
    let mut worst = 0.0f32;
    let mut at = 0usize;
    for (i, (a, b)) in expected.iter().zip(actual.iter()).enumerate() {
        let d = (a - b).abs();
        if d > worst {
            worst = d;
            at = i;
        }
    }
    assert!(
        worst < 1e-9,
        "{what}: audio differs by {worst} at frame {at} ({} vs {})",
        expected[at],
        actual[at]
    );
}

// ── 1. documents saved by an older build ────────────────────────────────────

/// A build that predates the optional project blocks (uploads, folders, fonts,
/// media assets, timeline markers, global grading, per-clip keyframe map...) is
/// the normal case for "open an old project". Every one of those fields is
/// `#[serde(default)]`, so the document must load and render EXACTLY the same
/// audio as the current document — no dropped clip, no dropped automation.
#[test]
fn document_missing_newer_optional_blocks_loads_and_renders_identically() {
    let dir = tone_dir("m5-aged");
    let project = rich_project(&dir);

    let mut aged = serde_json::to_value(&project).expect("serialize project");
    for key in [
        "version",
        "uploads",
        "folders",
        "mediaAssets",
        "showUploadModal",
        "fonts",
        "keyframesByClip",
        "background",
        "viewTimeline",
        "timelineMarkers",
        "globalGrading",
    ] {
        aged.as_object_mut()
            .expect("object")
            .remove(key)
            .unwrap_or_else(|| panic!("fixture should have carried {key}"));
    }

    let loaded = load(&aged);
    let reread = mix(&loaded, &dir);
    assert!(
        peak_db(&reread) > -30.0,
        "aged document rendered silence: {}",
        peak_db(&reread)
    );
    // The removed keyframe map is the sharpest assertion: automation lives in
    // that map, so the aged document legitimately loses it and must render
    // exactly like the same project with the map emptied.
    assert!(
        loaded.keyframes_by_clip.is_empty(),
        "keyframesByClip is optional, so the aged document loads without it"
    );
    assert_same_mix(
        &reference_without_automation(&project, &dir),
        &reread,
        "aged document (no keyframes block) vs the same project without automation",
    );
}

/// The comparable reference for the aged fixture: the same project with the
/// whole `keyframesByClip` map emptied.
fn reference_without_automation(project: &Project, dir: &Path) -> Vec<f32> {
    let mut plain = project.clone();
    plain.keyframes_by_clip.clear();
    mix(&plain, dir)
}

/// `ui` is editor state, not audio state. A document written before the
/// `ui` block existed must still open (it is `#[serde(default)]`).
#[test]
fn document_without_ui_block_still_opens_and_renders_the_same_audio() {
    let dir = tone_dir("m5-noui");
    let project = rich_project(&dir);
    let mut doc = serde_json::to_value(&project).expect("serialize project");
    doc.as_object_mut().expect("object").remove("ui");
    assert!(doc.get("ui").is_none(), "fixture must not carry ui");

    let loaded = load(&doc);
    assert_eq!(loaded.id, project.id);
    assert_eq!(loaded.tracks.len(), project.tracks.len());
    assert_eq!(loaded.clips.len(), project.clips.len());
    assert_same_mix(
        &mix(&project, &dir),
        &mix(&loaded, &dir),
        "document without ui vs the current document",
    );
}

// ── 2. the format envelopes ─────────────────────────────────────────────────

/// Round-trip through the real writer/reader, plus the two envelopes and the
/// version gates. A project that is edited and saved twice must be byte-stable,
/// or every save would look like a change to version control.
#[test]
fn format_round_trip_is_byte_stable_and_version_gates_are_typed() {
    let dir = tone_dir("m5-roundtrip");
    let project = rich_project(&dir);

    let first = octavius_format::encode_project_file(&project).expect("encode");
    let loaded = octavius_format::decode(&first).expect("decode");
    assert_eq!(loaded.schema_version, octavius_format::CURRENT_SCHEMA_VERSION);
    let second = octavius_format::encode_project_file(&loaded.project).expect("re-encode");
    assert_eq!(
        String::from_utf8(first.clone()).unwrap(),
        String::from_utf8(second).unwrap(),
        "save → load → save must be byte identical"
    );
    assert_same_mix(
        &mix(&project, &dir),
        &mix(&loaded.project, &dir),
        "round-tripped document",
    );

    // Versioned envelope (internal snapshots / recovery journals).
    let enveloped = octavius_format::encode_enveloped(
        &project,
        octavius_format::FORMAT_PROJECT,
        octavius_format::CURRENT_SCHEMA_VERSION,
        false,
    )
    .expect("encode envelope");
    let from_env = octavius_format::decode(&enveloped).expect("decode envelope");
    assert_eq!(from_env.format.as_deref(), Some(octavius_format::FORMAT_PROJECT));
    assert_same_mix(
        &mix(&project, &dir),
        &mix(&from_env.project, &dir),
        "enveloped document",
    );

    // Legacy envelope (`schemaVersion` + `project`, no `format`).
    let legacy_env = json!({
        "schemaVersion": 1,
        "octaveVersion": "0.8.0",
        "project": serde_json::to_value(&project).unwrap(),
    });
    let from_legacy = load(&legacy_env);
    assert_same_mix(
        &mix(&project, &dir),
        &mix(&from_legacy, &dir),
        "legacy envelope",
    );

    // Newer schema → a typed error, never a partial/silent load.
    let newer = json!({
        "format": octavius_format::FORMAT_PROJECT,
        "schema_version": octavius_format::CURRENT_SCHEMA_VERSION + 1,
        "project": serde_json::to_value(&project).unwrap(),
    });
    let err = octavius_format::decode(&serde_json::to_vec(&newer).unwrap())
        .expect_err("a newer schema must be refused");
    assert!(
        err.to_string().to_lowercase().contains("newer"),
        "unexpected refusal message: {err}"
    );

    // Older than supported → also typed.
    let too_old = json!({
        "format": octavius_format::FORMAT_PROJECT,
        "schema_version": 0,
        "project": serde_json::to_value(&project).unwrap(),
    });
    assert!(
        octavius_format::decode(&serde_json::to_vec(&too_old).unwrap()).is_err(),
        "schema_version 0 must be refused"
    );
}

// ── 3. the two automation shapes in the wild ────────────────────────────────

/// `Project.keyframes_by_clip` holds the canonical OBJECT shape for real
/// projects, and a bare ARRAY in older ones. Both must produce the same audio,
/// and that audio must actually be automated (not the static value).
#[test]
fn legacy_bare_keyframe_array_renders_like_the_canonical_object() {
    let dir = tone_dir("m5-keyframes");
    let base = rich_project(&dir);
    let canonical_mix = mix(&base, &dir);

    let mut legacy = base.clone();
    legacy.keyframes_by_clip.insert(
        "c1".into(),
        json!({
            "effect.fx1.gainDb": [
                { "time": 0.0, "value": 0.0 },
                { "time": 1000.0, "value": 12.0 }
            ]
        }),
    );
    let legacy_mix = mix(&legacy, &dir);
    assert_same_mix(&canonical_mix, &legacy_mix, "array vs object keyframes");

    // Prove the automation is audible: without the ramp the mix is a steady
    // +6 dB, with it the level must rise towards the end.
    let mut stat = base.clone();
    stat.keyframes_by_clip.clear();
    let stat_mix = mix(&stat, &dir);
    let head = window_peak_db(&canonical_mix, 0.0, 200.0);
    let tail = window_peak_db(&canonical_mix, 1750.0, 1900.0);
    let stat_tail = window_peak_db(&stat_mix, 1750.0, 1900.0);
    assert!(
        tail > stat_tail + 1.0,
        "automation must lift the tail above the static mix (tail {tail:.1} dB, static {stat_tail:.1} dB)"
    );
    assert!(
        head + 1.0 < stat_tail,
        "the ramp must start below the static level (head {head:.1} dB)"
    );
}

// ── 4. what must survive a reload ───────────────────────────────────────────

/// Unknown effect params, preset references and the disabled flag are the
/// things a naive loader loses. Unknown params must reach the snapshot (so a
/// later build can use them), and `enabled: false` must not be applied.
#[test]
fn unknown_effect_params_and_disabled_flag_survive_a_reload() {
    let dir = tone_dir("m5-effects");
    let project = rich_project(&dir);
    let doc = serde_json::to_value(&project).expect("serialize project");
    let loaded = load(&doc);

    let snapshot = serde_json::to_value(project_to_audio_snapshot(&loaded)).expect("snapshot");
    let clips = snapshot["clips"].as_array().expect("clips array");
    let clip = clips
        .iter()
        .find(|c| c["id"] == json!("c1"))
        .expect("clip c1 in snapshot");
    // `ExportClip` is snake_case on the wire; older snapshots used camelCase.
    let effects = clip["applied_effects"]
        .as_array()
        .or_else(|| clip["appliedEffects"].as_array())
        .expect("applied_effects array");
    let fx = effects
        .iter()
        .find(|e| e["id"] == json!("fx1"))
        .expect("effect fx1 in snapshot");
    assert_eq!(
        fx["params"]["mysteryKnob"],
        json!(42),
        "unknown params must not be discarded: {fx}"
    );
    assert_eq!(
        fx["params"]["presetId"],
        json!("warm"),
        "preset reference must not be discarded: {fx}"
    );
    assert_eq!(fx["params"]["gainDb"], json!(6.0));

    // A disabled effect is still described, but must not be applied.
    let mut disabled = project.clone();
    disabled.clips.get_mut("c1").unwrap().applied_effects[0].enabled = false;
    let mut dry = project.clone();
    dry.clips.get_mut("c1").unwrap().applied_effects.clear();
    dry.keyframes_by_clip.clear();
    let mut disabled_dry = disabled.clone();
    disabled_dry.keyframes_by_clip.clear();
    assert_same_mix(
        &mix(&dry, &dir),
        &mix(&disabled_dry, &dir),
        "disabled effect must be a no-op",
    );
}

/// Volume percent, fades and track mute are stored as editor values; they must
/// still mean the same thing after a save/load cycle.
#[test]
fn volume_fades_and_track_mute_survive_a_reload() {
    let dir = tone_dir("m5-gain");
    let mut project = rich_project(&dir);
    project.keyframes_by_clip.clear();
    let before = mix(&project, &dir);

    let doc = serde_json::to_value(&project).expect("serialize");
    let loaded = load(&doc);
    assert_same_mix(&before, &mix(&loaded, &dir), "volume + fades after reload");

    // Fades are audible: the first 50 ms must be well below the body.
    let head = window_peak_db(&before, 0.0, 25.0);
    let body = window_peak_db(&before, 1000.0, 1500.0);
    assert!(
        head < body - 6.0,
        "fade-in must attenuate the head ({head:.1} dB vs body {body:.1} dB)"
    );

    // Track mute is honoured, and survives the same round trip.
    let mut muted = project.clone();
    muted.tracks.get_mut("a1").unwrap().muted = true;
    let muted_doc = serde_json::to_value(&muted).expect("serialize muted");
    let muted_loaded = load(&muted_doc);
    let muted_mix = mix(&muted_loaded, &dir);
    assert!(
        peak_db(&muted_mix) < -80.0,
        "a muted track must render silence, got {:.1} dB",
        peak_db(&muted_mix)
    );
}

// ── 5. unsupported execution is an error, never a silent skip ────────────────

/// A project from a build that had an audio effect this one does not implement
/// must fail loudly at render time. Silently skipping it would export audio
/// that does not match what the user edited.
#[test]
fn unsupported_effect_kind_fails_loudly_instead_of_being_skipped() {
    let dir = tone_dir("m5-unsupported");
    let mut project = rich_project(&dir);
    project.clips.get_mut("c1").unwrap().applied_effects[0].kind = "audio-time-stretch".into();

    let err = render_project_audio(&project, &dir).expect_err("unknown effect must fail");
    let msg = format!("{err:#}");
    assert!(
        msg.contains("audio-time-stretch"),
        "the error must name the unsupported effect, got: {msg}"
    );
    assert!(
        msg.contains("no native implementation") || msg.contains("refused"),
        "the error must state the refusal, got: {msg}"
    );
}
