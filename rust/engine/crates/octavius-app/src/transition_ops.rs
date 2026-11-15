//! N7 transition apply ops — port of `panels/transition-panel.tsx`
//! `TransitionBrowser.handleApply` (pair resolution + apply defaults).
//!
//! Source rules mirrored exactly:
//! - target = selected clip, else clip at playhead.
//! - same-track neighbors sorted by start; previous = latest with
//!   `to <= target.from + 1` (1ms float tolerance); next = first with
//!   `from >= target.to - 1`.
//! - place auto/start/end/between → (outgoing, incoming?) pair; effective
//!   placement = incoming ? BETWEEN : OUT (IN is model-supported but no TS
//!   panel producer assigns it).
//! - duration default = registry `defaultDuration` s → ms; alignment center;
//!   params = numeric control defaults (non-numbers → 0).
//! - duplicate pair + placement rejected (panel info path, no dispatch).

use std::collections::HashMap;

use octavius_core::model::{Project, TransitionPlacement};

/// Place selector (`TransitionPlace` in the TS browser).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransitionPlace {
    #[default]
    Auto,
    Start,
    End,
    Between,
}

impl TransitionPlace {
    pub fn cycle(self) -> Self {
        match self {
            TransitionPlace::Auto => TransitionPlace::Start,
            TransitionPlace::Start => TransitionPlace::End,
            TransitionPlace::End => TransitionPlace::Between,
            TransitionPlace::Between => TransitionPlace::Auto,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TransitionPlace::Auto => "Auto",
            TransitionPlace::Start => "Start",
            TransitionPlace::End => "End",
            TransitionPlace::Between => "Between",
        }
    }
}

/// Clip at the playhead (`selectClipAtPlayhead` fallback for the browser).
pub fn clip_at_playhead(project: &Project) -> Option<String> {
    octavius_core::selectors::select_clip_at_playhead(project).map(|c| c.id.clone())
}

/// Resolve the (outgoing, incoming?) pair for `place`, or None when no
/// target clip exists. Pure (no dispatch) so the panel can pre-validate.
pub fn resolve_transition_pair(
    project: &Project,
    place: TransitionPlace,
) -> Option<(String, Option<String>)> {
    let target_id = project
        .ui
        .selection
        .iter()
        .find(|id| project.clips.contains_key(*id))
        .cloned()
        .or_else(|| clip_at_playhead(project))?;
    let target = project.clips.get(&target_id)?;

    let mut same: Vec<&octavius_core::model::Clip> = project
        .clips
        .values()
        .filter(|c| c.track_id == target.track_id && c.id != target_id)
        .collect();
    same.sort_by(|a, b| {
        a.display
            .from
            .partial_cmp(&b.display.from)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let previous = same
        .iter()
        .filter(|c| c.display.to <= target.display.from + 1.0)
        .max_by(|a, b| {
            a.display
                .to
                .partial_cmp(&b.display.to)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|c| c.id.clone());
    let next = same
        .iter()
        .find(|c| c.display.from >= target.display.to - 1.0)
        .map(|c| c.id.clone());

    match place {
        TransitionPlace::Start => {
            if let Some(prev) = previous {
                Some((prev, Some(target_id)))
            } else {
                Some((target_id, None))
            }
        }
        TransitionPlace::End => Some((target_id.clone(), None)),
        TransitionPlace::Between => Some((target_id.clone(), next)),
        TransitionPlace::Auto => {
            if previous.is_some() && next.is_some() {
                let dist_start = (project.ui.playhead_time - target.display.from).abs();
                let dist_end = (target.display.to - project.ui.playhead_time).abs();
                if dist_start < dist_end {
                    Some((previous.unwrap(), Some(target_id)))
                } else {
                    Some((target_id, next))
                }
            } else if previous.is_some()
                && (project.ui.playhead_time - target.display.from).abs()
                    < (target.display.to - project.ui.playhead_time).abs()
            {
                Some((previous.unwrap(), Some(target_id)))
            } else if next.is_some() {
                Some((target_id, next))
            } else {
                Some((target_id, None))
            }
        }
    }
}

/// Effective placement from the pair (`incoming ? BETWEEN : OUT`).
pub fn effective_placement(incoming: &Option<String>) -> TransitionPlacement {
    match incoming {
        Some(_) => TransitionPlacement::Between,
        None => TransitionPlacement::Out,
    }
}

/// Typed control defaults for apply — mirrors TS `defaultTransitionParams`
/// (a colour keeps its hex, a toggle its boolean).
pub fn default_transition_params(kind: &str) -> HashMap<String, serde_json::Value> {
    octavius_core::transitions::default_transition_params(kind)
}

/// Duplicate pair + placement already stored (panel info path).
pub fn duplicate_transition(
    project: &Project,
    outgoing: &str,
    incoming: &Option<String>,
    placement: TransitionPlacement,
) -> bool {
    project.transitions.values().any(|tr| {
        tr.outgoing_clip_id == outgoing
            && tr.incoming_clip_id.as_ref() == incoming.as_ref()
            && tr.placement == placement
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use octavius_core::commands::{add_clip, add_track};
    use octavius_core::model::{Clip, ClipType, TimeRange, Track, TrackGroup, TrackType};
    use octavius_core::reducer::reduce;

    fn seeded() -> Project {
        let mut p = octavius_core::model::create_empty_project("t");
        reduce(
            &mut p,
            add_track(Track {
                id: "v1".to_string(),
                track_type: TrackType::Video,
                group: TrackGroup::Video,
                name: "V1".to_string(),
                order: 0,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec![],
                paired_track_id: None, format: None,
            solo: false,
            applied_effects: vec![],
            }),
        );
        for (id, from, to) in [("a", 0.0, 1000.0), ("b", 1000.0, 2000.0)] {
            reduce(
                &mut p,
                add_clip(
                    Clip {
                        id: id.to_string(),
                        clip_type: ClipType::ColorMatte,
                        track_id: "v1".to_string(),
                        asset_id: None,
                        name: id.to_string(),
                        display: TimeRange { from, to },
                        trim: TimeRange {
                            from: 0.0,
                            to: to - from,
                        },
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
                    },
                    Some("v1".to_string()),
                ),
            );
        }
        p.ui.selection = vec!["b".to_string()];
        p.ui.playhead_time = 1500.0;
        p
    }

    #[test]
    fn auto_picks_closest_junction_to_playhead() {
        let p = seeded();
        // Target b, previous a, no next; playhead 1500 (closer to b.end
        // than b.from... dist_start=1500 > dist_end=500) with only previous:
        // dist_start < dist_end is false → falls to next (none) → fade-out.
        assert_eq!(
            resolve_transition_pair(&p, TransitionPlace::Auto),
            Some(("b".to_string(), None))
        );
        let mut q = p.clone();
        q.ui.playhead_time = 1100.0;
        assert_eq!(
            resolve_transition_pair(&q, TransitionPlace::Auto),
            Some(("a".to_string(), Some("b".to_string())))
        );
    }

    #[test]
    fn place_modes_resolve_ts_pairs() {
        let p = seeded();
        assert_eq!(
            resolve_transition_pair(&p, TransitionPlace::Start),
            Some(("a".to_string(), Some("b".to_string())))
        );
        assert_eq!(
            resolve_transition_pair(&p, TransitionPlace::End),
            Some(("b".to_string(), None))
        );
        assert_eq!(
            resolve_transition_pair(&p, TransitionPlace::Between),
            Some(("b".to_string(), None))
        );
        assert_eq!(
            effective_placement(&Some("b".to_string())),
            TransitionPlacement::Between
        );
        assert_eq!(effective_placement(&None), TransitionPlacement::Out);
    }

    #[test]
    fn no_target_when_project_empty() {
        let p = octavius_core::model::create_empty_project("e");
        assert_eq!(resolve_transition_pair(&p, TransitionPlace::Auto), None);
    }

    #[test]
    fn typed_defaults_keep_each_controls_authored_type() {
        let params = default_transition_params("cross-zoom");
        // Structural keys are FIRST-CLASS transition fields (`duration_ms`,
        // `easing`), not params — the bag must not duplicate them, and they
        // must never reach the shader uniforms. The TypeScript twin
        // (`transitions/params.ts::defaultTransitionParams`) omits them too.
        assert_eq!(params.get("duration"), None);
        assert_eq!(params.get("easing"), None);
        assert_eq!(params.get("zoomAmount"), Some(&serde_json::json!(200.0)));
        // Select defaults keep their string value (no 0.0 coercion).
        let split = default_transition_params("center-split");
        assert_eq!(
            split.get("splitDirection"),
            Some(&serde_json::json!("horizontal"))
        );
        // A colour control keeps its hex string.
        let dip = default_transition_params("dip-to-white");
        assert_eq!(dip.get("dipColor"), Some(&serde_json::json!("#ffffff")));
    }

    #[test]
    fn place_cycle_covers_all_ts_modes() {
        let mut place = TransitionPlace::Auto;
        let mut seen = vec![place.label()];
        for _ in 0..3 {
            place = place.cycle();
            seen.push(place.label());
        }
        assert_eq!(seen, vec!["Auto", "Start", "End", "Between"]);
    }
}
