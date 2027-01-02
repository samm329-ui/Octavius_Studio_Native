//! Phase 3, Item 15 (Library) durability: fresh-process proof that the
//! folder/upload records survive save -> branch -> merge -> restore -> reopen.

use octavius_core::fixtures::create_test_project;
use octavius_core::model::{Project, ProjectFolder, UploadType, UploadedFile};
use octavius_vcs::{create_core_subsystem_registry, VcsEngine};
use serde_json::{json, Value};
use tempfile::tempdir;

fn canonical_entities(p: &Project) -> Value {
    json!({ "folders": p.folders, "uploads": p.uploads })
}

fn hash_entities(p: &Project) -> String {
    octavius_vcs::sha256_hex(&serde_json::to_vec(&canonical_entities(p)).unwrap())
}

fn fixture_with_library(tag: &str) -> Project {
    let mut p = create_test_project(tag);
    p.folders.push(ProjectFolder { id: "folder-custom".into(), name: "Custom".into(), created_at: 1_700_000_000_000 });
    p.uploads.push(UploadedFile {
        id: "upload-a".into(), file_name: "b-roll.mp4".into(), file_path: "/media/broll.mp4".into(),
        file_size: 1234, content_type: "video/mp4".into(), upload_type: UploadType::Video,
        object_url: "file:///media/broll.mp4".into(), status: "completed".into(), progress: 1.0,
        created_at: 1_700_000_000_500, duration: Some(12.0), width: Some(1920), height: Some(1080),
        fps: Some(30.0), color: None, folder_id: Some("folder-custom".into()),
        probe: None, persist_status: None, asset_ref: None, decode_strategy: None,
        native_path: Some("/media/broll.mp4".into()), source_url: None,
    });
    p
}

#[test]
fn item15_subprocess_reopen_worker() {
    let Ok(repo) = std::env::var("OCTAVIUS_ITEM15_REPO") else { return; };
    let engine = VcsEngine::open_or_init(std::path::Path::new(&repo), "item15_subprocess_reopen").unwrap();
    let p = engine.load_active_project().unwrap();
    println!("ITEM15:{}", hash_entities(&p));
}

fn run_worker(repo: &std::path::Path) -> String {
    use std::process::Command;
    let exe = std::env::current_exe().unwrap();
    let out = Command::new(exe)
        .arg("--exact").arg("item15_subprocess_reopen_worker").arg("--nocapture")
        .env("OCTAVIUS_ITEM15_REPO", repo)
        .output()
        .unwrap();
    assert!(out.status.success(), "fresh-process worker must exit cleanly: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8(out.stdout).unwrap();
    stdout
        .lines()
        .find_map(|l| l.split_once("ITEM15:").map(|(_, value)| value))
        .expect("worker must print ITEM15 hash")
        .trim()
        .to_string()
}

#[test]
fn test_library_byte_identical_across_fresh_process_reopen() {
    let dir = tempdir().unwrap();
    let fixture = fixture_with_library("item15_durability");
    let before = hash_entities(&fixture);
    let engine = VcsEngine::open_or_init(dir.path(), "item15_subprocess_reopen").unwrap();
    engine.save_version(&fixture, Some("base".into()), None, None).unwrap();
    drop(engine);
    let after = run_worker(dir.path());
    assert_eq!(after, before, "folder/upload records must survive a fresh-process reopen byte-identically");
}

#[test]
fn test_library_lifecycle_branch_merge_restore_reopen() {
    let dir = tempdir().unwrap();
    let base = fixture_with_library("item15_lifecycle");
    let base_hash = hash_entities(&base);
    let engine = VcsEngine::open_or_init(dir.path(), "item15_lifecycle").unwrap();
    let s1 = engine.save_version(&base, Some("base".into()), None, None).unwrap();
    let base_commit = s1.commit_id.clone();
    let main_branch = engine.repo.get_head_branch().unwrap();
    let reg = create_core_subsystem_registry();

    // Branch A: rename the folder
    let branch_a = engine.create_branch("feat/rename", Some(base_commit.clone()), None).unwrap();
    engine.switch_branch(&branch_a.id).unwrap();
    let mut state_a = reg.read(&octavius_vcs::SubsystemId::new("library"), &base).unwrap();
    state_a.payload["folders"].as_array_mut().unwrap()[0]["name"] = json!("Custom Renamed");
    let (s_a, _) = engine.save_candidate_version(&base, &[(octavius_vcs::SubsystemId::new("library"), state_a)], Some("rename folder".into()), None, None).unwrap();
    let a_commit = s_a.commit_id.clone();

    // Back on Main: mark the upload failed
    engine.switch_branch(&main_branch.id).unwrap();
    let mut state_b = reg.read(&octavius_vcs::SubsystemId::new("library"), &base).unwrap();
    state_b.payload["uploads"].as_array_mut().unwrap()[0]["status"] = json!("failed");
    let _ = engine.save_candidate_version(&base, &[(octavius_vcs::SubsystemId::new("library"), state_b)], Some("mark upload failed".into()), None, None).unwrap();

    // Merge — disjoint field edits must merge cleanly.
    let combine = engine.combine_branches(&a_commit, None, None).unwrap();
    match combine {
        octavius_vcs::CombineResult::Success { .. } => {}
        octavius_vcs::CombineResult::Conflict { conflicts, .. } => panic!("disjoint library edits must merge cleanly: {:?}", conflicts.iter().map(|c| &c.path).collect::<Vec<_>>()),
    }

    drop(engine);
    let merged = {
        let engine = VcsEngine::open_or_init(dir.path(), "item15_lifecycle").unwrap();
        engine.load_active_project().unwrap()
    };
    assert_eq!(merged.folders[0].name, "Custom Renamed");
    assert_eq!(merged.uploads[0].status, "failed");

    // Restore the base; fresh-process reopen must show the base bytes.
    let engine = VcsEngine::open_or_init(dir.path(), "item15_lifecycle").unwrap();
    let restored = engine.restore_version(&base_commit, true).unwrap();
    assert_eq!(hash_entities(&restored), base_hash);
    drop(engine);
    let restored_hash = run_worker(dir.path());
    assert_eq!(restored_hash, base_hash);
}

#[test]
fn test_rejected_dangling_library_candidate_preserves_persisted_state() {
    let dir = tempdir().unwrap();
    let fixture = fixture_with_library("item15_gate_negative");
    let engine = VcsEngine::open_or_init(dir.path(), "item15_gate_negative").unwrap();
    engine.save_version(&fixture, Some("base".into()), None, None).unwrap();
    drop(engine);

    let engine = VcsEngine::open_or_init(dir.path(), "item15_gate_negative").unwrap();
    let active = engine.load_active_project().unwrap();
    let reg = create_core_subsystem_registry();
    let mut bad = reg.read(&octavius_vcs::SubsystemId::new("library"), &active).unwrap();
    bad.payload["uploads"].as_array_mut().unwrap()[0]["folderId"] = json!("folder-missing");
    let rejected = engine.save_candidate_version(&active, &[(octavius_vcs::SubsystemId::new("library"), bad)], Some("must fail".into()), None, None);
    assert!(rejected.is_err(), "an upload referencing a missing folder must be rejected by the gate");
    drop(engine);
    let after = run_worker(dir.path());
    assert_eq!(after, hash_entities(&fixture), "a rejected library save must leave persisted state identical to the base");
}
