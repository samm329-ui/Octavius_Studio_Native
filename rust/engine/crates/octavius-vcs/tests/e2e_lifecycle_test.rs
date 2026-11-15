//! Phase 2 Task 5.3: End-to-End Lifecycle Validation (§B, §15.2, §20.2).
//!
//! Executes the complete 9-step lifecycle scenario:
//! Create -> Save -> Commit -> Branch -> Independent Edits -> Merge -> Restore -> Restart -> Verify.

use octavius_core::model::{
    create_empty_project, Background, CanvasSize, Clip, ClipType, MediaAsset, Project, Sequence,
    SequenceTimebase, TimeRange, Track, TrackGroup, TrackType, Transform,
};
use octavius_vcs::adapter::*;
use octavius_vcs::maintenance::VcsMaintenance;
use octavius_vcs::repository::refs_manifest::RefsManifest;
use octavius_vcs::{CombineResult, VcsEngine};
use serde_json::json;
use std::process::Command;
use tempfile::tempdir;

fn build_lifecycle_project(proj_id: &str) -> Project {
    let mut p = create_empty_project("Feature Film Cut");
    p.id = proj_id.to_string();
    p.version = 2;
    p.root_sequence_id = "seq-main".to_string();
    p.background = Background { bg_type: "color".to_string(), value: "#050505".to_string() };
    p.view_timeline = true;
    p.tracks.clear();
    p.clips.clear();
    p.sequences.clear();

    p.sequences.insert("seq-main".to_string(), Sequence {
        id: "seq-main".to_string(),
        name: "Main Timeline".to_string(),
        duration: 12000.0,
        fps: 23.976,
        canvas: CanvasSize { width: 1920, height: 1080 },
        track_ids: vec!["trk-v1".to_string(), "trk-v2".to_string(), "trk-a1".to_string()],
        background: Default::default(),
        timebase: Some(SequenceTimebase { num: 24000, den: 1001 }),
    });

    let trk_v1 = Track {
        id: "trk-v1".to_string(), track_type: TrackType::Video, group: TrackGroup::Video,
        name: "V1".to_string(), order: 0, locked: false, muted: false, hidden: false,
        clip_ids: vec!["clip-v1-hero".to_string()], paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
    };
    let trk_v2 = Track {
        id: "trk-v2".to_string(), track_type: TrackType::Video, group: TrackGroup::Video,
        name: "V2".to_string(), order: 1, locked: false, muted: false, hidden: false,
        clip_ids: vec!["clip-v2-broll".to_string()], paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
    };
    let trk_a1 = Track {
        id: "trk-a1".to_string(), track_type: TrackType::Audio, group: TrackGroup::Audio,
        name: "A1".to_string(), order: 2, locked: false, muted: false, hidden: false,
        clip_ids: vec!["clip-a1-voice".to_string()], paired_track_id: None, format: None,
    solo: false,
    applied_effects: vec![],
    };
    p.tracks.insert("trk-v1".to_string(), trk_v1);
    p.tracks.insert("trk-v2".to_string(), trk_v2);
    p.tracks.insert("trk-a1".to_string(), trk_a1);

    let mk_clip = |id: &str, name: &str, trk: &str, asset: &str, from: f64, to: f64, ty: ClipType| Clip {
        id: id.to_string(), name: name.to_string(), track_id: trk.to_string(),
        asset_id: Some(asset.to_string()), clip_type: ty,
        display: TimeRange { from, to }, trim: TimeRange { from: 0.0, to: to - from },
        transform: Transform::default(), details: json!({}), applied_effects: Vec::new(),
        effect_ids: Vec::new(), keyframe_ids: Vec::new(), metadata: None, link_group_id: None,
        is_rotoscope_subject: false, rotoscope_source_track_id: None, rotoscope_matte_set_id: None,
        rotoscope_matte_version: None, rotoscope_matte_quality: None, label: None,
        is_merged: false, merged_clip_data: None, source_fps: None, source_duration: None,
        insertion_in: None, insertion_out: None,
    };
    p.clips.insert("clip-v1-hero".to_string(), mk_clip("clip-v1-hero", "Hero Master", "trk-v1", "asset-v1.mp4", 0.0, 5000.0, ClipType::Video));
    p.clips.insert("clip-v2-broll".to_string(), mk_clip("clip-v2-broll", "B-Roll Cut", "trk-v2", "asset-v2.mp4", 1000.0, 4000.0, ClipType::Video));
    p.clips.insert("clip-a1-voice".to_string(), mk_clip("clip-a1-voice", "Voiceover Track", "trk-a1", "asset-a1.wav", 0.0, 5000.0, ClipType::Audio));

    // The Item 12 publication gate requires clip→asset references to resolve;
    // register the three referenced assets (previously the project relied on
    // dangling clip references).
    let mk_asset = |id: &str, name: &str, kind: &str, dur: f64| MediaAsset {
        id: id.to_string(), name: name.to_string(), kind: kind.to_string(),
        duration: Some(dur), width: Some(1920), height: Some(1080), fps: Some(23.976),
        probe: None, persist_status: Some("persisted".to_string()),
        asset_ref: Some(format!("sha256-{}", id.replace(['.', '-'], "0"))),
        decode_strategy: Some("browser".to_string()), native_path: Some(id.to_string()),
        source_url: None, provenance: None,
    };
    p.media_assets.push(mk_asset("asset-v1.mp4", "Hero.mp4", "video", 5000.0));
    p.media_assets.push(mk_asset("asset-v2.mp4", "Broll.mp4", "video", 3000.0));
    p.media_assets.push(mk_asset("asset-a1.wav", "Voice.wav", "audio", 5000.0));
    p
}

#[test]
fn lifecycle_restart_worker() {
    let Ok(action) = std::env::var("OCTAVIUS_LIFECYCLE_ACTION") else { return; };
    if action == "reopen_and_verify" {
        let repo_dir = std::env::var("OCTAVIUS_LIFECYCLE_REPO").unwrap();
        let proj_id = std::env::var("OCTAVIUS_LIFECYCLE_PROJ_ID").unwrap();
        let restore_commit_id = std::env::var("OCTAVIUS_LIFECYCLE_COMMIT").unwrap();
        let merge_commit_id = std::env::var("OCTAVIUS_LIFECYCLE_MERGE_COMMIT").unwrap();
        let base_commit_id = std::env::var("OCTAVIUS_LIFECYCLE_BASE_COMMIT").unwrap();
        let main_commit_id = std::env::var("OCTAVIUS_LIFECYCLE_MAIN_COMMIT").unwrap();
        let feat_commit_id = std::env::var("OCTAVIUS_LIFECYCLE_FEAT_COMMIT").unwrap();
        let feat_branch_id = std::env::var("OCTAVIUS_LIFECYCLE_FEAT_BRANCH").unwrap();

        let engine = VcsEngine::open_or_init(std::path::Path::new(&repo_dir), &proj_id)
            .expect("Fresh process repo open failed");

        // 1. Recovery status verification
        octavius_vcs::transaction::TransactionManager::check_recovery_required(&engine.repo.root)
            .expect("Fresh process recovery check failed");

        // 2. HEAD and active branch verification
        let head = engine.repo.get_head_branch().unwrap();
        assert_eq!(head.id, "main");
        assert_eq!(head.name, "Main");
        assert_eq!(head.head_commit_id.as_deref(), Some(restore_commit_id.as_str()));
        let manifest = RefsManifest::load(&engine.repo.root).unwrap();
        assert_eq!(manifest.head.branch.as_deref(), Some(head.id.as_str()));
        assert!(manifest.head.detached_commit.is_none());

        // 3. Branch reference targets
        let feat_branch = engine.repo.get_branch(&feat_branch_id).unwrap();
        assert_eq!(feat_branch.head_commit_id.as_deref(), Some(feat_commit_id.as_str()));

        // 4. Commit DAG and merge parents
        let restore_commit = engine.repo.read_commit(&restore_commit_id).unwrap();
        assert_eq!(restore_commit.parents, vec![merge_commit_id.clone()]);
        let merge_commit = engine.repo.read_commit(&merge_commit_id).unwrap();
        assert_eq!(merge_commit.parents, vec![main_commit_id.clone(), feat_commit_id.clone()]);

        // 5. Historical merge commit readability & project verification
        let merge_snapshot = engine.repo.read_snapshot(&merge_commit.snapshot_id).unwrap();
        let merge_proj = merge_snapshot.decode_project().unwrap();
        assert_eq!(merge_proj.tracks["trk-v1"].name, "Track 1 - Hero Master");
        assert_eq!(merge_proj.clips.len(), 4);

        // 6. Restored project canonical content hash & hydration
        let active_proj = engine.load_active_project().expect("Fresh project hydration failed");
        let (_, active_hash) = octavius_vcs::canonical::canonicalize_project(&active_proj).unwrap();
        assert_eq!(active_hash, restore_commit.snapshot_id);
        let base_commit = engine.repo.read_commit(&base_commit_id).unwrap();
        assert_eq!(restore_commit.snapshot_id, base_commit.snapshot_id);

        // 7. Project, sequence, track and clip identity
        assert_eq!(active_proj.id, proj_id);
        assert_eq!(active_proj.name, "Feature Film Cut");
        assert!(active_proj.sequences.contains_key("seq-main"));
        assert_eq!(active_proj.tracks.len(), 3);
        assert_eq!(active_proj.clips.len(), 3);
        assert!(!active_proj.clips.contains_key("clip-v2-drone"));

        // 8. Ordered track membership and derived clip projections
        assert_eq!(active_proj.tracks["trk-v1"].name, "V1");
        assert_eq!(active_proj.tracks["trk-v1"].clip_ids, vec!["clip-v1-hero"]);
        assert_eq!(active_proj.clips["clip-v1-hero"].track_id, "trk-v1");
        assert_eq!(active_proj.tracks["trk-v2"].clip_ids, vec!["clip-v2-broll"]);
        assert_eq!(active_proj.clips["clip-v2-broll"].track_id, "trk-v2");

        // 9. Exact sequence rational timebase
        let tb = active_proj.sequences["seq-main"].timebase.as_ref().unwrap();
        assert_eq!(tb.num, 24000);
        assert_eq!(tb.den, 1001);

        // 10. Repository integrity
        let integ = VcsMaintenance::verify_integrity(&engine.repo).unwrap();
        assert!(integ.is_healthy);
        std::process::exit(0);
    }
}

#[test]
fn test_nine_step_lifecycle_validation() {
    let temp_dir = tempdir().unwrap();
    let proj_dir = temp_dir.path();
    let proj_id = "proj-e2e-lifecycle";

    // STEP 1: CREATE
    let engine = VcsEngine::open_or_init(proj_dir, proj_id).unwrap();
    let p_initial = build_lifecycle_project(proj_id);
    let reg = create_core_subsystem_registry();
    assert!(reg.validate_all(&p_initial).unwrap().is_empty());

    // STEP 2: SAVE
    let s1 = engine.save_version(&p_initial, Some("Initial Master".into()), Some("Lead Editor".into()), None).unwrap();
    let base_commit_id = s1.commit_id.clone();
    let c1 = engine.repo.read_commit(&base_commit_id).unwrap();
    let base_snapshot = engine.repo.read_snapshot(&c1.snapshot_id).unwrap();
    assert_eq!(base_snapshot.decode_project().unwrap().name, "Feature Film Cut");

    // STEP 3: COMMIT
    let head_branch = engine.repo.get_head_branch().unwrap();
    assert_eq!(head_branch.head_commit_id.as_deref(), Some(base_commit_id.as_str()));
    assert!(c1.parents.is_empty());

    // STEP 4: BRANCH
    let feature_branch = engine.create_branch("feature/track-rename", Some(base_commit_id.clone()), None).unwrap();
    assert_eq!(feature_branch.head_commit_id.as_deref(), Some(base_commit_id.as_str()));

    // STEP 5: INDEPENDENT EDITS
    // Branch A: Rename Track 1
    engine.switch_branch(&feature_branch.id).unwrap();
    let mut trk_state_a = reg.read(&SubsystemId::new("track"), &p_initial).unwrap();
    trk_state_a.payload["tracks"]["trk-v1"]["name"] = json!("Track 1 - Hero Master");
    let (s_feat, _) = engine.save_candidate_version(&p_initial, &[(SubsystemId::new("track"), trk_state_a)], Some("Rename Track 1".into()), None, None).unwrap();
    let feat_commit_id = s_feat.commit_id;

    // Branch B: Add Clip to Track 2
    engine.switch_branch(&head_branch.id).unwrap();
    let mut trk_state_b = reg.read(&SubsystemId::new("track"), &p_initial).unwrap();
    trk_state_b.payload["tracks"]["trk-v2"]["clip_ids"].as_array_mut().unwrap().push(json!("clip-v2-drone"));

    let mut clip_state_b = reg.read(&SubsystemId::new("clip"), &p_initial).unwrap();
    clip_state_b.payload["clips"]["clip-v2-drone"] = json!({
        "id": "clip-v2-drone", "name": "Drone Cut", "track_id": "trk-v2", "asset_id": "asset-drone.mp4",
        "type": "video", "display": { "from": 4000.0, "to": 7000.0 }, "source": { "from": 0.0, "to": 3000.0 }
    });
    // Item 12 gate: clip→asset references must resolve, so the drone asset is
    // registered in the same candidate (clip + track + media candidate).
    let mut media_state_b = reg.read(&SubsystemId::new("media"), &p_initial).unwrap();
    let mut assets = media_state_b.payload["media_assets"].as_array().unwrap().clone();
    assets.push(json!({
        "id": "asset-drone.mp4", "name": "Drone.mp4", "kind": "video",
        "duration": 3000.0, "width": 1920, "height": 1080, "fps": 23.976,
        "persistStatus": "persisted", "assetRef": "sha256-drone-ref",
        "decodeStrategy": "native", "nativePath": "asset-drone.mp4"
    }));
    media_state_b.payload["media_assets"] = json!(assets);
    let (s_main, _) = engine.save_candidate_version(&p_initial, &[
        (SubsystemId::new("track"), trk_state_b), (SubsystemId::new("clip"), clip_state_b), (SubsystemId::new("media"), media_state_b),
    ], Some("Add Drone Clip to Track 2".into()), None, None).unwrap();
    let main_commit_id = s_main.commit_id;

    // STEP 6: MERGE
    let combine_res = engine.combine_branches(&feat_commit_id, None, None).unwrap();
    let (merge_commit_id, merged) = match combine_res {
        CombineResult::Success { commit_id, merged_project } => (commit_id, merged_project),
        CombineResult::Conflict { .. } => panic!("Expected clean merge"),
    };
    assert_eq!(merged.tracks["trk-v1"].name, "Track 1 - Hero Master");
    assert_eq!(merged.tracks["trk-v2"].clip_ids, vec!["clip-v2-broll", "clip-v2-drone"]);
    assert_eq!(merged.clips["clip-v2-drone"].track_id, "trk-v2");
    assert_eq!(merged.clips.len(), 4);
    assert_eq!(merged.sequences["seq-main"].timebase.as_ref().unwrap().num, 24000);
    assert!(reg.validate_all(&merged).unwrap().is_empty());

    let merge_commit = engine.repo.read_commit(&merge_commit_id).unwrap();
    assert_eq!(merge_commit.parents, vec![main_commit_id.clone(), feat_commit_id.clone()]);

    // STEP 7: RESTORE PRE-MERGE
    let restored = engine.restore_version(&base_commit_id, true).unwrap();
    assert_eq!(restored.name, "Feature Film Cut");
    assert_eq!(restored.tracks["trk-v1"].name, "V1");
    assert_eq!(restored.tracks["trk-v2"].clip_ids, vec!["clip-v2-broll"]);
    assert!(!restored.clips.contains_key("clip-v2-drone"));
    assert_eq!(restored.clips.len(), 3);

    let head_after_restore = engine.repo.get_head_branch().unwrap();
    assert_eq!(head_after_restore.name, "Main");
    let restore_commit_id = head_after_restore.head_commit_id.unwrap();
    assert_ne!(restore_commit_id, merge_commit_id);

    let restore_commit = engine.repo.read_commit(&restore_commit_id).unwrap();
    assert_eq!(restore_commit.parents, vec![merge_commit_id.clone()]);
    assert_eq!(restore_commit.snapshot_id, c1.snapshot_id);

    let historical_merge = engine.repo.read_commit(&merge_commit_id).unwrap();
    assert_eq!(historical_merge.parents, vec![main_commit_id.clone(), feat_commit_id.clone()]);

    let feat_check = engine.repo.get_branch(&feature_branch.id).unwrap();
    assert_eq!(feat_check.head_commit_id.as_deref(), Some(feat_commit_id.as_str()));

    let manifest_after_restore = RefsManifest::load(&engine.repo.root).unwrap();
    assert!(manifest_after_restore.generation >= 5);
    assert_eq!(manifest_after_restore.head.branch.as_deref(), Some(head_after_restore.id.as_str()));
    assert!(manifest_after_restore.head.detached_commit.is_none());

    // STEP 8: RESTART (FRESH PROCESS)
    let exe = std::env::current_exe().unwrap();
    let status = Command::new(exe)
        .arg("--exact").arg("lifecycle_restart_worker").arg("--nocapture")
        .env("OCTAVIUS_LIFECYCLE_ACTION", "reopen_and_verify")
        .env("OCTAVIUS_LIFECYCLE_REPO", proj_dir.to_str().unwrap())
        .env("OCTAVIUS_LIFECYCLE_PROJ_ID", proj_id)
        .env("OCTAVIUS_LIFECYCLE_COMMIT", &restore_commit_id)
        .env("OCTAVIUS_LIFECYCLE_MERGE_COMMIT", &merge_commit_id)
        .env("OCTAVIUS_LIFECYCLE_BASE_COMMIT", &base_commit_id)
        .env("OCTAVIUS_LIFECYCLE_MAIN_COMMIT", &main_commit_id)
        .env("OCTAVIUS_LIFECYCLE_FEAT_COMMIT", &feat_commit_id)
        .env("OCTAVIUS_LIFECYCLE_FEAT_BRANCH", &feature_branch.id)
        .status().expect("Failed to spawn fresh process");
    assert_eq!(status.code(), Some(0));

    // STEP 9: FINAL VERIFICATION
    let reopened = VcsEngine::open_or_init(proj_dir, proj_id).unwrap();
    let integrity = VcsMaintenance::verify_integrity(&reopened.repo).unwrap();
    assert!(integrity.is_healthy);
    let manifest = RefsManifest::load(&reopened.repo.root).unwrap();
    assert!(manifest.generation >= 5);
    let active = reopened.load_active_project().unwrap();
    assert_eq!(active.clips.len(), 3);
    assert_eq!(active.tracks.len(), 3);
    assert_eq!(active.sequences["seq-main"].timebase.as_ref().unwrap().den, 1001);
}

#[test]
fn switch_branch_refuses_dirty_working_file_on_detached_head_and_fails_closed_on_corrupt_head_commit() {
    let dir = tempfile::tempdir().unwrap();
    let engine = VcsEngine::open_or_init(dir.path(), "switch_obs1").unwrap();
    let mut proj = build_lifecycle_project("switch_obs1");
    let c1 = engine.save_version(&proj, Some("v1".into()), None, None).unwrap();
    let alt = engine.create_branch("alt", Some(c1.commit_id.clone()), None).unwrap();

    // Advance main to distinct c2 so alt's target commit c1 remains valid & separate.
    proj.name = "Cut v2".to_string();
    let c2 = engine.save_version(&proj, Some("v2".into()), None, None).unwrap();

    // 1. Detached HEAD + dirty working file must refuse with WorkingTreeDirty
    let mut manifest = RefsManifest::load(&engine.repo.root).unwrap();
    manifest.head.branch = None;
    manifest.head.detached_commit = Some(c2.commit_id.clone());
    manifest.generation += 1;
    manifest.save(&engine.repo.root, None).unwrap();

    let wf = dir.path().join("switch_obs1.octavius");
    std::fs::write(&wf, b"{dirty uncommitted edit}").unwrap();
    let err = engine.switch_branch(&alt.id).unwrap_err();
    assert!(
        err.to_string().contains("WorkingTreeDirty"),
        "expected WorkingTreeDirty on detached HEAD, got: {err}"
    );

    // 2. Restore clean working file and reattach main, then corrupt c2 commit file
    // (alt still points to intact c1, isolating the current-HEAD read failure at branch.rs:73).
    let clean_proj = engine.preview_version(&c2.commit_id).unwrap();
    let (canonical, _) = octavius_vcs::canonicalize_project(&clean_proj).unwrap();
    std::fs::write(&wf, canonical).unwrap();
    let mut m2 = RefsManifest::load(&engine.repo.root).unwrap();
    m2.head.branch = Some("main".to_string());
    m2.head.detached_commit = None;
    m2.generation += 1;
    m2.save(&engine.repo.root, None).unwrap();

    let (prefix, rest) = c2.commit_id.split_at(2);
    let commit_path = engine.repo.root.join("objects/commits").join(prefix).join(format!("{rest}.json"));
    std::fs::write(&commit_path, b"corrupt-commit-bytes").unwrap();

    let err2 = engine.switch_branch(&alt.id).unwrap_err();
    assert!(
        !err2.to_string().contains("WorkingTreeDirty"),
        "corrupt commit object must fail closed with read error rather than silently switching or reporting dirty tree: {err2}"
    );
}

#[test]
fn list_versions_fails_closed_on_corrupt_commit_object() {
    let dir = tempfile::tempdir().unwrap();
    let engine = VcsEngine::open_or_init(dir.path(), "list_versions_fail_closed").unwrap();
    let mut proj = build_lifecycle_project("list_versions_fail_closed");
    let c1 = engine.save_version(&proj, Some("v1".into()), None, None).unwrap();
    proj.name = "Cut v2".to_string();
    let _c2 = engine.save_version(&proj, Some("v2".into()), None, None).unwrap();

    assert_eq!(engine.list_versions().unwrap().len(), 2);

    // Corrupt parent v1 commit object -> list_versions must fail closed instead of silently returning [v2].
    let (prefix, rest) = c1.commit_id.split_at(2);
    let commit_path = engine.repo.root.join("objects/commits").join(prefix).join(format!("{rest}.json"));
    std::fs::write(&commit_path, b"broken").unwrap();

    let err = engine.list_versions().expect_err("list_versions must fail closed when parent commit is corrupt");
    assert!(
        err.kind() == std::io::ErrorKind::InvalidData || err.kind() == std::io::ErrorKind::Other,
        "unexpected error kind: {err:?}"
    );
}

#[test]
fn engine_blocking_transaction_listing_and_conflict_resolution_e2e() {
    use octavius_vcs::{TransactionManager, TransactionStatus, TransactionType};

    let dir = tempfile::tempdir().unwrap();
    let engine = VcsEngine::open_or_init(dir.path(), "blocking_txn_e2e").unwrap();
    let mut proj = build_lifecycle_project("blocking_txn_e2e");
    let _c1 = engine.save_version(&proj, Some("v1".into()), None, None).unwrap();

    assert!(engine.list_blocking_transactions().unwrap().is_empty());

    // Begin an intent, advance generation externally, and run recovery to enter Conflict state.
    let mut tx = TransactionManager::begin(
        &engine.repo,
        TransactionType::SaveVersion,
        json!({"test": "conflict"}),
        None,
    )
    .unwrap();
    let mut m = RefsManifest::load(&engine.repo.root).unwrap();
    m.generation += 1;
    m.save(&engine.repo.root, None).unwrap();
    let _ = &mut tx;

    let recovered = TransactionManager::recover_interrupted_transactions(&engine.repo).unwrap();
    assert!(recovered >= 1 || !engine.list_blocking_transactions().unwrap().is_empty());

    let blocking = engine.list_blocking_transactions().unwrap();
    assert_eq!(blocking.len(), 1);
    assert_eq!(blocking[0].status, TransactionStatus::Conflict);
    let txn_id = blocking[0].txn_id.clone();

    // Subsequent mutations must block until explicitly reconciled.
    proj.name = "Blocked save".to_string();
    assert!(engine.save_version(&proj, Some("blocked".into()), None, None).is_err());

    // Explicit resolve_conflict clears the block and materializes the chosen state cleanly:
    engine.resolve_conflict(&txn_id, &proj).unwrap();
    assert!(engine.list_blocking_transactions().unwrap().is_empty());

    // Unblocked: save succeeds.
    let c2 = engine.save_version(&proj, Some("after resolve".into()), None, None).unwrap();
    assert_eq!(engine.list_versions().unwrap()[0].commit_id, c2.commit_id);

    // Sub-case B: When refs drift externally, abandon_conflict refuses rather than overwriting newer refs.
    let _tx2 = TransactionManager::begin(
        &engine.repo,
        TransactionType::SaveVersion,
        json!({"test": "conflict-abandon"}),
        None,
    )
    .unwrap();
    let mut m2 = RefsManifest::load(&engine.repo.root).unwrap();
    m2.generation += 1;
    m2.save(&engine.repo.root, None).unwrap();
    TransactionManager::recover_interrupted_transactions(&engine.repo).unwrap();
    let blocking2 = engine.list_blocking_transactions().unwrap();
    assert_eq!(blocking2.len(), 1);
    let abandon_err = engine.abandon_conflict(&blocking2[0].txn_id).unwrap_err();
    assert!(
        abandon_err.to_string().contains("RecoveryRequired"),
        "expected fail-closed RecoveryRequired on drifted abandon_conflict, got: {abandon_err}"
    );
}
