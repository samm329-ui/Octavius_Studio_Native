//! Phase 3, Item 12 (Media) durability: fresh-process proof that
//! `project.media_assets` (identity, ingested metadata, content references)
//! survives save -> branch -> merge -> restore -> reopen byte-identically.

use octavius_core::fixtures::create_test_project;
use octavius_core::model::Project;
use octavius_vcs::{create_core_subsystem_registry, VcsEngine, VcsOperations};
use serde_json::{json, Value};
use tempfile::tempdir;

// Save-time canonicalization normalizes legacy media probe metadata.
fn canonical_fixture(name: &str) -> Project {
    let project = create_test_project(name);
    let bytes = serde_json::to_vec(&project).unwrap();
    octavius_format::decode(&bytes).unwrap().project
}

fn canonical_entities(p: &Project) -> Value {
    json!({
        "media_assets": p.media_assets,
    })
}

fn hash_entities(p: &Project) -> String {
    octavius_vcs::sha256_hex(&serde_json::to_vec(&canonical_entities(p)).unwrap())
}

#[test]
fn item12_subprocess_reopen_worker() {
    let Ok(repo) = std::env::var("OCTAVIUS_ITEM12_REPO") else { return; };
    let engine = VcsEngine::open_or_init(std::path::Path::new(&repo), "item12_subprocess_reopen").unwrap();
    let p = engine.load_active_project().unwrap();
    println!("ITEM12:{}", hash_entities(&p));
}

fn run_worker(repo: &std::path::Path) -> String {
    use std::process::Command;
    let exe = std::env::current_exe().unwrap();
    let out = Command::new(exe)
        .arg("--exact").arg("item12_subprocess_reopen_worker").arg("--nocapture")
        .env("OCTAVIUS_ITEM12_REPO", repo)
        .output()
        .unwrap();
    assert!(out.status.success(), "fresh-process worker must exit cleanly: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8(out.stdout).unwrap();
    stdout
        .lines()
        .find_map(|l| l.split_once("ITEM12:").map(|(_, value)| value))
        .expect("worker must print ITEM12 hash")
        .trim()
        .to_string()
}

#[test]
fn test_media_assets_byte_identical_across_fresh_process_reopen() {
    let dir = tempdir().unwrap();
    let fixture = canonical_fixture("item12_durability");
    let before = hash_entities(&fixture);
    let engine = VcsEngine::open_or_init(dir.path(), "item12_subprocess_reopen").unwrap();
    engine.save_version(&fixture, Some("base".into()), None, None).unwrap();
    drop(engine);
    let after = run_worker(dir.path());
    assert_eq!(after, before, "media assets must survive a fresh-process reopen byte-identically");
}

#[test]
fn test_media_lifecycle_branch_merge_restore_reopen() {
    let dir = tempdir().unwrap();
    let base = canonical_fixture("item12_lifecycle");
    let base_hash = hash_entities(&base);
    let engine = VcsEngine::open_or_init(dir.path(), "item12_lifecycle").unwrap();
    let s1 = engine.save_version(&base, Some("base".into()), None, None).unwrap();
    let base_commit = s1.commit_id.clone();
    let main_branch = engine.repo.get_head_branch().unwrap();
    let reg = create_core_subsystem_registry();

    // Branch A: persist_status on asset-broll-city -> pending
    let branch_a = engine.create_branch("feat/pending", Some(base_commit.clone()), None).unwrap();
    engine.switch_branch(&branch_a.id).unwrap();
    let mut state_a = reg.read(&octavius_vcs::SubsystemId::new("media"), &base).unwrap();
    for asset in state_a.payload["media_assets"].as_array_mut().unwrap() {
        if asset["id"] == json!("asset-broll-city") {
            asset["persistStatus"] = json!("pending");
        }
    }
    let (s_a, _) = engine.save_candidate_version(&base, &[(octavius_vcs::SubsystemId::new("media"), state_a)], Some("broll pending".into()), None, None).unwrap();
    let a_commit = s_a.commit_id.clone();

    // Back on Main: rename interview asset
    engine.switch_branch(&main_branch.id).unwrap();
    let mut state_b = reg.read(&octavius_vcs::SubsystemId::new("media"), &base).unwrap();
    for asset in state_b.payload["media_assets"].as_array_mut().unwrap() {
        if asset["id"] == json!("asset-interview-raw") {
            asset["name"] = json!("Interview_AngleA_v2.mp4");
        }
    }
    let _ = engine.save_candidate_version(&base, &[(octavius_vcs::SubsystemId::new("media"), state_b)], Some("interview rename".into()), None, None).unwrap();

    // Merge branch A into Main — disjoint metadata edits must merge cleanly.
    let combine = engine.combine_branches(&a_commit, None, None).unwrap();
    match combine {
        octavius_vcs::CombineResult::Success { .. } => {}
        octavius_vcs::CombineResult::Conflict { conflicts, .. } => panic!("disjoint media edits must merge cleanly: {:?}", conflicts.iter().map(|c| &c.path).collect::<Vec<_>>()),
    }

    drop(engine);
    let merged = {
        let engine = VcsEngine::open_or_init(dir.path(), "item12_lifecycle").unwrap();
        engine.load_active_project().unwrap()
    };
    let interview = merged.media_assets.iter().find(|a| a.id == "asset-interview-raw").unwrap();
    let broll = merged.media_assets.iter().find(|a| a.id == "asset-broll-city").unwrap();
    assert_eq!(interview.name, "Interview_AngleA_v2.mp4", "main's rename must survive the merge");
    assert_eq!(broll.persist_status.as_deref(), Some("pending"), "branch's persist_status edit must survive the merge");

    // Restore the base; fresh-process reopen must show the base bytes.
    let engine = VcsEngine::open_or_init(dir.path(), "item12_lifecycle").unwrap();
    let restored = engine.restore_version(&base_commit, true).unwrap();
    assert_eq!(hash_entities(&restored), base_hash);
    drop(engine);
    let restored_hash = run_worker(dir.path());
    assert_eq!(restored_hash, base_hash);
}

#[test]
fn test_rejected_invalid_media_candidate_preserves_persisted_state() {
    let dir = tempdir().unwrap();
    let fixture = canonical_fixture("item12_gate_negative");
    let engine = VcsEngine::open_or_init(dir.path(), "item12_gate_negative").unwrap();
    engine.save_version(&fixture, Some("base".into()), None, None).unwrap();
    drop(engine);

    let engine = VcsEngine::open_or_init(dir.path(), "item12_gate_negative").unwrap();
    let active = engine.load_active_project().unwrap();
    let reg = create_core_subsystem_registry();
    let mut bad = reg.read(&octavius_vcs::SubsystemId::new("media"), &active).unwrap();
    // Corrupt the name of one asset beyond repair (empty string is fine to
    // commit; what must be rejected is a gate-failing kind).
    for asset in bad.payload["media_assets"].as_array_mut().unwrap() {
        if asset["id"] == json!("asset-interview-raw") {
            asset["kind"] = json!("film");
        }
    }
    let rejected = engine.save_candidate_version(&active, &[(octavius_vcs::SubsystemId::new("media"), bad)], Some("must fail".into()), None, None);
    assert!(rejected.is_err(), "invalid media candidate must be rejected by the gate");
    drop(engine);
    let after = run_worker(dir.path());
    assert_eq!(after, hash_entities(&fixture), "a rejected save must leave persisted state identical to the base");

    // Direct gate probe: an out-of-union kind rejects the project.
    let mut invalid = active.clone();
    invalid.media_assets[0].kind = "film".into();
    assert!(VcsOperations::validate_publication_gate(&invalid).is_err());
}
