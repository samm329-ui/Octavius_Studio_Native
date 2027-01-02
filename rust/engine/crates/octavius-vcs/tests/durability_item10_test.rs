//! Phase 3, Item 10 durability: fresh-process proof that text-clip detail
//! (`details.text`, `fontFamily`) survives save -> branch -> merge -> restore
//! -> reopen byte-identically, and font reference validation behaves at the
//! publication gate in a reopened repository.

use octavius_core::model::{Project, ClipType, Track, TrackGroup, TrackType};
use octavius_vcs::{create_core_subsystem_registry, VcsEngine, VcsOperations};
use serde_json::{json, Value};
use tempfile::tempdir;

fn fixture() -> (Project, String) {
    let mut p = octavius_core::fixtures::create_test_project("item10_durability");
    let text_clip = octavius_core::reducer::make_text_clip("t1", 5000.0, false);
    let id = text_clip.id.clone();
    p.clips.insert(id.clone(), text_clip);
    p.clips.get_mut(&id).unwrap().details["text"] = json!("नमस्ते दोस्तो — नमस्कार दोस्तों!");
    p.clips.get_mut(&id).unwrap().details["fontFamily"] = json!("Inter");
    p.clips.get_mut(&id).unwrap().details["fontWeight"] = json!("bold");
    let track = Track {
        id: "t1".to_string(),
        track_type: TrackType::Text,
        group: TrackGroup::Text,
        name: "T1".to_string(),
        order: 3,
        locked: false,
        hidden: false,
        muted: false,
        clip_ids: vec![id.clone()],
        paired_track_id: None, format: None,
    solo: false,
    applied_effects: vec![],
    };
    p.tracks.insert("t1".to_string(), track);
    (p, id)
}

fn canonical_entities(p: &Project) -> Value {
    let texts: serde_json::Map<String, Value> = p
        .clips
        .values()
        .filter(|c| c.clip_type == ClipType::Text)
        .map(|c| (c.id.clone(), json!({
            "text": c.details.get("text").cloned().unwrap_or(Value::Null),
            "fontFamily": c.details.get("fontFamily").cloned().unwrap_or(Value::Null),
            "fontUrl": c.details.get("fontUrl").cloned().unwrap_or(Value::Null),
            "fontWeight": c.details.get("fontWeight").cloned().unwrap_or(Value::Null),
            "animations": c.details.get("animations").cloned().unwrap_or(Value::Null),
        })))
        .collect();
    json!({ "texts": texts })
}

fn hash_entities(p: &Project) -> String {
    octavius_vcs::sha256_hex(&serde_json::to_vec(&canonical_entities(p)).unwrap())
}

#[test]
fn item10_subprocess_reopen_worker() {
    let Ok(repo) = std::env::var("OCTAVIUS_ITEM10_REPO") else { return; };
    let engine = VcsEngine::open_or_init(std::path::Path::new(&repo), "item10_subprocess_reopen").unwrap();
    let p = engine.load_active_project().unwrap();
    println!("ITEM10:{}", hash_entities(&p));
}

fn run_worker(repo: &std::path::Path) -> String {
    use std::process::Command;
    let exe = std::env::current_exe().unwrap();
    let out = Command::new(exe)
        .arg("--exact").arg("item10_subprocess_reopen_worker").arg("--nocapture")
        .env("OCTAVIUS_ITEM10_REPO", repo)
        .output()
        .unwrap();
    assert!(out.status.success(), "fresh-process worker must exit cleanly: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8(out.stdout).unwrap();
    stdout.lines().find_map(|l| l.split_once("ITEM10:").map(|(_, value)| value)).expect("worker must print ITEM10 hash").trim().to_string()
}

#[test]
fn test_text_byte_identical_across_fresh_process_reopen() {
    let dir = tempdir().unwrap();
    let (fixture, _id) = fixture();
    let before = hash_entities(&fixture);
    let engine = VcsEngine::open_or_init(dir.path(), "item10_subprocess_reopen").unwrap();
    engine.save_version(&fixture, Some("base".into()), None, None).unwrap();
    drop(engine);
    let after = run_worker(dir.path());
    assert_eq!(after, before, "text entities must survive a fresh-process reopen byte-identically");
}

#[test]
fn test_text_lifecycle_branch_merge_restore_reopen() {
    let dir = tempdir().unwrap();
    let (base, id) = fixture();
    let base_hash = hash_entities(&base);
    let engine = VcsEngine::open_or_init(dir.path(), "item10_lifecycle").unwrap();
    let s1 = engine.save_version(&base, Some("base".into()), None, None).unwrap();
    let base_commit = s1.commit_id.clone();
    let main_branch = engine.repo.get_head_branch().unwrap();

    let reg = create_core_subsystem_registry();

    // Branch: switch the text clip to a bundled font family (JetBrains Mono ships
    // with the editor — see data/fonts/bundled.ts).
    let feat = engine.create_branch("feat/custom-font", Some(base_commit.clone()), None).unwrap();
    engine.switch_branch(&feat.id).unwrap();
    let mut text_state = reg.read(&octavius_vcs::SubsystemId::new("text"), &base).unwrap();
    // Switch to a different resolvable family (bundled JetBrains Mono).
    text_state.payload["clips"][&id]["fontFamily"] = json!("JetBrains Mono");
    let (s_feat, _) = engine
        .save_candidate_version(&base, &[(octavius_vcs::SubsystemId::new("text"), text_state)], Some("branch font edit".into()), None, None)
        .unwrap();
    let feat_commit = s_feat.commit_id.clone();

    // Main: edit the text content (independent key on the same clip — different detail keys merge? No: presence is per detail KEY, different keys merge cleanly).
    engine.switch_branch(&main_branch.id).unwrap();
    let mut text_state_main = reg.read(&octavius_vcs::SubsystemId::new("text"), &base).unwrap();
    text_state_main.payload["clips"][&id]["text"] = json!("नए टेक्स्ट — शाखा पर संपादित");
    let (s_main, _) = engine
        .save_candidate_version(&base, &[(octavius_vcs::SubsystemId::new("text"), text_state_main)], Some("main text edit".into()), None, None)
        .unwrap();
    let _ = s_main;

    let combine = engine.combine_branches(&feat_commit, None, None).unwrap();
    match combine {
        octavius_vcs::CombineResult::Success { .. } => {}
        octavius_vcs::CombineResult::Conflict { conflicts, .. } => panic!("disjoint text-detail edits must merge cleanly, got: {:?}", conflicts.iter().map(|c| &c.path).collect::<Vec<_>>()),
    }

    drop(engine);
    let merged = {
        let engine = VcsEngine::open_or_init(dir.path(), "item10_lifecycle").unwrap();
        engine.load_active_project().unwrap()
    };
    assert_eq!(merged.clips[&id].details["text"], "नए टेक्स्ट — शाखा पर संपादित");
    assert_eq!(merged.clips[&id].details["fontFamily"], "JetBrains Mono");

    let engine = VcsEngine::open_or_init(dir.path(), "item10_lifecycle").unwrap();
    let restored = engine.restore_version(&base_commit, true).unwrap();
    assert_eq!(hash_entities(&restored), base_hash);
    drop(engine);
    let restored_hash = run_worker(dir.path());
    assert_eq!(restored_hash, base_hash, "restore + fresh-process reopen must reproduce base text entities byte-identically");
}

#[test]
fn test_missing_font_gate_in_fresh_process() {
    let dir = tempdir().unwrap();
    let (fixture, id) = fixture();
    let engine = VcsEngine::open_or_init(dir.path(), "item10_gate_negative").unwrap();
    engine.save_version(&fixture, Some("base".into()), None, None).unwrap();
    drop(engine);

    let engine = VcsEngine::open_or_init(dir.path(), "item10_gate_negative").unwrap();
    let active = engine.load_active_project().unwrap();
    let mut invalid = active.clone();
    invalid.clips.get_mut(&id).unwrap().details["fontFamily"] = json!("NoSuchCustomFont12345");
    assert!(VcsOperations::validate_publication_gate(&invalid).is_err(),
        "reopened repository must still fail closed on an unresolvable custom font reference");
    // And a fresh-process worker-hash baseline must equal the fixture bytes.
    drop(engine);
    let after = run_worker(dir.path());
    assert_eq!(after, hash_entities(&fixture), "rejected candidates must not alter persisted state");
}
