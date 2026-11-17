//! Selectors — TS-EXACT port of `engine/selectors.ts` (656 lines).
//!
//! TS source: `video-editor/src/features/editor/engine/selectors.ts`.
//! Same inputs/outputs (plan §5). Notable TS contracts:
//! - `selectOrderedTracks` sorts by `order`; `selectAllClips` reads
//!   `display.to` for duration; `selectClipAtPlayhead` hit-tests the playhead.
//! - `selectAudibleVolumeTargets`: extraction-muted videos (volume 0 + linked
//!   extracted-audio companion) redirect to the companion (media-toolbar).

use crate::model::{Clip, ClipType, Project, Track, TrackGroup};

/// TS `selectAllClips`.
pub fn select_all_clips(project: &Project) -> Vec<&Clip> {
    project.clips.values().collect()
}

/// TS `GROUP_ORDER` (selectors.ts): video 0 < audio 1 < text 2 < subtitle 3,
/// anything else 4. Ranked from `group`, which both reducers always write, so
/// the TS `a.group || <type fallback>` branch is dead on real data and is
/// deliberately not reproduced — one rank rule, no ghost semantics.
fn track_group_rank(group: &TrackGroup) -> u8 {
    match group {
        TrackGroup::Video => 0,
        TrackGroup::Audio => 1,
        TrackGroup::Text => 2,
        TrackGroup::Subtitle => 3,
    }
}

/// TS `selectOrderedTracks` — root-sequence `track_ids`, then group rank,
/// then `order`. Unknown tracks/sequences yield empty, never a panic.
pub fn select_ordered_tracks(project: &Project) -> Vec<&Track> {
    let mut v: Vec<&Track> = project
        .sequences
        .get(&project.root_sequence_id)
        .map(|s| {
            s.track_ids
                .iter()
                .filter_map(|id| project.tracks.get(id))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| {
        track_group_rank(&a.group)
            .cmp(&track_group_rank(&b.group))
            .then_with(|| a.order.cmp(&b.order))
    });
    v
}

/// TS `selectSelection` — selected clip ids (`ui.selection`).
pub fn select_selection(project: &Project) -> &[String] {
    &project.ui.selection
}

/// TS `selectPlayheadTime` (`ui.playheadTime`).
pub fn select_playhead_time(project: &Project) -> f64 {
    project.ui.playhead_time
}

/// TS `selectDuration` — max `display.to` (= sequence duration).
pub fn select_duration(project: &Project) -> f64 {
    project
        .clips
        .values()
        .map(|c| c.display.to)
        .fold(0.0, f64::max)
}

/// TS `selectSelectedClips`.
pub fn select_selected_clips(project: &Project) -> Vec<&Clip> {
    project
        .ui
        .selection
        .iter()
        .filter_map(|id| project.clips.get(id))
        .collect()
}

/// TS `selectActiveClip` — first selected clip, if any.
pub fn select_active_clip(project: &Project) -> Option<&Clip> {
    project
        .ui
        .selection
        .first()
        .and_then(|id| project.clips.get(id))
}

/// TS `selectTrackClips` — `track.clip_ids` is the authoritative membership
/// (model.rs: `clipIds` is authoritative); hits ordered by `display.from`
/// with an id tie-break so overlapping starts are deterministic. Unknown
/// tracks yield empty, missing clip ids are skipped, never a panic.
pub fn select_track_clips<'a>(project: &'a Project, track_id: &str) -> Vec<&'a Clip> {
    let mut v: Vec<&Clip> = project
        .tracks
        .get(track_id)
        .map(|t| {
            t.clip_ids
                .iter()
                .filter_map(|id| project.clips.get(id))
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| {
        a.display
            .from
            .total_cmp(&b.display.from)
            .then_with(|| a.id.cmp(&b.id))
    });
    v
}

/// TS `selectClipAtPlayhead` — latest start wins on overlap (deterministic,
/// insertion-order independent), `Transition` clips never returned, id
/// tie-break. `total_cmp` (not `partial_cmp().unwrap()`) so a NaN start
/// orders instead of panicking.
pub fn select_clip_at_playhead(project: &Project) -> Option<&Clip> {
    let t = project.ui.playhead_time;
    let mut hits: Vec<&Clip> = project
        .clips
        .values()
        .filter(|c| c.clip_type != ClipType::Transition && c.display.from <= t && t < c.display.to)
        .collect();
    hits.sort_by(|a, b| {
        a.display
            .from
            .total_cmp(&b.display.from)
            .then_with(|| a.id.cmp(&b.id))
    });
    hits.into_iter().last()
}

/// TS `selectAudibleVolumeTargets`: ids the volume slider reads/writes.
/// Extraction-muted video (volume 0 + same-group audio companion) redirects
/// to the companion so the slider only touches audible audio.
pub fn select_audible_volume_targets(project: &Project) -> Vec<String> {
    let mut out = Vec::new();
    for id in &project.ui.selection {
        let Some(c) = project.clips.get(id) else {
            continue;
        };
        let is_video_like = matches!(
            c.clip_type,
            crate::model::ClipType::Video | crate::model::ClipType::Audio
        );
        if !is_video_like {
            continue;
        }
        if c.volume_percent() == 0.0 {
            if let Some(g) = c.link_group_id.clone() {
                let companion = project.clips.values().find(|o| {
                    o.id != c.id
                        && o.link_group_id.as_deref() == Some(g.as_str())
                        && matches!(o.clip_type, crate::model::ClipType::Audio)
                });
                if let Some(comp) = companion {
                    out.push(comp.id.clone());
                    continue;
                }
            }
        }
        out.push(c.id.clone());
    }
    out
}

/// TS `selectFps` — root sequence fps.
pub fn select_fps(project: &Project) -> f64 {
    project
        .sequences
        .get(&project.root_sequence_id)
        .map(|s| s.fps)
        .unwrap_or(30.0)
}

/// The root sequence's EXACT rate — the rational timebase is the preview
/// pipeline's authoritative frame clock.
///
/// Derivation order: the sequence's persisted `timebase` (the only exact
/// record), then the preset derivation from the persisted `fps` float, then
/// a normalized rational approximation, and only as a last resort FPS_24
/// (never silently inventing a different rate than 24/1 — the model's own
/// default).
pub fn select_frame_rate(project: &Project) -> crate::time::FrameRate {
    let Some(seq) = project.sequences.get(&project.root_sequence_id) else {
        return crate::time::FrameRate::FPS_24;
    };
    // Persisted timebase (or the preset derivation from the persisted float)
    // wins. Only if that fails — e.g. an exotic rate the presets do not name —
    // approximate rationally from the float itself. Never invent 24.
    seq.timebase()
        .unwrap_or_else(|_| crate::time::FrameRate::from_f64(seq.fps))
}

/// Root sequence canvas size.
///
/// Mirrors [`select_fps`]: the root sequence is the program monitor's frame of
/// reference, so callers that need "the canvas" (preview sizing, fallback
/// element geometry) must not reach into `sequences` directly and pick a
/// different one. `(0, 0)` means "no canvas known" — the same convention
/// `render_monitor` uses to mean "derive from the sequence".
pub fn select_canvas(project: &Project) -> (u32, u32) {
    project
        .sequences
        .get(&project.root_sequence_id)
        .map(|s| (s.canvas.width, s.canvas.height))
        .unwrap_or((0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::EditorCommand;
    use crate::model::{create_empty_project, TimeRange};
    use crate::reducer::reduce;

    #[test]
    fn select_canvas_reads_the_root_sequence() {
        let mut project = create_empty_project("P");
        // The default project's root sequence carries the canvas.
        let (w, h) = select_canvas(&project);
        assert!(
            w > 0 && h > 0,
            "default project must have a canvas, got {w}x{h}"
        );

        // An unknown root id degrades to "no canvas known", not a panic.
        project.root_sequence_id = "missing".into();
        assert_eq!((0, 0), select_canvas(&project));
    }

    fn clip(id: &str, from: f64, to: f64) -> Clip {
        Clip {
            id: id.into(),
            clip_type: crate::model::ClipType::Video,
            track_id: "t".into(),
            asset_id: None,
            name: id.into(),
            display: TimeRange { from, to },
            trim: TimeRange {
                from: 0.0,
                to: to - from,
            },
            transform: Default::default(),
            details: serde_json::json!({"volume": 100}),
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
    fn duration_is_max_display_to() {
        let mut p = create_empty_project("t");
        reduce(
            &mut p,
            EditorCommand::AddTrack {
                track: crate::model::Track {
                    id: "t".into(),
                    track_type: crate::model::TrackType::Video,
                    group: crate::model::TrackGroup::Video,
                    name: "V0".into(),
                    order: 0,
                    locked: false,
                    muted: false,
                    hidden: false,
                    clip_ids: vec![],
                    paired_track_id: None, format: None,
                solo: false,
                applied_effects: vec![],
                },
            },
        );
        reduce(
            &mut p,
            EditorCommand::AddClip {
                clip: clip("a", 100.0, 1000.0),
                trackId: Some("t".into()),
            },
        );
        reduce(
            &mut p,
            EditorCommand::AddClip {
                clip: clip("b", 500.0, 2500.0),
                trackId: Some("t".into()),
            },
        );
        assert_eq!(select_duration(&p), 2500.0);
    }

    /// Parity contract (plan V2 Phase 1, Lock 2) — mirror of
    /// `apps/editor-ui/tests/selector-parity.test.ts`. TDD: written BEFORE the
    /// alignment fix; failures prove the live divergence.
    fn mk_clip(
        id: &str,
        clip_type: crate::model::ClipType,
        track_id: &str,
        from: f64,
        to: f64,
    ) -> Clip {
        let mut c = clip(id, from, to);
        c.clip_type = clip_type;
        c.track_id = track_id.into();
        c
    }

    fn mk_track(id: &str, group: crate::model::TrackGroup, order: i32) -> crate::model::Track {
        crate::model::Track {
            id: id.into(),
            track_type: match group {
                crate::model::TrackGroup::Video => crate::model::TrackType::Video,
                crate::model::TrackGroup::Audio => crate::model::TrackType::Audio,
                crate::model::TrackGroup::Text => crate::model::TrackType::Text,
                crate::model::TrackGroup::Subtitle => crate::model::TrackType::Caption,
            },
            group,
            name: id.into(),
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

    /// Overlapping pair + transition + stray, mirroring the TS fixture:
    /// v1(video,order 1)[c1,c2], a1(audio,order 0)[], t1(text,order 2)[].
    fn parity_project() -> Project {
        use crate::model::{ClipType, TrackGroup};
        let mut p = create_empty_project("parity");
        // Drop the cold-open V1/A1 lanes so the fixture owns every track.
        p.tracks.clear();
        p.clips.clear();
        for (id, group, order) in [
            ("v1", TrackGroup::Video, 1),
            ("a1", TrackGroup::Audio, 0),
            ("t1", TrackGroup::Text, 2),
        ] {
            let t = mk_track(id, group, order);
            p.tracks.insert(id.into(), t);
        }
        for c in [
            mk_clip("c1", ClipType::Video, "v1", 0.0, 2000.0),
            mk_clip("c2", ClipType::Video, "v1", 500.0, 1500.0),
            mk_clip("tr1", ClipType::Transition, "v1", 900.0, 1100.0),
            // Stray: claims v1 but v1.clip_ids will not list it.
            mk_clip("c3", ClipType::Video, "v1", 100.0, 200.0),
            mk_clip("a1", ClipType::Audio, "a1", 0.0, 2000.0),
        ] {
            p.clips.insert(c.id.clone(), c);
        }
        if let Some(t) = p.tracks.get_mut("v1") {
            t.clip_ids = vec!["c1".into(), "c2".into()];
        }
        if let Some(t) = p.tracks.get_mut("a1") {
            t.clip_ids = vec!["a1".into()];
        }
        let seq = p.sequences.get_mut(&p.root_sequence_id).unwrap();
        seq.track_ids = vec!["v1".into(), "a1".into(), "t1".into()];
        p
    }

    #[test]
    fn clip_at_playhead_latest_start_wins_and_skips_transitions() {
        let mut p = parity_project();
        reduce(&mut p, EditorCommand::SetPlayhead { timeMs: 1000.0 });
        assert_eq!(
            select_clip_at_playhead(&p).map(|c| c.id.as_str()),
            Some("c2"),
            "c2 starts later (500 > 0) and must win deterministically"
        );
        // NB: at t=1000 above, tr1 (start 900) is the latest covering start
        // and must be skipped so c2 wins — that first assert fails pre-fix.
        reduce(&mut p, EditorCommand::SetPlayhead { timeMs: 1550.0 });
        assert_eq!(
            select_clip_at_playhead(&p).map(|c| c.id.as_str()),
            Some("c1"),
            "only c1 covers 1550; regression guard for the skip rule"
        );
    }

    #[test]
    fn clip_at_playhead_lone_transition_returns_none() {
        use crate::model::ClipType;
        let mut p = create_empty_project("t");
        let tr = mk_clip("tr", ClipType::Transition, "v1", 900.0, 1100.0);
        p.clips.insert(tr.id.clone(), tr);
        reduce(&mut p, EditorCommand::SetPlayhead { timeMs: 950.0 });
        assert!(
            select_clip_at_playhead(&p).is_none(),
            "a lone transition under the playhead must not be returned"
        );
    }

    #[test]
    fn ordered_tracks_follow_sequence_then_group_rank_then_order() {
        let p = parity_project();
        let ids: Vec<&str> = select_ordered_tracks(&p)
            .iter()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(
            ids,
            vec!["v1", "a1", "t1"],
            "group rank (video<audio<text) beats raw order values (a1.order=0 < v1.order=1)"
        );
    }

    #[test]
    fn track_clips_use_clip_ids_membership_sorted_by_start() {
        let p = parity_project();
        let ids: Vec<&str> = select_track_clips(&p, "v1")
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(
            ids,
            vec!["c1", "c2"],
            "stray c3 (not in clip_ids) must be excluded; rest sorted by display.from"
        );
        assert!(select_track_clips(&p, "missing").is_empty());
    }

    #[test]
    fn clip_at_playhead_hit_tests_display() {
        let mut p = create_empty_project("t");
        reduce(
            &mut p,
            EditorCommand::AddTrack {
                track: crate::model::Track {
                    id: "t".into(),
                    track_type: crate::model::TrackType::Video,
                    group: crate::model::TrackGroup::Video,
                    name: "V0".into(),
                    order: 0,
                    locked: false,
                    muted: false,
                    hidden: false,
                    clip_ids: vec![],
                    paired_track_id: None, format: None,
                solo: false,
                applied_effects: vec![],
                },
            },
        );
        reduce(
            &mut p,
            EditorCommand::AddClip {
                clip: clip("a", 0.0, 1000.0),
                trackId: Some("t".into()),
            },
        );
        reduce(&mut p, EditorCommand::SetPlayhead { timeMs: 500.0 });
        assert_eq!(select_clip_at_playhead(&p).unwrap().id, "a");
        reduce(&mut p, EditorCommand::SetPlayhead { timeMs: 1500.0 });
        assert!(select_clip_at_playhead(&p).is_none());
    }
}
