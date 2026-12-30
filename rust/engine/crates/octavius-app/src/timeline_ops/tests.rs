use super::*;
use crate::dispatch::Store;
use crate::timeline::TimelineMetrics;
use octavius_core::commands::{
    add_clip, add_marker, add_track, clone_clip, delete_clips, link_clips, move_clip,
    remove_marker, remove_track, remove_transition, ripple_delete, set_mark_in, set_mark_out,
    set_playhead, set_selection, set_tool, set_zoom, split_clip, trim_clip_edge, unlink_clips,
    unmerge_clip, update_marker, update_track, RippleScope, TrimEdge, TrimRecovery,
};
use octavius_core::model::{
    ActiveTool, Clip, ClipType, MarkerColor, TimeRange, TimelineMarker, Track, TrackGroup,
    TrackType,
};
use octavius_core::ripple_delete::{plan_ripple_delete, ripple_plan_has_change, RippleOperation};
use octavius_core::selectors::{
    select_clip_at_playhead, select_fps, select_ordered_tracks, select_track_clips,
};
use octavius_core::time::js_round;
use serde::{Deserialize, Serialize};

fn mk_track(id: &str, order: i32) -> Track {
    Track {
        id: id.to_string(),
        track_type: TrackType::Video,
        group: TrackGroup::Video,
        name: format!("V{id}"),
        order,
        locked: false,
        muted: false,
        hidden: false,
        clip_ids: vec![],
        paired_track_id: None, format: None,
    solo: false,
    applied_effects: vec![],
    }
}

fn mk_clip(id: &str, track: &str, from: f64, to: f64) -> Clip {
    Clip {
        id: id.to_string(),
        clip_type: ClipType::Video,
        track_id: track.to_string(),
        asset_id: None,
        name: id.to_string(),
        display: TimeRange { from, to },
        trim: TimeRange { from, to },
        transform: Default::default(),
        details: serde_json::Value::Null,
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

fn seeded() -> Store {
    // Clean slate: the cold-open V1/A1 pair would otherwise duplicate the
    // explicit v1 this fixture declares.
    let mut s = Store::new_without_default_lanes("t");
    s.dispatch(add_track(mk_track("v1", 0)));
    s.dispatch(add_clip(
        mk_clip("a", "v1", 0.0, 1000.0),
        Some("v1".to_string()),
    ));
    s.dispatch(add_clip(
        mk_clip("b", "v1", 2000.0, 3000.0),
        Some("v1".to_string()),
    ));
    s.history = octavius_core::history::History::new();
    s
}

// -- move commit: destination-lane single pass (plan V2 Phase 2) --
//
// Contract (mirror: TS runDragFlush after the destination-lane fix): a
// lane-switch step snaps against the DESTINATION lane's neighbors and
// commits position + lane in one pass — never origin-lane snap followed
// by a horizontal fix-up flush.
#[test]
fn commit_move_full_snaps_on_destination_lane_in_one_pass() {
    // Arrange: m on v1 [1000,2000]; origin neighbor o1 on v1 [2900,3000];
    // destination neighbor d1 on v2 [1400,1455]. Drag m toward 1450 onto v2.
    let mut s = Store::new_without_default_lanes("t");
    s.dispatch(add_track(mk_track("v1", 0)));
    s.dispatch(add_track(mk_track("v2", 1)));
    s.dispatch(add_clip(
        mk_clip("m", "v1", 1000.0, 2000.0),
        Some("v1".to_string()),
    ));
    s.dispatch(add_clip(
        mk_clip("o1", "v1", 2900.0, 3000.0),
        Some("v1".to_string()),
    ));
    s.dispatch(add_clip(
        mk_clip("d1", "v2", 1400.0, 1455.0),
        Some("v2".to_string()),
    ));
    s.project.ui.zoom = 1.0; // ppm 0.1 → magnetic zone 200ms.
    s.history = octavius_core::history::History::new();

    // Act: origin 1000 + delta 450, destination lane v2.
    let mut snap = SnapEngine {
        enabled: true,
        snap_to_grid: false,
        snap_to_playhead: false,
        snap_to_clips: true,
        ..Default::default()
    };
    let (changed, snap_out) = commit_move_full(
        &mut s,
        "m",
        1000.0,
        450.0,
        Some("v2".to_string()),
        Some(&mut snap),
    );

    // Assert: moved, onto v2, start snapped to d1's END (1455, dist 5) —
    // not left at the desired 1450 (origin-lane basis would never see d1)
    // and not pulled to o1's 2900. Collision holds: 1455 does not overlap
    // d1 [1400,1455], so no push-out. One dispatch → one history entry.
    assert!(changed);
    let m = &s.project.clips["m"];
    assert_eq!(m.track_id, "v2");
    assert!((m.display.from - 1455.0).abs() < 1e-9);
    let out = snap_out.expect("snap engine ran");
    assert_eq!(out.boundary_clip_id.as_deref(), Some("d1"));
    assert_eq!(s.history.depth(), 1);
}

// -- snap --
#[test]
fn snap_collision_pushes_out_of_overlap() {
    let s = seeded();
    let clips: Vec<Clip> = s.project.clips.values().cloned().collect();
    let e = SnapEngine::default();
    // Desired 500 (dur 1000) overlaps a[0,1000] → pushed right to 1000.
    assert_eq!(
        e.clamp_to_collision(500.0, 1000.0, "v1", &clips, "c"),
        1000.0
    );
    // Far away passes through.
    assert_eq!(
        e.clamp_to_collision(5000.0, 1000.0, "v1", &clips, "c"),
        5000.0
    );
}

#[test]
fn snap_magnetic_locks_within_2px() {
    let s = seeded();
    let clips: Vec<Clip> = s.project.clips.values().cloned().collect();
    let mut e = SnapEngine::default();
    // ppm 0.1 → lock zone 20ms, magnetic zone 200ms. Desired 1400
    // (dur 500, end edge 1900) sits 100ms off b.start=2000: the end edge
    // is pulled but not locked, with no collision (lands at 1425).
    let r = e.magnetic_snap(1400.0, 500.0, 0.1, "c", "v1", &clips, 0.0, false);
    assert!(r.in_magnetic_zone && !r.locked);
    assert!((r.position - 1425.0).abs() < 1e-9);
    assert_eq!(r.snap_edge, Some(2000.0));
    assert_eq!(r.snap_edge_type, Some(TrimEdge::Right));
    // Within 2px on the end edge (1990 vs 2000, 10ms) → hard lock pulls
    // the end to 2000, i.e. start lands on 1500 with no collision.
    let r = e.magnetic_snap(1490.0, 500.0, 0.1, "c", "v1", &clips, 0.0, false);
    assert!(r.locked && r.position == 1500.0 && r.snap_edge == Some(2000.0));
}

#[test]
fn snap_disabled_passes_through_and_clears_lock() {
    let mut e = SnapEngine::default();
    e.enabled = false;
    let r = e.magnetic_snap(1995.0, 500.0, 0.1, "c", "v1", &[], 0.0, false);
    assert_eq!(r.position, 1995.0);
    assert!(!r.in_magnetic_zone);
}

#[test]
fn snap_allow_overlap_skips_collision_wall_keeps_pull() {
    let s = seeded();
    let clips: Vec<Clip> = s.project.clips.values().cloned().collect();
    // TS `allowOverlap: true`: live drag passes through neighbours — the
    // collision wall is replaced by a floor at 0, while magnetic pull and
    // hard lock still apply toward boundaries.
    let mut e = SnapEngine::default();
    // End edge 2995 vs b.end=3000 (5ms <= lock zone) → hard lock to 3000.
    // The clamped path would then sit INSIDE b and be pushed out to 3000;
    // allow_overlap lets it stay at 2500 (the live-drag behavior).
    let r = e.magnetic_snap(2495.0, 500.0, 0.1, "a", "v1", &clips, 0.0, true);
    assert!(r.locked);
    assert_eq!(r.position, 2500.0);
    assert_eq!(r.snap_edge, Some(3000.0));
    // The clamp path (allow_overlap=false) — same lock, then collision push-out.
    let mut e2 = SnapEngine::default();
    let r = e2.magnetic_snap(2495.0, 500.0, 0.1, "a", "v1", &clips, 0.0, false);
    assert!(r.locked);
    assert_eq!(r.position, 3000.0);
    // Floor at 0 is still enforced with allow_overlap.
    let r = e.magnetic_snap(-50.0, 500.0, 0.1, "a", "v1", &clips, 0.0, true);
    assert!(r.position >= 0.0);
}

#[test]
fn resolve_overwrite_covered_neighbor_is_deleted_with_link_peers() {
    let mut s = Store::new_without_default_lanes("t");
    s.dispatch(add_track(mk_track("v1", 0)));
    s.dispatch(add_clip(
        mk_clip("na", "v1", 1000.0, 2000.0),
        Some("v1".to_string()),
    ));
    s.dispatch(add_clip(
        mk_clip("nb", "v1", 1000.0, 2000.0),
        Some("v1".to_string()),
    ));
    // Give them a shared link group.
    assert!(s.dispatch(link_clips(vec!["na".into(), "nb".into()])));
    // Moved clip covers both ranges.
    s.dispatch(add_clip(
        mk_clip("m", "v1", 800.0, 2200.0),
        Some("v1".to_string()),
    ));
    let affected = octavius_core::timeline_ops::resolve_overwrite_clips(&mut s.project, &["m".to_string()]).unwrap();
    assert!(s.project.clips.get("na").is_none());
    assert!(s.project.clips.get("nb").is_none());
    assert!(s.project.clips.get("m").is_some(), "moved clip is not overwritten");
    let t = &s.project.tracks["v1"];
    assert!(!t.clip_ids.iter().any(|id| id == "na" || id == "nb"));
    assert!(affected.contains(&"na".to_string()) && affected.contains(&"nb".to_string()));
}

#[test]
fn resolve_overwrite_tail_overlap_trims_neighbor_head() {
    let mut s = Store::new_without_default_lanes("t");
    s.dispatch(add_track(mk_track("v1", 0)));
    s.dispatch(add_clip(
        mk_clip("nb", "v1", 1000.0, 2000.0),
        Some("v1".to_string()),
    ));
    s.dispatch(add_clip(
        mk_clip("m", "v1", 0.0, 1500.0),
        Some("v1".to_string()),
    ));
    octavius_core::timeline_ops::resolve_overwrite_clips(&mut s.project, &["m".to_string()]).unwrap();
    let nb = &s.project.clips["nb"];
    // covers_tail: neighbor ends after the lane end (2000 > 1500) → head cut at lane_end.
    assert_eq!(nb.display.from, 1500.0);
    assert_eq!(nb.trim.from, 1000.0 + (1500.0 - 1000.0)); // source_at_ms(nb, 1500)
    assert_eq!(nb.display.to, 2000.0);
}

#[test]
fn resolve_overwrite_head_overlap_trims_neighbor_tail() {
    let mut s = Store::new_without_default_lanes("t");
    s.dispatch(add_track(mk_track("v1", 0)));
    s.dispatch(add_clip(
        mk_clip("nb", "v1", 1000.0, 2000.0),
        Some("v1".to_string()),
    ));
    s.dispatch(add_clip(
        mk_clip("m", "v1", 1500.0, 2500.0),
        Some("v1".to_string()),
    ));
    octavius_core::timeline_ops::resolve_overwrite_clips(&mut s.project, &["m".to_string()]).unwrap();
    let nb = &s.project.clips["nb"];
    // covers_head: neighbour starts before the lane (1000 < 1500) → tail cut at lane_start.
    assert_eq!(nb.display.from, 1000.0);
    assert_eq!(nb.display.to, 1500.0);
    assert_eq!(nb.trim.to, 1000.0 + (1500.0 - 1000.0));
}

#[test]
fn resolve_overwrite_preserves_ordered_reverse_source_windows() {
    let mut s = Store::new_without_default_lanes("t");
    s.dispatch(add_track(mk_track("v1", 0)));
    let mut neighbor = mk_clip("n", "v1", 0.0, 1000.0);
    neighbor.trim = TimeRange { from: 100.0, to: 2100.0 };
    neighbor.details = serde_json::json!({"reverse": true, "timeRemap": 200, "playbackRate": 1});
    s.dispatch(add_clip(neighbor, Some("v1".into())));
    s.dispatch(add_clip(mk_clip("m", "v1", 200.0, 400.0), Some("v1".into())));
    octavius_core::timeline_ops::resolve_overwrite_clips(&mut s.project, &["m".into()]).unwrap();
    assert_eq!(s.project.clips["n"].trim, TimeRange { from: 1700.0, to: 2100.0 });
    let tail = s.project.clips.values().find(|c| c.id != "m" && c.display.from == 400.0).unwrap();
    assert_eq!(tail.trim, TimeRange { from: 100.0, to: 1300.0 });
}

#[test]
fn resolve_overwrite_inside_split_carves_linked_pair_tails_sharing_group() {
    let mut s = Store::new_without_default_lanes("t");
    s.dispatch(add_track(mk_track("v1", 0)));
    s.dispatch(add_clip(
        mk_clip("na", "v1", 1000.0, 2000.0),
        Some("v1".to_string()),
    ));
    s.dispatch(add_clip(
        mk_clip("nb", "v1", 1000.0, 2000.0),
        Some("v1".to_string()),
    ));
    // Linked pair on ONE lane — same range, one link group.
    assert!(s.dispatch(link_clips(vec!["na".into(), "nb".into()])));
    s.dispatch(add_clip(
        mk_clip("m", "v1", 1400.0, 1600.0),
        Some("v1".to_string()),
    ));
    octavius_core::timeline_ops::resolve_overwrite_clips(&mut s.project, &["m".to_string()]).unwrap();
    let na = &s.project.clips["na"];
    assert_eq!(na.display.from, 1000.0);
    assert_eq!(na.display.to, 1400.0, "head keeps the original id");
    let nb = &s.project.clips["nb"];
    assert_eq!(nb.display.from, 1000.0);
    assert_eq!(nb.display.to, 1400.0);
    // Carved tails: two new ids, both share ONE new link group id
    // (TS `rightGroupId` contract) — distinct from the head link group.
    let tails: Vec<&Clip> = s
        .project
        .clips
        .values()
        .filter(|c| c.display.from == 1600.0 && c.display.to == 2000.0)
        .collect();
    assert_eq!(tails.len(), 2, "both members of the pair were carved");
    assert!(tails.iter().all(|c| c.link_group_id.is_some()));
    assert_eq!(
        tails[0].link_group_id, tails[1].link_group_id,
        "tails share one new link group"
    );
    assert_ne!(
        na.link_group_id, tails[0].link_group_id,
        "tail group differs from head group"
    );
    // head tails trimmed exactly at lane start.
    assert_eq!(na.trim.to, 1000.0 + 400.0);
    // Track bookkeeping: the two tails were appended to the lane.
    let ids = &s.project.tracks["v1"].clip_ids;
    assert!(tails.iter().all(|c| ids.contains(&c.id)));
}
#[test]
fn snap_collision_wins_over_lock_target() {
    let mut s = seeded();
    let mut engine = SnapEngine::default();
    // Drag a by +1990: start edge 10ms off b.start locks to 2000, but
    // [2000,3000] overlaps b → pushed right to 3000, not 2000.
    assert!(commit_move(
        &mut s,
        "a",
        0.0,
        1990.0,
        None,
        Some(&mut engine)
    ));
    assert_eq!(s.project.clips["a"].display.from, 3000.0);
}

// -- selection --
#[test]
fn select_clip_replaces_and_additive_toggles() {
    let mut s = seeded();
    assert!(select_clip(&mut s, "a", false));
    assert_eq!(s.project.ui.selection, vec!["a".to_string()]);
    assert!(select_clip(&mut s, "b", true));
    assert_eq!(s.project.ui.selection.len(), 2);
    assert!(select_clip(&mut s, "a", true));
    assert_eq!(s.project.ui.selection, vec!["b".to_string()]);
    assert!(!select_clip(&mut s, "missing", false));
}

#[test]
fn select_clip_expands_link_group() {
    let mut s = seeded();
    s.dispatch(link_clips(vec!["a".to_string(), "b".to_string()]));
    assert!(select_clip(&mut s, "a", false));
    let mut sel = s.project.ui.selection.clone();
    sel.sort();
    assert_eq!(sel, vec!["a".to_string(), "b".to_string()]);
}

// -- razor --
#[test]
fn razor_frame_snaps_and_rejects_edges() {
    let mut s = seeded();
    // 30fps → frame 33.33ms; cursor 500 → cut 500.0.
    assert!(razor_split_at(&mut s, "a", 500.0));
    assert_eq!(s.project.clips.len(), 3);
    // Cursor exactly on the edge → guard rejects.
    let mut s2 = seeded();
    assert!(!razor_split_at(&mut s2, "a", 0.0));
    assert!(!razor_split_at(&mut s2, "missing", 500.0));
}

// -- delete / split-at-playhead --
#[test]
fn delete_selection_removes_clips_and_clears() {
    let mut s = seeded();
    select_clip(&mut s, "a", false);
    assert!(delete_selection(&mut s));
    assert!(!s.project.clips.contains_key("a"));
    assert!(s.project.clips.contains_key("b"));
    assert!(s.history.depth() > 0);
    assert!(s.undo());
    assert!(s.project.clips.contains_key("a"));
}

#[test]
fn delete_empty_selection_is_noop_without_history() {
    let mut s = seeded();
    assert!(!delete_selection(&mut s));
    assert_eq!(s.history.depth(), 0);
}

#[test]
fn split_at_playhead_prefers_selection_then_clip_beneath() {
    let mut s = seeded();
    s.dispatch(set_playhead(2500.0));
    // No selection → clip b under playhead splits into (1)/(2) halves.
    assert!(split_at_playhead(&mut s));
    assert_eq!(s.project.clips.len(), 3);
    // Selection wins: playhead inside selected clip a splits a even
    // though another clip sits under a different playhead position.
    // (Out-of-range selection+playhead is rejected by the reducer guard,
    // matching TS — split_clip(a, 2500) on a=[0,1000] returns false.)
    let mut s2 = seeded();
    select_clip(&mut s2, "a", false);
    s2.dispatch(set_playhead(500.0));
    assert!(split_at_playhead(&mut s2));
    assert_eq!(s2.project.clips.len(), 3);
    let mut s3 = seeded();
    select_clip(&mut s3, "a", false);
    s3.dispatch(set_playhead(2500.0));
    assert!(!split_at_playhead(&mut s3));
    // Empty timeline → false.
    let mut empty = Store::new("e");
    assert!(!split_at_playhead(&mut empty));
}

#[test]
fn split_at_playhead_ignores_transition_only_selection() {
    // Selecting a transition (not a clip) must not swallow the split shortcut:
    // the clip under the playhead is still a valid target.
    let mut s = seeded();
    s.dispatch(set_selection(vec!["transition-1".to_string()]));
    s.dispatch(set_playhead(2500.0));
    assert!(split_at_playhead(&mut s));
    assert_eq!(s.project.clips.len(), 3);
}

// -- move --
#[test]
fn commit_move_snaps_and_supports_undo_redo() {
    let mut s = seeded();
    // Drag a right by 1050ms unsnapped: 0→1050 overlaps nothing (b at 2000).
    let mut no_snap: Option<&mut SnapEngine> = None;
    assert!(commit_move(
        &mut s,
        "a",
        0.0,
        1050.0,
        None,
        no_snap.as_deref_mut()
    ));
    assert_eq!(s.project.clips["a"].display.from, 1050.0);
    assert!(s.undo());
    assert_eq!(s.project.clips["a"].display.from, 0.0);
    assert!(s.redo());
    assert_eq!(s.project.clips["a"].display.from, 1050.0);
}

#[test]
fn commit_move_floors_at_zero_and_fans_out_to_linked() {
    let mut s = seeded();
    s.dispatch(link_clips(vec!["a".to_string(), "b".to_string()]));
    let mut no_snap: Option<&mut SnapEngine> = None;
    // Drag a left past zero: both move by the clamped delta.
    assert!(commit_move(
        &mut s,
        "a",
        0.0,
        -100.0,
        None,
        no_snap.as_deref_mut()
    ));
    assert_eq!(s.project.clips["a"].display.from, 0.0);
    // b shifts by the same applied delta (0 - 0 = 0 → stays).
    assert_eq!(s.project.clips["b"].display.from, 2000.0);
    // Positive drag moves both by the same delta.
    assert!(commit_move(&mut s, "a", 0.0, 100.0, None, None));
    assert_eq!(s.project.clips["a"].display.from, 100.0);
    assert_eq!(s.project.clips["b"].display.from, 2100.0);
}

#[test]
fn commit_move_with_snap_engine_locks_to_boundary() {
    let mut s = seeded();
    let mut engine = SnapEngine::default();
    // Drag a by +990: end edge 1990 sits 10ms off b.start → hard lock
    // pulls the end to 2000, i.e. start lands exactly on 1000.
    assert!(commit_move(
        &mut s,
        "a",
        0.0,
        990.0,
        None,
        Some(&mut engine)
    ));
    assert_eq!(s.project.clips["a"].display.from, 1000.0);
}

// -- trim --
#[test]
fn commit_trim_quantizes_to_frames() {
    let mut s = seeded();
    // Source headroom beyond trim (source_duration 5000, trim/display
    // [0,1000]) so the soft-recovery clamp permits extending `to`.
    s.project.clips.get_mut("a").unwrap().source_duration = Some(5000.0);
    // 30fps → 33.33ms frames; raw +40ms quantizes to +33.33.
    // Origin-based: repeating the same step is positionally stable, and
    // a batched pair undoes in one step (TS endBatch parity).
    let origin = TimeRange {
        from: 0.0,
        to: 1000.0,
    };
    s.begin_batch();
    assert!(commit_trim(
        &mut s,
        "a",
        TrimEdge::Right,
        origin,
        40.0,
        false,
        false
    ));
    let to = s.project.clips["a"].display.to;
    assert!((to - 1033.3333).abs() < 0.01, "got {to}");
    assert!(commit_trim(
        &mut s,
        "a",
        TrimEdge::Right,
        origin,
        40.0,
        false,
        false
    ));
    let to2 = s.project.clips["a"].display.to;
    assert!((to2 - 1033.3333).abs() < 0.01, "got {to2}");
    s.end_batch();
    assert_eq!(s.history.depth(), 1);
    assert!(s.undo());
    assert_eq!(s.project.clips["a"].display.to, 1000.0);
}

// -- clipboard --
#[test]
fn copy_paste_offsets_from_playhead_and_strips_links() {
    let mut s = seeded();
    s.dispatch(link_clips(vec!["a".to_string(), "b".to_string()]));
    select_clip(&mut s, "a", false);
    assert_eq!(copy_selection(&mut s), 2);
    s.dispatch(set_playhead(5000.0));
    let ids = paste_at_playhead(&mut s);
    assert_eq!(ids.len(), 2);
    // Phase 4 D5: the playhead bound is the effective duration
    // max(stored 10000, contentEnd 3000), so set_playhead(5000) stands and
    // the group lands at 5000 and 7000 with links stripped (TS clamp
    // parity). Pre-D5 min-bound clamped the playhead to 3000.
    let mut froms: Vec<f64> = ids
        .iter()
        .map(|id| s.project.clips[id].display.from)
        .collect();
    froms.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(froms, vec![5000.0, 7000.0]);
    assert!(ids
        .iter()
        .all(|id| s.project.clips[id].link_group_id.is_none()));
    assert_eq!(s.project.ui.selection, ids);
}

#[test]
fn cut_copies_and_deletes_leaving_undo_path() {
    let mut s = seeded();
    select_clip(&mut s, "a", false);
    assert!(cut_selection(&mut s));
    assert!(!s.project.clips.contains_key("a"));
    assert_eq!(s.clipboard.len(), 1);
    assert!(s.undo());
}

#[test]
fn paste_empty_clipboard_is_noop() {
    let mut s = seeded();
    assert!(paste_at_playhead(&mut s).is_empty());
    assert_eq!(s.history.depth(), 0);
}

// -- GATE 3A.2: "one paste = ONE history entry" (shared contract) --
//
// The web side is pinned by
// `apps/editor-ui/tests/clipboard-batch-contract.test.ts`. Both sides must
// write exactly one entry, because the web caps history at 10 (`MAX_HISTORY`)
// — an unbatched paste of 10+ clips would evict the entire undo stack in a
// single gesture. Native caps at 120, so the count is a *shared contract*
// rather than a local detail of either store.

#[test]
fn paste_of_n_clips_costs_exactly_one_history_entry() {
    let mut s = seeded();
    select_clip(&mut s, "a", false);
    select_clip(&mut s, "b", true);
    assert_eq!(copy_selection(&mut s), 2);
    // Copy buffers; it does not edit (TS keeps the buffer outside engine state).
    assert_eq!(s.history.depth(), 0, "copy must not enter history");

    s.dispatch(set_playhead(5000.0));
    let ids = paste_at_playhead(&mut s);
    assert_eq!(ids.len(), 2, "precondition: two clips pasted");
    assert_eq!(s.history.depth(), 1, "N clips must cost ONE history entry");

    // ONE undo removes the whole paste and stops there. If the paste had
    // written N entries, this undo would have removed only the last clip and
    // left depth at N-1.
    assert!(s.undo());
    for id in &ids {
        assert!(
            !s.project.clips.contains_key(id),
            "paste did not fully undo: {id}"
        );
    }
    assert_eq!(s.history.depth(), 0, "the paste was more than one entry");
    assert!(
        s.project.clips.contains_key("a"),
        "one undo reached past the paste"
    );
    assert!(
        s.project.clips.contains_key("b"),
        "one undo reached past the paste"
    );

    // Redo restores the whole paste as one step too.
    assert!(s.redo());
    for id in &ids {
        assert!(
            s.project.clips.contains_key(id),
            "redo lost a pasted clip: {id}"
        );
    }
    assert_eq!(s.history.depth(), 1);
}

#[test]
fn paste_larger_than_the_web_history_cap_still_costs_one_entry() {
    // 12 is chosen to sit just past the WEB's cap (10), because that is the
    // boundary where batching stops being cosmetic: unbatched, 12 clips
    // would push 12 entries and evict all prior history. Native's own cap is
    // 120, so this number is about the shared contract, not native's limit.
    let mut s = Store::new_without_default_lanes("t");
    s.dispatch(add_track(mk_track("v1", 0)));
    for i in 0..12 {
        let id = format!("c{i}");
        s.dispatch(add_clip(
            mk_clip(&id, "v1", i as f64 * 1000.0, i as f64 * 1000.0 + 500.0),
            Some("v1".to_string()),
        ));
    }
    s.history = octavius_core::history::History::new();
    s.project.ui.selection = (0..12).map(|i| format!("c{i}")).collect();
    assert_eq!(copy_selection(&mut s), 12);

    let ids = paste_at_playhead(&mut s);
    assert_eq!(ids.len(), 12, "precondition: twelve clips pasted");
    assert_eq!(s.history.depth(), 1, "12 clips must still cost ONE entry");

    assert!(s.undo());
    assert_eq!(s.history.depth(), 0);
    for id in &ids {
        assert!(
            !s.project.clips.contains_key(id),
            "paste did not fully undo: {id}"
        );
    }
    for i in 0..12 {
        assert!(
            s.project.clips.contains_key(&format!("c{i}")),
            "an original clip was lost by the paste/undo round trip"
        );
    }
}

#[test]
fn paste_inside_an_outer_batch_is_absorbed_into_one_entry() {
    // `paste_from_clipboard` opens a batch unconditionally, so calling it
    // from inside another batch must not push a second entry — the depth
    // counter collapses them. This is what makes a future paste-while-
    // dragging path safe by construction rather than by discipline.
    let mut s = seeded();
    select_clip(&mut s, "a", false);
    copy_selection(&mut s);

    s.begin_batch();
    s.dispatch(add_clip(
        mk_clip("outer", "v1", 6000.0, 6500.0),
        Some("v1".to_string()),
    ));
    let ids = paste_at_playhead(&mut s);
    // A SECOND edit after the paste, still inside the outer batch. This is
    // what makes the test sensitive to depth mismanagement rather than just
    // to ordering: if the inner paste had closed the outer batch (underflow),
    // this dispatch would land outside it and push its own entry, leaving
    // depth at 2 instead of 1.
    s.dispatch(add_clip(
        mk_clip("outer2", "v1", 7000.0, 7500.0),
        Some("v1".to_string()),
    ));
    s.end_batch();

    assert_eq!(
        s.history.depth(),
        1,
        "the inner paste must not push its own entry"
    );
    assert!(s.undo());
    assert!(
        !s.project.clips.contains_key("outer"),
        "the outer edit should undo"
    );
    assert!(
        !s.project.clips.contains_key("outer2"),
        "the outer batch closed early"
    );
    for id in &ids {
        assert!(
            !s.project.clips.contains_key(id),
            "the paste should undo together with the outer edit"
        );
    }
    assert!(
        s.project.clips.contains_key("a"),
        "one undo reached past the batch"
    );
}

// -- markers / zoom / ripple --
#[test]
fn marker_add_and_next_prev_seek() {
    let mut s = seeded();
    s.dispatch(set_playhead(100.0));
    let id = add_marker_at_playhead(&mut s);
    s.dispatch(set_playhead(300.0));
    let id2 = add_marker_at_playhead(&mut s);
    assert!(s.project.timeline_markers.iter().any(|m| m.id == id));
    s.dispatch(set_playhead(0.0));
    assert!(marker_seek(&mut s, true));
    assert_eq!(s.project.ui.playhead_time, 100.0);
    assert!(marker_seek(&mut s, true));
    assert_eq!(s.project.ui.playhead_time, 300.0);
    assert!(!marker_seek(&mut s, true));
    assert!(marker_seek(&mut s, false));
    assert_eq!(s.project.ui.playhead_time, 100.0);
    assert!(remove_marker_by_id(&mut s, &id));
    assert!(remove_marker_by_id(&mut s, &id2));
    assert!(s.project.timeline_markers.is_empty());
}

#[test]
fn zoom_step_multiplies_within_metrics_range() {
    let mut s = seeded();
    let z0 = s.project.ui.zoom;
    assert!(zoom_step(&mut s, true));
    assert!((s.project.ui.zoom - (z0 * 1.5).clamp(0.1, 32.0)).abs() < 1e-9);
    assert!(zoom_step(&mut s, false));
}

#[test]
fn ripple_guards_empty_and_applies_over_marks() {
    let mut empty = Store::new("e");
    assert!(!ripple_from_marks_or_selection(&mut empty));
    // Marks-only region over empty timeline: planner rejects → false.
    let mut s = seeded();
    assert!(!ripple_from_marks_or_selection(&mut s));
}

#[test]
fn tool_ids_parse_and_reject_toolbar_locals() {
    assert_eq!(parse_tool_id("razor"), Some(ActiveTool::Razor));
    assert_eq!(parse_tool_id("hand"), Some(ActiveTool::Hand));
    assert_eq!(parse_tool_id("cut"), None);
    assert_eq!(parse_tool_id("slip"), None);
    let mut s = seeded();
    assert!(set_active_tool(&mut s, "razor"));
    assert_eq!(s.project.ui.active_tool, ActiveTool::Razor);
    assert!(!set_active_tool(&mut s, "cut"));
}

#[test]
fn track_forward_selects_from_boundary_with_linked() {
    let mut s = seeded();
    s.dispatch(link_clips(vec!["a".to_string(), "b".to_string()]));
    // Anchor a (from 0), same track: a + b (linked companion rides along).
    let mut ids = track_forward_selection(&s, Some("a"), 0.0, false);
    ids.sort();
    assert_eq!(ids, vec!["a".to_string(), "b".to_string()]);
    // Anchor b (from 2000): only b + linked a (link pulls a back in).
    let mut ids = track_forward_selection(&s, Some("b"), 0.0, false);
    ids.sort();
    assert_eq!(ids, vec!["a".to_string(), "b".to_string()]);
    // Empty-area origin 1500 all tracks: b qualifies; a rides via link.
    let ids = track_forward_selection(&s, None, 1500.0, true);
    assert!(ids.contains(&"b".to_string()));
    // Origin past everything: empty (never the playhead).
    assert!(track_forward_selection(&s, None, 99999.0, true).is_empty());
    assert!(select_track_forward(&mut s, "a", false));
    assert!(!select_track_forward(&mut s, "missing", false));
}

#[test]
fn add_video_track_numbers_like_header_quick_add() {
    let mut s = Store::new_without_default_lanes("t");
    let v1 = add_video_track(&mut s);
    assert_eq!(s.project.tracks[&v1].name, "V1");
    assert_eq!(s.project.tracks[&v1].order, 0);
    let v2 = add_video_track(&mut s);
    assert_eq!(s.project.tracks[&v2].name, "V2");
    assert_eq!(s.project.tracks[&v2].order, 1);
    let (name, order) = new_video_track_identity(&s);
    assert_eq!((name.as_str(), order), ("V3", 2));
}

#[test]
fn delete_tracks_renumbers_survivors_and_drops_clips() {
    let mut s = Store::new_without_default_lanes("t");
    for (id, order, name) in [("v1", 0, "V1"), ("v2", 1, "V2"), ("v3", 2, "V3")] {
        let mut t = mk_track(id, order);
        t.name = name.to_string();
        s.dispatch(add_track(t));
    }
    s.dispatch(add_clip(
        mk_clip("doomed", "v1", 0.0, 500.0),
        Some("v1".to_string()),
    ));
    assert!(delete_tracks(&mut s, &["v1".to_string()]));
    assert!(!s.project.tracks.contains_key("v1"));
    assert!(!s.project.clips.contains_key("doomed"));
    assert_eq!(s.project.tracks["v2"].name, "V1");
    assert_eq!(s.project.tracks["v2"].order, 0);
    assert_eq!(s.project.tracks["v3"].name, "V2");
    assert_eq!(s.project.tracks["v3"].order, 1);
    assert!(s.undo());
    assert!(s.project.tracks.contains_key("v1"));
    assert!(!delete_tracks(&mut s, &["missing".to_string()]));
}

#[test]
fn track_toggles_flip_single_bits() {
    let mut s = Store::new("t");
    s.dispatch(add_track(mk_track("v1", 0)));
    assert!(toggle_track_lock(&mut s, "v1"));
    assert!(s.project.tracks["v1"].locked);
    assert!(toggle_track_mute(&mut s, "v1"));
    assert!(s.project.tracks["v1"].muted);
    assert!(toggle_track_hide(&mut s, "v1"));
    assert!(s.project.tracks["v1"].hidden);
    assert!(!toggle_track_lock(&mut s, "missing"));
}

#[test]
fn batched_gesture_undoes_in_one_step() {
    let mut s = seeded();
    s.begin_batch();
    let mut no_snap: Option<&mut SnapEngine> = None;
    // Origin-based: two steps from origin 0 land exactly, idempotently.
    assert!(commit_move(
        &mut s,
        "a",
        0.0,
        100.0,
        None,
        no_snap.as_deref_mut()
    ));
    assert_eq!(s.project.clips["a"].display.from, 100.0);
    assert!(commit_move(&mut s, "a", 0.0, 200.0, None, None));
    assert_eq!(s.project.clips["a"].display.from, 200.0);
    // Repeating the same absolute step is a stable no-op positionally.
    assert!(commit_move(&mut s, "a", 0.0, 200.0, None, None));
    assert_eq!(s.project.clips["a"].display.from, 200.0);
    s.end_batch();
    assert_eq!(s.history.depth(), 1);
    assert!(s.undo());
    assert_eq!(s.project.clips["a"].display.from, 0.0);
}

#[test]
fn clear_selection_is_noop_when_empty() {
    let mut s = seeded();
    assert!(!clear_selection(&mut s));
    select_clip(&mut s, "a", false);
    assert!(clear_selection(&mut s));
    assert!(s.project.ui.selection.is_empty());
}

#[test]
fn mark_toggles_set_and_clear_within_1ms() {
    let mut s = seeded();
    s.dispatch(set_playhead(2000.0));
    assert!(toggle_mark_in(&mut s));
    assert_eq!(s.project.ui.mark_in, Some(2000.0));
    // Toggling again at the same playhead clears.
    assert!(toggle_mark_in(&mut s));
    assert_eq!(s.project.ui.mark_in, None);
    s.dispatch(set_playhead(2500.0));
    assert!(toggle_mark_out(&mut s));
    assert_eq!(s.project.ui.mark_out, Some(2500.0));
}

#[test]
fn step_frames_moves_one_frame_and_respects_marks() {
    let mut s = seeded();
    // 30fps: frame 0 → +1 frame = 33.33ms.
    assert!(step_frames(&mut s, 1));
    assert!((s.project.ui.playhead_time - 33.3333).abs() < 0.01);
    assert!(step_frames(&mut s, -1));
    assert!(s.project.ui.playhead_time.abs() < 1e-9);
    // Mark-out clamps the step.
    s.dispatch(set_playhead(0.0));
    s.project.ui.mark_out = Some(10.0);
    assert!(step_frames(&mut s, 5));
    assert_eq!(s.project.ui.playhead_time, 10.0);
}

#[test]
fn select_all_skips_transitions() {
    use octavius_core::model::ClipType;
    let mut s = seeded();
    let mut t = mk_clip("t", "v1", 0.0, 100.0);
    t.clip_type = ClipType::Transition;
    s.dispatch(add_clip(t, Some("v1".to_string())));
    assert!(select_all_clips(&mut s));
    assert!(!s.project.ui.selection.contains(&"t".to_string()));
    assert!(s.project.ui.selection.contains(&"a".to_string()));
}

#[test]
fn marker_pin_hit_test_and_move() {
    let mut s = seeded();
    // Pin zoom to 1 so the geometry math is asserted at a known scale
    // (the product default is TS's 0.1 = 0.01 px/ms; see model::default_zoom).
    s.project.ui.zoom = 1.0;
    s.dispatch(set_playhead(1000.0));
    let id = add_marker_at_playhead(&mut s);
    // Pin at 1000ms → x 100 (zoom 1); 5px window.
    assert_eq!(marker_pin_at(&s.project, 102.0), Some(id.clone()));
    assert_eq!(marker_pin_at(&s.project, 200.0), None);
    assert!(move_marker_to(&mut s, &id, 1500.0));
    assert_eq!(s.project.timeline_markers[0].time_ms, 1500.0);
    assert!(!move_marker_to(&mut s, "missing", 0.0));
}

#[test]
fn preview_zone_rule_matches_ts_precedence() {
    use crate::timeline_view::{GROUP_SEP_H, LANE_H};
    let mut s = seeded();
    let _lanes = ordered_lanes(&s.project);
    // Real lane hit → no preview, even above nothing.
    assert!(preview_zone(&s, "a", Some("v1"), -10.0, LANE_H, GROUP_SEP_H).is_none());
    // No hit + above top video lane (y < 0) → preview with V-label.
    let (top, label) = preview_zone(&s, "a", None, -10.0, LANE_H, GROUP_SEP_H).expect("preview");
    assert_eq!(top, 0.0);
    assert!(label.starts_with('V'));
    // Below the top → fallback, no preview.
    assert!(preview_zone(&s, "a", None, 10.0, LANE_H, GROUP_SEP_H).is_none());
    // Non-video clip → never.
    s.project.clips.get_mut("a").unwrap().clip_type = octavius_core::model::ClipType::Audio;
    assert!(preview_zone(&s, "a", None, -10.0, LANE_H, GROUP_SEP_H).is_none());
}

#[test]
fn preview_commit_creates_lane_and_moves_clip() {
    let mut s = seeded();
    assert!(commit_preview_lane(&mut s, "a"));
    assert_eq!(s.project.tracks.len(), 2);
    let track_id = s.project.clips["a"].track_id.clone();
    assert_ne!(track_id, "v1");
    // New lane carries the V-identity naming.
    assert!(s.project.tracks[&track_id].name.starts_with('V'));
    assert!(!commit_preview_lane(&mut s, "missing"));
}

// -- shape tool (§2 rectangle → real ClipType::Shape) --
#[test]
fn add_shape_at_emits_real_shape_with_render_fields() {
    let mut s = seeded();
    let id = add_shape_at(
        &mut s,
        "v1",
        1000.0,
        DEFAULT_SHAPE_DURATION_MS,
        40.0,
        60.0,
        320.0,
        180.0,
        "#ff0000",
        12.0,
    )
    .expect("shape created");
    let clip = &s.project.clips[&id];
    assert_eq!(clip.clip_type, ClipType::Shape);
    assert_eq!(clip.display.from, 1000.0);
    assert_eq!(clip.display.to, 6000.0);
    assert_eq!(clip.details["backgroundColor"], "#ff0000");
    assert_eq!(clip.details["borderRadius"].as_f64().unwrap(), 12.0);
    assert_eq!(clip.transform.x, 40.0);
    assert_eq!(clip.transform.y, 60.0);
    assert!(s.project.tracks["v1"].clip_ids.contains(&id));
    // Creating a shape is one undoable gesture.
    assert!(s.undo());
    assert!(!s.project.clips.contains_key(&id));
}

#[test]
fn add_shape_at_guards_missing_track() {
    let mut s = seeded();
    assert!(add_shape_at(
        &mut s,
        "nope",
        0.0,
        5000.0,
        0.0,
        0.0,
        100.0,
        100.0,
        DEFAULT_SHAPE_COLOR,
        0.0
    )
    .is_none());
}

/// Drag-to-size normalizes a negative drag into a positive box.
#[test]
fn add_shape_drag_normalizes_negative_drag() {
    let mut s = seeded();
    let id =
        add_shape_drag(&mut s, "v1", 0.0, (400.0, 300.0), (100.0, 50.0)).expect("shape created");
    let clip = &s.project.clips[&id];
    assert_eq!(clip.transform.x, 100.0);
    assert_eq!(clip.transform.y, 50.0);
    assert_eq!(clip.details["width"].as_f64().unwrap(), 300.0);
    assert_eq!(clip.details["height"].as_f64().unwrap(), 250.0);
}

/// Track-select forward: boundary is the clicked clip's `display.from`,
/// never the playhead; linked companions travel with the selection.
#[test]
fn track_forward_selection_uses_clip_start_as_boundary() {
    let mut s = seeded();
    s.dispatch(set_playhead(9000.0)); // must NOT influence the boundary
    let ids = track_forward_selection(&s, Some("b"), 0.0, false);
    assert_eq!(ids, vec!["b".to_string()]);
    // Empty-area click uses the click time across every track.
    let ids = track_forward_selection(&s, None, 1500.0, true);
    assert_eq!(ids, vec!["b".to_string()]);
}

#[test]
fn track_forward_selection_includes_linked_companions() {
    let mut s = seeded();
    s.dispatch(link_clips(vec!["a".to_string(), "b".to_string()]));
    let ids = track_forward_selection(&s, Some("a"), 0.0, false);
    assert_eq!(ids, vec!["a".to_string(), "b".to_string()]);
}

// -----------------------------------------------------------------------
// Fix 1 — external media drop (`commit_external_drop`)
//
// Authority: `store/upload-store.ts` `addFileToTimeline` (211-525). Each
// test names the TS line range it pins so the port stays checkable.
// -----------------------------------------------------------------------

fn drop_intent(file_type: &str, duration_ms: f64) -> DropIntent {
    DropIntent {
        asset_id: "asset-1".to_string(),
        name: "clip.mp4".to_string(),
        file_type: file_type.to_string(),
        src: "asset://clip.mp4".to_string(),
        duration_ms,
        source_in_ms: None,
        source_out_ms: None,
        width: 1920.0,
        height: 1080.0,
        fps: 30.0,
        drop_time_ms: None,
        target_track_id: None,
        color: None,
    }
}

/// `seeded()` lanes hold a[0,1000] and b[2000,3000]; a 1000 ms drop at the
/// default position appends to the lane end because `dropTimeMs` is unset.
#[test]
fn drop_without_target_appends_to_the_lowest_end_lane() {
    let mut s = seeded();
    let before = s.history.depth();
    let out = commit_external_drop(&mut s, &drop_intent("video", 1000.0));
    assert!(out.success, "{:?}", out.error);
    assert!(!out.created_track);
    assert_eq!(out.track_id.as_deref(), Some("v1"));
    let clip = &s.project.clips[out.clip_id.as_deref().unwrap()];
    // Lane end = b.display.to = 3000.
    assert_eq!(clip.display.from, 3000.0);
    assert_eq!(clip.display.to, 4000.0);
    assert_eq!(clip.trim.to, 1000.0);
    assert_eq!(clip.track_id, "v1");
    assert_eq!(clip.asset_id.as_deref(), Some("asset-1"));
    // TS `selectClip(clipId)` at the end of the pipeline.
    assert_eq!(s.project.ui.selection, vec![out.clip_id.clone().unwrap()]);
    // The reveal: TS seeks to `finalFrom`.
    assert_eq!(s.project.ui.playhead_time, 3000.0);
    // ONE undo entry for the whole gesture.
    assert_eq!(s.history.depth(), before + 1);
}

#[test]
fn drop_uses_source_in_out_for_trim_and_duration() {
    let mut s = seeded();
    let mut intent = drop_intent("video", 5000.0);
    intent.source_in_ms = Some(500.0);
    intent.source_out_ms = Some(1500.0);
    intent.drop_time_ms = Some(1000.0);
    let out = commit_external_drop(&mut s, &intent);
    assert!(out.success, "{:?}", out.error);
    let clip = &s.project.clips[out.clip_id.as_deref().unwrap()];
    assert_eq!(
        clip.display,
        TimeRange {
            from: 1000.0,
            to: 2000.0
        }
    );
    assert_eq!(
        clip.trim,
        TimeRange {
            from: 500.0,
            to: 1500.0
        }
    );
    assert_eq!(clip.source_duration, Some(5.0));
    assert_eq!(clip.insertion_in, Some(500.0));
    assert_eq!(clip.insertion_out, Some(1500.0));
}

#[test]
fn zero_source_range_uses_full_source() {
    let mut s = seeded();
    let mut intent = drop_intent("video", 5000.0);
    intent.source_in_ms = Some(0.0);
    intent.source_out_ms = Some(0.0);
    intent.drop_time_ms = Some(1000.0);

    let out = commit_external_drop(&mut s, &intent);

    assert!(out.success, "{:?}", out.error);
    let clip = &s.project.clips[out.clip_id.as_deref().unwrap()];
    assert_eq!(
        clip.trim,
        TimeRange {
            from: 0.0,
            to: 5000.0
        }
    );
    assert_eq!(
        clip.display,
        TimeRange {
            from: 3000.0,
            to: 8000.0
        }
    );
}

/// Native-preview fixation: the drop intent's `src` is the boundary where
/// a Rust-resolvable reference is lost or kept. `commit_external_drop`
/// must preserve it verbatim into `details.src` (and video `previewUrl`)
/// — never rewrite, guess, or drop it — so the renderer can either
/// resolve it (`octavius_media::resolve_media_source`) or report it in
/// `skipped_sources` honestly. A fabricated src here is how a black
/// frame becomes indistinguishable from a real one.
#[test]
fn drop_preserves_src_verbatim_for_renderer_attribution() {
    for src in [
        "http://asset.localhost/D%3A%5Cmedia%5Cclip.mp4",
        "asset://localhost/home/user/clip.mp4",
        "blob:http://localhost/abc-def",
    ] {
        let mut s = seeded();
        let mut intent = drop_intent("video", 1000.0);
        intent.src = src.to_string();
        let out = commit_external_drop(&mut s, &intent);
        assert!(out.success, "{src}: {:?}", out.error);
        let clip = &s.project.clips[out.clip_id.as_deref().unwrap()];
        assert_eq!(
            clip.details.get("src").and_then(|v| v.as_str()),
            Some(src),
            "details.src must carry the intent src verbatim"
        );
        assert_eq!(
            clip.metadata
                .as_ref()
                .and_then(|m| m.get("previewUrl"))
                .and_then(|v| v.as_str()),
            Some(src),
            "video previewUrl must carry the intent src verbatim"
        );
    }
}

/// TS `upload-store.ts:325` — a drop inside a gap that can host the clip
/// lands exactly at the drop position. The 1000 ms gap before `b` is
/// [1000, 2000), so a 500 ms clip at 1200 fits.
#[test]
fn drop_into_a_gap_lands_at_the_drop_position() {
    let mut s = seeded();
    let mut intent = drop_intent("video", 500.0);
    intent.drop_time_ms = Some(1200.0);
    intent.target_track_id = Some("v1".to_string());
    let out = commit_external_drop(&mut s, &intent);
    assert!(out.success, "{:?}", out.error);
    let clip = &s.project.clips[out.clip_id.as_deref().unwrap()];
    assert_eq!(clip.display.from, 1200.0);
    assert_eq!(clip.display.to, 1700.0);
}

/// The gap-fit scan is start-sorted and walks the list first: a clip too
/// long for the first gap must NOT be pushed into it. At 1200 the 1000 ms
/// clip would end at 2200 and overlap `b`, so the before-all-clips branch
/// wins because 1200 < a.display.from is false… it is, so the fallback is
/// "after last clip".
#[test]
fn drop_too_long_for_the_gap_falls_back_after_the_last_clip() {
    let mut s = seeded();
    let mut intent = drop_intent("video", 1000.0);
    intent.drop_time_ms = Some(1200.0);
    intent.target_track_id = Some("v1".to_string());
    let out = commit_external_drop(&mut s, &intent);
    assert!(out.success, "{:?}", out.error);
    let clip = &s.project.clips[out.clip_id.as_deref().unwrap()];
    // 1200 >= last.to (3000)? No. 1200 < first.from (0)? No. → after last.
    assert_eq!(clip.display.from, 3000.0);
}

/// The before-all-clips branch requires the drop to land strictly BEFORE
/// the first clip's start (`upload-store.ts:346`). With `a` starting at 0
/// no drop time can satisfy that, so a short drop on this fixture appends
/// after the last clip instead — the TS `else` arm is what actually runs.
#[test]
fn drop_before_the_first_clip_needs_a_nonzero_lane_start() {
    let mut s = seeded();
    // A lane that starts at 1000 makes the before-all branch reachable.
    s.dispatch(move_clip("a", 1000.0, None));
    let mut intent = drop_intent("video", 400.0);
    intent.drop_time_ms = Some(50.0);
    intent.target_track_id = Some("v1".to_string());
    let out = commit_external_drop(&mut s, &intent);
    assert!(out.success, "{:?}", out.error);
    let clip = &s.project.clips[out.clip_id.as_deref().unwrap()];
    // 50 < first.from (1000) → keep the drop position.
    assert_eq!(clip.display.from, 50.0);
}

/// Negative control for the branch above: with the lane starting at 0 the
/// same drop can never take the before-all branch, so it appends.
#[test]
fn drop_before_a_zero_started_lane_appends_instead() {
    let mut s = seeded();
    let mut intent = drop_intent("video", 400.0);
    intent.drop_time_ms = Some(50.0);
    intent.target_track_id = Some("v1".to_string());
    let out = commit_external_drop(&mut s, &intent);
    assert!(out.success, "{:?}", out.error);
    let clip = &s.project.clips[out.clip_id.as_deref().unwrap()];
    assert_eq!(clip.display.from, 3000.0);
}

/// A drop past the lane end appends there.
#[test]
fn drop_past_the_lane_end_stays_at_the_drop_position() {
    let mut s = seeded();
    let mut intent = drop_intent("video", 1000.0);
    intent.drop_time_ms = Some(9000.0);
    intent.target_track_id = Some("v1".to_string());
    let out = commit_external_drop(&mut s, &intent);
    assert!(out.success, "{:?}", out.error);
    assert_eq!(
        s.project.clips[out.clip_id.as_deref().unwrap()]
            .display
            .from,
        9000.0
    );
}

/// A drop with a target but no drop time appends after the lane end.
#[test]
fn drop_with_target_but_no_time_appends_to_that_lane() {
    let mut s = seeded();
    let mut intent = drop_intent("video", 1000.0);
    intent.target_track_id = Some("v1".to_string());
    let out = commit_external_drop(&mut s, &intent);
    assert!(out.success, "{:?}", out.error);
    assert_eq!(
        s.project.clips[out.clip_id.as_deref().unwrap()]
            .display
            .from,
        3000.0
    );
}

/// No lane in the group → one is created as `V{n}` with `order = count`,
/// mirroring `upload-store.ts:414`.
#[test]
fn drop_without_any_lane_creates_a_named_lane() {
    let mut s = Store::new_without_default_lanes("t");
    let out = commit_external_drop(&mut s, &drop_intent("video", 2000.0));
    assert!(out.success, "{:?}", out.error);
    assert!(out.created_track);
    let track = &s.project.tracks[out.track_id.as_deref().unwrap()];
    assert_eq!(track.name, "V1");
    assert_eq!(track.order, 0);
    assert_eq!(track.track_type, TrackType::Video);
    assert_eq!(track.group, TrackGroup::Video);
    assert!(
        s.project.clips[out.clip_id.as_deref().unwrap()]
            .display
            .from
            == 0.0
    );
}

/// An audio drop into an empty timeline creates `A1`, not `V1` — the
/// prefix follows the group (`upload-store.ts:391`).
#[test]
fn audio_drop_creates_a_prefixed_audio_lane() {
    let mut s = Store::new_without_default_lanes("t");
    let out = commit_external_drop(&mut s, &drop_intent("audio", 2000.0));
    assert!(out.success, "{:?}", out.error);
    let track = &s.project.tracks[out.track_id.as_deref().unwrap()];
    assert_eq!(track.name, "A1");
    assert_eq!(track.track_type, TrackType::Audio);
    assert_eq!(track.group, TrackGroup::Audio);
    let clip = &s.project.clips[out.clip_id.as_deref().unwrap()];
    assert_eq!(clip.clip_type, ClipType::Audio);
    assert_eq!(clip.details["audioSourceType"], "standalone");
}

/// Type/lane mismatch is refused with the TS message and changes nothing
/// (`validateFileTypeForTrack`, `upload-store.ts:134`).
#[test]
fn audio_drop_on_a_video_lane_is_refused_and_touches_nothing() {
    let mut s = seeded();
    let before = s.project.clone();
    let before_history = s.history.depth();
    let mut intent = drop_intent("audio", 1000.0);
    intent.target_track_id = Some("v1".to_string());
    let out = commit_external_drop(&mut s, &intent);
    assert!(!out.success);
    assert_eq!(
        out.error.as_deref(),
        Some("Audio clips cannot be moved to Video tracks")
    );
    assert_eq!(s.project, before, "a refused drop must not mutate state");
    assert_eq!(
        s.history.depth(),
        before_history,
        "and must not add history"
    );
}

/// An unknown target lane fails with the TS message rather than creating
/// a lane (`upload-store.ts:318`).
#[test]
fn drop_on_a_missing_lane_is_refused() {
    let mut s = seeded();
    let mut intent = drop_intent("video", 1000.0);
    intent.target_track_id = Some("nope".to_string());
    let out = commit_external_drop(&mut s, &intent);
    assert!(!out.success);
    assert_eq!(out.error.as_deref(), Some("Target track not found"));
}

/// A non-finite duration is sanitized to the TS 5 s default
/// (`sanitizePositiveFiniteDuration`).
#[test]
fn non_finite_duration_falls_back_to_the_ts_default() {
    let mut s = seeded();
    let out = commit_external_drop(&mut s, &drop_intent("video", f64::NAN));
    assert!(out.success, "{:?}", out.error);
    let clip = &s.project.clips[out.clip_id.as_deref().unwrap()];
    assert_eq!(clip.display.to - clip.display.from, 5000.0);
}

/// First video on an empty timeline adopts the project canvas + fps
/// (`upload-store.ts:258`).
#[test]
fn first_video_adopts_project_canvas_and_fps() {
    let mut s = Store::new_without_default_lanes("t");
    let mut intent = drop_intent("video", 1000.0);
    intent.width = 1280.0;
    intent.height = 720.0;
    intent.fps = 24.0;
    let out = commit_external_drop(&mut s, &intent);
    assert!(out.success, "{:?}", out.error);
    let seq = &s.project.sequences[&s.project.root_sequence_id];
    assert_eq!(seq.canvas.width, 1280);
    assert_eq!(seq.canvas.height, 720);
    assert_eq!(seq.fps, 24.0);
}

/// A later video must NOT re-adopt settings — only the first one does.
#[test]
fn second_video_does_not_change_project_settings() {
    let mut s = seeded();
    let mut intent = drop_intent("video", 1000.0);
    intent.width = 640.0;
    intent.height = 480.0;
    intent.fps = 12.0;
    let out = commit_external_drop(&mut s, &intent);
    assert!(out.success, "{:?}", out.error);
    let seq = &s.project.sequences[&s.project.root_sequence_id];
    assert_ne!(seq.canvas.width, 640);
    assert_ne!(seq.fps, 12.0);
}

/// The root sequence extends to cover the new clip
/// (`upload-store.ts:495`). The cold-open sequence is 10 s, so this drop
/// must land past that to move the bound at all — a 20 s clip appended at
/// 3000 ends at 23 000.
#[test]
fn drop_extends_the_root_sequence_duration() {
    let mut s = seeded();
    let original = s.project.sequences[&s.project.root_sequence_id].duration;
    assert_eq!(original, 10_000.0, "cold-open bound this test relies on");
    let out = commit_external_drop(&mut s, &drop_intent("video", 20_000.0));
    assert!(out.success, "{:?}", out.error);
    assert_eq!(
        s.project.sequences[&s.project.root_sequence_id].duration,
        23_000.0
    );
}

/// A drop that ends inside the existing bounds must not touch the
/// sequence duration — the TS `newEndMs > currentSeq.duration` guard.
#[test]
fn drop_inside_existing_bounds_leaves_the_sequence_duration_alone() {
    let mut s = seeded();
    let before = s.project.sequences[&s.project.root_sequence_id].duration;
    assert_eq!(before, 10_000.0);
    // Appended at 3000 and ending at 4000 — well inside the 10 s bound.
    let out = commit_external_drop(&mut s, &drop_intent("video", 1000.0));
    assert!(out.success, "{:?}", out.error);
    assert_eq!(
        s.project.sequences[&s.project.root_sequence_id].duration,
        before
    );
}

/// The whole gesture is ONE undo entry: undo removes the new lane AND the
/// clip it was created for.
#[test]
fn drop_that_creates_a_lane_undoes_as_one_entry() {
    let mut s = Store::new_without_default_lanes("t");
    let out = commit_external_drop(&mut s, &drop_intent("video", 1000.0));
    assert!(out.success, "{:?}", out.error);
    let track_id = out.track_id.clone().unwrap();
    let clip_id = out.clip_id.clone().unwrap();
    assert!(s.project.tracks.contains_key(&track_id));
    assert!(s.project.clips.contains_key(&clip_id));
    assert_eq!(s.history.depth(), 1);
    assert!(s.undo());
    assert!(
        !s.project.tracks.contains_key(&track_id),
        "lane restored away"
    );
    assert!(
        !s.project.clips.contains_key(&clip_id),
        "clip restored away"
    );
}

/// Deriving the clip's type from the file type matches TS
/// (`upload-store.ts:271`).
#[test]
fn clip_type_follows_the_file_type() {
    for (file_type, expected) in [
        ("video", ClipType::Video),
        ("image", ClipType::Image),
        ("audio", ClipType::Audio),
        ("adjustment", ClipType::Adjustment),
        ("colormatte", ClipType::ColorMatte),
    ] {
        let mut s = Store::new_without_default_lanes("t");
        let out = commit_external_drop(&mut s, &drop_intent(file_type, 1000.0));
        assert!(out.success, "{file_type}: {:?}", out.error);
        assert_eq!(
            s.project.clips[out.clip_id.as_deref().unwrap()].clip_type,
            expected,
            "file type {file_type}"
        );
    }
}

/// A `colormatte` drop carries its colour; other types must not get one.
#[test]
fn colormatte_drop_carries_its_colour_only() {
    let mut s = Store::new_without_default_lanes("t");
    let mut intent = drop_intent("colormatte", 1000.0);
    intent.color = Some("#ff00ff".to_string());
    let out = commit_external_drop(&mut s, &intent);
    assert!(out.success, "{:?}", out.error);
    let clip = &s.project.clips[out.clip_id.as_deref().unwrap()];
    assert_eq!(clip.details["color"], "#ff00ff");

    let mut s2 = Store::new_without_default_lanes("t");
    let out2 = commit_external_drop(&mut s2, &drop_intent("video", 1000.0));
    assert!(out2.success, "{:?}", out2.error);
    let clip2 = &s2.project.clips[out2.clip_id.as_deref().unwrap()];
    assert!(
        clip2.details.get("color").is_none(),
        "video carries no colour"
    );
    assert!(
        clip2.details.get("audioSourceType").is_none(),
        "video carries no audio source type"
    );
    assert!(clip2.details.get("previewUrl").is_none());
    // `metadata.previewUrl` IS present for video (TS `previewUrl: …`).
    assert_eq!(
        clip2.metadata.as_ref().unwrap()["previewUrl"],
        "asset://clip.mp4"
    );
}

/// Negative control: the drop must be the ONLY writer. Re-running the same
/// intent on a fresh store must produce the same layout, proving the
/// placement math is not reading incidental state.
#[test]
fn placement_is_deterministic_across_runs() {
    let mut layouts = Vec::new();
    for _ in 0..2 {
        let mut s = seeded();
        let mut intent = drop_intent("video", 700.0);
        intent.drop_time_ms = Some(1100.0);
        intent.target_track_id = Some("v1".to_string());
        let out = commit_external_drop(&mut s, &intent);
        assert!(out.success, "{:?}", out.error);
        let clip = &s.project.clips[out.clip_id.as_deref().unwrap()];
        layouts.push((clip.display.from, clip.display.to));
    }
    assert_eq!(layouts[0], layouts[1]);
    assert_eq!(layouts[0], (1100.0, 1800.0));
}
