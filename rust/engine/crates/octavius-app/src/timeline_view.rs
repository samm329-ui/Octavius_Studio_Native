//! N4 lane/clip projection — engine state → Slint timeline geometry.
//!
//! TS authorities: `timeline/timeline.tsx` lane stack (group order, segment
//! heights, `TRACK_LABEL_WIDTH`), `timeline/ruler.tsx` + `playhead.tsx`
//! (`x = timeMs * pxPerMs - scrollLeft`), `timeline/new-track-drop-resolver.ts`
//! group walk. Single metrics authority stays [`TimelineMetrics`]; this module
//! only maps state through it. Coordinates are lanes-local px (0 = lanes left
//! top); the Slint lanes/ruler column shares that frame.

use crate::timeline::TimelineMetrics;
use crate::timeline_ops::ordered_lanes;
use octavius_core::model::{ClipType, Project, TrackGroup};

/// Default lane height (TS `segmentHeights[group] ?? 36`).
pub const LANE_H: f64 = 36.0;
/// Group separator strip (TS `GROUP_SEPARATOR_HEIGHT = 4`).
pub const GROUP_SEP_H: f64 = 4.0;
/// Clip block inset inside its lane.
pub const CLIP_PAD: f64 = 3.0;
/// Track header/label width (TS `TRACK_LABEL_WIDTH = 140`).
pub const LABEL_W: f64 = 140.0;
/// Ruler strip height (TS ruler 28px).
pub const RULER_H: f64 = 28.0;

/// One lane row for separators/labels.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneRow {
    pub id: String,
    pub y: f64,
    pub h: f64,
    pub label: String,
    pub group: String,
}

/// One clip block for the Slint repeater.
#[derive(Debug, Clone, PartialEq)]
pub struct ClipBlock {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub selected: bool,
    pub label: String,
    pub kind: String,
}

pub fn clip_kind(clip_type: &ClipType) -> &'static str {
    match clip_type {
        ClipType::Video => "video",
        ClipType::Audio => "audio",
        ClipType::Image => "image",
        ClipType::Text => "text",
        ClipType::Caption => "caption",
        ClipType::Transition => "transition",
        ClipType::Shape => "shape",
        ClipType::Overlay => "overlay",
        ClipType::ColorMatte => "colormatte",
        ClipType::Adjustment => "adjustment",
        ClipType::MotionGraphic => "motion-graphic",
    }
}

/// One ruler marker pin for the Slint repeater.
#[derive(Debug, Clone, PartialEq)]
pub struct MarkerPin {
    pub id: String,
    pub x: f64,
}

/// Marker pins over the visible lanes window (TS markers layer).
pub fn project_markers(project: &Project) -> Vec<MarkerPin> {
    let metrics = TimelineMetrics::new(project.ui.zoom, project.ui.scroll_x);
    project
        .timeline_markers
        .iter()
        .map(|m| MarkerPin {
            id: m.id.clone(),
            x: metrics.ms_to_screen_x(m.time_ms),
        })
        .collect()
}

/// Engine tool → editing-rail id (inverse of `parse_tool_id`).
pub fn tool_id(tool: &octavius_core::model::ActiveTool) -> &'static str {
    use octavius_core::model::ActiveTool::*;
    match tool {
        Select => "select",
        TrackSelect => "trackSelect",
        RippleEdit => "rippleEdit",
        Razor => "razor",
        Pen => "pen",
        Rectangle => "rectangle",
        Hand => "hand",
        Text => "text",
    }
}

/// Shared lane layout: (track id, lanes-local top y). One math authority
/// for rendering (projection), pointer hit-testing (drag lane detect), and
/// the new-track preview zone. Separators sit between groups.
pub fn lane_layout_ids(lanes: &[(String, TrackGroup)]) -> Vec<(String, f64)> {
    let mut out = Vec::new();
    let mut y = 0.0;
    let mut last_group: Option<TrackGroup> = None;
    for (id, group) in lanes {
        if last_group.as_ref() != Some(group) {
            if last_group.is_some() {
                y += GROUP_SEP_H;
            }
            last_group = Some(match group {
                TrackGroup::Subtitle => TrackGroup::Subtitle,
                TrackGroup::Text => TrackGroup::Text,
                TrackGroup::Video => TrackGroup::Video,
                TrackGroup::Audio => TrackGroup::Audio,
            });
        }
        out.push((id.clone(), y));
        y += LANE_H;
    }
    out
}

/// One transition bridge for the Slint repeater.
///
/// TS authority (`timeline.tsx:2267-2366`): visual width floors at 8px so the
/// bridge stays clickable at low zoom; anchor derives from the *visual*
/// width (center: cut − w/2, start: cut, end: cut − w); the cut is the
/// OUTGOING clip's `display.to` (transitions never modify clip display);
/// vertical band = 20%..80% of the lane height; label = first two
/// kind words + duration seconds; amber border, white when selected.
#[derive(Debug, Clone, PartialEq)]
pub struct TransitionBridge {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub label: String,
    pub sub: String,
    pub selected: bool,
    pub warning: bool,
}

/// Bridges over the visible lane stack (hidden tracks excluded, like the
/// TS trackPositions build).
pub fn project_bridges(project: &Project) -> Vec<TransitionBridge> {
    let metrics = TimelineMetrics::new(project.ui.zoom, project.ui.scroll_x);
    let lanes = ordered_lanes(project);
    let layout = lane_layout_ids(&lanes);
    let mut out = Vec::new();
    for t in project.transitions.values() {
        let Some(outgoing) = project.clips.get(&t.outgoing_clip_id) else {
            continue;
        };
        if project
            .tracks
            .get(&outgoing.track_id)
            .map(|tr| tr.hidden)
            .unwrap_or(true)
        {
            continue;
        }
        let Some((_, top)) = layout.iter().find(|(id, _)| *id == outgoing.track_id) else {
            continue;
        };
        let duration_px = t.duration_ms * metrics.px_per_ms();
        let w = duration_px.max(8.0);
        let cut_px = metrics.ms_to_screen_x(outgoing.display.to);
        let x = match t.alignment {
            octavius_core::model::TransitionAlignment::Center => cut_px - w / 2.0,
            octavius_core::model::TransitionAlignment::Start => cut_px,
            octavius_core::model::TransitionAlignment::End => cut_px - w,
        };
        let kind_words: Vec<&str> = t.kind.split('-').take(2).collect();
        out.push(TransitionBridge {
            id: t.id.clone(),
            x,
            y: top + LANE_H * 0.2,
            w,
            h: LANE_H * 0.6,
            label: kind_words.join(" "),
            sub: format!("{:.1}s", t.duration_ms / 1000.0),
            selected: project.ui.selection.contains(&t.id),
            warning: t.handles.warning,
        });
    }
    out.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// Total lane-stack height (separators included).
pub fn lane_stack_height(lanes: &[(String, TrackGroup)]) -> f64 {
    let layout = lane_layout_ids(lanes);
    layout.last().map(|(_, y)| y + LANE_H).unwrap_or(0.0)
}

/// Pointer lane hit-test (TS `data-track-id` rect walk): topmost lane whose
/// [y, y+h) contains the lanes-local pointer y.
pub fn lane_at_y(project: &Project, y: f64) -> Option<String> {
    let lanes = ordered_lanes(project);
    lane_layout_ids(&lanes)
        .into_iter()
        .find(|(_, top)| y >= *top && y < *top + LANE_H)
        .map(|(id, _)| id)
}

fn lane_group_name(track: &octavius_core::model::Track) -> String {
    match track.track_type {
        octavius_core::model::TrackType::Audio => "audio".to_string(),
        octavius_core::model::TrackType::Caption => "subtitle".to_string(),
        octavius_core::model::TrackType::Text => "text".to_string(),
        _ => "video".to_string(),
    }
}

/// One ruler tick for the Slint repeater.
#[derive(Debug, Clone, PartialEq)]
pub struct RulerTick {
    pub x: f64,
    pub label: String,
}

/// Ruler ticks over the visible lanes window (TS ruler canvas redraw on
/// scrollLeft; legacy grid `frameMs * 5`, widened to keep ~70px spacing).
/// `lanes_w_px` is the Rust-owned lanes width (layout math, not Slint).
pub fn project_ruler(project: &Project, lanes_w_px: f64) -> Vec<RulerTick> {
    use octavius_core::selectors::select_fps;
    let metrics = TimelineMetrics::new(project.ui.zoom, project.ui.scroll_x);
    let fps = select_fps(project).max(1.0);
    let mut step = (1000.0 / fps) * 5.0;
    while step * metrics.px_per_ms() < 70.0 && step < 60_000.0 {
        step *= 2.0;
    }
    let start_ms = (metrics.screen_x_to_ms(0.0) / step).floor().max(0.0) * step;
    let end_ms = metrics.screen_x_to_ms(lanes_w_px.max(0.0)).max(0.0);
    let mut out = Vec::new();
    let mut t = start_ms;
    while t <= end_ms && out.len() < 500 {
        out.push(RulerTick {
            x: metrics.ms_to_screen_x(t),
            label: crate::timeline::format_timecode(t, fps),
        });
        t += step;
    }
    out
}

/// Project the full lane stack: rows, clip blocks, playhead x.
pub fn project_timeline(project: &Project) -> (Vec<LaneRow>, Vec<ClipBlock>, f64) {
    let metrics = TimelineMetrics::new(project.ui.zoom, project.ui.scroll_x);
    let lanes = ordered_lanes(project);
    let layout = lane_layout_ids(&lanes);
    let mut rows = Vec::new();
    let mut lane_y: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
    for (id, y) in &layout {
        let track = project.tracks.get(id);
        rows.push(LaneRow {
            id: id.clone(),
            y: *y,
            h: LANE_H,
            label: track.map(|t| t.name.clone()).unwrap_or_default(),
            group: track
                .map(|t| lane_group_name(t))
                .unwrap_or_else(|| "video".to_string()),
        });
        lane_y.insert(id.clone(), *y);
    }
    let mut blocks = Vec::new();
    let mut clips: Vec<&octavius_core::model::Clip> = project.clips.values().collect();
    clips.sort_by(|a, b| {
        a.track_id
            .cmp(&b.track_id)
            .then_with(|| a.display.from.partial_cmp(&b.display.from).unwrap())
    });
    for clip in clips {
        let Some(top) = lane_y.get(&clip.track_id) else {
            continue;
        };
        let x = metrics.ms_to_screen_x(clip.display.from);
        let w = (clip.display.to - clip.display.from).max(0.0) * metrics.px_per_ms();
        blocks.push(ClipBlock {
            id: clip.id.clone(),
            x,
            y: top + CLIP_PAD,
            w,
            h: LANE_H - CLIP_PAD * 2.0,
            selected: project.ui.selection.contains(&clip.id),
            label: clip.name.clone(),
            kind: clip_kind(&clip.clip_type).to_string(),
        });
    }
    let playhead_x = metrics.ms_to_screen_x(project.ui.playhead_time);
    (rows, blocks, playhead_x)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dispatch::Store;
    use octavius_core::commands::{add_clip, add_track, set_selection};
    use octavius_core::model::{Clip, TimeRange, Track, TrackType};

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
            clip_type: octavius_core::model::ClipType::Video,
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

    #[test]
    fn projection_maps_clips_through_metrics_with_selection() {
        let mut s = Store::new_without_default_lanes("t");
        // Pin zoom to 1 so the geometry math is asserted at a known scale
        // (the product default is TS's 0.1 = 0.01 px/ms; see model::default_zoom).
        s.project.ui.zoom = 1.0;
        s.dispatch(add_track(mk_track("v1", 0)));
        s.dispatch(add_clip(
            mk_clip("a", "v1", 1000.0, 2000.0),
            Some("v1".to_string()),
        ));
        s.dispatch(set_selection(vec!["a".to_string()]));
        // zoom 1 → 0.1px/ms: x = 100, w = 100, lane 0 selected.
        let (rows, blocks, px) = project_timeline(&s.project);
        assert_eq!(rows.len(), 1);
        assert_eq!(blocks.len(), 1);
        assert!((blocks[0].x - 100.0).abs() < 1e-9);
        assert!((blocks[0].w - 100.0).abs() < 1e-9);
        assert!((blocks[0].y - CLIP_PAD).abs() < 1e-9);
        assert!(blocks[0].selected);
        assert_eq!(blocks[0].label, "a");
        assert!((px - 0.0).abs() < 1e-9);
    }

    #[test]
    fn projection_orders_groups_and_offsets_lanes() {
        let mut s = Store::new_without_default_lanes("t");
        let mut audio = mk_track("a1", 0);
        audio.track_type = TrackType::Audio;
        audio.group = TrackGroup::Audio;
        audio.name = "A1".to_string();
        s.dispatch(add_track(mk_track("v1", 0)));
        s.dispatch(add_track(audio));
        let (rows, _, _) = project_timeline(&s.project);
        assert_eq!(rows.len(), 2);
        // Video group first, audio after separator.
        assert_eq!(rows[0].id, "v1");
        assert_eq!(rows[1].id, "a1");
        assert!((rows[1].y - (LANE_H + GROUP_SEP_H)).abs() < 1e-9);
    }

    /// TS `getTrackGroups` (timeline.tsx:150-176) reverses every visual group:
    /// *"Visual tracks (video/text/subtitle) grow upward: reverse so V2 renders
    /// above V1"*. Audio keeps ascending order. Proven here with V1/V2/V3 plus
    /// A1/A2 so an ascending-only implementation fails loudly.
    #[test]
    fn visual_groups_render_highest_order_first_audio_ascending() {
        let mut s = Store::new_without_default_lanes("t");
        for (id, order) in [("v1", 0), ("v2", 1), ("v3", 2)] {
            s.dispatch(add_track(mk_track(id, order)));
        }
        for (id, order) in [("a1", 0), ("a2", 1)] {
            let mut t = mk_track(id, order);
            t.track_type = TrackType::Audio;
            t.group = TrackGroup::Audio;
            t.name = format!("A{id}");
            s.dispatch(add_track(t));
        }
        let (rows, _, _) = project_timeline(&s.project);
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        // Video group descending (V3 topmost), then audio ascending.
        assert_eq!(ids, vec!["v3", "v2", "v1", "a1", "a2"]);
        // Y walk: 3 video lanes, separator, then audio.
        assert!((rows[0].y - 0.0).abs() < 1e-9);
        assert!((rows[2].y - LANE_H * 2.0).abs() < 1e-9);
        assert!((rows[3].y - (LANE_H * 3.0 + GROUP_SEP_H)).abs() < 1e-9);
        assert!((rows[4].y - (LANE_H * 4.0 + GROUP_SEP_H)).abs() < 1e-9);
        // The topmost lane is the highest-order video track, so the new-track
        // preview zone still resolves to the video group origin.
        let lanes = ordered_lanes(&s.project);
        assert_eq!(
            crate::timeline_ops::top_video_lane_top_y(&lanes, LANE_H, GROUP_SEP_H),
            Some(0.0)
        );
    }

    /// TS `selectOrderedTracks` sources from `seq.trackIds`, so a track that is
    /// absent from the root sequence is never rendered — and the order for
    /// `(group, order)` ties follows `trackIds`, not `HashMap` iteration.
    #[test]
    fn lanes_come_from_root_sequence_track_ids_in_stable_order() {
        let mut s = Store::new_without_default_lanes("t");
        s.dispatch(add_track(mk_track("v1", 0)));
        s.dispatch(add_track(mk_track("orphan", 0)));
        // Remove the orphan from the sequence membership only.
        let root = s.project.root_sequence_id.clone();
        s.project
            .sequences
            .get_mut(&root)
            .unwrap()
            .track_ids
            .retain(|id| id != "orphan");
        let (rows, _, _) = project_timeline(&s.project);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, "v1");
        // Membership is the authority even though the track object survives.
        assert!(s.project.tracks.contains_key("orphan"));
    }

    #[test]
    fn tool_ids_roundtrip_with_parse() {
        use crate::timeline_ops::parse_tool_id;
        for id in [
            "select",
            "trackSelect",
            "rippleEdit",
            "razor",
            "pen",
            "rectangle",
            "hand",
            "text",
        ] {
            assert_eq!(tool_id(&parse_tool_id(id).unwrap()), id);
        }
    }

    #[test]
    fn lane_hit_test_matches_projected_rows() {
        let mut s = Store::new_without_default_lanes("t");
        s.dispatch(add_track(mk_track("v1", 0)));
        // y 0..36 → v1; below the lane → none.
        assert_eq!(lane_at_y(&s.project, 10.0), Some("v1".to_string()));
        assert_eq!(lane_at_y(&s.project, 35.9), Some("v1".to_string()));
        assert_eq!(lane_at_y(&s.project, 36.0), None);
        assert_eq!(lane_at_y(&s.project, -1.0), None);
    }

    #[test]
    fn ruler_ticks_cover_visible_window_on_grid() {
        let mut s = Store::new("t");
        s.dispatch(add_track(mk_track("v1", 0)));
        // zoom 1 → 0.1px/ms; 1000px window → 0..10000ms; grid 5 frames
        // (166.7ms) widened to ≥70px → step 1333ms; first tick at 0.
        let ticks = project_ruler(&s.project, 1000.0);
        assert!(!ticks.is_empty());
        assert!((ticks[0].x - 0.0).abs() < 1e-9);
        assert_eq!(ticks[0].label, crate::timeline::format_timecode(0.0, 30.0));
        for w in ticks.windows(2) {
            assert!(w[1].x > w[0].x);
        }
        // Scrolled window starts at the scroll offset.
        s.dispatch(octavius_core::commands::set_scroll(Some(500.0), None));
        let ticks = project_ruler(&s.project, 1000.0);
        assert!(!ticks.is_empty());
        assert!(ticks[0].x <= 1e-9);
    }

    #[test]
    fn bridges_project_with_ts_geometry_and_hidden_gating() {
        use octavius_core::commands::apply_transition;
        use octavius_core::model::{TransitionAlignment, TransitionEasing, TransitionPlacement};
        let mut s = Store::new_without_default_lanes("t");
        // Pin zoom to 1 so the geometry math is asserted at a known scale
        // (the product default is TS's 0.1 = 0.01 px/ms; see model::default_zoom).
        s.project.ui.zoom = 1.0;
        s.dispatch(add_track(mk_track("v1", 0)));
        s.dispatch(add_clip(
            mk_clip("a", "v1", 0.0, 1000.0),
            Some("v1".to_string()),
        ));
        s.dispatch(add_clip(
            mk_clip("b", "v1", 1000.0, 2000.0),
            Some("v1".to_string()),
        ));
        assert!(project_bridges(&s.project).is_empty());
        s.dispatch(apply_transition(
            "a",
            Some("b".to_string()),
            "cross-dissolve",
            500.0,
            Default::default(),
            Some(TransitionAlignment::Center),
            Some(TransitionEasing::Linear),
            Some(false),
            Some(TransitionPlacement::Between),
        ));
        let bridges = project_bridges(&s.project);
        assert_eq!(bridges.len(), 1);
        let br = &bridges[0];
        // zoom 1 → 0.1px/ms: 500ms = 50px centered on cut 1000 → x = 75.
        assert!((br.x - 75.0).abs() < 1e-9);
        assert!((br.w - 50.0).abs() < 1e-9);
        assert!((br.y - LANE_H * 0.2).abs() < 1e-9);
        assert!((br.h - LANE_H * 0.6).abs() < 1e-9);
        assert_eq!(br.sub, "0.5s");
        assert!(!br.selected);
        // Selection by transition id marks the bridge (TS setSelection([id])).
        s.dispatch(octavius_core::commands::set_selection(vec![br.id.clone()]));
        assert!(project_bridges(&s.project)[0].selected);
        // Hidden tracks drop their bridges (TS trackPositions skip).
        let mut hidden = mk_track("v1", 0);
        hidden.hidden = true;
        hidden.clip_ids = s.project.tracks["v1"].clip_ids.clone();
        s.project.tracks.insert("v1".to_string(), hidden);
        assert!(project_bridges(&s.project).is_empty());
    }
}
