//! FilmCraft-grade timeline edit algebra for Octavius.
//!
//! Provides Overwrite, Insert, Roll, Slip, Slide, and Rate-Stretch operations
//! with handle validation, linked-partner preservation, and sub-frame precision.

use crate::model::{Clip, Project, TimeRange};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

const DEFAULT_FRAME_MS: f64 = 33.333; // 1 frame @ 30fps default
const EPSILON_MS: f64 = 0.5;

/// Computes minimum clip duration in milliseconds based on the sequence frame rate.
#[inline]
pub fn sequence_min_clip_ms(project: &Project) -> f64 {
    let Some(sequence) = project.sequences.get(&project.root_sequence_id) else {
        return 1000.0 / 30.0;
    };
    if let Ok(context) = crate::time_context::TimeContext::for_sequence(sequence) {
        return context.frame_ms();
    }
    // Preserve the legacy fallback for malformed/ambiguous imported rates
    // until the timeline operation API can propagate a typed timebase error.
    if sequence.fps > 0.0 { 1000.0 / sequence.fps } else { DEFAULT_FRAME_MS }
}

/// Source offset in milliseconds at a given display timestamp.
///
/// Static rate follows the media evaluator's timeRemap and playbackRate contract.
#[inline]
pub fn source_at_ms(clip: &Clip, display_ms: f64) -> f64 {
    use crate::time_convert::{source_time_for_display, DisplayMs, SourceMs};
    let percent = clip.details.get("timeRemap").and_then(Value::as_f64).unwrap_or(100.0);
    let playback = clip.details.get("playbackRate").and_then(Value::as_f64).unwrap_or(1.0);
    if !percent.is_finite() || !playback.is_finite() { return f64::NAN; }
    let speed = ((percent / 100.0) * playback.max(0.0)).max(0.0625);
    let reverse = clip.details.get("reverse").and_then(|v| v.as_bool()) == Some(true);
    match source_time_for_display(
        DisplayMs(display_ms),
        DisplayMs(clip.display.from),
        SourceMs(clip.trim.from),
        SourceMs(clip.trim.to),
        speed,
        reverse,
    ) {
        Ok(mapped) => mapped.0,
        // Non-finite speed/source: there is no meaningful mapping.
        Err(_) => f64::NAN,
    }
}

/// Map a surviving display interval to an ordered source interval.
fn source_window_for_display(clip: &Clip, display: TimeRange) -> Result<TimeRange, String> {
    if !clip.trim.from.is_finite() || !clip.trim.to.is_finite() || clip.trim.to <= clip.trim.from {
        return Err(format!("Invalid source window for clip '{}'", clip.id));
    }
    let reverse = clip.details.get("reverse").and_then(Value::as_bool) == Some(true);
    let boundary = |time: f64| {
        if time <= clip.display.from {
            if reverse { clip.trim.to } else { clip.trim.from }
        } else if time >= clip.display.to {
            if reverse { clip.trim.from } else { clip.trim.to }
        } else {
            source_at_ms(clip, time).clamp(clip.trim.from, clip.trim.to)
        }
    };
    let first = boundary(display.from);
    let last = boundary(display.to);
    if !first.is_finite() || !last.is_finite() || first == last {
        return Err(format!("Cannot map overwrite source window for clip '{}'", clip.id));
    }
    Ok(TimeRange { from: first.min(last), to: first.max(last) })
}

/// Preserve the original outer fades on surviving pieces. A cut within an
/// envelope needs its original coordinates and cannot be represented by a
/// fresh fade duration, so reject it before applying any edits.
fn overwrite_piece_details(clip: &Clip, display: TimeRange) -> Result<Value, String> {
    let duration = clip.display.to - clip.display.from;
    let fade = |camel: &str, snake: &str| {
        clip.details.get(camel).or_else(|| clip.details.get(snake))
            .and_then(Value::as_f64).unwrap_or(0.0).max(0.0)
    };
    let fade_in = fade("fadeInMs", "fade_in_ms");
    let fade_out = fade("fadeOutMs", "fade_out_ms");
    for cut in [display.from - clip.display.from, display.to - clip.display.from] {
        if cut > 0.0 && cut < duration
            && ((cut < fade_in) || (cut > duration - fade_out))
        {
            return Err(format!("Overwrite cuts inside a fade for clip '{}'", clip.id));
        }
    }
    let mut details = clip.details.clone();
    if let Some(object) = details.as_object_mut() {
        if display.from > clip.display.from {
            for name in ["fadeInMs", "fade_in_ms"] {
                if let Some(value) = object.get_mut(name) { *value = Value::from(0); }
            }
        }
        if display.to < clip.display.to {
            for name in ["fadeOutMs", "fade_out_ms"] {
                if let Some(value) = object.get_mut(name) { *value = Value::from(0); }
            }
        }
    }
    Ok(details)
}

/// Animated speed requires curve integration and rebasing before partial overwrite.
fn validate_overwrite_speed(project: &Project, clip: &Clip) -> Result<(), String> {
    let animated = project.keyframes_by_clip.get(&clip.id)
        .and_then(|bag| bag.get("timeRemap"))
        .and_then(|track| track.get("keyframes"))
        .and_then(Value::as_array)
        .is_some_and(|keys| keys.len() > 1);
    if animated {
        return Err(format!("Partial overwrite of animated speed requires a rebased curve for clip '{}'", clip.id));
    }
    Ok(())
}

/// Partition an authoritative keyframe bag around an overwritten interval.
///
/// `head_end` and `tail_start` are clip-local milliseconds measured from the
/// ORIGINAL clip's `display.from` (ADR D-001). Keys at or before `head_end`
/// stay on the head piece with unchanged time and unchanged id; keys at or
/// after `tail_start` move to the generated tail piece, keeping their id but
/// rebasing time by `-tail_start` (the tail has a new local origin). Keys
/// strictly inside `(head_end, tail_start)` belong to the replaced media and
/// are dropped. `±INFINITY` disables one side (head-only / tail-only trim).
///
/// This is the single ownership rule for overwrite edits. `keyframes_by_clip`
/// is keyed by clip id, so a generated tail MUST receive an explicit copy —
/// cloning the `Clip` struct does not copy its animation bag.
fn partition_keyframes_around_overwrite(
    bag: Option<&Value>,
    head_end: f64,
    tail_start: f64,
) -> Result<(Option<Value>, Option<Value>), String> {
    let Some(bag) = bag else { return Ok((None, None)); };
    if bag.get("timeRemap").and_then(|t| t.get("keyframes"))
        .and_then(Value::as_array).is_some_and(|keys| !keys.is_empty())
    {
        return Err("Partial overwrite of animated speed requires a rebased curve".into());
    }
    let split = |time: f64| {
        crate::reducer::keyframes::partition_keyframe_value(bag, time, 0.0)
            .ok_or_else(|| "Unsupported or malformed animated curve; overwrite rejected".to_string())
    };
    let head = if head_end.is_finite() { Some(split(head_end)?.0) } else { None };
    let tail = if tail_start.is_finite() {
        let mut right = split(tail_start)?.1;
        // A key exactly at the tail boundary belongs to the surviving tail.
        // Retain its authored identity when no head owns that same key.
        if let (Some(original), Some(out)) = (bag.as_object(), right.as_object_mut()) {
            for (property, track) in out.iter_mut() {
                let authored = original.get(property).and_then(|t| t.get("keyframes"))
                    .and_then(Value::as_array).and_then(|keys| keys.iter().find(|key|
                        key.get("time").and_then(Value::as_f64) == Some(tail_start)));
                if let Some(id) = authored.and_then(|key| key.get("id")).cloned() {
                    if let Some(first) = track.get_mut("keyframes").and_then(Value::as_array_mut)
                        .and_then(|keys| keys.first_mut()).and_then(Value::as_object_mut)
                    {
                        first.insert("id".into(), id);
                    }
                }
            }
        }
        Some(right)
    } else { None };
    Ok((head, tail))
}

/// Key ids actually owned by a keyframe bag. `Clip.keyframe_ids` is a legacy
/// projection; after a partition it must name only the keys the piece owns.
fn key_ids_in_bag(bag: Option<&Value>) -> Vec<String> {
    let Some(obj) = bag.and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for track in obj.values() {
        let Some(keys) = track.get("keyframes").and_then(Value::as_array) else {
            continue;
        };
        for key in keys {
            if let Some(id) = key.get("id").and_then(Value::as_str) {
                ids.push(id.to_string());
            }
        }
    }
    ids
}

/// Overwrite edit: replaces whatever is under `clip.display` on `target_track_id`.
///
/// Implements standard NLE overwrite semantics:
/// - Any existing clip completely covered is deleted.
/// - Overlap on head -> shortens start and shifts `trim.from`.
/// - Overlap on tail -> shortens end and trims `trim.to`.
/// - Inside cut -> splits the existing clip in two (head + tail).
/// Linked companions sharing the exact display range are cut synchronously.
pub fn overwrite_clip(
    project: &mut Project,
    target_track_id: &str,
    clip: Clip,
) -> Result<Vec<String>, String> {
    let track = project
        .tracks
        .get(target_track_id)
        .ok_or_else(|| format!("Target track '{target_track_id}' not found"))?;
    if track.locked {
        return Err("Target track is locked".to_string());
    }

    let lane_start = clip.display.from;
    let lane_end = clip.display.to;
    if (lane_end - lane_start) <= EPSILON_MS {
        return Err("Clip duration is too small for overwrite".to_string());
    }
    // A-15: an id collision would leave the old clip's authoritative keyframe
    // bag attached to the replacement. Reject instead of inheriting animation.
    if project.clips.contains_key(&clip.id) {
        return Err(format!(
            "Overwrite clip id '{}' already exists — id reuse is not allowed",
            clip.id
        ));
    }

    let mut affected_ids = Vec::new();
    let mut to_delete = HashSet::new();
    let mut to_update: HashMap<String, (TimeRange, TimeRange)> = HashMap::new();
    let mut to_add: Vec<Clip> = Vec::new();
    // A-13: a linked group on the same track must be edited once. Without
    // this guard the peer's tail is generated twice, duplicating key ids.
    let mut handled: HashSet<String> = HashSet::new();
    // Planned keyframe-bag ownership changes, keyed by the clip id that will
    // own the bag after the edit. `None` removes a now-empty bag.
    let mut kf_plan: HashMap<String, Option<Value>> = HashMap::new();

    let existing_clips: Vec<Clip> = project
        .clips
        .values()
        .filter(|c| c.track_id == target_track_id && c.id != clip.id)
        .cloned()
        .collect();

    for neighbor in existing_clips {
        if handled.contains(&neighbor.id) {
            continue;
        }
        let n_start = neighbor.display.from;
        let n_end = neighbor.display.to;

        // No overlap
        if n_end <= lane_start + EPSILON_MS || n_start >= lane_end - EPSILON_MS {
            continue;
        }

        let link_peers: Vec<Clip> = if let Some(group) = &neighbor.link_group_id {
            project
                .clips
                .values()
                .filter(|c| {
                    c.id != neighbor.id
                        && c.link_group_id.as_deref() == Some(group.as_str())
                        && (c.display.from - neighbor.display.from).abs() < EPSILON_MS
                        && (c.display.to - neighbor.display.to).abs() < EPSILON_MS
                })
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        handled.insert(neighbor.id.clone());
        for peer in &link_peers {
            handled.insert(peer.id.clone());
        }

        let covers_head = lane_start <= n_start + EPSILON_MS;
        let covers_tail = lane_end >= n_end - EPSILON_MS;
        if !(covers_head && covers_tail) {
            validate_overwrite_speed(project, &neighbor)?;
            for peer in &link_peers { validate_overwrite_speed(project, peer)?; }
        }

        if covers_head && covers_tail {
            // Completely covered: delete neighbor and companions
            to_delete.insert(neighbor.id.clone());
            affected_ids.push(neighbor.id.clone());
            for peer in link_peers {
                to_delete.insert(peer.id.clone());
                affected_ids.push(peer.id.clone());
            }
        } else if covers_head {
            // Overlap on head: shorten neighbor's start
            let new_disp = TimeRange { from: lane_end, to: n_end };
            let new_trim = source_window_for_display(&neighbor, new_disp)?;
            to_update.insert(neighbor.id.clone(), (new_disp, new_trim));
            affected_ids.push(neighbor.id.clone());
            let (_, kept) = partition_keyframes_around_overwrite(
                project.keyframes_by_clip.get(&neighbor.id),
                f64::NEG_INFINITY,
                lane_end - n_start,
            )?;
            kf_plan.insert(neighbor.id.clone(), kept);
            for peer in link_peers {
                let p_trim = source_window_for_display(&peer, new_disp)?;
                to_update.insert(peer.id.clone(), (new_disp, p_trim));
                affected_ids.push(peer.id.clone());
                let (_, p_kept) = partition_keyframes_around_overwrite(
                    project.keyframes_by_clip.get(&peer.id),
                    f64::NEG_INFINITY,
                    lane_end - peer.display.from,
                )?;
                kf_plan.insert(peer.id.clone(), p_kept);
            }
        } else if covers_tail {
            // Overlap on tail: shorten neighbor's end
            let new_disp = TimeRange { from: n_start, to: lane_start };
            let new_trim = source_window_for_display(&neighbor, new_disp)?;
            to_update.insert(neighbor.id.clone(), (new_disp, new_trim));
            affected_ids.push(neighbor.id.clone());
            let (kept, _) = partition_keyframes_around_overwrite(
                project.keyframes_by_clip.get(&neighbor.id),
                lane_start - n_start,
                f64::INFINITY,
            )?;
            kf_plan.insert(neighbor.id.clone(), kept);
            for peer in link_peers {
                let p_trim = source_window_for_display(&peer, new_disp)?;
                to_update.insert(peer.id.clone(), (new_disp, p_trim));
                affected_ids.push(peer.id.clone());
                let (p_kept, _) = partition_keyframes_around_overwrite(
                    project.keyframes_by_clip.get(&peer.id),
                    lane_start - peer.display.from,
                    f64::INFINITY,
                )?;
                kf_plan.insert(peer.id.clone(), p_kept);
            }
        } else {
            // Dropped clip sits strictly inside neighbor: split in two
            let head_disp = TimeRange { from: n_start, to: lane_start };
            let head_trim = source_window_for_display(&neighbor, head_disp)?;
            to_update.insert(neighbor.id.clone(), (head_disp, head_trim));
            affected_ids.push(neighbor.id.clone());
            let (head_kf, tail_kf) = partition_keyframes_around_overwrite(
                project.keyframes_by_clip.get(&neighbor.id),
                lane_start - n_start,
                lane_end - n_start,
            )?;
            kf_plan.insert(neighbor.id.clone(), head_kf);

            let tail_disp = TimeRange { from: lane_end, to: n_end };
            let tail_trim = source_window_for_display(&neighbor, tail_disp)?;
            let mut tail_piece = neighbor.clone();
            tail_piece.id = format!("clip-{}", Uuid::new_v4());
            tail_piece.display = tail_disp;
            tail_piece.trim = tail_trim;
            tail_piece.details = overwrite_piece_details(&neighbor, tail_disp)?;
            affected_ids.push(tail_piece.id.clone());
            // The tail is a NEW clip id: copy and rebase its keyframe bag.
            kf_plan.insert(tail_piece.id.clone(), tail_kf);
            to_add.push(tail_piece);

            for peer in link_peers {
                let p_head_trim = source_window_for_display(&peer, head_disp)?;
                to_update.insert(peer.id.clone(), (head_disp, p_head_trim));
                affected_ids.push(peer.id.clone());
                let (p_head_kf, p_tail_kf) = partition_keyframes_around_overwrite(
                    project.keyframes_by_clip.get(&peer.id),
                    lane_start - peer.display.from,
                    lane_end - peer.display.from,
                )?;
                kf_plan.insert(peer.id.clone(), p_head_kf);

                let p_tail_trim = source_window_for_display(&peer, tail_disp)?;
                let mut p_tail = peer.clone();
                p_tail.id = format!("clip-{}", Uuid::new_v4());
                p_tail.display = tail_disp;
                p_tail.trim = p_tail_trim;
                p_tail.details = overwrite_piece_details(&peer, tail_disp)?;
                affected_ids.push(p_tail.id.clone());
                kf_plan.insert(p_tail.id.clone(), p_tail_kf);
                to_add.push(p_tail);
            }
        }
    }

    let mut details_plan = HashMap::new();
    for (id, (display, _)) in &to_update {
        let original = project.clips.get(id).ok_or_else(|| format!("Missing clip '{id}'"))?;
        details_plan.insert(id.clone(), overwrite_piece_details(original, *display)?);
    }

    // Apply deletions (compound: clip + dependent keyframe tracks atomically)
    let removed_for_delete: Vec<String> = to_delete
        .iter()
        .filter(|id| project.clips.get(*id).is_some())
        .cloned()
        .collect();
    crate::reducer::helpers::cascade_transitions_delete(project, removed_for_delete.clone());
    for id in &to_delete {
        if let Some(c) = project.clips.remove(id) {
            if let Some(t) = project.tracks.get_mut(&c.track_id) {
                t.clip_ids.retain(|cid| cid != id);
            }
        }
    }
    crate::reducer::helpers::cascade_keyframes_by_clip_delete(project, removed_for_delete);

    // Apply updates
    for (id, (disp, trim)) in to_update {
        if let Some(c) = project.clips.get_mut(&id) {
            c.display = disp;
            c.trim = trim;
            if let Some(details) = details_plan.remove(&id) { c.details = details; }
        }
    }

    // Apply additions
    for tail in to_add {
        let tid = tail.track_id.clone();
        let cid = tail.id.clone();
        project.clips.insert(cid.clone(), tail);
        if let Some(t) = project.tracks.get_mut(&tid) {
            t.clip_ids.push(cid);
        }
    }

    // Apply authoritative keyframe ownership. This runs after clip creation so
    // the generated tail id is already a real clip in the candidate project
    // before it receives an animation bag.
    for (id, bag) in kf_plan {
        // A-14: the legacy projection must name only the keys this piece owns
        // after partitioning. Clips whose bag was not touched keep theirs.
        let ids = key_ids_in_bag(bag.as_ref());
        if let Some(c) = project.clips.get_mut(&id) {
            c.keyframe_ids = ids;
        }
        match bag {
            Some(v) => {
                project.keyframes_by_clip.insert(id, v);
            }
            None => {
                project.keyframes_by_clip.remove(&id);
            }
        }
    }

    // Insert new clip
    let mut new_clip = clip;
    new_clip.track_id = target_track_id.to_string();
    let new_id = new_clip.id.clone();
    project.clips.insert(new_id.clone(), new_clip);
    if let Some(t) = project.tracks.get_mut(target_track_id) {
        t.clip_ids.push(new_id.clone());
    }
    affected_ids.push(new_id);

    Ok(affected_ids)
}

/// Overwrite resolve after a drag release: apply the standard overwrite
/// policy to the lanes the dropped clips land on.
///
/// The live drag deliberately ignores collision walls (a full track would
/// clamp the clip back to its origin and read as a dead drag — see the snap
/// engine's `allow_overlap`). The committed position can therefore overlap
/// neighbours. This command resolves those overlaps, per moved clip vs its
/// own lane:
///
///   - neighbour fully covered by the moved clip → delete it (link group
///     cascade included)
///   - overlap on the neighbour's head (it starts before the lane) →
///     shorten its end to the lane start
///   - overlap on the neighbour's tail (it ends after the lane) →
///     shorten its start to the lane end
///   - moved clip sits inside a longer neighbour → split the neighbour in
///     two; carved tails share ONE new link group id per split pair
///
/// Linked companions sharing the neighbour's exact display range are edited
/// with it. `moved_ids` is the whole placed link group and is excluded from
/// neighbour resolution (those clips are being placed, not overwritten).
/// Clips on other lanes are untouched.
///
/// Port of the TS `planOverwriteCommands` (`timeline/timeline-overwrite.ts`);
/// semantics matched 1:1, including the shared `rightGroupId` for carved
/// tails and the 0.5 ms epsilon.
pub fn resolve_overwrite_clips(
    project: &mut Project,
    moved_ids: &[String],
) -> Result<Vec<String>, String> {
    let eps = EPSILON_MS;
    let moved: HashSet<String> = moved_ids.iter().cloned().collect();
    let mut handled: HashSet<String> = HashSet::new();
    let mut affected: Vec<String> = Vec::new();
    let mut to_delete: HashSet<String> = HashSet::new();
    let mut to_update: HashMap<String, (TimeRange, TimeRange)> = HashMap::new();
    let mut to_add: Vec<Clip> = Vec::new();
    // A-01: the drag-release path owns the same authoritative keyframe bags
    // as `overwrite_clip`. Generated tails are new ids and need an explicit
    // copy; surviving pieces must not keep keys from the overwritten region.
    let mut kf_plan: HashMap<String, Option<Value>> = HashMap::new();

    for moved_id in moved_ids {
        let Some(moving) = project.clips.get(moved_id).cloned() else {
            continue;
        };
        if project
            .tracks
            .get(&moving.track_id)
            .is_some_and(|t| t.locked)
        {
            continue;
        }
        let lane_start = moving.display.from;
        let lane_end = moving.display.to;
        if (lane_end - lane_start) <= eps {
            continue;
        }

        let mut lane_neighbors: Vec<Clip> = project
            .clips
            .values()
            .filter(|c| c.track_id == moving.track_id)
            .cloned()
            .collect();
        lane_neighbors.sort_by(|a, b| {
            a.display
                .from
                .total_cmp(&b.display.from)
                .then_with(|| a.id.cmp(&b.id))
        });

        for neighbor in lane_neighbors {
            if moved.contains(&neighbor.id) || handled.contains(&neighbor.id) {
                continue;
            }
            let overlap_start = lane_start.max(neighbor.display.from);
            let overlap_end = lane_end.min(neighbor.display.to);
            if overlap_end - overlap_start <= eps {
                continue;
            }

            // Linked companions covering exactly the same display range
            // (extracted audio) get the same edit, matching `linkedPeers`.
            let link_peers: Vec<Clip> = neighbor
                .link_group_id
                .as_deref()
                .map(|group| {
                    project
                        .clips
                        .values()
                        .filter(|peer| {
                            peer.id != neighbor.id
                                && peer.link_group_id.as_deref() == Some(group)
                                && (peer.display.from - neighbor.display.from).abs() < eps
                                && (peer.display.to - neighbor.display.to).abs() < eps
                        })
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let group: Vec<Clip> = std::iter::once(neighbor.clone())
                .chain(link_peers)
                .collect();
            // Link-group content commands may cascade beyond equal display
            // ranges. A locked companion makes the entire overwrite invalid.
            let locked_link = neighbor.link_group_id.as_deref().is_some_and(|group_id| {
                project.clips.values().any(|member| {
                    member.link_group_id.as_deref() == Some(group_id)
                        && project.tracks.get(&member.track_id).is_some_and(|t| t.locked)
                })
            });
            if locked_link || project.tracks.get(&neighbor.track_id).is_some_and(|t| t.locked) {
                return Err("Overwrite requires editing a linked clip on a locked track".into());
            }
            for member in &group {
                handled.insert(member.id.clone());
            }

            let covers_whole = neighbor.display.from >= lane_start - eps
                && neighbor.display.to <= lane_end + eps;
            if covers_whole {
                for member in &group {
                    to_delete.insert(member.id.clone());
                    affected.push(member.id.clone());
                }
                continue;
            }

            let covers_head = neighbor.display.from < lane_start;
            let covers_tail = neighbor.display.to > lane_end;
            for member in &group { validate_overwrite_speed(project, member)?; }

            if covers_head && covers_tail {
                // Moved clip sits inside the neighbour: carve the tail out
                // as new pieces so the remainder stays linked as a pair.
                let right_group = format!("link-{}", Uuid::new_v4());
                for member in &group {
                    let (head_bag, tail_bag) = partition_keyframes_around_overwrite(
                        project.keyframes_by_clip.get(&member.id),
                        lane_start - member.display.from,
                        lane_end - member.display.from,
                    )?;
                    if lane_start - member.display.from > eps {
                        let new_disp = TimeRange {
                            from: member.display.from,
                            to: lane_start,
                        };
                        let new_trim = source_window_for_display(member, new_disp)?;
                        to_update.insert(member.id.clone(), (new_disp, new_trim));
                        affected.push(member.id.clone());
                        kf_plan.insert(member.id.clone(), head_bag);
                    } else {
                        // The head remnant is gone; its bag is cascaded with
                        // the deleted clip. The tail still takes `tail_bag`.
                        to_delete.insert(member.id.clone());
                        affected.push(member.id.clone());
                    }
                    if member.display.to - lane_end > eps {
                        let mut tail_piece = member.clone();
                        tail_piece.id = format!("clip-{}", Uuid::new_v4());
                        tail_piece.display = TimeRange {
                            from: lane_end,
                            to: member.display.to,
                        };
                        tail_piece.trim = source_window_for_display(member, tail_piece.display)?;
                        tail_piece.details = overwrite_piece_details(member, tail_piece.display)?;
                        tail_piece.link_group_id = if member.link_group_id.is_some() {
                            Some(right_group.clone())
                        } else {
                            None
                        };
                        kf_plan.insert(tail_piece.id.clone(), tail_bag);
                        to_add.push(tail_piece.clone());
                        affected.push(tail_piece.id.clone());
                    }
                }
                continue;
            }

            if covers_head {
                for member in &group {
                    let (kept, _) = partition_keyframes_around_overwrite(
                        project.keyframes_by_clip.get(&member.id),
                        lane_start - member.display.from,
                        f64::INFINITY,
                    )?;
                    let new_disp = TimeRange {
                        from: member.display.from,
                        to: lane_start,
                    };
                    let new_trim = source_window_for_display(member, new_disp)?;
                    to_update.insert(member.id.clone(), (new_disp, new_trim));
                    affected.push(member.id.clone());
                    kf_plan.insert(member.id.clone(), kept);
                }
                continue;
            }

            if covers_tail {
                for member in &group {
                    let (_, kept) = partition_keyframes_around_overwrite(
                        project.keyframes_by_clip.get(&member.id),
                        f64::NEG_INFINITY,
                        lane_end - member.display.from,
                    )?;
                    let new_disp = TimeRange {
                        from: lane_end,
                        to: member.display.to,
                    };
                    let new_trim = source_window_for_display(member, new_disp)?;
                    to_update.insert(member.id.clone(), (new_disp, new_trim));
                    affected.push(member.id.clone());
                    kf_plan.insert(member.id.clone(), kept);
                }
            }
        }
    }

    let mut details_plan = HashMap::new();
    for (id, (display, _)) in &to_update {
        let original = project.clips.get(id).ok_or_else(|| format!("Missing clip '{id}'"))?;
        details_plan.insert(id.clone(), overwrite_piece_details(original, *display)?);
    }

    // Apply deletions (compound: clip + dependent keyframe tracks atomically).
    let removed_for_delete: Vec<String> = to_delete
        .iter()
        .filter(|id| project.clips.get(*id).is_some())
        .cloned()
        .collect();
    crate::reducer::helpers::cascade_transitions_delete(project, removed_for_delete.clone());
    for id in &to_delete {
        if let Some(c) = project.clips.remove(id) {
            if let Some(t) = project.tracks.get_mut(&c.track_id) {
                t.clip_ids.retain(|cid| cid != id);
            }
        }
    }
    crate::reducer::helpers::cascade_keyframes_by_clip_delete(project, removed_for_delete);

    // Apply updates
    for (id, (disp, trim)) in to_update {
        if let Some(c) = project.clips.get_mut(&id) {
            c.display = disp;
            c.trim = trim;
            if let Some(details) = details_plan.remove(&id) { c.details = details; }
        }
    }

    // Apply additions (carved tails)
    for tail in to_add {
        let tid = tail.track_id.clone();
        let cid = tail.id.clone();
        project.clips.insert(cid.clone(), tail);
        if let Some(t) = project.tracks.get_mut(&tid) {
            t.clip_ids.push(cid);
        }
    }

    // Apply the same authoritative bag ownership rule as `overwrite_clip`.
    for (id, bag) in kf_plan {
        let ids = key_ids_in_bag(bag.as_ref());
        if let Some(c) = project.clips.get_mut(&id) {
            c.keyframe_ids = ids;
        }
        match bag {
            Some(v) => {
                project.keyframes_by_clip.insert(id, v);
            }
            None => {
                project.keyframes_by_clip.remove(&id);
            }
        }
    }

    Ok(affected)
}

/// Validate finite edit delta and clamp into `[min_delta, max_delta]` without panicking.
///
/// Invalid inputs (non-finite delta/bounds) or empty intervals (`min_delta > max_delta`,
/// e.g. a clip already shorter than `sequence_min_clip_ms`) return `Err` so `reducer::reduce`
/// declines the command without mutating project state or pushing a bogus undo entry.
/// Valid boundary clamps where `min_delta <= max_delta` still return `Ok(0.0)` via caller.
fn checked_clamp_edit_delta(
    delta_ms: f64,
    min_delta: f64,
    max_delta: f64,
    op_name: &str,
) -> Result<f64, String> {
    if !delta_ms.is_finite() {
        return Err(format!("{op_name} delta must be finite"));
    }
    if !min_delta.is_finite() || !max_delta.is_finite() {
        return Err(format!("{op_name} bounds must be finite"));
    }
    if min_delta > max_delta {
        return Err(format!(
            "{op_name} range is empty: clips are shorter than minimum duration (min_delta={min_delta}, max_delta={max_delta})"
        ));
    }
    Ok(delta_ms.clamp(min_delta, max_delta))
}

fn has_finite_clip_ranges(clip: &Clip) -> bool {
    clip.display.from.is_finite()
        && clip.display.to.is_finite()
        && clip.trim.from.is_finite()
        && clip.trim.to.is_finite()
}

/// Roll edit between two adjacent clips on the same track.
/// Moves cut point by `delta_ms` without changing overall track duration.
pub fn roll_edit(
    project: &mut Project,
    left_clip_id: &str,
    right_clip_id: &str,
    delta_ms: f64,
) -> Result<f64, String> {
    if !delta_ms.is_finite() {
        return Err("Roll edit delta must be finite".to_string());
    }
    let (left_clip, right_clip) = {
        let l = project.clips.get(left_clip_id).ok_or("Left clip not found")?.clone();
        let r = project.clips.get(right_clip_id).ok_or("Right clip not found")?.clone();
        (l, r)
    };

    if left_clip.track_id != right_clip.track_id {
        return Err("Clips must be on the same track for a roll edit".to_string());
    }
    if !has_finite_clip_ranges(&left_clip) || !has_finite_clip_ranges(&right_clip) {
        return Err("Clip ranges must be finite for a roll edit".to_string());
    }
    if (left_clip.display.to - right_clip.display.from).abs() > EPSILON_MS {
        return Err("Clips must be adjacent for a roll edit".to_string());
    }

    let left_dur = left_clip.display.to - left_clip.display.from;
    let right_dur = right_clip.display.to - right_clip.display.from;

    // Clamp delta without panicking when clips are shorter than `min_clip`.
    let min_clip = sequence_min_clip_ms(project);
    let min_delta = -(left_dur - min_clip);
    let max_delta = right_dur - min_clip;
    let clamped_delta = checked_clamp_edit_delta(delta_ms, min_delta, max_delta, "Roll edit")?;

    if clamped_delta.abs() < 1e-4 {
        return Ok(0.0);
    }

    // Update left clip
    if let Some(l) = project.clips.get_mut(left_clip_id) {
        l.display.to += clamped_delta;
        l.trim.to += clamped_delta;
    }

    // Update right clip
    if let Some(r) = project.clips.get_mut(right_clip_id) {
        r.display.from += clamped_delta;
        r.trim.from += clamped_delta;
    }

    Ok(clamped_delta)
}

/// Slip edit: shifts source media offset without altering timeline position or duration.
pub fn slip_edit(
    project: &mut Project,
    clip_id: &str,
    delta_media_ms: f64,
) -> Result<f64, String> {
    let clip = project.clips.get_mut(clip_id).ok_or("Clip not found")?;
    let dur = clip.trim.to - clip.trim.from;
    let max_source = clip
        .source_duration
        .map(|s| s * 1000.0)
        .unwrap_or(f64::MAX);

    let new_from = (clip.trim.from + delta_media_ms).clamp(0.0, (max_source - dur).max(0.0));
    let applied_delta = new_from - clip.trim.from;

    clip.trim.from = new_from;
    clip.trim.to = new_from + dur;

    Ok(applied_delta)
}

/// Slide edit: moves clip by `delta_ms` while extending previous clip and shortening next clip.
pub fn slide_edit(
    project: &mut Project,
    clip_id: &str,
    delta_ms: f64,
) -> Result<f64, String> {
    if !delta_ms.is_finite() {
        return Err("Slide edit delta must be finite".to_string());
    }
    let target = project.clips.get(clip_id).ok_or("Clip not found")?.clone();
    if !has_finite_clip_ranges(&target) {
        return Err("Target clip ranges must be finite for a slide edit".to_string());
    }
    let track = project.tracks.get(&target.track_id).ok_or("Track not found")?;

    let mut sorted_clips: Vec<Clip> = track
        .clip_ids
        .iter()
        .filter_map(|id| project.clips.get(id).cloned())
        .collect();
    if sorted_clips.iter().any(|c| !has_finite_clip_ranges(c)) {
        return Err("Track clip ranges must be finite for a slide edit".to_string());
    }
    sorted_clips.sort_by(|a, b| a.display.from.total_cmp(&b.display.from));

    let idx = sorted_clips
        .iter()
        .position(|c| c.id == target.id)
        .ok_or("Clip position in track not found")?;

    let prev = if idx > 0 { Some(&sorted_clips[idx - 1]) } else { None };
    let next = sorted_clips.get(idx + 1);

    let min_clip = sequence_min_clip_ms(project);
    let min_d = if let Some(p) = prev {
        -(p.display.to - p.display.from - min_clip)
    } else {
        -target.display.from
    };

    let max_d = if let Some(n) = next {
        n.display.to - n.display.from - min_clip
    } else {
        f64::MAX
    };

    let clamped = checked_clamp_edit_delta(delta_ms, min_d, max_d, "Slide edit")?;
    if clamped.abs() < 1e-4 {
        return Ok(0.0);
    }

    if let Some(p) = prev {
        if let Some(pc) = project.clips.get_mut(&p.id) {
            pc.display.to += clamped;
            pc.trim.to += clamped;
        }
    }

    if let Some(n) = next {
        if let Some(nc) = project.clips.get_mut(&n.id) {
            nc.display.from += clamped;
            nc.trim.from += clamped;
        }
    }

    if let Some(t) = project.clips.get_mut(clip_id) {
        t.display.from += clamped;
        t.display.to += clamped;
    }

    Ok(clamped)
}

#[cfg(test)]
#[path = "timeline_ops_tests.rs"]
mod tests;
