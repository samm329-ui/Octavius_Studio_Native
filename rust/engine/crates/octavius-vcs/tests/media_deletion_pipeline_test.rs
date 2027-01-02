//! Phase 3, Item 12 (Media) — deletion through the production candidate pipeline.
//!
//! Required acceptance evidence that the publication gate, not merely an
//! isolated adapter test, enforces clip→asset closure:
//!
//! 1. A valid project contains an asset referenced by a clip.
//! 2. A candidate deletes the asset while the clip reference remains.
//! 3. The candidate is rejected; publication does not occur.
//! 4. The active project (and persisted bytes) remain unchanged.
//! 5. Nothing is committed; HEAD does not move.
//! 6. A fresh process reopens and confirms the asset + clip reference intact.
//!
//! And the valid counterpart: once all references are removed, deleting the
//! asset succeeds.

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
    let mut refs: Vec<(String, String)> = p.clips.iter()
        .filter_map(|(id, c)| c.asset_id.as_ref().map(|a| (id.clone(), a.clone())))
        .collect();
    refs.sort();
    json!({
        "media_assets": p.media_assets,
        "clip_refs": refs,
    })
}

fn hash_entities(p: &Project) -> String {
    octavius_vcs::sha256_hex(&serde_json::to_vec(&canonical_entities(p)).unwrap())
}

#[test]
fn item12_deletion_subprocess_reopen_worker() {
    let Ok(repo) = std::env::var("OCTAVIUS_ITEM12_DEL_REPO") else { return; };
    let engine = VcsEngine::open_or_init(std::path::Path::new(&repo), "item12_deletion_pipeline").unwrap();
    let p = engine.load_active_project().unwrap();
    println!("ITEM12DEL:{}", hash_entities(&p));
}

fn run_worker(repo: &std::path::Path) -> String {
    use std::process::Command;
    let exe = std::env::current_exe().unwrap();
    let out = Command::new(exe)
        .arg("--exact").arg("item12_deletion_subprocess_reopen_worker").arg("--nocapture")
        .env("OCTAVIUS_ITEM12_DEL_REPO", repo)
        .output()
        .unwrap();
    assert!(out.status.success(), "fresh-process worker must exit cleanly: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8(out.stdout).unwrap();
    stdout
        .lines()
        .find_map(|l| l.split_once("ITEM12DEL:").map(|(_, value)| value))
        .expect("worker must print ITEM12DEL hash")
        .trim()
        .to_string()
}

#[test]
fn deletion_under_clip_reference_is_rejected_and_everything_survives() {
    let dir = tempdir().unwrap();
    let base = canonical_fixture("item12_deletion_reject");
    let base_hash = hash_entities(&base);

    let engine = VcsEngine::open_or_init(dir.path(), "item12_deletion_pipeline").unwrap();
    engine.save_version(&base, Some("base".into()), None, None).unwrap();
    let head_before = engine.repo.get_head_branch().unwrap().head_commit_id.clone();

    // STEP 2→3: candidate deletes the referenced asset while clips keep referencing it.
    let reg = create_core_subsystem_registry();
    let mut media_state = reg.read(&octavius_vcs::SubsystemId::new("media"), &base).unwrap();
    let kept: Vec<Value> = media_state.payload["media_assets"].as_array().unwrap()
        .iter()
        .filter(|a| a["id"] != json!("asset-broll-city"))
        .cloned()
        .collect();
    media_state.payload["media_assets"] = json!(kept);
    let res = engine.save_candidate_version(&base, &[(octavius_vcs::SubsystemId::new("media"), media_state)],
        Some("delete broll asset".into()), None, None);
    let err = res.unwrap_err().to_string();
    assert!(err.contains("MEDIA_REFERENCE_DANGLING"),
        "deletion under a clip reference must be rejected naming MEDIA_REFERENCE_DANGLING, got: {}", err);

    // STEP 4→5: active project unchanged; HEAD unmoved; nothing published.
    let head_after = engine.repo.get_head_branch().unwrap().head_commit_id.clone();
    assert_eq!(head_before, head_after, "branch HEAD must not move when the candidate is rejected");
    let head_commit = engine.repo.read_commit(head_after.as_deref().unwrap()).unwrap();
    assert_eq!(head_commit.sequence_number, 1, "no additional commit may be created");
    drop(engine);

    // STEP 6: fresh process reopens; original asset + clip reference must be intact.
    let hash_after = run_worker(dir.path());
    assert_eq!(hash_after, base_hash, "fresh-process reopen must show the original assets and clip references");

    // Belt and braces: reopen in-process and verify references explicitly.
    let engine2 = VcsEngine::open_or_init(dir.path(), "item12_deletion_pipeline").unwrap();
    let reopened = engine2.load_active_project().unwrap();
    assert!(reopened.media_assets.iter().any(|a| a.id == "asset-broll-city"), "broll-city asset must still exist after reopen");
    let broll_clip = reopened.clips.values().find(|c| c.asset_id.as_deref() == Some("asset-broll-city")).expect("a clip must still reference the asset");
    assert_eq!(broll_clip.asset_id.as_deref(), Some("asset-broll-city"));
}

#[test]
fn deletion_after_all_references_removed_succeeds() {
    let dir = tempdir().unwrap();
    let base = canonical_fixture("item12_deletion_ok");

    let engine = VcsEngine::open_or_init(dir.path(), "item12_deletion_pipeline").unwrap();
    let base_commit = engine.save_version(&base, Some("base".into()), None, None).unwrap();
    let reg = create_core_subsystem_registry();

    // STEP A: candidate clears the broll-city clip reference.
    let mut clip_state = reg.read(&octavius_vcs::SubsystemId::new("clip"), &base).unwrap();
    {
        let clips = clip_state.payload["clips"].as_object_mut().unwrap();
        for (_, c) in clips.iter_mut() {
            if c["asset_id"] == json!("asset-broll-city") {
                c["asset_id"] = Value::Null;
            }
        }
    }
    let (s1, refreshed) = engine.save_candidate_version(&base, &[(octavius_vcs::SubsystemId::new("clip"), clip_state)],
        Some("drop broll reference".into()), None, None).unwrap();
    assert_ne!(s1.commit_id, base_commit.commit_id);
    assert!(refreshed.clips.values().all(|c| c.asset_id.as_deref() != Some("asset-broll-city")),
        "the reference must be gone before deletion");

    // STEP B: candidate deletes the broll-city asset — now legal.
    let mut media_state = reg.read(&octavius_vcs::SubsystemId::new("media"), &refreshed).unwrap();
    let kept: Vec<Value> = media_state.payload["media_assets"].as_array().unwrap()
        .iter()
        .filter(|a| a["id"] != json!("asset-broll-city"))
        .cloned()
        .collect();
    media_state.payload["media_assets"] = json!(kept);
    let res = engine.save_candidate_version(&refreshed, &[(octavius_vcs::SubsystemId::new("media"), media_state)],
        Some("drop broll asset".into()), None, None);
    assert!(res.is_ok(), "deletion with no remaining references must succeed: {:?}", res.err());

    let active = engine.load_active_project().unwrap();
    assert!(active.media_assets.iter().all(|a| a.id != "asset-broll-city"));
    assert!(active.media_assets.iter().any(|a| a.id == "asset-interview-raw"), "unrelated asset is preserved");
    assert!(VcsOperations::validate_publication_gate(&active).is_ok());
    let _ = base_commit;
}
