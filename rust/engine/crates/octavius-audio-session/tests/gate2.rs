//! Gate 2 - canonical audio-session ownership: persistence round-trips, identity stability,
//! timebase conversions through real projects, processor resolution reports, and safety
//! guarantees (corruption, unknown future fields, missing media/processors).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use octavius_audio_session::{
    audio_fingerprint, missing_media, referenced_keyframes, resolve_effect_chains,
    session::AudioSessionView, timebase::*, video_fingerprint,
};
use octavius_plugins::NerAudioProcessor;
use octavius_core::model::{
    AppliedEffect, Clip, ClipType, Project, TimeRange, Track, TrackGroup, TrackType, Transform,
};
use serde_json::{json, Value};
use transit_dsp::Plugin;

// ---------- fixtures ----------

fn audio_track(id: &str, name: &str, order: i32) -> Track {
    Track {
        id: id.into(),
        track_type: TrackType::Audio,
        group: TrackGroup::Audio,
        name: name.into(),
        order,
        locked: false,
        muted: false,
        hidden: false,
        clip_ids: vec!["aclip1".into()],
        paired_track_id: Some("vtrack1".into()),
        format: None,
        solo: false,
        applied_effects: vec![],
    }
}

fn video_track(id: &str, name: &str, order: i32, clip_ids: Vec<String>) -> Track {
    Track {
        id: id.into(),
        track_type: TrackType::Video,
        group: TrackGroup::Video,
        name: name.into(),
        order,
        locked: false,
        muted: false,
        hidden: false,
        clip_ids,
        paired_track_id: Some("atrack1".into()),
        format: None,
        solo: false,
        applied_effects: vec![],
    }
}

fn audio_clip() -> Clip {
    Clip {
        id: "aclip1".into(),
        clip_type: ClipType::Audio,
        track_id: "atrack1".into(),
        asset_id: Some("asset-audio-1".into()),
        name: "Dialogue.wav".into(),
        display: TimeRange { from: 250.0, to: 4250.0 },
        trim: TimeRange { from: 0.0, to: 4000.0 },
        transform: Transform::default(),
        details: json!({
            "volume": 100.0,
            "fadeInMs": 250.0,
            "fadeOutMs": 300.0,
            "src": "Dialogue.wav",
            "nativePath": "ASSET_PLACEHOLDER",
        }),
        applied_effects: audio_effects(),
        effect_ids: vec!["fx1".into()],
        keyframe_ids: vec!["kf1".into()],
        metadata: None,
        link_group_id: Some("link-grp-1".into()),
        is_rotoscope_subject: false,
        rotoscope_source_track_id: None,
        rotoscope_matte_set_id: None,
        rotoscope_matte_version: None,
        rotoscope_matte_quality: None,
        label: None,
        is_merged: false,
        merged_clip_data: None,
        source_fps: None,
        source_duration: Some(4000.0),
        insertion_in: None,
        insertion_out: None,
    }
}

fn audio_effects() -> Vec<AppliedEffect> {
    vec![AppliedEffect {
        id: "fx1".into(),
        kind: "graphic-eq".into(),
        params: json!({ "b17": 4.5, "b18": -1.0, "masterGainDb": -2.0 }),
        enabled: true,
    }]
}

fn video_clip() -> Clip {
    Clip {
        id: "vclip1".into(),
        clip_type: ClipType::ColorMatte,
        track_id: "vtrack1".into(),
        asset_id: None,
        name: "Matte".into(),
        display: TimeRange { from: 250.0, to: 4250.0 },
        trim: TimeRange { from: 0.0, to: 4000.0 },
        transform: Transform::default(),
        details: json!({"color": "#aabbcc"}),
        applied_effects: vec![],
        effect_ids: vec![],
        keyframe_ids: vec![],
        metadata: None,
        link_group_id: Some("link-grp-1".into()),
        is_rotoscope_subject: false,
        rotoscope_source_track_id: None,
        rotoscope_matte_set_id: None,
        rotoscope_matte_version: None,
        rotoscope_matte_quality: None,
        label: None,
        is_merged: false,
        merged_clip_data: None,
        source_fps: None,
        source_duration: None,
        insertion_in: None,
        insertion_out: None,
    }
}

fn keyframes_registry() -> serde_json::Map<String, Value> {
    let kf = json!({
        "id": "kf1",
        "property": "effect.fx1.b17",
        "keyframes": [
            {"id": "k1", "time": 0.0, "value": 0.0, "interpolation": "linear"},
            {"id": "k2", "time": 2000.0, "value": 4.5, "interpolation": "linear"}
        ],
        "defaultValue": 0.0,
        "valueTypeName": "number"
    });
    let mut m = serde_json::Map::new();
    m.insert("kf1".into(), kf);
    m
}

/// A representative project: paired video+audio tracks, a linked matte/audio clip pair,
/// one effect with an automation reference, markers, and a registered media asset row.
pub fn representative_project(native_path: &str) -> Project {
    let mut project = octavius_core::model::create_empty_project("gate2-fixture");
    project.tracks.clear();
    project.sequences.clear();
    let mut clip = audio_clip();
    clip.details["nativePath"] = json!(native_path);
    project.tracks.insert("vtrack1".into(), video_track("vtrack1", "V1", 0, vec!["vclip1".into()]));
    project.tracks.insert("atrack1".into(), audio_track("atrack1", "A1", 1));
    project.clips.insert("vclip1".into(), video_clip());
    project.clips.insert("aclip1".into(), clip);
    project.keyframes = keyframes_registry().into_iter().collect();
    project.transitions.insert(
        "tr1".into(),
        octavius_core::model::Transition {
            id: "tr1".into(),
            kind: "crossfade".into(),
            outgoing_clip_id: "vclip1".into(),
            incoming_clip_id: Some("vclip1".into()),
            placement: octavius_core::model::TransitionPlacement::Between,
            duration_ms: 500.0,
            alignment: octavius_core::model::TransitionAlignment::Center,
            easing: octavius_core::model::TransitionEasing::default(),
            params: [("x".to_string(), json!(1.0))].into_iter().collect(),
            reverse: false,
            handles: Default::default(),
        },
    );
    project.assets.insert(
        "asset-audio-1".into(),
        json!({"id": "asset-audio-1", "kind": "audio", "name": "Dialogue.wav", "src": "Dialogue.wav", "nativePath": native_path, "durationMs": 4000.0}),
    );
    project
}

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("octavius-gate2-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn temp_asset(name: &str) -> std::path::PathBuf {
    let dir = temp_dir("assets");
    let path = dir.join(name);
    if !path.exists() {
        std::fs::write(&path, b"RIFF----WAVEfmt fake-fixture-for-identity-checks").unwrap();
    }
    path
}

fn save_and_load(project: &Project, tag: &str) -> Project {
    let dir = temp_dir(tag);
    let path = dir.join("project.json");
    octavius_app::persistence_ops::save_project_to_file(project, &path).expect("save");
    octavius_app::persistence_ops::load_project_only(&path).expect("load")
}

// ---------- 1. Project save/load round-trip ----------

#[test]
fn project_roundtrip_through_file_save_and_load() {
    let asset = temp_asset("Dialogue.wav");
    let project = representative_project(&asset.to_string_lossy());
    let loaded = save_and_load(&project, "roundtrip");
    assert_eq!(loaded.name, "gate2-fixture");
    assert_eq!(loaded.clips.len(), 2);
    assert_eq!(loaded.tracks.len(), 2);
}

// ---------- 2. Audio-session save/load round-trip (fingerprint, both domains) ----------

#[test]
fn audio_session_roundtrip_is_fingerprint_stable() {
    let asset = temp_asset("Dialogue.wav");
    let project = representative_project(&asset.to_string_lossy());
    let loaded = save_and_load(&project, "audio-roundtrip");
    assert_eq!(audio_fingerprint(&project), audio_fingerprint(&loaded), "audio fingerprint changed across save/load");
    assert_eq!(video_fingerprint(&project), video_fingerprint(&loaded), "video fingerprint changed across save/load");

    // Second generation: serialization must be idempotent on the subset.
    let reloaded = save_and_load(&loaded, "audio-roundtrip-2");
    assert_eq!(audio_fingerprint(&loaded), audio_fingerprint(&reloaded));
    assert_eq!(video_fingerprint(&loaded), video_fingerprint(&reloaded));
}

// ---------- 3. Stable track and clip identities ----------

#[test]
fn track_and_clip_identities_survive_roundtrip() {
    let asset = temp_asset("Dialogue.wav");
    let project = representative_project(&asset.to_string_lossy());
    let loaded = save_and_load(&project, "identity");
    assert_eq!(loaded.tracks["vtrack1"].paired_track_id.as_deref(), Some("atrack1"));
    assert_eq!(loaded.tracks["atrack1"].paired_track_id.as_deref(), Some("vtrack1"));
    assert_eq!(loaded.tracks["vtrack1"].order, 0);
    assert_eq!(loaded.tracks["atrack1"].order, 1);
    assert_eq!(loaded.clips["aclip1"].track_id, "atrack1");
    assert_eq!(loaded.tracks["atrack1"].clip_ids, vec!["aclip1".to_string()]);
    assert_eq!(loaded.tracks["vtrack1"].clip_ids, vec!["vclip1".to_string()]);
}
// ---------- 4. Stable media references ----------

#[test]
fn media_references_survive_and_report_issues() {
    let asset = temp_asset("Dialogue.wav");
    let project = representative_project(&asset.to_string_lossy());
    let loaded = save_and_load(&project, "media");
    assert_eq!(loaded.clips["aclip1"].asset_id.as_deref(), Some("asset-audio-1"));
    assert!(loaded.assets.contains_key("asset-audio-1"));
    // Registered & existing -> no issues at all.
    assert!(missing_media(&loaded, &temp_dir("assets")).is_empty(), "resolve failed for a registered asset");

    // Break the row -> the report must name the clip and asset.
    let mut broken = loaded.clone();
    broken.assets.remove("asset-audio-1").expect("row");
    let issues = missing_media(&broken, &temp_dir("assets"));
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].clip_id.as_deref(), Some("aclip1"));
    assert_eq!(issues[0].asset_id.as_deref(), Some("asset-audio-1"));

    // Break the file -> NativePathMissing.
    let mut missing_file = loaded.clone();
    missing_file.clips.get_mut("aclip1").expect("clip").details["nativePath"] = json!("/this/path/is/not/here/dialogue.wav");
    missing_file.assets.get_mut("asset-audio-1").expect("row")["nativePath"] = json!("/this/path/is/not/here/dialogue.wav");
    let issues = missing_media(&missing_file, &temp_dir("assets"));
    assert_eq!(issues.len(), 1);
}

// ---------- 5. Linked audio/video relationships ----------

#[test]
fn av_pairing_and_clip_linking_survive_roundtrip() {
    let asset = temp_asset("Dialogue.wav");
    let project = representative_project(&asset.to_string_lossy());
    let loaded = save_and_load(&project, "linkage");
    assert_eq!(loaded.clips["aclip1"].link_group_id.as_deref(), Some("link-grp-1"));
    assert_eq!(loaded.clips["vclip1"].link_group_id.as_deref(), Some("link-grp-1"));
    assert_eq!(loaded.tracks["vtrack1"].paired_track_id.as_deref(), Some("atrack1"));
    assert_eq!(loaded.tracks["atrack1"].paired_track_id.as_deref(), Some("vtrack1"));
}

// ---------- 6. Exact frame/sample conversions ----------

#[test]
fn frame_sample_conversions_are_exact_at_48k() {
    // 1 ms == 48 samples; 1000 ms == 48000 samples.
    assert_eq!(ms_to_samples(1.0, 48_000), 48);
    assert_eq!(ms_to_samples(1000.0, 48_000), 48_000);
    // Fade bounds 250 ms/300 ms == 12000/14400 samples.
    let (fi, fo) = fade_bounds(192_000, 250.0, 300.0, 48_000);
    assert_eq!((fi.start, fi.end), (0, 12_000));
    assert_eq!((fo.start, fo.end), (192_000 - 14_400, 192_000));
    // Half-open arithmetic works for non-integer offsets.
    assert_eq!(ms_to_samples(0.5, 48_000), 24);
    assert_eq!(ms_to_samples(2.5, 48_000), 120);
    // Frames at 25 fps: 40 frame == 1600 ms == 76800 samples.
    assert_eq!(frame_to_samples(40, 25.0, 48_000), 76_800);
}

// ---------- 7. Clip gain and fade persistence ----------

#[test]
fn clip_gain_and_fades_persist_exactly() {
    let asset = temp_asset("Dialogue.wav");
    let project = representative_project(&asset.to_string_lossy());
    let loaded = save_and_load(&project, "fades");
    let details = &loaded.clips["aclip1"].details;
    assert_eq!(details["volume"], json!(100.0));
    assert_eq!(details["fadeInMs"], json!(250.0));
    assert_eq!(details["fadeOutMs"], json!(300.0));
}

// ---------- 8. Processor identity and parameter persistence ----------

#[test]
fn processor_identity_and_params_persist_and_resolve() {
    let asset = temp_asset("Dialogue.wav");
    let project = representative_project(&asset.to_string_lossy());
    let loaded = save_and_load(&project, "processors");

    let resolutions = resolve_effect_chains(&loaded);
    assert_eq!(resolutions.len(), 1);
    let r = &resolutions[0];
    assert_eq!(r.effect_id, "fx1");
    assert_eq!(r.kind, "graphic-eq");
    assert_eq!(r.state, octavius_audio_session::ChainState::Resolved);

    // Build the canonical adapter straight from the *loaded* params; identity carries through.
    let mut p = NerAudioProcessor::new("graphic-eq").expect("supported kind");
    for (k, v) in loaded.clips["aclip1"].applied_effects[0].params.as_object().unwrap() {
        let f = v.as_f64().unwrap_or(0.0) as f32;
        assert!(p.set_param(k, f), "param {k} rejected");
    }
    assert_eq!(p.info().id, "graphic-eq");
    assert_eq!(p.param("b17"), Some(4.5));
    assert_eq!(p.param("b18"), Some(-1.0));
    assert_eq!(p.param("masterGainDb"), Some(-2.0));
}

// ---------- 9. Preset compatibility ----------

#[test]
fn preset_save_apply_cycle_is_param_exact() {
    let asset = temp_asset("Dialogue.wav");
    let project = representative_project(&asset.to_string_lossy());
    let loaded = save_and_load(&project, "presets");
    // A "preset" is just the stored params JSON; it must survive as-is.
    let preset: Value = loaded.clips["aclip1"].applied_effects[0].params.clone();
    let mut p = NerAudioProcessor::new("graphic-eq").expect("supported");
    for (k, v) in preset.as_object().unwrap() {
        assert!(p.set_param(k, v.as_f64().unwrap_or(0.0) as f32));
    }
    let blob = p.save_state().expect("state");
    let mut q = NerAudioProcessor::new("graphic-eq").expect("supported");
    assert!(q.load_state(&blob));
    for (k, v) in preset.as_object().unwrap() {
        assert_eq!(q.param(k), Some(v.as_f64().unwrap_or(0.0) as f32), "preset param {k} diverged");
    }
}

// ---------- 10. Automation lane reference preservation ----------

#[test]
fn automation_lane_references_survive_roundtrip() {
    let asset = temp_asset("Dialogue.wav");
    let project = representative_project(&asset.to_string_lossy());
    let loaded = save_and_load(&project, "automation");
    // Keyframe registry equals (deep) after round-trip.
    assert_eq!(loaded.keyframes.get("kf1"), project.keyframes.get("kf1"));
    // The clip's reference list is unchanged.
    assert_eq!(loaded.clips["aclip1"].keyframe_ids, vec!["kf1".to_string()]);
    // Both the lane registry and the reference survive a second generation.
    let reloaded = save_and_load(&loaded, "automation-2");
    assert_eq!(reloaded.keyframes.get("kf1"), loaded.keyframes.get("kf1"));
    assert_eq!(referenced_keyframes(&reloaded).into_iter().collect::<Vec<_>>(), vec!["kf1"]);
}

// ---------- 11. Missing media and missing processor recovery ----------

#[test]
fn missing_processor_is_reported_not_fatal() {
    let asset = temp_asset("Dialogue.wav");
    let mut project = representative_project(&asset.to_string_lossy());
    project.clips.get_mut("aclip1").expect("clip").applied_effects.push(AppliedEffect {
        id: "fx2".into(),
        kind: "definitely-not-a-real-effect".into(),
        params: json!({"mode": "x"}),
        enabled: true,
    });
    let loaded = save_and_load(&project, "missing-proc");
    let resolutions = resolve_effect_chains(&loaded);
    assert_eq!(resolutions.len(), 2);
    let fx2 = resolutions.iter().find(|r| r.effect_id == "fx2").expect("fx2");
    match &fx2.state {
        octavius_audio_session::ChainState::UnsupportedKind { reason } => {
            assert!(reason.contains("definitely-not-a-real-effect"));
        }
        other => panic!("expected UnsupportedKind, got {other:?}"),
    }
    // The supported sibling is unaffected.
    let fx1 = resolutions.iter().find(|r| r.effect_id == "fx1").expect("fx1");
    assert_eq!(fx1.state, octavius_audio_session::ChainState::Resolved);
}

#[test]
fn missing_media_reports_and_never_silently_substitutes() {
    let project = representative_project("/definitely/not/a/real/path/dialogue.wav");
    let issues = missing_media(&project, &temp_dir("assets"));
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].clip_id.as_deref(), Some("aclip1"));
    assert_eq!(issues[0].asset_id.as_deref(), Some("asset-audio-1"));
}

// ---------- 12. Backward-compatible project loading ----------

#[test]
fn bare_and_legacy_envelope_both_load() {
    let asset = temp_asset("Dialogue.wav");
    let project = representative_project(&asset.to_string_lossy());
    let dir = temp_dir("backcompat");

    // Bare (current) layout.
    let bare_path = dir.join("bare.json");
    octavius_app::persistence_ops::save_project_to_file(&project, &bare_path).expect("save bare");
    let loaded_bare = octavius_app::persistence_ops::load_project_only(&bare_path).expect("bare loads");
    assert_eq!(audio_fingerprint(&project), audio_fingerprint(&loaded_bare));

    // Legacy envelope layout (schemaVersion + project).
    let envelope = json!({ "schemaVersion": 1, "octaveVersion": "0.1.0", "project": project });
    let legacy_path = dir.join("legacy.json");
    std::fs::write(&legacy_path, serde_json::to_string_pretty(&envelope).unwrap()).unwrap();
    let loaded_legacy = octavius_app::persistence_ops::load_project_only(&legacy_path).expect("legacy envelope loads");
    assert_eq!(audio_fingerprint(&project), audio_fingerprint(&loaded_legacy));
}

// ---------- 13. Unknown fields and future schema versions ----------

#[test]
fn unknown_fields_are_load_time_lenient_and_too_new_fails_loudly() {
    let asset = temp_asset("Dialogue.wav");
    let project = representative_project(&asset.to_string_lossy());

    // 1. Extra top-level junk key: loads fine (lenient), audio state intact.
    let mut bare_with_junk = serde_json::to_value(&project).unwrap();
    bare_with_junk
        .as_object_mut()
        .expect("project is an object")
        .insert("futureStuff".into(), json!({ "nested": [1, 2, 3] }));
    let (value, _meta) = octavius_app::persistence_ops::load_project_from_value(&bare_with_junk).expect("junk-tolerant load");
    assert_eq!(audio_fingerprint(&value), audio_fingerprint(&project));

    // 2. Future envelope schema (too new): loud error, never a half-applied project.
    let too_new = json!({
        "format": "octavius.json",
        "schema_version": 999,
        "project": project,
    });
    let res = octavius_format::decode(serde_json::to_vec(&too_new).unwrap().as_slice());
    assert!(res.is_err(), "too-new envelope must be rejected");

    // 3. Future legacy schemaVersion: loud error as well.
    let too_new_legacy = json!({ "schemaVersion": 999, "project": project });
    let res = octavius_app::persistence_ops::load_project_from_value(&too_new_legacy);
    assert!(res.is_err(), "too-new legacy envelope must be rejected");
}

// ---------- 14. Corruption handling ----------

#[test]
fn corrupt_files_error_out_without_panicking() {
    let dir = temp_dir("corrupt");
    let truncated = dir.join("truncated.json");
    std::fs::write(&truncated, b"{\"tracks\": {\"v").unwrap();
    assert!(octavius_app::persistence_ops::load_project_only(&truncated).is_err());

    let garbage = dir.join("garbage.json");
    std::fs::write(&garbage, b"not json at all").unwrap();
    assert!(octavius_app::persistence_ops::load_project_only(&garbage).is_err());

    let wrong_types = dir.join("wrong.json");
    std::fs::write(&wrong_types, b"{\"tracks\": 42, \"clips\": [], \"name\": true}").unwrap();
    assert!(octavius_app::persistence_ops::load_project_only(&wrong_types).is_err());
}

// ---------- 15. No unintended modification of video project state ----------

#[test]
fn audio_mutations_do_not_touch_video_state() {
    let asset = temp_asset("Dialogue.wav");
    let mut project = representative_project(&asset.to_string_lossy());
    let before_video = video_fingerprint(&project);
    let before_audio = audio_fingerprint(&project);

    // Touch only an audio clip and re-save/load.
    project.clips.get_mut("aclip1").expect("clip").details["volume"] = json!(80.0);
    let loaded = save_and_load(&project, "video-untouched");
    assert_eq!(video_fingerprint(&loaded), before_video, "video state moved during an audio round-trip");
    assert_ne!(audio_fingerprint(&loaded), before_audio, "audio fingerprint failed to notice an audio change");

    // And the reverse: editing only a video clip must not move the audio subset.
    let mut project = representative_project(&asset.to_string_lossy());
    let before_audio = audio_fingerprint(&project);
    project.clips.get_mut("vclip1").expect("clip").name = "RenamedMatte".into();
    let loaded = save_and_load(&project, "audio-untouched");
    assert_eq!(audio_fingerprint(&loaded), before_audio, "audio fingerprint moved during a video-only edit");
    assert_eq!(
        loaded.clips["vclip1"].name, "RenamedMatte",
        "the video edit did not persist"
    );
}

// ---------- 16. Audio-session view statistics ----------

#[test]
fn session_view_reports_expected_counts() {
    let asset = temp_asset("Dialogue.wav");
    let project = representative_project(&asset.to_string_lossy());
    let view = AudioSessionView::new(&project);
    let stats = view.stats();
    assert_eq!(stats.tracks, 1);
    assert_eq!(stats.clips, 1);
    assert_eq!(stats.effects, 1);
    assert_eq!(view.audio_clips().len(), 1);
    assert_eq!(view.audio_tracks()[0].id, "atrack1");
}