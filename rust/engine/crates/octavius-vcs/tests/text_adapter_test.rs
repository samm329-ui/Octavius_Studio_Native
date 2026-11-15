//! Phase 3 - Item 10 (Text): adapter contract, validation, gate, merge.

use octavius_core::fixtures::create_test_project;
use octavius_core::model::{Project, ClipType, FontData, Track, TrackGroup, TrackType};
use octavius_vcs::schema::text_schema::TEXT_SCHEMA;
use octavius_vcs::operations::VcsOperations;
use octavius_vcs::{create_core_subsystem_registry, TextAdapter, SubsystemAdapter,
    SubsystemId, SubsystemState};
use serde_json::json;
use tempfile::tempdir;

fn text_id() -> SubsystemId { SubsystemId::new("text") }
fn registry_state(p: &Project) -> SubsystemState { TextAdapter::new().read(p).unwrap() }

fn fixture_with_text_clip() -> (Project, String) {
    let mut p = create_test_project("text_fixture");
    let text_clip = octavius_core::reducer::make_text_clip("t1", 5000.0, false);
    let id = text_clip.id.clone();
    p.clips.insert(id.clone(), text_clip);
    p.clips.get_mut(&id).unwrap().details["text"] = json!("Hello Octavius");
    p.clips.get_mut(&id).unwrap().details["fontFamily"] = json!("Inter");
    let text_track = Track {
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
    p.tracks.insert("t1".to_string(), text_track);
    (p, id)
}

// -- 1. Registry & ownership --

#[test]
fn test_canonical_registry_registers_text_adapter() {
    let reg = create_core_subsystem_registry();
    assert!(reg.adapters().contains_key(&text_id()), "text adapter must be registered in the canonical factory");
    assert_eq!(reg.adapters().len(), 17, "project, sequence, track, clip, clip-transform, effect, keyframe, mask, transition, audio, caption, text, color-grading, media, markers, fonts, library");
    let mut seen = std::collections::HashSet::new();
    for adapter in reg.adapters().values() {
        for path in adapter.schema().iter().map(|s| s.path) {
            assert!(seen.insert(path), "duplicate schema ownership across registry: {}", path);
        }
    }
    let paths: Vec<&str> = reg.adapters()[&text_id()].schema().iter().map(|p| p.path).collect();
    assert_eq!(paths, vec!["clip.details.text", "clip.details.fontFamily", "clip.details.fontUrl"]);
    assert_eq!(TEXT_SCHEMA.len(), 3);
}

// -- 2. Read --

#[test]
fn test_read_surfaces_text_clip_owners_only() {
    let adapter = TextAdapter::new();
    let (p, id) = fixture_with_text_clip();
    let state = adapter.read(&p).unwrap();
    assert_eq!(state.payload["clips"][&id]["text"], "Hello Octavius");
    assert_eq!(state.payload["clips"][&id]["fontFamily"], "Inter");
    assert!(state.payload["clips"][&id].get("color").is_none(), "styling keys must not leak into the owned view");
}

// -- 3. Validation rules --

#[test]
fn test_validation_shape_and_reference_rules() {
    let adapter = TextAdapter::new();
    let (p, _id) = fixture_with_text_clip();
    assert!(adapter.validate(&p).unwrap().is_empty());
    assert!(VcsOperations::validate_publication_gate(&p).is_ok());

    // Non-string details.text is corruption → gate blocks.
    let mut bad = p.clone();
    let id = p.clips.values().find(|c| c.clip_type == ClipType::Text).unwrap().id.clone();
    bad.clips.get_mut(&id).unwrap().details["text"] = json!(42);
    assert!(adapter.validate(&bad).unwrap().iter().any(|v| v.code == "TEXT_SHAPE_INVALID" && v.severity == octavius_vcs::ViolationSeverity::Error));
    assert!(VcsOperations::validate_publication_gate(&bad).is_err());

    // Unresolvable family → TEXT_FONT_REFERENCE_MISSING (Error).
    let mut bad2 = p.clone();
    bad2.clips.get_mut(&id).unwrap().details["fontFamily"] = json!("NoSuchCustomFont12345");
    let violations = adapter.validate(&bad2).unwrap();
    assert!(violations.iter().any(|v| v.code == "TEXT_FONT_REFERENCE_MISSING" && v.severity == octavius_vcs::ViolationSeverity::Error));
    assert!(VcsOperations::validate_publication_gate(&bad2).is_err());

    // Resolved custom family via project.fonts is legal.
    let mut ok = p.clone();
    ok.fonts.push(FontData { name: "NoSuchCustomFont12345".into(), post_script_name: "NoSuchCustomFont-Bold".into(), url: Some("fonts/custom.otf".into()), category: None, preview: None });
    ok.clips.get_mut(&id).unwrap().details["fontFamily"] = json!("NoSuchCustomFont12345");
    assert!(adapter.validate(&ok).unwrap().iter().all(|v| v.severity != octavius_vcs::ViolationSeverity::Error));

    // Non-string fontUrl is corruption.
    let mut bad3 = p.clone();
    bad3.clips.get_mut(&id).unwrap().details["fontUrl"] = json!(123);
    assert!(adapter.validate(&bad3).unwrap().iter().any(|v| v.code == "TEXT_SHAPE_INVALID"));
}

// -- 4. Merge semantics --

#[test]
fn test_production_merge_independent_text_edits_merge_cleanly() {
    let (base, id) = fixture_with_text_clip();
    let mut ours = base.clone();
    ours.clips.get_mut(&id).unwrap().details["text"] = json!("Ours text");
    let mut theirs = base.clone();
    theirs.clips.get_mut(&id).unwrap().details["color"] = json!("#ffcc00");
    match octavius_vcs::merge::three_way_merge(&base, &ours, &theirs) {
        octavius_vcs::MergeResult::Clean { merged_project } => {
            assert_eq!(merged_project.clips[&id].details["text"], "Ours text");
            assert_eq!(merged_project.clips[&id].details["color"], "#ffcc00");
        }
        octavius_vcs::MergeResult::Conflicted { conflicts, .. } => panic!("independent text detail edits must merge cleanly: {:?}", conflicts),
    }
}

#[test]
fn test_production_merge_same_key_divergent_text_conflicts() {
    let (base, id) = fixture_with_text_clip();
    let mut ours = base.clone();
    ours.clips.get_mut(&id).unwrap().details["text"] = json!("Ours");
    let mut theirs = base.clone();
    theirs.clips.get_mut(&id).unwrap().details["text"] = json!("Theirs");
    match octavius_vcs::merge::three_way_merge(&base, &ours, &theirs) {
        octavius_vcs::MergeResult::Conflicted { conflicts, .. } => {
            assert!(conflicts.iter().any(|c| c.path == "clip.details.text"), "divergent text edits must conflict at clip.details.text: {:?}", conflicts.iter().map(|c| &c.path).collect::<Vec<_>>());
        }
        octavius_vcs::MergeResult::Clean { .. } => panic!("divergent text edits must not merge cleanly"),
    }
}

// -- 5. Multi-line / rich text bytes round-trip --

#[test]
fn test_multiline_rich_text_round_trips_byte_identically() {
    let multiline = "Line one\nLine two — नमस्ते\nLine three 🎉";
    let (p, id) = fixture_with_text_clip();
    let mut target = p.clone();
    target.clips.get_mut(&id).unwrap().details["text"] = json!(multiline);
    target.clips.get_mut(&id).unwrap().details["fontWeight"] = json!("bold");
    target.clips.get_mut(&id).unwrap().details["animations"] = json!(["typewriter"]);
    let adapter = TextAdapter::new();
    let state = adapter.read(&target).unwrap();
    assert_eq!(state.payload["clips"][&id]["text"].as_str().unwrap(), multiline);
    // Full snapshot round trip through serde bytes.
    let bytes = serde_json::to_vec(&target).unwrap();
    let restored: Project = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(restored.clips[&id].details["text"], multiline);
    assert_eq!(restored.clips[&id].details["fontWeight"], "bold");
    assert_eq!(restored.clips[&id].details["animations"], json!(["typewriter"]));
}

// -- 6. plan_restore / candidate rollback --

#[test]
fn test_candidate_rollback_validation_failure_preserves_active() {
    let dir = tempdir().unwrap();
    let engine = octavius_vcs::VcsEngine::open_or_init(dir.path(), "text_rollback").unwrap();
    let (p, id) = fixture_with_text_clip();
    let before = p.clips.len();
    let mut bad = registry_state(&p);
    bad.payload["clips"][&id]["text"] = json!(42);
    let res = engine.save_candidate_version(&p, &[(text_id(), bad)], Some("should fail".into()), None, None);
    assert!(res.is_err());
    assert_eq!(p.clips.len(), before);
    assert_eq!(engine.repo.get_head_branch().unwrap().head_commit_id, None);
}

#[test]
fn test_plan_restore_reports_owned_changes() {
    let adapter = TextAdapter::new();
    let (mut target, id) = fixture_with_text_clip();
    target.clips.get_mut(&id).unwrap().details["text"] = json!("Changed text");
    let current = target.clone();
    let plan = adapter.plan_restore(&current, &adapter.read(&current).unwrap()).unwrap();
    assert!(plan.mutations.is_empty());
    let (mut replacement, rid) = fixture_with_text_clip();
    replacement.clips.get_mut(&rid).unwrap().details["text"] = json!("Different text");
    let plan2 = adapter.plan_restore(&current, &adapter.read(&replacement).unwrap()).unwrap();
    assert!(plan2.mutations.iter().any(|m| matches!(m, octavius_vcs::RestoreMutation::FieldChanged { entity_id, .. } if entity_id == &rid)));
    let plan3 = adapter.plan_restore(&replacement, &adapter.read(&current).unwrap()).unwrap();
    assert!(plan3.mutations.iter().any(|m| matches!(m, octavius_vcs::RestoreMutation::FieldChanged { entity_id, .. } if entity_id == &rid)));
}
