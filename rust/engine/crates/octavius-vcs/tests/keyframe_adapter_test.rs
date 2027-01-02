//! Phase 3 - Item 5 (Keyframes): adapter contract, gating, legacy preservation E2E.
//!
//! Option 1 (deferred migration): legacy `project.keyframes` map and `clip.keyframe_ids`
//! are preserved verbatim; warnings are reported, never block; structural corruption fails closed.

use octavius_core::fixtures::create_test_project;
use octavius_core::model::Project;
use octavius_vcs::schema::keyframe_schema::KEYFRAME_SCHEMA;
use octavius_vcs::{create_core_subsystem_registry, KeyframeAdapter, SubsystemAdapter,
    SubsystemId, SubsystemState};
use octavius_vcs::operations::VcsOperations;
use serde_json::json;
use tempfile::tempdir;

const CLIP: &str = "clip-video-interview-1";

fn keyframe_id() -> SubsystemId { SubsystemId::new("keyframe") }

fn registry_state(p: &Project) -> SubsystemState {
    KeyframeAdapter::new().read(p).unwrap()
}

fn edited(base: &Project, edit: impl Fn(&mut Project)) -> Project {
    let mut p = base.clone();
    edit(&mut p);
    p
}

// -- 1. Canonical registry & ownership --

#[test]
fn test_canonical_registry_registers_keyframe_adapter() {
    let reg = create_core_subsystem_registry();
    assert!(reg.adapters().contains_key(&keyframe_id()), "keyframe adapter must be registered in the canonical factory");
    assert_eq!(reg.adapters().len(), 17, "project, sequence, track, clip, clip-transform, effect, keyframe, mask, transition, audio, caption, text, color-grading, media, markers, fonts, library");
    let mut seen = std::collections::HashSet::new();
    for adapter in reg.adapters().values() {
        for path in adapter.schema().iter().map(|s| s.path) {
            assert!(seen.insert(path), "duplicate schema ownership across registry: {}", path);
        }
    }
    let paths: Vec<&str> = reg.adapters()[&keyframe_id()].schema().iter().map(|p| p.path).collect();
    assert_eq!(paths, vec!["project.keyframes_by_clip", "clip.keyframe_ids", "project.keyframes"]);
    assert_eq!(KEYFRAME_SCHEMA.len(), 3);
}

// -- 2. Fixture validates (warnings ok, no blocking errors) --

#[test]
fn test_fixture_reports_legacy_projection_as_warning_only() {
    let adapter = KeyframeAdapter::new();
    let p = create_test_project("fixture_warn");
    let violations = adapter.validate(&p).unwrap();
    let finding = violations.iter().find(|v| v.code == "UNVERIFIED_LEGACY_PROJECTION").expect("fixture clip1 carries legacy keyframe_ids");
    assert_eq!(finding.severity, octavius_vcs::ViolationSeverity::Warning);
    assert!(VcsOperations::validate_publication_gate(&p).is_ok(), "Warning must not block publication");
}

// -- 3. Validation boundaries --

#[test]
fn test_validation_boundaries() {
    let adapter = KeyframeAdapter::new();
    // Duplicate keyframe time -> Warning, gate still ok.
    let p = edited(&create_test_project("dup_time"), |p| {
        let mut tracks = p.keyframes_by_clip.get_mut(CLIP).unwrap().clone();
        let mut track = tracks["transform.opacity"].clone();
        track["keyframes"].as_array_mut().unwrap().insert(1, json!({"time": 0.0, "value": 0.5, "interpolation": "linear"}));
        tracks["transform.opacity"] = track;
        p.keyframes_by_clip.insert(CLIP.to_string(), tracks);
    });
    let violations = adapter.validate(&p).unwrap();
    let dup = violations.iter().find(|v| v.code == "DUPLICATE_KEYFRAME_TIME").expect("duplicate time must be reported");
    assert_eq!(dup.severity, octavius_vcs::ViolationSeverity::Warning);
    assert!(VcsOperations::validate_publication_gate(&p).is_ok());

    // Unparseable track -> Error, blocks gate.
    let p = edited(&create_test_project("bad_track"), |p| {
        p.keyframes_by_clip.get_mut(CLIP).unwrap()["transform.opacity"] = json!("not-a-track");
    });
    let violations = adapter.validate(&p).unwrap();
    assert!(violations.iter().any(|v| v.code == "KF_TRACK_NOT_PARSEABLE" && v.severity == octavius_vcs::ViolationSeverity::Error));
    assert!(VcsOperations::validate_publication_gate(&p).is_err());

    // Track for a clip that does not exist -> Error.
    let p = edited(&create_test_project("dangling"), |p| {
        p.keyframes_by_clip.insert("missing-clip".to_string(), json!({"opacity": {"property": "opacity", "keyframes": []}}));
    });
    let violations = adapter.validate(&p).unwrap();
    assert!(violations.iter().any(|v| v.code == "KF_TRACK_MISSING_CLIP"));

    // Legacy project.keyframes non-empty -> Warning, non-blocking.
    let p = edited(&create_test_project("legacy_present"), |p| {
        p.keyframes.insert("legacy-1".to_string(), json!({"clipId": "old-clip", "property": "opacity"}));
    });
    let violations = adapter.validate(&p).unwrap();
    let finding = violations.iter().find(|v| v.code == "LEGACY_KEYFRAMES_PRESENT").expect("legacy map must be reported");
    assert_eq!(finding.severity, octavius_vcs::ViolationSeverity::Warning);
    assert!(VcsOperations::validate_publication_gate(&p).is_ok());
}

// -- 4. Candidate rollback on validation failure --

#[test]
fn test_candidate_rollback_preserves_active_project() {
    let dir = tempdir().unwrap();
    let engine = octavius_vcs::VcsEngine::open_or_init(dir.path(), "keyframe_candidate_rollback").unwrap();
    let p = create_test_project("candidate_rollback");
    let prior_tracks = p.keyframes_by_clip.get(CLIP).cloned();

    let mut bad_state = registry_state(&p);
    bad_state.payload["keyframes_by_clip"][CLIP]["transform.opacity"] = json!("not-a-track");
    let res = engine.save_candidate_version(&p, &[(keyframe_id(), bad_state)], Some("should fail".into()), None, None);
    assert!(res.is_err(), "invalid keyframes candidate must not publish");
    assert_eq!(p.keyframes_by_clip.get(CLIP).cloned(), prior_tracks, "active project must be untouched");
    assert_eq!(engine.repo.get_head_branch().unwrap().head_commit_id, None, "no commit may be published for a rejected candidate");
}

// -- 5. plan_restore & write round-trip --

#[test]
fn test_plan_restore_adds_track_and_preserves_legacy_verbatim() {
    let adapter = KeyframeAdapter::new();
    let target_project = edited(&create_test_project("restore_target"), |p| {
        p.keyframes_by_clip.get_mut(CLIP).unwrap()["transform.scale"] = json!({
            "property": "transform.scale",
            "keyframes": [{"time": 50.0, "value": 1.0, "interpolation": "linear"}]
        });
        p.keyframes.insert("legacy-1".to_string(), json!({"clipId": "old", "property": "opacity"}));
    });
    let target_state = adapter.read(&target_project).unwrap();
    let current = create_test_project("restore_current");

    let plan = adapter.plan_restore(&current, &target_state).unwrap();
    assert!(plan.mutations.iter().any(|m| matches!(m, octavius_vcs::RestoreMutation::EntityAdded { entity_id, .. } if entity_id == "clip-video-interview-1.transform.scale")),
        "new track must appear as a fine-grained EntityAdded: {:?}", plan.mutations.iter().map(|m| (std::mem::discriminant(m), match m { octavius_vcs::RestoreMutation::EntityAdded { entity_id, .. } => entity_id.clone(), octavius_vcs::RestoreMutation::EntityRemoved { entity_id, .. } => entity_id.clone(), octavius_vcs::RestoreMutation::FieldChanged { entity_id, .. } => entity_id.clone() })).collect::<Vec<_>>());

    let mut candidate = current.clone();
    adapter.write(&mut candidate, &target_state).unwrap();
    assert_eq!(candidate.keyframes_by_clip[CLIP]["transform.scale"]["property"], "transform.scale");
    assert!(candidate.keyframes.contains_key("legacy-1"));

    let mut bad_state = adapter.read(&current).unwrap();
    bad_state.payload["clips"]["missing-clip"] = json!({ "keyframe_ids": [] });
    assert!(adapter.write(&mut current.clone(), &bad_state).is_err());
    let mut bad_state = adapter.read(&current).unwrap();
    bad_state.payload["clips"][CLIP]["keyframe_ids"] = json!(5);
    assert!(adapter.write(&mut current.clone(), &bad_state).is_err());
}

// -- 6. Full legacy preservation E2E: save -> branch -> merge -> restore -> reopen --

#[test]
fn test_legacy_keyframe_data_survives_full_lifecycle() {
    let dir = tempdir().unwrap();
    let engine = octavius_vcs::VcsEngine::open_or_init(dir.path(), "keyframe_legacy_e2e").unwrap();
    let mut fixture = create_test_project("legacy_e2e");
    fixture.keyframes.insert("legacy-alpha".to_string(), json!({"clipId": CLIP, "property": "opacity", "value": 0.5}));
    let base = engine.save_version(&fixture, Some("base".into()), None, None).unwrap();

    // Capture pre-merge serialized legacy submaps.
    let legacy_bytes = serde_json::to_vec(&fixture.keyframes).unwrap();
    let ids_bytes = serde_json::to_vec(&fixture.clips[CLIP].keyframe_ids).unwrap();
    let tracks_bytes = serde_json::to_vec(&fixture.keyframes_by_clip).unwrap();
    let _ = &tracks_bytes;

    let branch = engine.create_branch("feature/scale", Some(base.commit_id.clone()), None).unwrap();
    engine.switch_branch(&branch.id).unwrap();
    let mut ours = fixture.clone();
    ours.keyframes_by_clip.get_mut(CLIP).unwrap()["transform.opacity"]["keyframes"]
        .as_array_mut().unwrap().push(json!({"time": 4000.0, "value": 0.5, "interpolation": "linear"}));
    let ours_commit = engine.save_version(&ours, Some("ours keyframe add".into()), None, None).unwrap();

    let main = engine.repo.get_branch("main").unwrap();
    engine.switch_branch(&main.id).unwrap();
    let mut theirs = fixture.clone();
    theirs.keyframes_by_clip.get_mut(CLIP).unwrap()["transform.scale"] = json!({
        "property": "transform.scale",
        "keyframes": [{"time": 10.0, "value": 1.5, "interpolation": "linear"}]
    });
    let _theirs_commit = engine.save_version(&theirs, Some("theirs new track".into()), None, None).unwrap();

    let merge = engine.combine_branches(&ours_commit.commit_id, None, None).unwrap();
    match merge {
        octavius_vcs::CombineResult::Success { .. } => {
            let merged = engine.load_active_project().unwrap();
            assert_eq!(serde_json::to_vec(&merged.keyframes).unwrap(), legacy_bytes, "legacy project.keyframes must be byte-identical after merge");
            assert_eq!(serde_json::to_vec(&merged.clips[CLIP].keyframe_ids).unwrap(), ids_bytes, "legacy clip.keyframe_ids must be byte-identical after merge");
            // Theirs' new track preserved; ours' appended keyframe preserved (whole-track: theirs didn't touch the opacity track).
            let opacity = merged.keyframes_by_clip[CLIP]["transform.opacity"]["keyframes"].as_array().unwrap();
            assert_eq!(opacity.len(), 5);
            assert!(merged.keyframes_by_clip[CLIP]["transform.scale"].is_object());
        }
        octavius_vcs::CombineResult::Conflict { conflicts, .. } => panic!("independent track edits must not conflict: {:?}", conflicts),
    }

    // Restore to base and verify legacy bytes again.
    let restored = engine.restore_version(&base.commit_id, true).unwrap();
    assert_eq!(serde_json::to_vec(&restored.keyframes).unwrap(), legacy_bytes, "legacy map must survive restore");
    assert_eq!(serde_json::to_vec(&restored.clips[CLIP].keyframe_ids).unwrap(), ids_bytes);

    // Reopen repository fresh (snapshot decode path) and re-verify.
    drop(restored);
    let engine2 = octavius_vcs::VcsEngine::open_or_init(dir.path(), "keyframe_legacy_e2e").unwrap();
    let reopened = engine2.load_active_project().unwrap();
    assert_eq!(serde_json::to_vec(&reopened.keyframes).unwrap(), legacy_bytes, "legacy map must survive repository reopen");
    assert!(reopened.keyframes_by_clip.contains_key(CLIP), "keyframes_by_clip must be present on reopen");
    let _ = tracks_bytes;
}

// -- 7. A4: typed keyframes survive a genuine fresh-process reopen (byte-level) --

#[test]
fn keyframe_subprocess_reopen_worker() {
    let Ok(repo) = std::env::var("OCTAVIUS_KF_REPO") else { return; };
    let engine = octavius_vcs::VcsEngine::open_or_init(std::path::Path::new(&repo), "keyframe_subprocess_reopen").unwrap();
    let p = engine.load_active_project().unwrap();
    println!("KFC:{}", octavius_vcs::sha256_hex(&serde_json::to_vec(&p.keyframes_by_clip).unwrap()));
    println!("LEG:{}", octavius_vcs::sha256_hex(&serde_json::to_vec(&p.keyframes).unwrap()));
}

#[test]
fn test_typed_keyframes_byte_identical_across_fresh_process_reopen() {
    use std::process::Command;
    let dir = tempdir().unwrap();
    let engine = octavius_vcs::VcsEngine::open_or_init(dir.path(), "keyframe_subprocess_reopen").unwrap();
    let mut fixture = create_test_project("kf_subprocess_e2e");
    fixture.keyframes.insert("legacy-alpha".to_string(), json!({"clipId": CLIP, "property": "opacity"}));
    let before_kfc = serde_json::to_vec(&fixture.keyframes_by_clip).unwrap();
    let before_leg = serde_json::to_vec(&fixture.keyframes).unwrap();
    let before_kfc_hash = octavius_vcs::sha256_hex(&before_kfc);
    let before_leg_hash = octavius_vcs::sha256_hex(&before_leg);
    engine.save_version(&fixture, Some("base".into()), None, None).unwrap();
    drop(engine);

    // Fresh PROCESS reopen via the test binary's own worker (not just a re-open in the same process).
    let exe = std::env::current_exe().unwrap();
    let out = Command::new(exe)
        .arg("--exact").arg("keyframe_subprocess_reopen_worker").arg("--nocapture")
        .env("OCTAVIUS_KF_REPO", dir.path())
        .output()
        .unwrap();
    assert!(out.status.success(), "reopen worker must exit cleanly: {:?}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8(out.stdout).unwrap();
    let kfc = stdout.lines().find_map(|l| l.split_once("KFC:").map(|(_, value)| value)).expect("worker must print KFC hash").trim();
    let leg = stdout.lines().find_map(|l| l.split_once("LEG:").map(|(_, value)| value)).expect("worker must print LEG hash").trim();

    assert_eq!(kfc, before_kfc_hash, "typed keyframes must survive a fresh-process reopen byte-identically");
    assert_eq!(leg, before_leg_hash, "legacy project.keyframes must survive a fresh-process reopen byte-identically");
}
