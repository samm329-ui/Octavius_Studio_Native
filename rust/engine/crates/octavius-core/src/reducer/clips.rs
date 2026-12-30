#![allow(non_snake_case)]

use super::*;
use crate::commands::{PartialTimeRange, SplitTemporaryIds, TransformPatch};
use crate::model::{Clip, ClipType, Project, TimeRange, Track};
use serde_json::Value;

pub(crate) fn delete_clips_linked(project: &mut Project, requested: Vec<String>) -> bool {
    if requested.is_empty() || requested.iter().any(|id| !project.clips.contains_key(id)) {
        return false;
    }
    let mut doomed = std::collections::HashSet::new();
    for id in &requested {
        for linked in get_linked_clip_ids(project, id) {
            doomed.insert(linked);
        }
    }
    if doomed.is_empty() {
        return false;
    }
    let mut removed_any = false;
    for id in &doomed {
        if project.clips.contains_key(id) {
            removed_any = true;
        }
        project.keyframes_by_clip.remove(id);
        remove_clip_everywhere(project, id);
    }
    project.ui.selection.retain(|id| !doomed.contains(id));
    removed_any
}

pub(crate) fn unmerge_clip(project: &mut Project, clip_id: &str) -> bool {
    let Some(src) = project.clips.get(clip_id).cloned() else {
        return false;
    };
    if !src.is_merged || src.merged_clip_data.is_none() || !src.applied_effects.is_empty() {
        return false;
    }
    let Some(track) = project.tracks.get(&src.track_id).cloned() else {
        return false;
    };
    let mut children = match src.merged_clip_data {
        Some(children) if !children.is_empty() => children,
        _ => return false,
    };
    // merged_clip_data is display-ordered by construction; sort defensively so
    // the boundary mapping (entrance -> first, exit -> last) stays sound.
    children.sort_by(|a, b| {
        a.display
            .from
            .partial_cmp(&b.display.from)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let first_child_id = children[0].id.clone();
    let last_child_id = children[children.len() - 1].id.clone();

    // Plan the transition remap BEFORE any mutation (fail-closed on ambiguity).
    let transition_plan = match plan_transition_actions(project, |id, role| {
        if id == clip_id {
            match role {
                TransitionRole::Entrance => EndpointMap::Retarget(first_child_id.clone()),
                TransitionRole::Exit => EndpointMap::Retarget(last_child_id.clone()),
            }
        } else {
            EndpointMap::Identity
        }
    }) {
        Ok(p) => p,
        Err(TransitionRetargetError::Ambiguous { .. }) => return false,
    };
    // Partition the merged clip's keyframe bag across the restored children.
    let merged_bag = project.keyframes_by_clip.remove(clip_id);
    let partitions = partition_keyframe_values_multi(merged_bag.as_ref(), &children);
    let mut new_clip_ids: Vec<String> = track
        .clip_ids
        .iter()
        .filter(|id| id.as_str() != clip_id)
        .cloned()
        .collect();
    let first_child = &children[0];
    let insert_idx = new_clip_ids
        .iter()
        .position(|id| {
            project
                .clips
                .get(id)
                .map(|c| c.display.from > first_child.display.from)
                .unwrap_or(false)
        })
        .unwrap_or(new_clip_ids.len());

    project.clips.remove(clip_id);
    for (offset, child) in children.iter().enumerate() {
        project.clips.insert(child.id.clone(), child.clone());
        new_clip_ids.insert(insert_idx + offset, child.id.clone());
    }
    if let Some(t) = project.tracks.get_mut(&src.track_id) {
        t.clip_ids = new_clip_ids;
    }
    for (id, bag) in partitions {
        project.keyframes_by_clip.insert(id, bag);
    }
    apply_transition_actions(project, transition_plan);
    project.ui.selection = children.iter().map(|c| c.id.clone()).collect();
    true
}

pub(crate) const MIN_CLIP_MS: f64 = 100.0;

pub(crate) fn is_synthetic_clip(clip: &Clip) -> bool {
    matches!(clip.clip_type, ClipType::Text | ClipType::Caption)
}

pub(crate) fn hard_bounds_ms(clip: &Clip) -> (f64, f64) {
    if is_synthetic_clip(clip) {
        return (f64::NEG_INFINITY, f64::INFINITY);
    }
    let inferred = (clip.trim.to - clip.trim.from) / 1000.0;
    let source = clip.source_duration.unwrap_or(inferred) * 1000.0;
    let end = source.max(clip.trim.to).max(clip.trim.from + MIN_CLIP_MS);
    (0.0, end)
}

pub(crate) fn soft_bounds_ms(clip: &Clip) -> (f64, f64) {
    if is_synthetic_clip(clip) && clip.insertion_out.is_none() {
        return (
            clip.insertion_in.unwrap_or(f64::NEG_INFINITY),
            f64::INFINITY,
        );
    }
    let hi = clip.insertion_out.unwrap_or_else(|| hard_bounds_ms(clip).1);
    let lo = clip.insertion_in.unwrap_or(0.0);
    (lo, hi)
}

pub(crate) fn clamp_trim_value(trim: TimeRange, lo: f64, hi: f64) -> TimeRange {
    clamp_trim_value_min(trim, lo, hi, MIN_CLIP_MS)
}

/// F-01: clamp with an explicit minimum SOURCE window. Speed-adjusted clips
/// need `MIN_CLIP_MS * rate` of source to yield `MIN_CLIP_MS` of display.
pub(crate) fn clamp_trim_value_min(trim: TimeRange, lo: f64, hi: f64, min_window: f64) -> TimeRange {
    let to = trim.to.max(trim.from + min_window).min(hi);
    let from = trim.from.max(lo).min(to - min_window);
    TimeRange {
        from,
        to: to.max(from + min_window),
    }
}

/// F-01: authoritative static source rate, mirroring evaluation's
/// `resolve_source_time` (source_time.rs): timeRemap% × playbackRate,
/// floored at 0.0625. Keyframed speed tracks (>1 key) are NOT represented
/// here — split/trim of keyframed-speed clips remains a documented gap.
pub(crate) fn clip_source_rate(clip: &Clip) -> f64 {
    let time_remap_pct = clip
        .details
        .get("timeRemap")
        .and_then(Value::as_f64)
        .unwrap_or(100.0);
    let playback_rate = clip
        .details
        .get("playbackRate")
        .and_then(Value::as_f64)
        .unwrap_or(1.0);
    ((time_remap_pct / 100.0) * playback_rate.max(0.0)).max(0.0625)
}

/// F-01: reverse playback flag, same predicate as evaluation
/// (`resolve_source_time`): details.reverse === true over a real window.
pub(crate) fn clip_is_reversed(clip: &Clip) -> bool {
    clip.details.get("reverse").and_then(Value::as_bool) == Some(true)
        && clip.trim.to > clip.trim.from
}

pub(crate) fn clip_playback_rate(clip: &Clip) -> f64 {
    let raw = clip.details.get("playbackRate").and_then(Value::as_f64);
    let value = match raw {
        Some(v) if v != 0.0 && !v.is_nan() => v,
        _ => 1.0,
    };
    value.max(0.0625)
}

pub(crate) fn clone_with_time(clip: &Clip, trim: TimeRange, display: TimeRange) -> Clip {
    Clip {
        trim,
        display,
        ..clip.clone()
    }
}

pub fn get_linked_clip_ids(project: &Project, clip_id: &str) -> Vec<String> {
    let Some(clip) = project.clips.get(clip_id) else {
        return vec![clip_id.to_string()];
    };
    match &clip.link_group_id {
        Some(group) => project
            .clips
            .values()
            .filter(|c| c.link_group_id.as_deref() == Some(group.as_str()))
            .map(|c| c.id.clone())
            .collect(),
        None => vec![clip.id.clone()],
    }
}

pub(crate) fn update_clip(
    project: &mut Project,
    clip_id: &str,
    details: Option<&Value>,
    transform: Option<&TransformPatch>,
    display: Option<&PartialTimeRange>,
    trim: Option<&PartialTimeRange>,
    name: Option<&str>,
    applied_effects: Option<&Vec<crate::model::AppliedEffect>>,
    asset_id: Option<&str>,
) -> bool {
    let Some(c) = project.clips.get_mut(clip_id) else {
        return false;
    };
    if let Some(v) = asset_id {
        // Fail closed: an empty repoint would orphan the clip's source.
        if v.is_empty() {
            return false;
        }
        c.asset_id = Some(v.to_string());
    }
    if let Some(v) = name {
        c.name = v.to_string();
    }
    if let Some(v) = applied_effects {
        c.applied_effects = v.clone();
    }
    if let Some(d) = display {
        if let Some(from) = d.from {
            c.display.from = from;
        }
        if let Some(to) = d.to {
            c.display.to = to;
        }
    }
    if let Some(t) = trim {
        if let Some(from) = t.from {
            c.trim.from = from;
        }
        if let Some(to) = t.to {
            c.trim.to = to;
        }
    }
    if let Some(t) = transform {
        if let Some(v) = t.x {
            c.transform.x = v;
        }
        if let Some(v) = t.y {
            c.transform.y = v;
        }
        if let Some(v) = t.scale_x {
            c.transform.scale_x = v;
        }
        if let Some(v) = t.scale_y {
            c.transform.scale_y = v;
        }
        if let Some(v) = t.rotate {
            c.transform.rotate = v;
        }
        if let Some(v) = t.opacity {
            c.transform.opacity = v;
        }
        if let Some(v) = t.flip_x {
            c.transform.flip_x = v;
        }
        if let Some(v) = t.flip_y {
            c.transform.flip_y = v;
        }
        if let Some(v) = t.anchor_x {
            c.transform.anchor_x = v;
        }
        if let Some(v) = t.anchor_y {
            c.transform.anchor_y = v;
        }
    }
    if let Some(d) = details {
        c.details = shallow_merge_value(&c.details, d);
        if let Some(obj) = c.details.as_object_mut() {
            obj.remove("appliedEffects");
        }
    }
    true
}

pub(crate) fn remove_clip_everywhere(project: &mut Project, clip_id: &str) -> bool {
    let removed = project.clips.remove(clip_id).is_some();
    if !removed {
        return false;
    }
    for t in project.tracks.values_mut() {
        t.clip_ids.retain(|id| id != clip_id);
    }
    project.ui.selection.retain(|id| id != clip_id);
    // Transitions touching the clip die with it (TS clip-context-menu/delete).
    let dead: Vec<String> = project
        .transitions
        .values()
        .filter(|tr| {
            tr.outgoing_clip_id == clip_id || tr.incoming_clip_id.as_deref() == Some(clip_id)
        })
        .map(|tr| tr.id.clone())
        .collect();
    for id in dead {
        project.transitions.remove(&id);
    }
    // Phase 4 D5: no duration shrink on delete — the persisted duration is
    // grow-only (see `grow_sequence_duration` in the reduce post-step).
    true
}

pub(crate) fn clone_clip_into_lane(project: &mut Project, clip_id: &str, position: &str) -> bool {
    let src = match project.clips.get(clip_id) {
        Some(c) => c.clone(),
        None => return false,
    };
    let source_track = match project.tracks.get(&src.track_id) {
        Some(t) => t.clone(),
        None => return false,
    };
    let root = project.root_sequence_id.clone();
    let prefix = track_type_prefix(&source_track.track_type);
    let next_number = max_track_number(project, prefix) + 1;
    let Some(seq) = project.sequences.get_mut(&root) else {
        return false;
    };
    let source_index = seq.track_ids.iter().position(|id| id == &source_track.id);
    let above = position == "above";
    let insert_index = if above {
        source_index.unwrap_or_else(|| seq.track_ids.len().saturating_sub(1))
    } else {
        source_index.map(|i| i + 1).unwrap_or(0)
    };
    let new_track_id = uuid::Uuid::new_v4().to_string();
    let mut new_track = Track {
        id: new_track_id.clone(),
        track_type: source_track.track_type.clone(),
        group: source_track.group.clone(),
        name: format!("{}{}", prefix, next_number),
        order: if above {
            source_track.order - 1
        } else {
            source_track.order + 1
        },
        locked: false,
        muted: false,
        hidden: false,
        clip_ids: Vec::new(),
        paired_track_id: None, format: None,
    solo: false,
    applied_effects: vec![],
    };
    let clone_id = uuid::Uuid::new_v4().to_string();
    let cloned = Clip {
        id: clone_id.clone(),
        name: format!("{} (copy)", src.name),
        track_id: new_track_id.clone(),
        display: TimeRange {
            from: src.display.from,
            to: src.display.to,
        },
        ..src
    };
    new_track.clip_ids.push(clone_id.clone());
    if insert_index >= seq.track_ids.len() {
        seq.track_ids.push(new_track_id.clone());
    } else {
        seq.track_ids.insert(insert_index, new_track_id.clone());
    }
    project.tracks.insert(new_track_id, new_track);
    project.clips.insert(clone_id.clone(), cloned);
    clone_keyframes_for_clip(project, clip_id, &clone_id);
    project.ui.selection = vec![clone_id];
    true
}

pub(crate) fn clone_clip_to_new_lane(project: &mut Project, clip_id: &str, position: &str) -> bool {
    clone_clip_into_lane(project, clip_id, position)
}

pub(crate) fn clone_clip(project: &mut Project, clip_id: &str) -> bool {
    clone_clip_into_lane(project, clip_id, "below")
}

fn split_fade_supported(clip: &Clip, split_time_ms: f64) -> bool {
    let duration = clip.display.to - clip.display.from;
    let local = split_time_ms - clip.display.from;
    let fade = |camel: &str, snake: &str| {
        clip.details.get(camel).or_else(|| clip.details.get(snake))
            .and_then(Value::as_f64).unwrap_or(0.0).max(0.0)
    };
    // A cut inside a fade needs the original envelope coordinates. Until that
    // representation exists, refuse the whole linked split before mutation.
    local >= fade("fadeInMs", "fade_in_ms")
        && local <= duration - fade("fadeOutMs", "fade_out_ms")
}

fn clear_split_fade(clip: &mut Clip, names: [&str; 2]) {
    if let Some(details) = clip.details.as_object_mut() {
        for name in names {
            if let Some(value) = details.get_mut(name) {
                *value = Value::from(0);
            }
        }
    }
}

pub(crate) fn split_clip(project: &mut Project, clip_id: &str, split_time_ms: f64) -> bool {
    split_clip_with_temp_ids(project, clip_id, split_time_ms, None)
}

pub(crate) fn split_clip_with_temp_ids(
    project: &mut Project,
    clip_id: &str,
    split_time_ms: f64,
    temporary_ids: Option<&SplitTemporaryIds>,
) -> bool {
    if let Some(temp) = temporary_ids {
        if temp.left.is_empty()
            || temp.right.is_empty()
            || temp.left == temp.right
            || project.clips.contains_key(&temp.left)
            || project.clips.contains_key(&temp.right)
        {
            return false;
        }
    }
    let src = match project.clips.get(clip_id) {
        Some(c) => c.clone(),
        None => return false,
    };
    if split_time_ms <= src.display.from || split_time_ms >= src.display.to {
        return false;
    }
    let group_ids = get_linked_clip_ids(project, clip_id);
    let mut group_clips = Vec::new();
    for id in group_ids {
        if let Some(c) = project.clips.get(&id) {
            if split_time_ms > c.display.from && split_time_ms < c.display.to {
                group_clips.push(c.clone());
            }
        }
    }
    if group_clips.is_empty() || group_clips.iter().any(|c| !split_fade_supported(c, split_time_ms)) {
        return false;
    }
    // Plan every animated track before touching any linked clip.
    let mut split_tracks = std::collections::HashMap::new();
    let mut source_deltas = std::collections::HashMap::new();
    for c in &group_clips {
        let local = split_time_ms - c.display.from;
        if let Some(source) = project.keyframes_by_clip.get(&c.id) {
            if let Some(speed) = source.get("timeRemap").filter(|v|
                v.get("keyframes").and_then(Value::as_array).is_some_and(|k| !k.is_empty())) {
                let Some(delta) = split_speed_source_delta(speed, local) else { return false; };
                source_deltas.insert(c.id.clone(), delta);
            }
            let Some(parts) = partition_keyframe_value(source, local, c.display.to - c.display.from) else {
                return false;
            };
            split_tracks.insert(c.id.clone(), parts);
        }
    }
    let is_multi = group_clips.len() > 1;
    let left_group = is_multi.then(|| uuid::Uuid::new_v4().to_string());
    let right_group = is_multi.then(|| uuid::Uuid::new_v4().to_string());
    let mut selection = Vec::new();
    // Plan the transition boundary remap BEFORE mutating anything: an
    // ambiguous mapping must reject the whole split atomically. Pieces take
    // pre-generated ids so the plan can reference them.
    let piece_ids: Vec<(String, String)> = group_clips
        .iter()
        .map(|_| (uuid::Uuid::new_v4().to_string(), uuid::Uuid::new_v4().to_string()))
        .collect();
    let transition_plan = match plan_transition_actions(project, |id, role| {
        match group_clips.iter().position(|c| c.id == id) {
            Some(i) => match role {
                TransitionRole::Entrance => EndpointMap::Retarget(piece_ids[i].0.clone()),
                TransitionRole::Exit => EndpointMap::Retarget(piece_ids[i].1.clone()),
            },
            None => EndpointMap::Identity,
        }
    }) {
        Ok(p) => p,
        Err(TransitionRetargetError::Ambiguous { .. }) => return false,
    };
    for (index, c) in group_clips.into_iter().enumerate() {
        let Some(original) = project.clips.remove(&c.id) else {
            continue;
        };
        let (first_id, second_id) = piece_ids[index].clone();
        let delta = split_time_ms - original.display.from;
        // F-01: the split boundary is a SOURCE time. Timeline deltas map
        // through the clip's rate, mirrored inside the trim window when
        // reversed — the inverse of resolve_source_time (source_time.rs).
        // Keyframe partitioning below stays in display-local time (delta).
        let src_delta = source_deltas.remove(&c.id)
            .unwrap_or_else(|| delta * clip_source_rate(&original))
            .clamp(0.0, (original.trim.to - original.trim.from).max(0.0));
        let (first_trim, second_trim) = if clip_is_reversed(&original) {
            let boundary = original.trim.to - src_delta;
            (
                TimeRange {
                    from: boundary,
                    to: original.trim.to,
                },
                TimeRange {
                    from: original.trim.from,
                    to: boundary,
                },
            )
        } else {
            let boundary = original.trim.from + src_delta;
            (
                TimeRange {
                    from: original.trim.from,
                    to: boundary,
                },
                TimeRange {
                    from: boundary,
                    to: original.trim.to,
                },
            )
        };
        let mut first = Clip {
            id: first_id.clone(),
            display: TimeRange {
                from: original.display.from,
                to: split_time_ms,
            },
            trim: first_trim,
            name: format!("{} (1)", original.name),
            link_group_id: left_group.clone().or(original.link_group_id.clone()),
            ..original.clone()
        };
        let mut second = Clip {
            id: second_id.clone(),
            display: TimeRange {
                from: split_time_ms,
                to: original.display.to,
            },
            trim: second_trim,
            name: format!("{} (2)", original.name),
            link_group_id: right_group.clone().or(original.link_group_id),
            ..original
        };
        clear_split_fade(&mut first, ["fadeOutMs", "fade_out_ms"]);
        clear_split_fade(&mut second, ["fadeInMs", "fade_in_ms"]);
        project.keyframes_by_clip.remove(&c.id);
        if let Some((left, right)) = split_tracks.remove(&c.id) {
            first.keyframe_ids = split_bag_key_ids(&left);
            second.keyframe_ids = split_bag_key_ids(&right);
            project.keyframes_by_clip.insert(first_id.clone(), left);
            project.keyframes_by_clip.insert(second_id.clone(), right);
        }
        project.clips.insert(first_id.clone(), first);
        project.clips.insert(second_id.clone(), second);
        if let Some(track) = project.tracks.get_mut(&c.track_id) {
            track.clip_ids.retain(|id| id != &c.id);
            track.clip_ids.push(first_id.clone());
            track.clip_ids.push(second_id.clone());
        }
        selection.push(first_id);
        selection.push(second_id);
    }
    apply_transition_actions(project, transition_plan);
    project.ui.selection = selection;
    true
}

pub(crate) fn merge_clips(project: &mut Project, clip_ids: Vec<String>) -> bool {
    if clip_ids.len() != 2 {
        return false;
    }
    let (Some(a), Some(b)) = (
        project.clips.get(&clip_ids[0]).cloned(),
        project.clips.get(&clip_ids[1]).cloned(),
    ) else {
        return false;
    };
    if a.track_id != b.track_id || a.clip_type != b.clip_type {
        return false;
    }
    let (first, second) = if a.display.from <= b.display.from {
        (a, b)
    } else {
        (b, a)
    };
    if first.display.to != second.display.from {
        return false;
    }
    if matches!(first.clip_type, ClipType::Video | ClipType::Audio)
        && (!first.applied_effects.is_empty() || !second.applied_effects.is_empty())
    {
        return false;
    }
    let Some(track) = project.tracks.get(&first.track_id).cloned() else {
        return false;
    };
    let mut originals = Vec::new();
    if first.is_merged {
        if let Some(data) = first.merged_clip_data.clone() {
            originals.extend(data);
        } else {
            originals.push(first.clone());
        }
    } else {
        originals.push(first.clone());
    }
    if second.is_merged {
        if let Some(data) = second.merged_clip_data.clone() {
            originals.extend(data);
        } else {
            originals.push(second.clone());
        }
    } else {
        originals.push(second.clone());
    }
    originals.sort_by(|a, b| {
        a.display
            .from
            .partial_cmp(&b.display.from)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let merged_id = uuid::Uuid::new_v4().to_string();
    // Plan the transition boundary remap BEFORE any mutation (fail-closed).
    let transition_plan = match plan_transition_actions(project, |id, role| {
        if id == first.id {
            match role {
                TransitionRole::Entrance => EndpointMap::Retarget(merged_id.clone()),
                TransitionRole::Exit => EndpointMap::Lost,
            }
        } else if id == second.id {
            match role {
                TransitionRole::Exit => EndpointMap::Retarget(merged_id.clone()),
                TransitionRole::Entrance => EndpointMap::Lost,
            }
        } else {
            EndpointMap::Identity
        }
    }) {
        Ok(p) => p,
        Err(TransitionRetargetError::Ambiguous { .. }) => return false,
    };
    // Merge the two adjacent clips' keyframe bags (second bag's times shift
    // by the first half's span) into the compound clip.
    let shift = second.display.from - first.display.from;
    let first_bag = project.keyframes_by_clip.remove(&first.id);
    let second_bag = project.keyframes_by_clip.remove(&second.id);
    let merged_bag = merge_keyframe_values(first_bag, second_bag, shift);
    let merged = Clip {
        id: merged_id.clone(),
        clip_type: first.clip_type.clone(),
        track_id: first.track_id.clone(),
        asset_id: first.asset_id.clone(),
        name: format!("{} + {}", first.name, second.name),
        display: TimeRange {
            from: first.display.from,
            to: second.display.to,
        },
        trim: TimeRange {
            from: first.trim.from,
            to: second.trim.to,
        },
        transform: first.transform.clone(),
        details: first.details.clone(),
        applied_effects: Vec::new(),
        effect_ids: Vec::new(),
        keyframe_ids: Vec::new(),
        metadata: first.metadata.clone(),
        link_group_id: first.link_group_id.clone(),
        is_rotoscope_subject: first.is_rotoscope_subject,
        rotoscope_source_track_id: first.rotoscope_source_track_id.clone(),
        rotoscope_matte_set_id: first.rotoscope_matte_set_id.clone(),
        rotoscope_matte_version: first.rotoscope_matte_version,
        rotoscope_matte_quality: first.rotoscope_matte_quality.clone(),
        label: Some("merged".to_string()),
        is_merged: true,
        merged_clip_data: Some(originals),
        source_fps: first.source_fps,
        source_duration: first.source_duration,
        insertion_in: first.insertion_in,
        insertion_out: first.insertion_out,
    };
    project.clips.remove(&first.id);
    project.clips.remove(&second.id);
    let mut new_clip_ids: Vec<String> = track
        .clip_ids
        .iter()
        .filter(|id| id.as_str() != first.id && id.as_str() != second.id)
        .cloned()
        .collect();
    let insert_idx = new_clip_ids
        .iter()
        .position(|id| {
            project
                .clips
                .get(id)
                .map(|c| c.display.from > merged.display.from)
                .unwrap_or(false)
        })
        .unwrap_or(new_clip_ids.len());
    new_clip_ids.insert(insert_idx, merged_id.clone());
    project.clips.insert(merged_id.clone(), merged);
    if let Some(t) = project.tracks.get_mut(&first.track_id) {
        t.clip_ids = new_clip_ids;
    }
    if let Some(bag) = merged_bag {
        project.keyframes_by_clip.insert(merged_id.clone(), bag);
    }
    apply_transition_actions(project, transition_plan);
    project.ui.selection = vec![merged_id];
    true
}

/// TS MOVE_CLIP moves only the named clip. Linked siblings are handled by
/// split/delete/trim paths, not by a same-delta move here.
pub(crate) fn move_clip(
    project: &mut Project,
    clip_id: &str,
    new_start: f64,
    new_track_id: Option<&str>,
) -> bool {
    let src = match project.clips.get(clip_id) {
        Some(c) => c.clone(),
        None => return false,
    };
    if let Some(target_id) = new_track_id {
        if target_id != src.track_id {
            let Some(target) = project.tracks.get(target_id) else {
                // A missing target lane must be refused. Trusting the id set the
                // clip's track_id to a lane that does not exist (an orphan the
                // TS mirror cannot even represent faithfully).
                return false;
            };
            if !validate_clip_move_to_track(&src.clip_type, &target.group) {
                return false;
            }
        }
    }
    let duration = src.display.to - src.display.from;
    let next_track_id = new_track_id.unwrap_or(src.track_id.as_str()).to_string();
    if let (Some(target_id), true) = (
        new_track_id,
        target_id_different(&src.track_id, new_track_id),
    ) {
        if let (Some(old), Some(new)) = (
            project.tracks.get(&src.track_id).cloned(),
            project.tracks.get(target_id).cloned(),
        ) {
            if let Some(t) = project.tracks.get_mut(&old.id) {
                t.clip_ids.retain(|id| id != clip_id);
            }
            if let Some(t) = project.tracks.get_mut(&new.id) {
                t.clip_ids.push(clip_id.to_string());
            }
        }
    }
    if let Some(c) = project.clips.get_mut(clip_id) {
        c.display.from = new_start;
        c.display.to = new_start + duration;
        c.track_id = next_track_id;
        true
    } else {
        false
    }
}
