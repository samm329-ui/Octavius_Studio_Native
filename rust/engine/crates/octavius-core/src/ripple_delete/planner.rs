use crate::model::Track;
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::intervals::*;
use super::scope::*;
use super::state::*;
use super::transitions::*;
use super::types::*;
use crate::model::{Clip, Project, TimeRange, UiState};

pub fn should_confirm_ripple_delete(plan: &RipplePlan, policy: &RippleImpactPolicy) -> bool {
    if !plan.valid {
        return true;
    }
    if !plan.blocked.is_empty() && policy.confirm_on_protected_conflict {
        return true;
    }
    if !plan.warnings.is_empty() && !plan.blocked.is_empty() {
        return true;
    }
    if plan.summary.removed_ms >= policy.duration_threshold_ms {
        return true;
    }
    let total_clips = plan.summary.clips_removed
        + plan.summary.clips_split
        + plan.summary.clips_trimmed
        + plan.summary.clips_moved;
    if total_clips >= policy.clip_count_threshold {
        return true;
    }
    plan.summary.affected_tracks >= policy.track_count_threshold
}

#[allow(unused_assignments)]
pub fn plan_ripple_delete(project: &Project, operation: &RippleOperation) -> RipplePlan {
    let fps = project
        .sequences
        .get(&project.root_sequence_id)
        .map(|s| s.fps)
        .unwrap_or(30.0);
    let regions = normalize_intervals(&operation.regions, fps);
    let scope = resolve_scope(project, &operation.scope, operation.preserve_linked_sync);
    let mut blocked = Vec::new();
    let warnings = scope
        .warnings
        .iter()
        .map(|message| RippleWarning {
            kind: "scope".into(),
            message: message.clone(),
        })
        .collect();

    if regions.is_empty() {
        return empty_plan(&regions, scope, blocked, warnings, project);
    }

    for tid in &scope.blocked_track_ids {
        let Some(track) = project.tracks.get(tid) else {
            continue;
        };
        for clip in clips_for_track(project, tid) {
            if regions
                .iter()
                .any(|r| clip.display.from < r.to && clip.display.to > r.from)
            {
                blocked.push(RippleBlock {
                    kind: "protected-track".into(),
                    track_id: Some(tid.clone()),
                    clip_id: Some(clip.id.clone()),
                    message: format!(
                        "Clip {} on locked track {} intersects deletion and will not be modified.",
                        clip.name, track.name
                    ),
                });
            }
        }
    }

    let mut deletes = Vec::new();
    let mut updates: BTreeMap<String, RippleUpdate> = BTreeMap::new();
    let mut creates = Vec::new();
    let mut split_new_ids_by_original: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut moves: BTreeMap<String, f64> = BTreeMap::new();
    let mut affected_track_ids: BTreeSet<String> = BTreeSet::new();
    let mut empty_range = true;

    for tid in &scope.effective_track_ids {
        if !project.tracks.contains_key(tid) {
            continue;
        }
        for clip in clips_for_track(project, tid) {
            let retained = get_retained_segments(clip.display.from, clip.display.to, &regions);
            let cid = clip.id.clone();

            if retained.is_empty() {
                deletes.push(cid);
                affected_track_ids.insert(tid.clone());
                empty_range = false;
                continue;
            }

            if retained.len() == 1 {
                let seg = retained[0];
                if seg.from == clip.display.from && seg.to == clip.display.to {
                    let disp = displacement_at(clip.display.from, &regions);
                    if disp > 0.0 {
                        moves.insert(cid, (clip.display.from - disp).max(0.0));
                        affected_track_ids.insert(tid.clone());
                    }
                    continue;
                }

                let disp = displacement_at(seg.from, &regions);
                let new_display = TimeRange {
                    from: (seg.from - disp).max(0.0),
                    to: (seg.to - disp).max(0.0),
                };
                if new_display.to <= new_display.from {
                    deletes.push(cid);
                    affected_track_ids.insert(tid.clone());
                    empty_range = false;
                    continue;
                }
                let rate = ripple_playback_rate(clip);
                let new_trim = TimeRange {
                    from: clip.trim.from + (seg.from - clip.display.from) * rate,
                    to: clip.trim.from + (seg.to - clip.display.from) * rate,
                };
                updates.insert(
                    cid,
                    RippleUpdate {
                        new_display,
                        new_trim,
                    },
                );
                affected_track_ids.insert(tid.clone());
                empty_range = false;
                continue;
            }

            let rate = ripple_playback_rate(clip);
            let t_from = clip.trim.from;
            let mut new_ids = Vec::new();
            for seg in &retained {
                let disp = displacement_at(seg.from, &regions);
                let new_display = TimeRange {
                    from: (seg.from - disp).max(0.0),
                    to: (seg.to - disp).max(0.0),
                };
                if new_display.to <= new_display.from {
                    continue;
                }
                let new_trim = TimeRange {
                    from: t_from + (seg.from - clip.display.from) * rate,
                    to: t_from + (seg.to - clip.display.from) * rate,
                };
                let new_id = nanoid();
                new_ids.push(new_id.clone());
                let suffix = if new_ids.len() == 1 {
                    clip.name.clone()
                } else {
                    format!("{} ({})", clip.name, new_ids.len())
                };
                creates.push(Clip {
                    id: new_id,
                    display: new_display,
                    trim: new_trim,
                    name: suffix,
                    ..clip.clone()
                });
            }

            if new_ids.is_empty() {
                deletes.push(cid);
            } else if new_ids.len() == 1 {
                let seg = retained[0];
                let disp = displacement_at(seg.from, &regions);
                updates.insert(
                    cid,
                    RippleUpdate {
                        new_display: TimeRange {
                            from: (seg.from - disp).max(0.0),
                            to: (seg.to - disp).max(0.0),
                        },
                        new_trim: TimeRange {
                            from: t_from + (seg.from - clip.display.from) * rate,
                            to: t_from + (seg.to - clip.display.from) * rate,
                        },
                    },
                );
                creates.pop();
            } else {
                deletes.push(cid.clone());
                split_new_ids_by_original.insert(cid, new_ids);
            }
            affected_track_ids.insert(tid.clone());
            empty_range = false;
        }
    }

    empty_range = deletes.is_empty() && updates.is_empty() && creates.is_empty();

    let mut updated_clips_for_transitions: HashMap<String, Clip> = HashMap::new();
    for (cid, update) in &updates {
        let Some(original) = project.clips.get(cid) else {
            continue;
        };
        updated_clips_for_transitions.insert(
            cid.clone(),
            Clip {
                display: update.new_display,
                trim: update.new_trim,
                ..original.clone()
            },
        );
    }
    for (cid, new_from) in &moves {
        let Some(original) = project.clips.get(cid) else {
            continue;
        };
        let duration = original.display.to - original.display.from;
        updated_clips_for_transitions.insert(
            cid.clone(),
            Clip {
                display: TimeRange {
                    from: *new_from,
                    to: *new_from + duration,
                },
                ..original.clone()
            },
        );
    }

    let deleted_set: HashSet<String> = deletes.iter().cloned().collect();
    let new_clips_map: HashMap<String, Clip> =
        creates.iter().map(|c| (c.id.clone(), c.clone())).collect();
    let transition_plan = plan_transitions(
        &project.transitions,
        &project.clips,
        &updated_clips_for_transitions,
        &deleted_set,
        &new_clips_map,
        &regions,
    );

    let playhead_to = compute_playhead_to(project.ui.playhead_time, &regions);
    let selection_to = compute_selection_to_from_plan(
        &project.ui.selection,
        &deleted_set,
        &split_new_ids_by_original,
        project,
    );
    let marker_deltas = compute_marker_deltas(&project.timeline_markers, &regions);
    let region_key = region_key(&regions);
    let mut baseline: BTreeMap<String, ClipVersion> = BTreeMap::new();
    for cid in deletes
        .iter()
        .chain(updates.keys())
        .chain(moves.keys())
        .chain(split_new_ids_by_original.keys())
    {
        if let Some(clip) = project.clips.get(cid) {
            baseline.insert(
                cid.clone(),
                ClipVersion {
                    from: clip.display.from,
                    to: clip.display.to,
                    track_id: clip.track_id.clone(),
                },
            );
        }
    }

    let mut validation_errors = Vec::new();
    for r in &regions {
        if r.from < 0.0 || r.to <= r.from {
            validation_errors.push(format!("Invalid interval {}-{}", r.from, r.to));
        }
    }
    for (cid, update) in &updates {
        if update.new_display.from < 0.0 || update.new_display.to <= update.new_display.from {
            validation_errors.push(format!("Clip {cid} would have invalid display"));
        }
    }
    for clip in &creates {
        if clip.display.from < 0.0 || clip.display.to <= clip.display.from {
            validation_errors.push(format!("New clip {} invalid display", clip.id));
        }
    }
    for (cid, new_from) in &moves {
        if *new_from < 0.0 {
            validation_errors.push(format!("Clip {cid} would move to negative position"));
        }
    }
    for block in &blocked {
        let Some(clip_id) = &block.clip_id else {
            continue;
        };
        if deleted_set.contains(clip_id)
            || updates.contains_key(clip_id)
            || moves.contains_key(clip_id)
        {
            validation_errors.push(format!("Blocked clip {clip_id} would be modified"));
        }
        if split_new_ids_by_original.contains_key(clip_id) {
            validation_errors.push(format!("Blocked clip {clip_id} would be split"));
        }
    }

    let removed_ms = total_removed_duration(&regions);
    let clips_removed = deleted_set.len();
    let clips_split = split_new_ids_by_original.len();
    let clips_trimmed = updates.len();
    let clips_moved = moves.len();
    let affected_tracks = affected_track_ids.len();
    let summary = RippleSummary {
        removed_ms,
        affected_tracks,
        clips_removed,
        clips_split,
        clips_trimmed,
        clips_moved,
        empty_range,
    };
    RipplePlan {
        regions,
        scope,
        deletes,
        updates,
        creates,
        split_new_ids_by_original,
        moves,
        transition_removed_ids: transition_plan.0,
        transition_updated: transition_plan.1,
        playhead_to,
        selection_to,
        marker_deltas,
        blocked,
        warnings,
        summary,
        baseline,
        region_key,
        valid: validation_errors.is_empty(),
        validation_errors,
    }
}

pub fn apply_ripple_delete(project: &mut Project, operation: RippleOperation) -> bool {
    let plan = plan_ripple_delete(project, &operation);
    if !plan.valid || !ripple_plan_has_change(&plan, project) {
        return false;
    }
    match apply_ripple_delete_plan(project, &plan) {
        Some(next) => {
            *project = next;
            true
        }
        None => false,
    }
}

pub fn apply_ripple_delete_plan(state: &Project, plan: &RipplePlan) -> Option<Project> {
    if !plan.valid {
        return Some(state.clone());
    }
    for (cid, baseline) in &plan.baseline {
        let Some(current) = state.clips.get(cid) else {
            return Some(state.clone());
        };
        if current.display.from != baseline.from
            || current.display.to != baseline.to
            || current.track_id != baseline.track_id
        {
            return Some(state.clone());
        }
    }

    let has_work = !plan.deletes.is_empty()
        || !plan.updates.is_empty()
        || !plan.creates.is_empty()
        || !plan.moves.is_empty()
        || !plan.transition_removed_ids.is_empty()
        || !plan.transition_updated.is_empty()
        || !plan.marker_deltas.is_empty()
        || plan.playhead_to != state.ui.playhead_time
        || plan.selection_to != state.ui.selection;
    if !has_work && plan.regions.is_empty() {
        return Some(state.clone());
    }

    let mut new_clips = state.clips.clone();
    let mut new_tracks = state.tracks.clone();
    let deleted_set: HashSet<String> = plan.deletes.iter().cloned().collect();

    for cid in &plan.deletes {
        new_clips.remove(cid);
    }
    for (cid, update) in &plan.updates {
        let Some(original) = new_clips.get(cid).cloned() else {
            continue;
        };
        new_clips.insert(
            cid.clone(),
            Clip {
                display: update.new_display,
                trim: update.new_trim,
                ..original
            },
        );
    }
    for (cid, new_from) in &plan.moves {
        let Some(original) = new_clips.get(cid).cloned() else {
            continue;
        };
        let duration = original.display.to - original.display.from;
        new_clips.insert(
            cid.clone(),
            Clip {
                display: TimeRange {
                    from: *new_from,
                    to: *new_from + duration,
                },
                ..original
            },
        );
    }

    let mut split_link_map = BTreeMap::new();
    for (orig_id, new_ids) in &plan.split_new_ids_by_original {
        let link_group_id = state
            .clips
            .get(orig_id)
            .and_then(|c| c.link_group_id.clone());
        split_link_map.insert(orig_id.clone(), (link_group_id, new_ids.clone()));
    }
    let relink_map = re_link_split_groups(&split_link_map);
    for created in &plan.creates {
        let mut final_clip = created.clone();
        if let Some(link_group_id) = relink_map.get(&created.id) {
            final_clip.link_group_id = link_group_id.clone();
        }
        new_clips.insert(final_clip.id.clone(), final_clip);
    }

    let mut track_ids_to_rebuild: BTreeSet<String> =
        plan.scope.effective_track_ids.iter().cloned().collect();
    for cid in plan
        .deletes
        .iter()
        .chain(plan.updates.keys())
        .chain(plan.moves.keys())
        .chain(plan.split_new_ids_by_original.keys())
    {
        if let Some(tid) = state.clips.get(cid).map(|c| c.track_id.clone()) {
            if !tid.is_empty() {
                track_ids_to_rebuild.insert(tid);
            }
        }
    }
    for created in &plan.creates {
        if !created.track_id.is_empty() {
            track_ids_to_rebuild.insert(created.track_id.clone());
        }
    }

    for tid in track_ids_to_rebuild {
        let Some(track) = new_tracks.get(&tid).cloned() else {
            continue;
        };
        let old_ids = track.clip_ids.clone();
        let mut new_ids: Vec<String> = if old_ids.is_empty() {
            new_clips
                .values()
                .filter(|c| c.track_id == tid)
                .map(|c| c.id.clone())
                .collect()
        } else {
            old_ids
                .into_iter()
                .filter(|id| !deleted_set.contains(id))
                .collect()
        };
        for created in &plan.creates {
            if created.track_id == tid && !new_ids.contains(&created.id) {
                new_ids.push(created.id.clone());
            }
        }
        for cid in plan.updates.keys().chain(plan.moves.keys()) {
            let is_relevant = state
                .clips
                .get(cid)
                .is_some_and(|c| c.track_id == tid && !deleted_set.contains(cid));
            if is_relevant && !new_ids.contains(cid) {
                new_ids.push(cid.clone());
            }
        }
        new_ids.sort_by(|a, b| {
            new_clips
                .get(a)
                .map(|c| c.display.from)
                .unwrap_or(f64::MAX)
                .partial_cmp(&new_clips.get(b).map(|c| c.display.from).unwrap_or(f64::MAX))
                .unwrap_or(Ordering::Equal)
                .then_with(|| a.cmp(b))
        });
        new_ids.dedup();
        new_tracks.insert(
            tid,
            Track {
                clip_ids: new_ids,
                solo: false,
                applied_effects: vec![],
                ..track
            },
        );
    }

    let mut new_keyframes = state.keyframes_by_clip.clone();
    for cid in &plan.deletes {
        new_keyframes.remove(cid);
    }
    for (cid, update) in &plan.updates {
        let Some(original) = state.clips.get(cid) else {
            continue;
        };
        let Some(source_tracks) = state
            .keyframes_by_clip
            .get(cid)
            .and_then(Value::as_object)
            .filter(|m| !m.is_empty())
            .cloned()
        else {
            continue;
        };
        let rate = ripple_playback_rate(original);
        let offset = (update.new_trim.from - original.trim.from) / rate;
        let duration = update.new_display.to - update.new_display.from;
        let filtered = partition_keyframe_tracks(&source_tracks, offset, duration);
        if filtered.is_empty() {
            new_keyframes.remove(cid);
        } else {
            new_keyframes.insert(cid.clone(), Value::Object(filtered));
        }
    }
    let mut new_to_original = HashMap::new();
    for (orig, ids) in &plan.split_new_ids_by_original {
        for id in ids {
            new_to_original.insert(id.clone(), orig.clone());
        }
    }
    for created in &plan.creates {
        let Some(orig_id) = new_to_original.get(&created.id) else {
            continue;
        };
        let Some(original) = state.clips.get(orig_id) else {
            continue;
        };
        let Some(source_tracks) = state
            .keyframes_by_clip
            .get(orig_id)
            .and_then(Value::as_object)
            .filter(|m| !m.is_empty())
            .cloned()
        else {
            continue;
        };
        let rate = ripple_playback_rate(original);
        let offset = (created.trim.from - original.trim.from) / rate;
        let duration = created.display.to - created.display.from;
        let filtered = partition_keyframe_tracks(&source_tracks, offset, duration);
        if !filtered.is_empty() {
            new_keyframes.insert(created.id.clone(), Value::Object(filtered));
        }
    }

    let mut new_transitions = state.transitions.clone();
    for id in &plan.transition_removed_ids {
        new_transitions.remove(id);
    }
    for (id, transition) in &plan.transition_updated {
        new_transitions.insert(id.clone(), transition.clone());
    }

    let mut new_markers = state.timeline_markers.clone();
    for delta in &plan.marker_deltas {
        if let Some(marker) = new_markers.iter_mut().find(|m| m.id == delta.marker_id) {
            marker.time_ms = delta.new_time_ms;
            marker.end_time_ms = delta.new_end_time_ms;
        }
    }

    let new_playhead = clamp_playhead_to_content(state, &new_clips, plan.playhead_to);
    let ui = UiState {
        playhead_time: new_playhead,
        selection: plan.selection_to.clone(),
        ..state.ui.clone()
    };

    Some(Project {
        clips: new_clips,
        tracks: new_tracks,
        transitions: new_transitions,
        keyframes_by_clip: new_keyframes,
        timeline_markers: new_markers,
        ui,
        ..state.clone()
    })
}

pub fn ripple_plan_has_change(plan: &RipplePlan, project: &Project) -> bool {
    !plan.deletes.is_empty()
        || !plan.updates.is_empty()
        || !plan.creates.is_empty()
        || !plan.moves.is_empty()
        || !plan.transition_removed_ids.is_empty()
        || !plan.transition_updated.is_empty()
        || !plan.marker_deltas.is_empty()
        || plan.playhead_to != project.ui.playhead_time
        || plan.selection_to != project.ui.selection
}
