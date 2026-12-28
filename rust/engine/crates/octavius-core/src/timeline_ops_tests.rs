use super::*;
use crate::model::*;

fn make_clip(id: &str, track_id: &str, from: f64, to: f64) -> Clip {
    Clip {
        id: id.to_string(),
        clip_type: ClipType::Video,
        track_id: track_id.to_string(),
        asset_id: None,
        name: id.to_string(),
        display: TimeRange { from, to },
        trim: TimeRange { from: 0.0, to: to - from },
        transform: Default::default(),
        details: serde_json::json!({}),
        applied_effects: vec![],
        effect_ids: vec![],
        keyframe_ids: vec![],
        metadata: None,
        link_group_id: None,
        is_rotoscope_subject: false,
        rotoscope_source_track_id: None,
        rotoscope_matte_set_id: None,
        rotoscope_matte_version: None,
        rotoscope_matte_quality: None,
        label: None,
        is_merged: false,
        merged_clip_data: None,
        source_fps: None,
        source_duration: None,
        insertion_in: None,
        insertion_out: None,
    }
}

fn test_project() -> Project {
    let mut p = create_empty_project("test");
    let track = Track {
        id: "track-1".to_string(),
        name: "V1".to_string(),
        track_type: TrackType::Video,
        group: TrackGroup::Video,
        order: 0,
        locked: false,
        muted: false,
        hidden: false,
        clip_ids: Vec::new(),
        paired_track_id: None, format: None,
    solo: false,
    applied_effects: vec![],
    };
    p.tracks.insert("track-1".to_string(), track);
    p
}

#[test]
fn minimum_clip_uses_persisted_rational_rate_over_legacy_fps() {
    let mut project = test_project();
    let sequence = project.sequences.get_mut(&project.root_sequence_id).unwrap();
    sequence.fps = 30.0;
    sequence.timebase = Some(crate::timebase::SequenceTimebase { num: 24_000, den: 1_001 });
    let duration = sequence_min_clip_ms(&project);
    assert!((duration - 1000.0 * 1_001.0 / 24_000.0).abs() < 1e-10);
}

#[test]
fn minimum_clip_derives_legacy_broadcast_rate_and_preserves_invalid_fallback() {
    let mut project = test_project();
    let sequence = project.sequences.get_mut(&project.root_sequence_id).unwrap();
    sequence.timebase = None;
    sequence.fps = 23.98;
    assert!((sequence_min_clip_ms(&project) - 1000.0 * 1_001.0 / 24_000.0).abs() < 1e-10);
    project.sequences.get_mut(&project.root_sequence_id).unwrap().fps = 0.0;
    assert_eq!(sequence_min_clip_ms(&project), DEFAULT_FRAME_MS);
}

#[test]
fn test_overwrite_head_split_and_roll() {
    let mut p = test_project();
    let base_clip = make_clip("base-1", "track-1", 1000.0, 5000.0);
    p.clips.insert(base_clip.id.clone(), base_clip);
    p.tracks.get_mut("track-1").unwrap().clip_ids.push("base-1".to_string());

    // Overwrite middle: 2000 to 3000
    let cutter = make_clip("cutter-1", "track-1", 2000.0, 3000.0);

    let res = overwrite_clip(&mut p, "track-1", cutter).unwrap();
    assert!(res.contains(&"cutter-1".to_string()));
    // Original base-1 is head: from 1000 to 2000
    let head = p.clips.get("base-1").unwrap();
    assert_eq!(head.display.from, 1000.0);
    assert_eq!(head.display.to, 2000.0);

    // A new tail clip was created: from 3000 to 5000
    assert_eq!(p.clips.len(), 3);
}

#[test]
fn test_slip_edit() {
    let mut p = test_project();
    let mut clip = make_clip("c1", "track-1", 1000.0, 3000.0);
    // source_duration is stored in seconds (10.0 s = 10_000 ms).
    clip.source_duration = Some(10.0);
    clip.trim = TimeRange { from: 500.0, to: 2500.0 };
    p.clips.insert(clip.id.clone(), clip);

    let delta = slip_edit(&mut p, "c1", 200.0).unwrap();
    assert_eq!(delta, 200.0);
    let updated = p.clips.get("c1").unwrap();
    assert_eq!(updated.trim.from, 700.0);
    assert_eq!(updated.trim.to, 2700.0);
    assert_eq!(updated.display.from, 1000.0);
}

#[test]
fn test_slip_edit_clamps_to_source_duration_seconds_converted_to_ms() {
    let mut p = test_project();
    let mut clip = make_clip("c1", "track-1", 1000.0, 3000.0);
    // 5s source, 2s clip starting at 2500ms -> max trim.from is 3000ms (delta +500ms).
    clip.source_duration = Some(5.0);
    clip.trim = TimeRange { from: 2500.0, to: 4500.0 };
    p.clips.insert(clip.id.clone(), clip);

    let delta = slip_edit(&mut p, "c1", 1500.0).unwrap();
    assert_eq!(delta, 500.0);
    let updated = p.clips.get("c1").unwrap();
    assert_eq!(updated.trim.from, 3000.0);
    assert_eq!(updated.trim.to, 5000.0);
}

#[test]
fn test_roll_edit() {
    let mut p = test_project();
    let c1 = make_clip("c1", "track-1", 1000.0, 3000.0);
    let c2 = make_clip("c2", "track-1", 3000.0, 5000.0);
    p.clips.insert(c1.id.clone(), c1);
    p.clips.insert(c2.id.clone(), c2);
    p.tracks.get_mut("track-1").unwrap().clip_ids = vec!["c1".into(), "c2".into()];

    let delta = roll_edit(&mut p, "c1", "c2", 500.0).unwrap();
    assert_eq!(delta, 500.0);
    let c1_up = p.clips.get("c1").unwrap();
    let c2_up = p.clips.get("c2").unwrap();
    assert_eq!(c1_up.display.to, 3500.0);
    assert_eq!(c2_up.display.from, 3500.0);
}

#[test]
fn test_roll_edit_rejects_short_clips_and_non_finite_without_mutating() {
    let mut p = test_project();
    let min_clip = sequence_min_clip_ms(&p);
    let short = (min_clip * 0.25).max(1.0);
    let c1 = make_clip("c1", "track-1", 0.0, short);
    let c2 = make_clip("c2", "track-1", short, short * 2.0);
    p.clips.insert(c1.id.clone(), c1);
    p.clips.insert(c2.id.clone(), c2);
    p.tracks.get_mut("track-1").unwrap().clip_ids = vec!["c1".into(), "c2".into()];
    let snapshot = p.clips.clone();

    assert!(roll_edit(&mut p, "c1", "c2", 10.0).is_err());
    assert!(roll_edit(&mut p, "c1", "c2", f64::NAN).is_err());
    assert!(roll_edit(&mut p, "c1", "c2", f64::INFINITY).is_err());
    assert!(roll_edit(&mut p, "c1", "c2", f64::NEG_INFINITY).is_err());
    assert_eq!(
        serde_json::to_value(&p.clips).unwrap(),
        serde_json::to_value(&snapshot).unwrap(),
        "rejected roll_edit must leave project clips unchanged"
    );

    // Valid clips with NaN adjacency bound must also be rejected.
    p.clips.get_mut("c1").unwrap().display.to = f64::NAN;
    assert!(roll_edit(&mut p, "c1", "c2", 10.0).is_err());
}

#[test]
fn test_roll_edit_boundary_clamp_remains_valid_noop() {
    let mut p = test_project();
    let min_clip = sequence_min_clip_ms(&p);
    let c1 = make_clip("c1", "track-1", 0.0, min_clip);
    let c2 = make_clip("c2", "track-1", min_clip, min_clip + 1000.0);
    p.clips.insert(c1.id.clone(), c1);
    p.clips.insert(c2.id.clone(), c2);
    p.tracks.get_mut("track-1").unwrap().clip_ids = vec!["c1".into(), "c2".into()];

    // Trying to shrink c1 below min_clip clamps to 0.0 cleanly (valid boundary no-op).
    let applied = roll_edit(&mut p, "c1", "c2", -500.0).unwrap();
    assert_eq!(applied, 0.0);
    assert_eq!(p.clips.get("c1").unwrap().display.to, min_clip);
    assert_eq!(p.clips.get("c2").unwrap().display.from, min_clip);
}

#[test]
fn test_slide_edit_rejects_short_neighbors_and_nan_without_mutating() {
    let mut p = test_project();
    let min_clip = sequence_min_clip_ms(&p);
    let short = (min_clip * 0.25).max(1.0);
    let c1 = make_clip("c1", "track-1", 0.0, short);
    let c2 = make_clip("c2", "track-1", short, short + 1000.0);
    let c3 = make_clip("c3", "track-1", short + 1000.0, short * 2.0 + 1000.0);
    p.clips.insert(c1.id.clone(), c1);
    p.clips.insert(c2.id.clone(), c2);
    p.clips.insert(c3.id.clone(), c3);
    p.tracks.get_mut("track-1").unwrap().clip_ids = vec!["c1".into(), "c2".into(), "c3".into()];
    let snapshot = p.clips.clone();

    assert!(slide_edit(&mut p, "c2", 10.0).is_err());
    assert!(slide_edit(&mut p, "c2", f64::NAN).is_err());
    assert!(slide_edit(&mut p, "c2", f64::INFINITY).is_err());
    assert!(slide_edit(&mut p, "c2", f64::NEG_INFINITY).is_err());
    assert_eq!(
        serde_json::to_value(&p.clips).unwrap(),
        serde_json::to_value(&snapshot).unwrap(),
        "rejected slide_edit must leave project clips unchanged"
    );

    // Non-finite clip position on track must not panic during sorting.
    p.clips.get_mut("c1").unwrap().display.from = f64::NAN;
    assert!(slide_edit(&mut p, "c2", 10.0).is_err());
}

#[test]
fn test_slide_edit_valid_and_preserves_short_clip_bounds() {
    let mut p = test_project();
    let c1 = make_clip("c1", "track-1", 0.0, 2000.0);
    let c2 = make_clip("c2", "track-1", 2000.0, 3000.0);
    let c3 = make_clip("c3", "track-1", 3000.0, 5000.0);
    p.clips.insert(c1.id.clone(), c1);
    p.clips.insert(c2.id.clone(), c2);
    p.clips.insert(c3.id.clone(), c3);
    p.tracks.get_mut("track-1").unwrap().clip_ids = vec!["c1".into(), "c2".into(), "c3".into()];

    let applied = slide_edit(&mut p, "c2", 250.0).unwrap();
    assert_eq!(applied, 250.0);
    assert_eq!(p.clips.get("c1").unwrap().display.to, 2250.0);
    assert_eq!(p.clips.get("c2").unwrap().display.from, 2250.0);
    assert_eq!(p.clips.get("c2").unwrap().display.to, 3250.0);
    assert_eq!(p.clips.get("c3").unwrap().display.from, 3250.0);
}

// ─── Overwrite-tail keyframe ownership regression (D-001 / data integrity) ──

fn keyframe_bag_fixture() -> serde_json::Value {
    // Keys at local 500/1000/2000/2500/3500 ms. Overwrite of timeline
    // [2000, 3000] on a clip starting at 1000 covers local [1000, 2000]:
    // k1/k2 stay on the head, k3/k4/k5 move to the generated tail and are
    // rebased by -2000. Key ids must survive unchanged.
    serde_json::json!({
        "opacity": {
            "keyframes": [
                { "id": "k1", "time": 500.0, "value": 0.0, "interpolation": "linear" },
                { "id": "k2", "time": 1000.0, "value": 25.0, "interpolation": "linear" },
                { "id": "k3", "time": 2000.0, "value": 50.0, "interpolation": "linear" },
                { "id": "k4", "time": 2500.0, "value": 75.0, "interpolation": "linear" },
                { "id": "k5", "time": 3500.0, "value": 100.0, "interpolation": "linear" }
            ],
            "defaultValue": 0.0
        }
    })
}

fn key_id_times(bag: Option<&serde_json::Value>) -> Vec<(String, f64)> {
    bag.and_then(|v| v.get("opacity"))
        .and_then(|v| v.get("keyframes"))
        .and_then(serde_json::Value::as_array)
        .map(|keys| {
            keys.iter()
                .map(|k| {
                    (
                        k.get("id").and_then(serde_json::Value::as_str).unwrap_or("").to_string(),
                        k.get("time").and_then(serde_json::Value::as_f64).unwrap_or(-1.0),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn overwrite_inside_preserves_generated_tail_keyframe_bag() {
    let mut p = test_project();
    let base = make_clip("base-1", "track-1", 1000.0, 5000.0);
    p.clips.insert(base.id.clone(), base);
    p.tracks.get_mut("track-1").unwrap().clip_ids.push("base-1".into());
    p.keyframes_by_clip
        .insert("base-1".to_string(), keyframe_bag_fixture());
    let before = p.clone();

    let cutter = make_clip("cutter-1", "track-1", 2000.0, 3000.0);
    let affected = overwrite_clip(&mut p, "track-1", cutter.clone()).unwrap();
    let tail_id = affected
        .iter()
        .find(|id| id.as_str() != "base-1" && id.as_str() != "cutter-1")
        .cloned()
        .expect("generated tail id must be reported as affected");

    // Timing: the generated tail starts at the overwrite end.
    assert_eq!(p.clips[&tail_id].display.from, 3000.0);
    assert_eq!(p.clips[&tail_id].display.to, 5000.0);

    // Ownership: head keeps keys at/before the overwrite start, tail receives
    // keys at/after the overwrite end with their ids intact and times rebased
    // to the tail's new local origin. No key is duplicated or silently zeroed.
    assert_eq!(
        key_id_times(p.keyframes_by_clip.get("base-1")),
        vec![("k1".to_string(), 500.0), ("k2".to_string(), 1000.0)]
    );
    let tail_keys = key_id_times(p.keyframes_by_clip.get(&tail_id));
    assert_eq!(
        tail_keys,
        vec![
            ("k3".to_string(), 0.0),
            ("k4".to_string(), 500.0),
            ("k5".to_string(), 1500.0)
        ],
        "generated tail must own its keyframe bag with rebased times"
    );

    // Save / reload: the bag survives the project serialization boundary.
    let saved = serde_json::to_string(&p).unwrap();
    let reloaded: Project = serde_json::from_str(&saved).unwrap();
    assert_eq!(key_id_times(reloaded.keyframes_by_clip.get(&tail_id)), tail_keys);

    // Subsequent evaluation: canonical emission sees the tail's local times.
    let tail_bag = p.keyframes_by_clip[&tail_id]
        .as_object()
        .cloned()
        .unwrap_or_default();
    let emitted = crate::keyframes::canonical_keyframe_tracks(&tail_bag, &[]);
    let emitted_track = emitted.get("opacity").expect("opacity track emitted");
    let emitted_times: Vec<f64> = emitted_track.keyframes.iter().map(|k| k.time).collect();
    assert_eq!(emitted_times, vec![0.0, 500.0, 1500.0]);
    // opacity is authored in percent and emitted as a 0..1 factor (0.01 scale).
    assert_eq!(emitted_track.keyframes[0].value, 0.5);

    // Undo / redo: a published candidate is reversible through the same
    // serialized snapshot path used by the editor.
    let mut q = before;
    let cmd = crate::commands::EditorCommand::OverwriteClip {
        clip: cutter,
        trackId: Some("track-1".to_string()),
    };
    let mut history = crate::history::History::new();
    history.push_cmd(&cmd, &q);
    assert!(crate::reducer::reduce(&mut q, cmd));
    // A-18: OVERWRITE mints a fresh tail id on every run, so the id from the
    // first edit can never prove undo. Capture the id from THIS run instead.
    let q_tail_id = q.clips.keys()
        .find(|id| id.as_str() != "base-1" && id.as_str() != "cutter-1")
        .cloned()
        .expect("reduce must create a tail in this run");
    assert!(q.keyframes_by_clip.contains_key(&q_tail_id));
    assert!(history.undo(&mut q));
    assert!(!q.clips.contains_key(&q_tail_id));
    assert!(!q.keyframes_by_clip.contains_key(&q_tail_id));
    assert_eq!(key_id_times(q.keyframes_by_clip.get("base-1")).len(), 5);
    assert!(history.redo(&mut q));
    let tail_after_redo = q
        .clips
        .keys()
        .find(|id| id.as_str() != "base-1" && id.as_str() != "cutter-1")
        .cloned()
        .expect("redo must recreate the tail");
    assert_eq!(key_id_times(q.keyframes_by_clip.get(&tail_after_redo)), tail_keys);
}

// ─── Phase 1 audit remediation ────────────────────────────────────────────────

fn project_with_overwrite_target() -> Project {
    let mut p = test_project();
    let base = make_clip("base-1", "track-1", 1000.0, 5000.0);
    p.clips.insert(base.id.clone(), base);
    p.tracks.get_mut("track-1").unwrap().clip_ids.push("base-1".into());
    p.keyframes_by_clip
        .insert("base-1".to_string(), keyframe_bag_fixture());
    p
}

#[test]
fn remediation_a01_resolve_overwrite_preserves_generated_tail_bag() {
    // The production drag-release gesture calls RESOLVE_OVERWRITE, not the
    // native-only OVERWRITE. This test reproduces the original loss there.
    let mut p = project_with_overwrite_target();
    let mut cutter = make_clip("cutter-1", "track-1", 2000.0, 3000.0);
    cutter.link_group_id = None;
    p.clips.insert(cutter.id.clone(), cutter);
    p.tracks.get_mut("track-1").unwrap().clip_ids.push("cutter-1".into());

    resolve_overwrite_clips(&mut p, &["cutter-1".to_string()]).unwrap();
    assert_eq!(key_id_times(p.keyframes_by_clip.get("base-1")), vec![
        ("k1".to_string(), 500.0),
        ("k2".to_string(), 1000.0)
    ]);
    let tail_id = p.clips.keys()
        .find(|id| id.as_str() != "base-1" && id.as_str() != "cutter-1")
        .cloned()
        .expect("carved tail must exist");
    assert_eq!(key_id_times(p.keyframes_by_clip.get(&tail_id)), vec![
        ("k3".to_string(), 0.0),
        ("k4".to_string(), 500.0),
        ("k5".to_string(), 1500.0)
    ]);
    let saved = serde_json::to_string(&p).unwrap();
    let reloaded: Project = serde_json::from_str(&saved).unwrap();
    assert_eq!(key_id_times(reloaded.keyframes_by_clip.get(&tail_id)).len(), 3);
}

#[test]
fn remediation_a01_resolve_overwrite_head_and_tail_trims_partition_bags() {
    // Head trim: overwrite covers the head of the neighbour, surviving keys
    // keep their times. Tail trim: surviving keys are rebased to the new origin.
    let mut head = project_with_overwrite_target();
    let mut cutter = make_clip("cutter-1", "track-1", 1000.0, 2500.0);
    cutter.link_group_id = None;
    head.clips.insert(cutter.id.clone(), cutter);
    resolve_overwrite_clips(&mut head, &["cutter-1".to_string()]).unwrap();
    assert_eq!(head.clips["base-1"].display.from, 2500.0);
    let head_keys = key_id_times(head.keyframes_by_clip.get("base-1"));
    assert!(head_keys[0].0.starts_with("split-"));
    assert_eq!(head_keys[0].1, 0.0);
    assert_eq!(&head_keys[1..], &[
        ("k3".to_string(), 500.0),
        ("k4".to_string(), 1000.0),
        ("k5".to_string(), 2000.0)
    ]);

    let mut tail = project_with_overwrite_target();
    let mut cutter = make_clip("cutter-1", "track-1", 2500.0, 5000.0);
    cutter.link_group_id = None;
    tail.clips.insert(cutter.id.clone(), cutter);
    resolve_overwrite_clips(&mut tail, &["cutter-1".to_string()]).unwrap();
    assert_eq!(tail.clips["base-1"].display.to, 2500.0);
    let tail_keys = key_id_times(tail.keyframes_by_clip.get("base-1"));
    assert_eq!(&tail_keys[..2], &[
        ("k1".to_string(), 500.0),
        ("k2".to_string(), 1000.0)
    ]);
    assert!(tail_keys[2].0.starts_with("split-"));
    assert_eq!(tail_keys[2].1, 1500.0);
}

#[test]
fn remediation_a11_malformed_keyframe_track_rejects_the_edit() {
    let mut p = project_with_overwrite_target();
    p.keyframes_by_clip.insert(
        "base-1".to_string(),
        serde_json::json!({ "opacity": { "keyframes": "not-an-array" } }),
    );
    let before = p.clone();
    let cutter = make_clip("cutter-1", "track-1", 2000.0, 3000.0);
    assert!(overwrite_clip(&mut p, "track-1", cutter).is_err());
    assert_eq!(
        serde_json::to_string(&p).unwrap(),
        serde_json::to_string(&before).unwrap(),
        "a rejected candidate must leave the project bit-for-bit untouched"
    );
}

#[test]
fn remediation_a13_same_track_link_peers_do_not_duplicate_tails() {
    let mut p = test_project();
    for id in ["a", "b"] {
        let mut clip = make_clip(&format!("{id}-1"), "track-1", 1000.0, 5000.0);
        clip.link_group_id = Some("pair".to_string());
        p.clips.insert(clip.id.clone(), clip);
        p.tracks.get_mut("track-1").unwrap().clip_ids.push(format!("{id}-1"));
        p.keyframes_by_clip
            .insert(format!("{id}-1"), keyframe_bag_fixture());
    }
    let cutter = make_clip("cutter-1", "track-1", 2000.0, 3000.0);
    overwrite_clip(&mut p, "track-1", cutter).unwrap();
    let tails: Vec<_> = p.clips.values()
        .filter(|c| (c.display.from - 3000.0).abs() < 0.1 && c.id != "cutter-1")
        .collect();
    assert_eq!(tails.len(), 2, "one generated tail per linked member, not four");
    // One tail per linked member, each owning exactly the keys after the
    // overwrite start, rebased by -2000. A linked pair may legitimately share
    // key ids across its two distinct clips; the defect was duplicate TAILS.
    for tail in &tails {
        assert_eq!(key_id_times(p.keyframes_by_clip.get(&tail.id)), vec![
            ("k3".to_string(), 0.0),
            ("k4".to_string(), 500.0),
            ("k5".to_string(), 1500.0)
        ]);
    }
}

#[test]
fn remediation_a14_keyframe_ids_track_the_partitioned_bag() {
    let mut p = project_with_overwrite_target();
    let cutter = make_clip("cutter-1", "track-1", 2000.0, 3000.0);
    overwrite_clip(&mut p, "track-1", cutter).unwrap();
    let tail_id = p.clips.keys()
        .find(|id| id.as_str() != "base-1" && id.as_str() != "cutter-1")
        .cloned()
        .unwrap();
    let expected: Vec<String> = key_id_times(p.keyframes_by_clip.get(&tail_id))
        .into_iter().map(|(id, _)| id).collect();
    assert_eq!(p.clips[&tail_id].keyframe_ids, expected);
    assert_eq!(p.clips["base-1"].keyframe_ids.len(), 2);
}

#[test]
fn remediation_a12_exact_boundary_key_is_left_biased_and_subframe_exact() {
    let mut p = test_project();
    let clip = make_clip("base-1", "track-1", 1000.0, 5000.0);
    p.clips.insert(clip.id.clone(), clip);
    p.keyframes_by_clip.insert("base-1".to_string(), serde_json::json!({
        "opacity": { "keyframes": [
            { "id": "exact", "time": 2000.5, "value": 10.0, "interpolation": "linear" },
            { "id": "after", "time": 2000.50025, "value": 20.0, "interpolation": "linear" }
        ], "defaultValue": 0.0 }
    }));
    assert!(crate::reduce(&mut p, crate::commands::EditorCommand::SplitClip {
        clipId: "base-1".into(), splitTimeMs: 3000.5, temporaryIds: None,
    }));
    let mut all: Vec<(String, f64)> = p.keyframes_by_clip.values()
        .filter_map(|bag| {
            let keys = key_id_times(Some(bag));
            (!keys.is_empty()).then_some(keys)
        }).flatten()
        .filter(|(id, _)| id == "after" || id == "exact")
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(all[0], ("after".to_string(), 0.0002500000000509317)); // rebased, exact f64
    assert_eq!(all[1], ("exact".to_string(), 2_000.5)); // boundary stays on the head
}

#[test]
fn remediation_a12_moved_clip_fires_at_display_origin_plus_local_time() {
    let mut p = project_with_subframe_keys();
    assert!(crate::reduce(
        &mut p,
        crate::commands::EditorCommand::MoveClip {
            clipId: "base-1".into(),
            newStart: 20_000.0,
            newTrackId: None,
        }
    ));
    let local = p.keyframes_by_clip["base-1"]
        .get("opacity").and_then(|v| v.get("keyframes"))
        .and_then(serde_json::Value::as_array).unwrap()[0]
        .get("time").and_then(serde_json::Value::as_f64).unwrap();
    assert_eq!(local, 1_500.0);
    assert_eq!(p.clips["base-1"].display.from + local, 21_500.0);
}

#[test]
fn remediation_a15_reusing_a_clip_id_is_rejected() {
    let mut p = project_with_overwrite_target();
    let cutter = make_clip("base-1", "track-1", 6000.0, 7000.0);
    assert!(overwrite_clip(&mut p, "track-1", cutter).is_err());
    assert_eq!(key_id_times(p.keyframes_by_clip.get("base-1")).len(), 5);
}

// ─── D-001 executable time-domain policy ─────────────────────────────────────
//
// Canonical clock is clip-local composition time in f64 ms from
// `clip.display.from`, excluding `trim.from` (ADR D-001). Per-operation policy:
//   move / trim / speed / reverse / freeze / transition -> PRESERVE times
//   split / overwrite-tail / ripple / merge            -> OFFSET or PARTITION
// Every requirement below is asserted against stored keyframe IDs and times,
// including subframe values, so a clock reinterpretation reddens these tests.

fn subframe_bag_fixture() -> serde_json::Value {
    serde_json::json!({
        "opacity": {
            "keyframes": [
                { "id": "sub-0", "time": 1500.0, "value": 1.0, "interpolation": "linear" },
                { "id": "sub-1", "time": 2000.50025, "value": 10.0, "interpolation": "linear" },
                { "id": "sub-2", "time": 3333.333333, "value": 90.0, "interpolation": "hold" }
            ],
            "defaultValue": 0.0
        }
    })
}

fn project_with_subframe_keys() -> Project {
    let mut p = test_project();
    let clip = make_clip("base-1", "track-1", 1000.0, 5000.0);
    p.clips.insert(clip.id.clone(), clip);
    p.tracks.get_mut("track-1").unwrap().clip_ids.push("base-1".into());
    p.keyframes_by_clip
        .insert("base-1".to_string(), subframe_bag_fixture());
    p
}

#[test]
fn d001_move_and_trim_preserve_clip_local_time() {
    let mut p = project_with_subframe_keys();
    let original = key_id_times(p.keyframes_by_clip.get("base-1"));

    assert!(crate::reduce(
        &mut p,
        crate::commands::EditorCommand::MoveClip {
            clipId: "base-1".into(),
            newStart: 20_000.0,
            newTrackId: None,
        }
    ));
    assert_eq!(p.clips["base-1"].display.from, 20_000.0);
    assert_eq!(key_id_times(p.keyframes_by_clip.get("base-1")), original);

    // A trim shifts the clip's media in-point only; the keyframe clock stays
    // anchored at display.from, so stored times are untouched.
    assert!(crate::reduce(
        &mut p,
        crate::commands::EditorCommand::TrimClip {
            clipId: "base-1".into(),
            display: TimeRange { from: 20_000.0, to: 24_000.0 },
            trim: Some(TimeRange { from: 3_000.0, to: 7_000.0 }),
        }
    ));
    assert_eq!(p.clips["base-1"].trim.from, 3_000.0);
    assert_eq!(key_id_times(p.keyframes_by_clip.get("base-1")), original);
}

#[test]
fn d001_split_offsets_only_the_tail_with_subframe_precision() {
    let mut p = project_with_subframe_keys();
    // Split at timeline 3000.5 => local 2000.5. A boundary key belongs to the
    // earlier piece (left-biased); the later key is rebased by -2000.5 and
    // keeps its id and full f64 precision.
    assert!(crate::reduce(
        &mut p,
        crate::commands::EditorCommand::SplitClip {
            clipId: "base-1".into(),
            splitTimeMs: 3_000.5,
            temporaryIds: None,
        }
    ));
    let mut all: Vec<(String, f64)> = p
        .keyframes_by_clip
        .values()
        .filter_map(|bag| {
            let keys = key_id_times(Some(bag));
            (!keys.is_empty()).then_some(keys)
        })
        .flatten()
        // The split adds two boundary keys; authored keys retain their IDs.
        .filter(|(id, _)| id.starts_with("sub-"))
        .collect();
    all.sort_by(|a, b| a.0.cmp(&b.0));
    let ids: Vec<&str> = all.iter().map(|(id, _)| id.as_str()).collect();
    assert_eq!(ids, vec!["sub-0", "sub-1", "sub-2"]);
    // sub-0 stays on the head at its original time; the other two are rebased
    // by -2000.5 with full f64 precision (tolerance covers subtraction noise,
    // never frame rounding).
    assert!((all[0].1 - 1_500.0).abs() < 1e-9, "{:?}", all);
    assert!((all[1].1 - (2_000.50025 - 2_000.5)).abs() < 1e-9, "{:?}", all);
    assert!((all[2].1 - (3_333.333333 - 2_000.5)).abs() < 1e-9, "{:?}", all);
}

#[test]
fn d001_speed_reverse_and_freeze_preserve_keyframe_time() {
    let mut p = project_with_subframe_keys();
    let original = key_id_times(p.keyframes_by_clip.get("base-1"));
    assert!(crate::reduce(
        &mut p,
        crate::commands::EditorCommand::UpdateClip {
            clipId: "base-1".into(),
            details: Some(serde_json::json!({
                "timeRemap": 200.0,
                "playbackRate": 2.0,
                "reverse": true
            })),
            transform: None,
            display: None,
            trim: None,
            name: None,
            appliedEffects: None,
            assetId: None,
        }
    ));
    assert_eq!(key_id_times(p.keyframes_by_clip.get("base-1")), original);

    // Canonical emission still uses the same clip-local times: retiming is a
    // source-media concern and never restamps an animated property.
    let bag = p.keyframes_by_clip["base-1"].as_object().cloned().unwrap();
    let emitted = crate::keyframes::canonical_keyframe_tracks(&bag, &[]);
    let times: Vec<f64> = emitted["opacity"].keyframes.iter().map(|k| k.time).collect();
    assert_eq!(times, vec![1_500.0, 2_000.50025, 3_333.333333]);
    // "hold" (freeze) interpolation is a sampling rule, not a time rewrite.
    assert_eq!(emitted["opacity"].keyframes[2].interpolation, "hold");
}

#[test]
fn overwrite_preserves_linear_samples_and_outer_fades() {
    use crate::keyframes::{sample_number, KeyframeTrack};
    let mut p = project_with_overwrite_target();
    p.clips.get_mut("base-1").unwrap().details =
        serde_json::json!({"fadeInMs": 100.0, "fadeOutMs": 120.0});
    let original = KeyframeTrack::from_json("opacity", &p.keyframes_by_clip["base-1"]["opacity"]).unwrap();
    let cutter = make_clip("cutter-1", "track-1", 2250.0, 3250.0);
    p.clips.insert(cutter.id.clone(), cutter);
    resolve_overwrite_clips(&mut p, &["cutter-1".into()]).unwrap();
    let tail = p.clips.keys().find(|id| id.as_str() != "base-1" && id.as_str() != "cutter-1").unwrap();
    assert_eq!(p.clips["base-1"].details, serde_json::json!({"fadeInMs": 100.0, "fadeOutMs": 0}));
    assert_eq!(p.clips[tail].details, serde_json::json!({"fadeInMs": 0, "fadeOutMs": 120.0}));
    let head_track = KeyframeTrack::from_json("opacity", &p.keyframes_by_clip["base-1"]["opacity"]).unwrap();
    let tail_track = KeyframeTrack::from_json("opacity", &p.keyframes_by_clip[tail]["opacity"]).unwrap();
    for t in [0.0, 500.0, 1000.0, 1200.0, 1250.0] {
        assert!((sample_number(&original, t) - sample_number(&head_track, t)).abs() < 1e-9);
    }
    for t in [2250.0, 2300.0, 2500.0, 3000.0, 3500.0, 5000.0] {
        assert!((sample_number(&original, t) - sample_number(&tail_track, t - 2250.0)).abs() < 1e-9);
    }
}

#[test]
fn overwrite_inside_fade_rejects_without_mutation() {
    let mut p = project_with_overwrite_target();
    p.clips.get_mut("base-1").unwrap().details = serde_json::json!({"fadeInMs": 500.0});
    let cutter = make_clip("cutter-1", "track-1", 1200.0, 3000.0);
    p.clips.insert(cutter.id.clone(), cutter);
    let before = serde_json::to_value(&p).unwrap();
    assert!(resolve_overwrite_clips(&mut p, &["cutter-1".into()]).is_err());
    assert_eq!(serde_json::to_value(&p).unwrap(), before);
}

#[test]
fn resolve_overwrite_rejects_locked_link_without_mutation() {
    for offset in [0.0, 0.1, 100.0] {
        let mut p = test_project();
        let mut locked = p.tracks["track-1"].clone();
        locked.id = "locked".into();
        locked.locked = true;
        locked.clip_ids = vec!["companion".into()];
        p.tracks.insert(locked.id.clone(), locked);
        let mut base = make_clip("base", "track-1", 0.0, 4000.0);
        base.link_group_id = Some("linked".into());
        let mut companion = make_clip("companion", "locked", offset, 4000.0 + offset);
        companion.link_group_id = Some("linked".into());
        let mover = make_clip("mover", "track-1", 1000.0, 2000.0);
        for clip in [base, companion, mover] {
            p.clips.insert(clip.id.clone(), clip);
        }
        p.tracks.get_mut("track-1").unwrap().clip_ids = vec!["base".into(), "mover".into()];
        let before = serde_json::to_value(&p).unwrap();
        assert!(resolve_overwrite_clips(&mut p, &["mover".into()]).is_err());
        assert_eq!(serde_json::to_value(&p).unwrap(), before);
    }
}

#[test]
fn resolve_overwrite_matches_linked_boundary_epsilon() {
    for (offset, expected_end) in [(0.1, 1000.0), (0.5, 4000.5)] {
        let mut p = test_project();
        let mut other = p.tracks["track-1"].clone();
        other.id = "other".into();
        other.clip_ids = vec!["companion".into()];
        p.tracks.insert(other.id.clone(), other);
        let mut base = make_clip("base", "track-1", 0.0, 4000.0);
        base.link_group_id = Some("linked".into());
        let mut companion = make_clip("companion", "other", offset, 4000.0 + offset);
        companion.link_group_id = Some("linked".into());
        let mover = make_clip("mover", "track-1", 1000.0, 2000.0);
        for clip in [base, companion, mover] {
            p.clips.insert(clip.id.clone(), clip);
        }
        p.tracks.get_mut("track-1").unwrap().clip_ids = vec!["base".into(), "mover".into()];
        resolve_overwrite_clips(&mut p, &["mover".into()]).unwrap();
        assert_eq!(p.clips["companion"].display.to, expected_end);
    }
}

#[test]
fn resolve_overwrite_uses_shared_linked_boundary_fixtures() {
    let fixtures: serde_json::Value = serde_json::from_str(include_str!(
        "../tests/fixtures/timeline-linked-boundaries.json"
    )).unwrap();
    for fixture in fixtures.as_array().unwrap() {
        let mut p = test_project();
        let mut other = p.tracks["track-1"].clone();
        other.id = "other".into();
        other.clip_ids = vec!["companion".into()];
        p.tracks.insert(other.id.clone(), other);
        let start = fixture["startOffset"].as_f64().unwrap();
        let end = 4000.0 + fixture["endOffset"].as_f64().unwrap();
        let mut base = make_clip("base", "track-1", 0.0, 4000.0);
        base.link_group_id = Some("linked".into());
        let mut companion = make_clip("companion", "other", start, end);
        companion.link_group_id = Some(if fixture["sameGroup"].as_bool().unwrap() {
            "linked".into()
        } else {
            "unrelated".into()
        });
        let mover = make_clip("mover", "track-1", 1000.0, 2000.0);
        for clip in [base, companion, mover] {
            p.clips.insert(clip.id.clone(), clip);
        }
        p.tracks.get_mut("track-1").unwrap().clip_ids = vec!["base".into(), "mover".into()];
        resolve_overwrite_clips(&mut p, &["mover".into()]).unwrap();
        let expected = if fixture["matches"].as_bool().unwrap() { 1000.0 } else { end };
        assert_eq!(p.clips["companion"].display.to, expected, "{}", fixture["name"]);
    }
}
