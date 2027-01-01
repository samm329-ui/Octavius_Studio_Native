//! Native source insert, overwrite and clipboard block insertion.

use std::collections::{HashMap, HashSet};

use crate::model::{Clip, Project, TransitionPlacement};
use crate::timeline_ops::resolve_overwrite_clips;

const EPSILON_MS: f64 = 0.5;

#[derive(Debug, Clone, PartialEq)]
pub struct InsertOutcome {
    pub shifted_locked_track_ids: Vec<String>,
    pub removed_transition_ids: Vec<String>,
}

fn validate_placements(project: &Project, placements: &[Clip]) -> Result<f64, String> {
    if placements.is_empty() {
        return Err("NothingToPlace: no clips to insert".to_string());
    }
    let mut ids = HashSet::new();
    let duration_ms = placements[0].display.to - placements[0].display.from;
    if !(duration_ms > EPSILON_MS) {
        return Err("InvalidRange: inserted range has no duration".to_string());
    }
    for p in placements {
        if !ids.insert(p.id.as_str()) || project.clips.contains_key(&p.id) {
            return Err(format!("DuplicateClipId: {}", p.id));
        }
        if !p.display.from.is_finite() || !p.display.to.is_finite()
            || !p.trim.from.is_finite() || !p.trim.to.is_finite()
            || p.display.from < 0.0 || p.trim.from < 0.0 || p.trim.to <= p.trim.from
        {
            return Err(format!("InvalidRange: {}", p.id));
        }
        let d = p.display.to - p.display.from;
        if (d - duration_ms).abs() > EPSILON_MS {
            return Err("DurationMismatch: placements must share one duration".to_string());
        }
        match project.tracks.get(&p.track_id) {
            None => return Err(format!("TrackNotFound: {}", p.track_id)),
            Some(t) if t.locked => {
                return Err(format!(
                    "TrackLocked: destination track {} is locked",
                    t.name
                ))
            }
            _ => {}
        }
    }
    Ok(duration_ms)
}

fn resort_track(project: &mut Project, track_id: &str) {
    let mut pairs: Vec<(f64, String)> = Vec::new();
    if let Some(track) = project.tracks.get(track_id) {
        for id in &track.clip_ids {
            if let Some(c) = project.clips.get(id) {
                pairs.push((c.display.from, id.clone()));
            }
        }
    }
    pairs.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.1.cmp(&b.1))
    });
    if let Some(track) = project.tracks.get_mut(track_id) {
        track.clip_ids = pairs.into_iter().map(|(_, id)| id).collect();
    }
}

fn note_locked(track_id: &str, locked: &mut Vec<String>) {
    if !locked.iter().any(|t| t == track_id) {
        locked.push(track_id.to_string());
    }
}

/// Ripple-insert `placements` (already positioned at the edit point) into
/// `project`, shifting existing content at/after `at_ms` on unlocked
/// tracks. Locked non-target tracks never shift (enumerated in the
/// outcome); BETWEEN transitions straddling the shift boundary are
/// removed.
pub fn insert_source_clips(
    project: &mut Project,
    placements: &[Clip],
    at_ms: f64,
) -> Result<InsertOutcome, String> {
    let duration_ms = validate_placements(project, placements)?;
    if !at_ms.is_finite() || at_ms < 0.0
        || placements.iter().any(|p| (p.display.from - at_ms).abs() > EPSILON_MS)
    {
        return Err("InvalidRange: insertion point does not match placements".into());
    }

    insert_clip_block(project, placements, at_ms, duration_ms)
}

/// Insert a block whose clips may have different offsets and durations.
pub fn insert_clip_block(
    project: &mut Project, placements: &[Clip], at_ms: f64, duration_ms: f64,
) -> Result<InsertOutcome, String> {
    if placements.is_empty() || !at_ms.is_finite() || at_ms < 0.0
        || !duration_ms.is_finite() || duration_ms <= EPSILON_MS {
        return Err("InvalidRange: empty block".into());
    }
    let mut ids = HashSet::new();
    for p in placements {
        if !ids.insert(p.id.as_str()) || project.clips.contains_key(&p.id)
            || !p.display.from.is_finite() || !p.display.to.is_finite()
            || p.display.from < at_ms || p.display.to <= p.display.from
            || p.display.to > at_ms + duration_ms + EPSILON_MS
            || project.tracks.get(&p.track_id).is_none_or(|t| t.locked) {
            return Err("Invalid or locked block placement".into());
        }
    }
    let mut by_group: HashMap<String, Vec<String>> = HashMap::new();
    for c in project.clips.values() {
        if let Some(g) = &c.link_group_id {
            by_group.entry(g.clone()).or_default().push(c.id.clone());
        }
    }

    let mut shifted: HashSet<String> = HashSet::new();
    let mut shifted_locked_track_ids: Vec<String> = Vec::new();
    let mut decided: HashSet<String> = HashSet::new();
    for clip in project.clips.values() {
        if clip.display.from < at_ms - EPSILON_MS {
            continue;
        }
        if let Some(g) = &clip.link_group_id {
            if !decided.insert(g.clone()) {
                continue;
            }
            let group_ids = by_group.get(g).cloned().unwrap_or_default();
            let all_qualify = group_ids.iter().all(|id| {
                project
                    .clips
                    .get(id)
                    .map(|m| m.display.from >= at_ms - EPSILON_MS)
                    .unwrap_or(false)
            });
            let any_locked = group_ids.iter().any(|id| {
                project
                    .clips
                    .get(id)
                    .and_then(|m| project.tracks.get(&m.track_id))
                    .map(|t| t.locked)
                    .unwrap_or(false)
            });
            if all_qualify && !any_locked {
                for id in &group_ids {
                    shifted.insert(id.clone());
                }
            } else {
                for id in &group_ids {
                    if let Some(m) = project.clips.get(id) {
                        if m.display.from >= at_ms - EPSILON_MS {
                            note_locked(&m.track_id, &mut shifted_locked_track_ids);
                        }
                    }
                }
            }
            continue;
        }
        let locked = project
            .tracks
            .get(&clip.track_id)
            .map(|t| t.locked)
            .unwrap_or(false);
        if locked {
            note_locked(&clip.track_id, &mut shifted_locked_track_ids);
            continue;
        }
        shifted.insert(clip.id.clone());
    }

    for id in &shifted {
        if let Some(c) = project.clips.get_mut(id) {
            c.display.from += duration_ms;
            c.display.to += duration_ms;
        }
    }

    let mut removed_transition_ids = Vec::new();
    let transition_ids: Vec<String> = project.transitions.keys().cloned().collect();
    for tid in transition_ids {
        let remove = {
            let t = &project.transitions[&tid];
            t.placement == TransitionPlacement::Between
                && t.incoming_clip_id
                    .as_ref()
                    .map(|inc| shifted.contains(&t.outgoing_clip_id) != shifted.contains(inc))
                    .unwrap_or(false)
        };
        if remove {
            project.transitions.remove(&tid);
            removed_transition_ids.push(tid);
        }
    }

    let mut affected: HashSet<String> = shifted
        .iter()
        .filter_map(|id| project.clips.get(id))
        .map(|c| c.track_id.clone())
        .collect();
    for p in placements {
        project.clips.insert(p.id.clone(), p.clone());
        if let Some(t) = project.tracks.get_mut(&p.track_id) {
            t.clip_ids.push(p.id.clone());
        }
        affected.insert(p.track_id.clone());
    }
    for tid in affected {
        resort_track(project, &tid);
    }

    Ok(InsertOutcome {
        shifted_locked_track_ids,
        removed_transition_ids,
    })
}

/// Overwrite: place `placements`, then resolve neighbours with the same
/// authoritative machinery as drag-drop (`resolve_overwrite_clips`).
/// Returns the affected clip ids from that resolution.
pub fn overwrite_source_clips(
    project: &mut Project,
    placements: &[Clip],
) -> Result<Vec<String>, String> {
    let _ = validate_placements(project, placements)?;
    let ids: Vec<String> = placements.iter().map(|p| p.id.clone()).collect();
    let mut affected: HashSet<String> = HashSet::new();
    let previous_membership: Vec<(String, Vec<String>)> = placements
        .iter()
        .map(|p| p.track_id.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .map(|id| {
            let members = project.tracks[&id].clip_ids.clone();
            (id, members)
        })
        .collect();
    for p in placements {
        project.clips.insert(p.id.clone(), p.clone());
        if let Some(t) = project.tracks.get_mut(&p.track_id) {
            t.clip_ids.push(p.id.clone());
        }
        affected.insert(p.track_id.clone());
    }
    for tid in affected {
        resort_track(project, &tid);
    }
    match resolve_overwrite_clips(project, &ids) {
        Ok(affected) => Ok(affected),
        Err(error) => {
            // resolve_overwrite_clips completes its fallible planning before
            // applying changes. Restore only the provisional placements.
            for id in &ids {
                project.clips.remove(id);
            }
            for (id, members) in previous_membership {
                if let Some(track) = project.tracks.get_mut(&id) {
                    track.clip_ids = members;
                }
            }
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::create_test_project;
    use crate::model::{Track, TrackGroup, TrackType};

    fn track(id: &str, ty: TrackType, group: TrackGroup, order: i32, locked: bool) -> Track {
        Track {
            id: id.to_string(),
            track_type: ty,
            group,
            name: id.to_string(),
            order,
            locked,
            muted: false,
            hidden: false,
            clip_ids: Vec::new(),
            paired_track_id: None,
            format: None,
            solo: false,
            applied_effects: Vec::new(),
        }
    }

    fn clip(id: &str, track_id: &str, from: f64, to: f64) -> Clip {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "type": match track_id {
                "a1" => "audio",
                _ => "video",
            },
            "trackId": track_id,
            "name": id,
            "display": { "from": from, "to": to },
            "trim": { "from": from, "to": to },
        }))
        .expect("clip fixture")
    }

    fn project_with(track_specs: &[(&str, TrackType, TrackGroup, bool)], clips: &[Clip]) -> Project {
        let mut p = create_test_project("source_edit_test");
        p.tracks.clear();
        p.clips.clear();
        for (i, (id, ty, group, locked)) in track_specs.iter().enumerate() {
            p.tracks.insert(
                id.to_string(),
                track(id, ty.clone(), group.clone(), i as i32, *locked),
            );
        }
        for c in clips {
            p.clips.insert(c.id.clone(), c.clone());
            if let Some(t) = p.tracks.get_mut(&c.track_id) {
                t.clip_ids.push(c.id.clone());
            }
        }
        p
    }

    #[test]
    fn insert_shifts_downstream_and_places() {
        let mut p = project_with(
            &[("v1", TrackType::Video, TrackGroup::Video, false)],
            &[clip("c1", "v1", 0.0, 1000.0), clip("c2", "v1", 1000.0, 2000.0)],
        );
        let incoming = clip("new", "v1", 1000.0, 1500.0);
        let out = insert_source_clips(&mut p, &[incoming], 1000.0).unwrap();
        assert!(out.shifted_locked_track_ids.is_empty());
        assert_eq!(p.clips["c1"].display.from, 0.0);
        assert_eq!(p.clips["c2"].display.from, 1500.0);
        assert_eq!(p.clips["new"].display.from, 1000.0);
    }

    #[test]
    fn insert_rejects_locked_destination_without_mutation() {
        let mut p = project_with(
            &[("v1", TrackType::Video, TrackGroup::Video, true)],
            &[clip("c1", "v1", 0.0, 1000.0)],
        );
        let incoming = clip("new", "v1", 0.0, 500.0);
        assert!(insert_source_clips(&mut p, &[incoming], 0.0).is_err());
        assert!(!p.clips.contains_key("new"));
        assert_eq!(p.clips["c1"].display.from, 0.0);
    }

    #[test]
    fn insert_leaves_locked_lane_and_enumerates_it() {
        let mut p = project_with(
            &[
                ("v1", TrackType::Video, TrackGroup::Video, false),
                ("a1", TrackType::Audio, TrackGroup::Audio, true),
            ],
            &[clip("c1", "v1", 1000.0, 2000.0), clip("a1c", "a1", 1000.0, 2000.0)],
        );
        let incoming = clip("new", "v1", 1000.0, 1500.0);
        let out = insert_source_clips(&mut p, &[incoming], 1000.0).unwrap();
        assert_eq!(out.shifted_locked_track_ids, vec!["a1".to_string()]);
        assert_eq!(p.clips["c1"].display.from, 1500.0);
        assert_eq!(p.clips["a1c"].display.from, 1000.0);
    }

    #[test]
    fn overwrite_replaces_covered_range() {
        let mut p = project_with(
            &[("v1", TrackType::Video, TrackGroup::Video, false)],
            &[clip("c1", "v1", 0.0, 1000.0), clip("c2", "v1", 1000.0, 2000.0)],
        );
        let incoming = clip("new", "v1", 500.0, 1500.0);
        overwrite_source_clips(&mut p, &[incoming]).unwrap();
        assert_eq!(p.clips["new"].display.from, 500.0);
        assert_eq!(p.clips["c1"].display.to, 500.0);
        assert_eq!(p.clips["c2"].display.from, 1500.0);
    }

    #[test]
    fn semantic_source_commands_use_native_reducer() {
        use crate::commands::EditorCommand;
        let mut p = project_with(
            &[("v1", TrackType::Video, TrackGroup::Video, false)],
            &[clip("c1", "v1", 1000.0, 2000.0)],
        );
        let insert = EditorCommand::SourceInsert {
            clips: vec![clip("inserted", "v1", 1000.0, 1500.0)],
            atMs: 1000.0,
        };
        let wire = serde_json::to_value(&insert).unwrap();
        assert_eq!(wire["type"], "SOURCE_INSERT");
        assert!(crate::reduce(&mut p, serde_json::from_value(wire).unwrap()));
        assert_eq!(p.clips["c1"].display.from, 1500.0);
        let overwrite = EditorCommand::SourceOverwrite {
            clips: vec![clip("overwritten", "v1", 1500.0, 1750.0)],
        };
        assert!(crate::reduce(&mut p, overwrite));
        assert_eq!(p.clips["overwritten"].display.from, 1500.0);
        assert_eq!(p.clips["c1"].display.from, 1750.0);
    }

    #[test]
    fn invalid_source_commands_leave_project_unchanged() {
        use crate::commands::EditorCommand;
        let mut p = project_with(
            &[("v1", TrackType::Video, TrackGroup::Video, false)],
            &[clip("c1", "v1", 0.0, 1000.0)],
        );
        let before = serde_json::to_value(&p).unwrap();
        assert!(!crate::reduce(&mut p, EditorCommand::SourceInsert {
            clips: vec![clip("c1", "v1", 0.0, 500.0)], atMs: 0.0,
        }));
        assert_eq!(serde_json::to_value(&p).unwrap(), before);
        assert!(!crate::reduce(&mut p, EditorCommand::SourceOverwrite {
            clips: vec![clip("new", "missing", 0.0, 500.0)],
        }));
        assert_eq!(serde_json::to_value(&p).unwrap(), before);
    }
}
