//! Phase 3, Item 11 durability: fresh-process proof that `project.global_grading`
//! (enabled + params incl. Lumetri-style module shapes) survives
//! save -> branch -> merge -> restore -> reopen byte-identically.

use octavius_core::fixtures::create_test_project;
use octavius_core::model::Project;
use octavius_vcs::{create_core_subsystem_registry, VcsEngine, VcsOperations};
use serde_json::{json, Value};
use tempfile::tempdir;

fn fixture() -> Project {
    let mut p = create_test_project("item11_durability");
    p.global_grading.enabled = true;
    p.global_grading.params = json!({
        "basicCorrection": {
            "temperature": 5600.0,
            "exposure": 0.75,
            "highlights": 0.1
        },
        "creative": {
            "intensity": 0.35,
            "fadedFilm": 0.2
        },
        "curves": {
            "rgbCurves": {
                "master": {
                    "points": [
                        {"x": 0, "y": 0},
                        {"x": 64, "y": 66},
                        {"x": 127, "y": 127},
                        {"x": 255, "y": 255}
                    ]
                }
            }
        }
    });
    p
}

fn canonical_entities(p: &Project) -> Value {
    json!({
        "enabled": p.global_grading.enabled,
        "params": p.global_grading.params,
    })
}

fn hash_entities(p: &Project) -> String {
    octavius_vcs::sha256_hex(&serde_json::to_vec(&canonical_entities(p)).unwrap())
}

#[test]
fn item11_subprocess_reopen_worker() {
    let Ok(repo) = std::env::var("OCTAVIUS_ITEM11_REPO") else { return; };
    let engine = VcsEngine::open_or_init(std::path::Path::new(&repo), "item11_subprocess_reopen").unwrap();
    let p = engine.load_active_project().unwrap();
    println!("ITEM11:{}", hash_entities(&p));
}

fn run_worker(repo: &std::path::Path) -> String {
    use std::process::Command;
    let exe = std::env::current_exe().unwrap();
    let out = Command::new(exe)
        .arg("--exact").arg("item11_subprocess_reopen_worker").arg("--nocapture")
        .env("OCTAVIUS_ITEM11_REPO", repo)
        .output()
        .unwrap();
    assert!(out.status.success(), "fresh-process worker must exit cleanly: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8(out.stdout).unwrap();
    stdout
        .lines()
        .find_map(|l| l.split_once("ITEM11:").map(|(_, value)| value))
        .expect("worker must print ITEM11 hash")
        .trim()
        .to_string()
}

#[test]
fn test_global_grading_byte_identical_across_fresh_process_reopen() {
    let dir = tempdir().unwrap();
    let fixture = fixture();
    let before = hash_entities(&fixture);
    let engine = VcsEngine::open_or_init(dir.path(), "item11_subprocess_reopen").unwrap();
    engine.save_version(&fixture, Some("base".into()), None, None).unwrap();
    drop(engine);
    let after = run_worker(dir.path());
    assert_eq!(after, before, "global grading must survive a fresh-process reopen byte-identically");
}

#[test]
fn test_global_grading_lifecycle_branch_merge_restore_reopen() {
    let dir = tempdir().unwrap();
    let base = fixture();
    let base_hash = hash_entities(&base);
    let engine = VcsEngine::open_or_init(dir.path(), "item11_lifecycle").unwrap();
    let s1 = engine.save_version(&base, Some("base".into()), None, None).unwrap();
    let base_commit = s1.commit_id.clone();
    let main_branch = engine.repo.get_head_branch().unwrap();
    let reg = create_core_subsystem_registry();

    // Branch A: lower highlights.
    let branch_a = engine.create_branch("feat/highlights", Some(base_commit.clone()), None).unwrap();
    engine.switch_branch(&branch_a.id).unwrap();
    let mut state_a = reg.read(&octavius_vcs::SubsystemId::new("color-grading"), &base).unwrap();
    state_a.payload["global_grading"]["params"]["basicCorrection"]["highlights"] = json!(0.45);
    let (s_a, _) = engine.save_candidate_version(&base, &[(octavius_vcs::SubsystemId::new("color-grading"), state_a)], Some("highlights 0.45".into()), None, None).unwrap();
    let a_commit = s_a.commit_id.clone();

    // Back on Main: lower exposure.
    engine.switch_branch(&main_branch.id).unwrap();
    let mut state_b = reg.read(&octavius_vcs::SubsystemId::new("color-grading"), &base).unwrap();
    state_b.payload["global_grading"]["params"]["basicCorrection"]["exposure"] = json!(0.95);
    let (s_b, _) = engine.save_candidate_version(&base, &[(octavius_vcs::SubsystemId::new("color-grading"), state_b)], Some("exposure 0.95".into()), None, None).unwrap();
    let _ = s_b;

    // Merge branch A into Main — disjoint sub-key edits must merge cleanly.
    let combine = engine.combine_branches(&a_commit, None, None).unwrap();
    match combine {
        octavius_vcs::CombineResult::Success { .. } => {}
        octavius_vcs::CombineResult::Conflict { conflicts, .. } => panic!("disjoint grading sub-key edits must merge cleanly: {:?}", conflicts.iter().map(|c| &c.path).collect::<Vec<_>>()),
    }

    drop(engine);
    let merged = {
        let engine = VcsEngine::open_or_init(dir.path(), "item11_lifecycle").unwrap();
        engine.load_active_project().unwrap()
    };
    assert_eq!(merged.global_grading.params["basicCorrection"]["exposure"], 0.95, "main's exposure edit must survive the merge");
    assert_eq!(merged.global_grading.params["basicCorrection"]["highlights"], 0.45, "branch's highlights edit must survive the merge");

    // Restore the base; fresh-process reopen must show the base bytes.
    let engine = VcsEngine::open_or_init(dir.path(), "item11_lifecycle").unwrap();
    let restored = engine.restore_version(&base_commit, true).unwrap();
    assert_eq!(hash_entities(&restored), base_hash);
    drop(engine);
    let restored_hash = run_worker(dir.path());
    assert_eq!(restored_hash, base_hash);
}

#[test]
fn test_rejected_invalid_grading_candidate_preserves_persisted_state() {
    let dir = tempdir().unwrap();
    let fixture = fixture();
    let engine = VcsEngine::open_or_init(dir.path(), "item11_gate_negative").unwrap();
    engine.save_version(&fixture, Some("base".into()), None, None).unwrap();
    drop(engine);

    let engine = VcsEngine::open_or_init(dir.path(), "item11_gate_negative").unwrap();
    let active = engine.load_active_project().unwrap();
    let reg = create_core_subsystem_registry();
    let mut bad = reg.read(&octavius_vcs::SubsystemId::new("color-grading"), &active).unwrap();
    bad.payload["global_grading"]["params"] = json!("definitely-not-an-object");
    let rejected = engine.save_candidate_version(&active, &[(octavius_vcs::SubsystemId::new("color-grading"), bad)], Some("must fail".into()), None, None);
    assert!(rejected.is_err(), "invalid global grading candidate must be rejected by the gate");
    drop(engine);
    let after = run_worker(dir.path());
    assert_eq!(after, hash_entities(&fixture), "a rejected grading save must leave persisted state identical to the base");

    let mut invalid = active.clone();
    invalid.global_grading.params = json!([1, 2, 3]);
    assert!(VcsOperations::validate_publication_gate(&invalid).is_err());
}
