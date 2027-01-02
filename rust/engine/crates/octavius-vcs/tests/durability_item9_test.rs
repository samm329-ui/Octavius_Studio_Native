//! Phase 3, Item 9 durability: fresh-process proof that caption state
//! (top-level `project.captions` with word-level timings, and
//! opaque per-clip cue data in `clip.details`) survives save → branch →
//! merge → restore → fresh-process reopen byte-identically.

use octavius_core::fixtures::create_test_project;
use octavius_core::model::Project;
use octavius_vcs::{create_core_subsystem_registry, VcsEngine, VcsOperations};
use serde_json::{json, Value};
use tempfile::tempdir;

const CLIP: &str = "clip-video-interview-1";
const CAP: &str = "cap-1";

fn fixture() -> Project {
    let mut p = create_test_project("item9_durability");
    // Word-level Hinglish + Hindi cue with timing closure (valid: end > start).
    if let Some(c) = p.captions.get_mut(CAP) {
        c["language"] = json!("hi-en");
        c["script"] = json!("Devanagari");
        c["speaker"] = json!("Aditi");
        c["words"] = json!([
            {"text": "नमस्ते", "startMs": 500.0, "endMs": 800.0},
            {"text": "doston", "startMs": 900.0, "endMs": 1250.0, "leadingSpace": true},
            {"text": "कैसे", "startMs": 1350.0, "endMs": 1650.0, "leadingSpace": true},
            {"text": "हैं?", "startMs": 1700.0, "endMs": 2100.0, "leadingSpace": true}
        ]);
    }
    // Opaque per-clip cue data carrying Hindi words.
    let c = p.clips.get_mut(CLIP).unwrap();
    c.details["opaqueCueData"] = json!({
        "version": 1,
        "enabled": true,
        "captions": {
            "cues": [{
                "id": "cue-1",
                "startMs": 600.0,
                "endMs": 2200.0,
                "text": "नमस्ते दोस्तों",
                "words": [
                    {"text": "नमस्ते", "startMs": 600.0, "endMs": 1000.0},
                    {"text": "दोस्तों", "startMs": 1100.0, "endMs": 1600.0, "leadingSpace": true}
                ]
            }],
            "settings": {"enabled": true, "language": "hi", "fontFamily": "Inter", "fontSize": 24, "bottomOffset": 8, "maxWidth": 90, "maxRows": 2, "animationStyle": "fade", "boxRadius": 6, "textColor": "#ffffff", "inactiveTextColor": "#999999", "backgroundOpacity": 0.4, "timelineQuickAdd": true}
        }
    });
    p
}

fn canonical_entities(p: &Project) -> Value {
    let clip = p.clips.get(CLIP);
    json!({
        "captions": p.captions,
        "opaqueCueData": clip.and_then(|c| c.details.get("opaqueCueData").cloned()).unwrap_or(Value::Null),
    })
}

fn hash_entities(p: &Project) -> String {
    octavius_vcs::sha256_hex(&serde_json::to_vec(&canonical_entities(p)).unwrap())
}

// ---------- hidden subprocess worker ----------

#[test]
fn item9_subprocess_reopen_worker() {
    let Ok(repo) = std::env::var("OCTAVIUS_ITEM9_REPO") else { return; };
    let engine = VcsEngine::open_or_init(std::path::Path::new(&repo), "item9_subprocess_reopen").unwrap();
    let p = engine.load_active_project().unwrap();
    println!("ITEM9:{}", hash_entities(&p));
}

fn run_worker(repo: &std::path::Path) -> String {
    use std::process::Command;
    let exe = std::env::current_exe().unwrap();
    let out = Command::new(exe)
        .arg("--exact").arg("item9_subprocess_reopen_worker").arg("--nocapture")
        .env("OCTAVIUS_ITEM9_REPO", repo)
        .output()
        .unwrap();
    assert!(out.status.success(), "fresh-process worker must exit cleanly: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8(out.stdout).unwrap();
    stdout
        .lines()
        .find_map(|l| l.split_once("ITEM9:").map(|(_, value)| value))
        .expect("worker must print ITEM9 hash")
        .trim()
        .to_string()
}

// ---------- 1. fresh-process byte identity ----------

#[test]
fn test_captions_byte_identical_across_fresh_process_reopen() {
    let dir = tempdir().unwrap();
    let fixture = fixture();
    let before = hash_entities(&fixture);
    let engine = VcsEngine::open_or_init(dir.path(), "item9_subprocess_reopen").unwrap();
    engine.save_version(&fixture, Some("base".into()), None, None).unwrap();
    drop(engine);
    let after = run_worker(dir.path());
    assert_eq!(after, before, "caption entities must survive a fresh-process reopen byte-identically");
}

// ---------- 2. save -> branch -> merge -> restore -> reopen ----------

#[test]
fn test_caption_lifecycle_branch_merge_restore_reopen() {
    let dir = tempdir().unwrap();
    let engine = VcsEngine::open_or_init(dir.path(), "item9_lifecycle").unwrap();
    let base = fixture();
    let base_hash = hash_entities(&base);
    let s1 = engine.save_version(&base, Some("base".into()), None, None).unwrap();
    let base_commit = s1.commit_id.clone();
    let main_branch = engine.repo.get_head_branch().unwrap();

    let reg = create_core_subsystem_registry();

    // Branch: edit the caption text (caption entity path).
    let feat = engine.create_branch("feat/caption-fix", Some(base_commit.clone()), None).unwrap();
    engine.switch_branch(&feat.id).unwrap();
    let mut cap_state = reg.read(&octavius_vcs::SubsystemId::new("caption"), &base).unwrap();
    cap_state.payload["captions"][CAP]["text"] = json!("नमस्कार दोस्तो, कैसे हैं?");
    let (s_feat, _) = engine
        .save_candidate_version(&base, &[(octavius_vcs::SubsystemId::new("caption"), cap_state)], Some("branch caption edit".into()), None, None)
        .unwrap();
    let feat_commit = s_feat.commit_id.clone();

    // Back on main: add a NEW caption (different key — presence merge recurses
    // only at caption-key granularity; disjoint keys merge cleanly).
    engine.switch_branch(&main_branch.id).unwrap();
    let mut cap_state_main = reg.read(&octavius_vcs::SubsystemId::new("caption"), &base).unwrap();
    cap_state_main.payload["captions"]["cap-main-extra"] = json!({
        "id": "cap-main-extra",
        "startMs": 4200.0,
        "endMs": 5000.0,
        "text": "added on main",
        "language": "en"
    });
    let (s_main, _) = engine
        .save_candidate_version(&base, &[(octavius_vcs::SubsystemId::new("caption"), cap_state_main)], Some("main caption add".into()), None, None)
        .unwrap();
    let _ = s_main;

    // Merge — disjoint caption keys (cap-1 text on branch; cap-main-extra added on main) → clean merge expected.
    let combine = engine.combine_branches(&feat_commit, None, None).unwrap();
    match combine {
        octavius_vcs::CombineResult::Success { .. } => {}
        octavius_vcs::CombineResult::Conflict { conflicts, .. } => panic!("compatible caption sub-key edits must merge cleanly, got: {:?}", conflicts.iter().map(|c| &c.path).collect::<Vec<_>>()),
    }

    // Fresh-process reopen: branch text + main language both present.
    drop(engine);
    let merged = {
        let engine = VcsEngine::open_or_init(dir.path(), "item9_lifecycle").unwrap();
        engine.load_active_project().unwrap()
    };
    assert_eq!(merged.captions[CAP]["text"], "नमस्कार दोस्तो, कैसे हैं?");
    assert!(merged.captions.contains_key("cap-main-extra"), "main's disjoint caption addition must survive the merge");
    assert_eq!(merged.captions[CAP]["words"][0]["text"], "नमस्ते", "word-level timing data must survive the merge byte-identically");

    // Restore the base; fresh-process reopen must show the base bytes.
    let engine = VcsEngine::open_or_init(dir.path(), "item9_lifecycle").unwrap();
    let restored = engine.restore_version(&base_commit, true).unwrap();
    assert_eq!(hash_entities(&restored), base_hash);
    drop(engine);
    let restored_hash = run_worker(dir.path());
    assert_eq!(restored_hash, base_hash, "restore + fresh-process reopen must reproduce base caption state byte-identically");
}

// ---------- 3. negative: rejected candidates leave persisted state untouched ----------

#[test]
fn test_rejected_invalid_caption_candidate_preserves_persisted_state() {
    let dir = tempdir().unwrap();
    let fixture = fixture();
    let engine = VcsEngine::open_or_init(dir.path(), "item9_gate_negative").unwrap();
    engine.save_version(&fixture, Some("base".into()), None, None).unwrap();
    drop(engine);

    let engine = VcsEngine::open_or_init(dir.path(), "item9_gate_negative").unwrap();
    let active = engine.load_active_project().unwrap();
    let reg = create_core_subsystem_registry();
    let mut bad = reg.read(&octavius_vcs::SubsystemId::new("caption"), &active).unwrap();
    bad.payload["captions"][CAP]["endMs"] = json!(10.0); // breaks timing closure
    let rejected = engine.save_candidate_version(&active, &[(octavius_vcs::SubsystemId::new("caption"), bad)], Some("must fail".into()), None, None);
    assert!(rejected.is_err(), "invalid caption must be rejected by the gate");
    drop(engine);
    let after = run_worker(dir.path());
    assert_eq!(after, hash_entities(&fixture), "a rejected caption save must leave persisted state identical to the base");

    // Direct gate check on a malformed candidate in memory.
    let mut invalid = active.clone();
    invalid.captions.get_mut(CAP).unwrap()["words"] = json!([{"text": "", "startMs": 0.0, "endMs": 1.0}]);
    assert!(VcsOperations::validate_publication_gate(&invalid).is_err());
}
