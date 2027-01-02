//! Phase 3, Item 13 (Markers) durability: fresh-process proof that
//! `project.timeline_markers` (identity, timebase, full field set) survives
//! save -> branch -> merge -> restore -> reopen byte-identically.

use octavius_core::fixtures::create_test_project;
use octavius_core::model::Project;
use octavius_vcs::{create_core_subsystem_registry, VcsEngine, VcsOperations};
use serde_json::{json, Value};
use tempfile::tempdir;

fn canonical_entities(p: &Project) -> Value {
    json!({ "timeline_markers": p.timeline_markers })
}

fn hash_entities(p: &Project) -> String {
    octavius_vcs::sha256_hex(&serde_json::to_vec(&canonical_entities(p)).unwrap())
}

#[test]
fn item13_subprocess_reopen_worker() {
    let Ok(repo) = std::env::var("OCTAVIUS_ITEM13_REPO") else { return; };
    let engine = VcsEngine::open_or_init(std::path::Path::new(&repo), "item13_subprocess_reopen").unwrap();
    let p = engine.load_active_project().unwrap();
    println!("ITEM13:{}", hash_entities(&p));
}

fn run_worker(repo: &std::path::Path) -> String {
    use std::process::Command;
    let exe = std::env::current_exe().unwrap();
    let out = Command::new(exe)
        .arg("--exact").arg("item13_subprocess_reopen_worker").arg("--nocapture")
        .env("OCTAVIUS_ITEM13_REPO", repo)
        .output()
        .unwrap();
    assert!(out.status.success(), "fresh-process worker must exit cleanly: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8(out.stdout).unwrap();
    stdout
        .lines()
        .find_map(|l| l.split_once("ITEM13:").map(|(_, value)| value))
        .expect("worker must print ITEM13 hash")
        .trim()
        .to_string()
}

#[test]
fn test_markers_byte_identical_across_fresh_process_reopen() {
    let dir = tempdir().unwrap();
    let fixture = create_test_project("item13_durability");
    let before = hash_entities(&fixture);
    let engine = VcsEngine::open_or_init(dir.path(), "item13_subprocess_reopen").unwrap();
    engine.save_version(&fixture, Some("base".into()), None, None).unwrap();
    drop(engine);
    let after = run_worker(dir.path());
    assert_eq!(after, before, "markers must survive a fresh-process reopen byte-identically");
}

#[test]
fn test_markers_lifecycle_branch_merge_restore_reopen() {
    let dir = tempdir().unwrap();
    let base = create_test_project("item13_lifecycle");
    let base_hash = hash_entities(&base);
    let engine = VcsEngine::open_or_init(dir.path(), "item13_lifecycle").unwrap();
    let s1 = engine.save_version(&base, Some("base".into()), None, None).unwrap();
    let base_commit = s1.commit_id.clone();
    let main_branch = engine.repo.get_head_branch().unwrap();
    let reg = create_core_subsystem_registry();

    // Branch A: marker notes edited
    let branch_a = engine.create_branch("feat/note", Some(base_commit.clone()), None).unwrap();
    engine.switch_branch(&branch_a.id).unwrap();
    let mut state_a = reg.read(&octavius_vcs::SubsystemId::new("markers"), &base).unwrap();
    state_a.payload["timeline_markers"].as_array_mut().unwrap()[0]["notes"] = json!("branch note text");
    let (s_a, _) = engine.save_candidate_version(&base, &[(octavius_vcs::SubsystemId::new("markers"), state_a)], Some("marker note".into()), None, None).unwrap();
    let a_commit = s_a.commit_id.clone();

    // Back on Main: marker color edited
    engine.switch_branch(&main_branch.id).unwrap();
    let mut state_b = reg.read(&octavius_vcs::SubsystemId::new("markers"), &base).unwrap();
    state_b.payload["timeline_markers"].as_array_mut().unwrap()[0]["color"] = json!("color7");
    let _ = engine.save_candidate_version(&base, &[(octavius_vcs::SubsystemId::new("markers"), state_b)], Some("marker color".into()), None, None).unwrap();

    // Merge — disjoint marker-field edits must merge cleanly.
    let combine = engine.combine_branches(&a_commit, None, None).unwrap();
    match combine {
        octavius_vcs::CombineResult::Success { .. } => {}
        octavius_vcs::CombineResult::Conflict { conflicts, .. } => panic!("disjoint marker edits must merge cleanly: {:?}", conflicts.iter().map(|c| &c.path).collect::<Vec<_>>()),
    }

    drop(engine);
    let merged = {
        let engine = VcsEngine::open_or_init(dir.path(), "item13_lifecycle").unwrap();
        engine.load_active_project().unwrap()
    };
    assert_eq!(merged.timeline_markers[0].notes.as_deref(), Some("branch note text"));
    assert_eq!(merged.timeline_markers[0].color, octavius_core::model::MarkerColor::Color7);

    // Restore the base; fresh-process reopen must show the base bytes.
    let engine = VcsEngine::open_or_init(dir.path(), "item13_lifecycle").unwrap();
    let restored = engine.restore_version(&base_commit, true).unwrap();
    assert_eq!(hash_entities(&restored), base_hash);
    drop(engine);
    let restored_hash = run_worker(dir.path());
    assert_eq!(restored_hash, base_hash);
}

#[test]
fn test_rejected_invalid_marker_candidate_preserves_persisted_state() {
    let dir = tempdir().unwrap();
    let fixture = create_test_project("item13_gate_negative");
    let engine = VcsEngine::open_or_init(dir.path(), "item13_gate_negative").unwrap();
    engine.save_version(&fixture, Some("base".into()), None, None).unwrap();
    drop(engine);

    let engine = VcsEngine::open_or_init(dir.path(), "item13_gate_negative").unwrap();
    let active = engine.load_active_project().unwrap();
    let reg = create_core_subsystem_registry();
    let mut bad = reg.read(&octavius_vcs::SubsystemId::new("markers"), &active).unwrap();
    bad.payload["timeline_markers"].as_array_mut().unwrap()[0]["timeMs"] = json!(-100.0);
    let rejected = engine.save_candidate_version(&active, &[(octavius_vcs::SubsystemId::new("markers"), bad)], Some("must fail".into()), None, None);
    assert!(rejected.is_err(), "an out-of-range marker candidate must be rejected by the gate");
    drop(engine);
    let after = run_worker(dir.path());
    assert_eq!(after, hash_entities(&fixture), "a rejected marker save must leave persisted state identical to the base");

    let mut invalid = active.clone();
    invalid.timeline_markers[0].time_ms = f64::NAN;
    assert!(VcsOperations::validate_publication_gate(&invalid).is_err());
}
