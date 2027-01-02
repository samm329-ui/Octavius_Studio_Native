#![allow(non_snake_case)]

use super::*;
use crate::commands::EditorCommand;
use crate::model::{CropSize, Position, Project, Sequence, Transition, TransitionHandles, UploadedFile};
use serde_json::{Map, Value};

/// A malformed authored track must never be silently replaced by a fresh
/// default on the next keyframe edit. New writes fail closed instead.
fn authored_keyframe_track_is_malformed(
    project: &Project,
    clip_id: &str,
    property: &str,
) -> bool {
    project
        .keyframes_by_clip
        .get(clip_id)
        .and_then(|entry| entry.get(property))
        .is_some_and(|raw| crate::keyframes::KeyframeTrack::from_json(property, raw).is_none())
}

/// Applies one command. Returns true if state changed.
/// Phase 4 D5: after any successful command, grow-only maintenance keeps
/// the persisted root duration >= content end (never shrinks).
pub fn reduce(project: &mut Project, cmd: EditorCommand) -> bool {
    let changed = reduce_inner(project, cmd);
    if changed {
        crate::reducer::helpers::grow_sequence_duration(project);
    }
    changed
}

fn reduce_inner(project: &mut Project, cmd: EditorCommand) -> bool {
    // Reject the entire command before changing any locked content.
    if locks::locked_content_target(project, &cmd).is_some() {
        return false;
    }
    match cmd {
        EditorCommand::LoadProject(_) => false, // full replace handled by loader
        EditorCommand::AddTrack { track } => {
            let Some(seq) = project.sequences.get_mut(&project.root_sequence_id) else {
                return false;
            };
            seq.track_ids.push(track.id.clone());
            project.tracks.insert(track.id.clone(), track);
            true
        }
        EditorCommand::RemoveTrack { trackId } => {
            let Some(track) = project.tracks.remove(&trackId) else {
                return false;
            };
            let doomed: Vec<String> = track.clip_ids.clone();
            for cid in &doomed {
                project.clips.remove(cid);
            }
            crate::reducer::helpers::cascade_keyframes_by_clip_delete(project, doomed.clone());
            crate::reducer::helpers::cascade_transitions_delete(project, doomed);
            if let Some(seq) = project.sequences.get_mut(&project.root_sequence_id) {
                seq.track_ids.retain(|t| t != &trackId);
            }
            // TRK-PAIR: clear the surviving partner's back-reference so no
            // stale paired_track_id dangles at a deleted track.
            for other in project.tracks.values_mut() {
                if other.paired_track_id.as_deref() == Some(trackId.as_str()) {
                    other.paired_track_id = None;
                }
            }
            true
        }
        EditorCommand::UpdateTrack {
            trackId,
            locked,
            muted,
            hidden,
            name,
            order,
            pairedTrackId,
            solo,
        } => {
            if let Some(t) = project.tracks.get_mut(&trackId) {
                if let Some(v) = locked {
                    t.locked = v;
                }
                if let Some(v) = muted {
                    t.muted = v;
                }
                if let Some(v) = hidden {
                    t.hidden = v;
                }
                if let Some(v) = name {
                    t.name = v;
                }
                if let Some(v) = order {
                    t.order = v;
                }
                if let Some(v) = pairedTrackId {
                    t.paired_track_id = Some(v);
                }
                if let Some(v) = solo {
                    t.solo = v;
                }
                true
            } else {
                false
            }
        }
        EditorCommand::SetTrackEffects {
            trackId,
            effects,
        } => {
            if let Some(t) = project.tracks.get_mut(&trackId) {
                t.applied_effects = effects;
                true
            } else {
                false
            }
        }
        EditorCommand::InsertTrackAbove { sourceTrackId } => {
            insert_track_at(project, &sourceTrackId, -1)
        }
        EditorCommand::InsertTrackBelow { sourceTrackId } => {
            insert_track_at(project, &sourceTrackId, 1)
        }
        EditorCommand::CloneClipToNewLane { clipId, position } => {
            clone_clip_to_new_lane(project, &clipId, &position)
        }
        EditorCommand::AddClip { clip, trackId } => {
            let tid = trackId.unwrap_or_else(|| clip.track_id.clone());
            let mut clip = clip;
            if clip.applied_effects.is_empty() && clip.details.get("appliedEffects").is_none() {
                clip.applied_effects = Vec::new();
            }
            clip.track_id = tid.clone();
            let id = clip.id.clone();
            let clip_end = {
                let Some(track) = project.tracks.get_mut(&tid) else {
                    return false;
                };
                track.clip_ids.push(id.clone());
                clip.display.to
            };
            if let Some(seq) = project.sequences.get_mut(&project.root_sequence_id) {
                seq.duration = seq.duration.max(clip_end);
            }
            project.clips.insert(id, clip);
            true
        }
        EditorCommand::OverwriteClip { clip, trackId } => {
            let tid = trackId.unwrap_or_else(|| clip.track_id.clone());
            let end = clip.display.to;
            match crate::timeline_ops::overwrite_clip(project, &tid, clip) {
                Ok(_) => {
                    if let Some(seq) = project.sequences.get_mut(&project.root_sequence_id) {
                        seq.duration = seq.duration.max(end);
                    }
                    true
                }
                Err(_) => false,
            }
        }
        EditorCommand::ResolveOverwrite { clipIds } => {
            // Drop-overwrite after a drag release. The moved clips were
            // already committed by the preceding MOVE_CLIP in the same batch;
            // this only resolves the neighbours now overlapping them.
            match crate::timeline_ops::resolve_overwrite_clips(project, &clipIds) {
                Ok(_) => {
                    let end = project
                        .clips
                        .values()
                        .map(|c| c.display.to)
                        .fold(0.0_f64, f64::max);
                    if let Some(seq) = project.sequences.get_mut(&project.root_sequence_id) {
                        seq.duration = seq.duration.max(end);
                    }
                    true
                }
                Err(_) => false,
            }
        }
        EditorCommand::RollClip {
            leftClipId,
            rightClipId,
            deltaMs,
        } => crate::timeline_ops::roll_edit(project, &leftClipId, &rightClipId, deltaMs).is_ok(),
        EditorCommand::SlipClip {
            clipId,
            deltaMediaMs,
        } => crate::timeline_ops::slip_edit(project, &clipId, deltaMediaMs).is_ok(),
        EditorCommand::SlideClip { clipId, deltaMs } => {
            crate::timeline_ops::slide_edit(project, &clipId, deltaMs).is_ok()
        }
        EditorCommand::DeleteClip { clipIds } => delete_clips_linked(project, clipIds),
        EditorCommand::ClearAll => {
            project.clips.clear();
            project.tracks.clear();
            project.transitions.clear();
            // Clear dependent keyframe tracks too — every clip dies.
            project.keyframes_by_clip.clear();
            // §1 #10 unification: TS clears the dead `markers` map while Rust
            // cleared only the live `timeline_markers` array. Clear BOTH so no
            // stale marker survives a clear-all on either side.
            project.timeline_markers.clear();
            project.markers.clear();
            project.ui.selection.clear();
            project.ui.playhead_time = 0.0;
            project.ui.is_playing = false;
            // The root sequence is structure, not content: emptying
            // `sequences` left `root_sequence_id` dangling, after which
            // ADD_TRACK was declined and SET_CANVAS/SET_FPS could not apply
            // (SET_FPS even reported success while changing nothing). Keep
            // the root sequence (settings survive) with no tracks, exactly
            // like the TS reducer.
            let root = project.root_sequence_id.clone();
            let mut kept = project
                .sequences
                .get(&root)
                .cloned()
                .unwrap_or_else(|| Sequence::empty(root.clone()));
            kept.track_ids.clear();
            project.sequences.clear();
            project.sequences.insert(root, kept);
            true
        }
        EditorCommand::SourceInsert { clips, atMs } => {
            crate::source_edit::insert_source_clips(project, &clips, atMs).is_ok()
        }
        EditorCommand::SourceOverwrite { clips } => {
            crate::source_edit::overwrite_source_clips(project, &clips).is_ok()
        }
        EditorCommand::SplitClip {
            clipId,
            splitTimeMs,
            temporaryIds,
        } => split_clip_with_temp_ids(project, &clipId, splitTimeMs, temporaryIds.as_ref()),
        EditorCommand::CloneClip { clipId } => clone_clip(project, &clipId),
        EditorCommand::LinkClips { clipIds } => {
            if clipIds.len() < 2 {
                return false;
            }
            let group = format!("link-{}", uuid::Uuid::new_v4());
            for id in &clipIds {
                if let Some(c) = project.clips.get_mut(id) {
                    c.link_group_id = Some(group.clone());
                }
            }
            true
        }
        EditorCommand::UnlinkClips { clipIds } => {
            for id in &clipIds {
                if let Some(c) = project.clips.get_mut(id) {
                    c.link_group_id = None;
                }
            }
            true
        }
        EditorCommand::MergeClips { clipIds } => merge_clips(project, clipIds),
        EditorCommand::UnmergeClip { clipId } => unmerge_clip(project, &clipId),
        EditorCommand::MoveClip {
            clipId,
            newStart,
            newTrackId,
        } => move_clip(project, &clipId, newStart, newTrackId.as_deref()),
        EditorCommand::MoveLinkedClips { clipId, newStart, newTrackId } => {
            if !newStart.is_finite() || newStart < 0.0 { return false; }
            let Some(source) = project.clips.get(&clipId).cloned() else { return false; };
            let ids = crate::reducer::get_linked_clip_ids(project, &clipId);
            let delta = newStart - source.display.from;
            if ids.iter().any(|id| project.clips.get(id).is_some_and(|c| c.display.from + delta < 0.0)) { return false; }
            let mut draft = project.clone();
            let target = newTrackId.as_deref().unwrap_or(&source.track_id);
            if !move_clip(&mut draft, &clipId, newStart, Some(target)) { return false; }
            for id in ids.iter().filter(|id| *id != &clipId) {
                let Some(partner) = draft.clips.get(id).cloned() else { continue; };
                let mut lane: Option<String> = None;
                if newTrackId.is_some() && target != source.track_id {
                    let source_group = draft.tracks.get(&source.track_id).map(|t| &t.group);
                    let target_group = draft.tracks.get(target).map(|t| &t.group);
                    let partner_group = draft.tracks.get(&partner.track_id).map(|t| &t.group);
                    let pair_needed = matches!((source_group, target_group, partner_group),
                        (Some(crate::model::TrackGroup::Video), Some(crate::model::TrackGroup::Video), Some(crate::model::TrackGroup::Audio)) |
                        (Some(crate::model::TrackGroup::Audio), Some(crate::model::TrackGroup::Audio), Some(crate::model::TrackGroup::Video)));
                    if pair_needed {
                        let group = draft.tracks[&partner.track_id].group.clone();
                        lane = draft.tracks.get(target).and_then(|t| t.paired_track_id.clone())
                            .filter(|id| draft.tracks.get(id).is_some_and(|t| t.group == group));
                        if lane.is_none() {
                            lane = draft.tracks.values().find(|t| t.group == group && t.paired_track_id.as_deref() == Some(target)).map(|t| t.id.clone());
                        }
                        if lane.is_none() {
                            let mut track = draft.tracks[&partner.track_id].clone();
                            track.id = uuid::Uuid::new_v4().to_string();
                            track.clip_ids.clear();
                            track.locked = false;
                            track.paired_track_id = Some(target.to_string());
                            track.order = draft.tracks.values().map(|t| t.order).max().unwrap_or(0) + 1;
                            let prefix = if group == crate::model::TrackGroup::Audio { "A" } else { "V" };
                            let mut n = 1;
                            while draft.tracks.values().any(|t| t.name == format!("{prefix}{n}")) { n += 1; }
                            track.name = format!("{prefix}{n}");
                            let id = track.id.clone();
                            draft.tracks.insert(id.clone(), track);
                            if let Some(t) = draft.tracks.get_mut(target) { t.paired_track_id = Some(id.clone()); }
                            if let Some(seq) = draft.sequences.get_mut(&draft.root_sequence_id) { seq.track_ids.push(id.clone()); }
                            lane = Some(id);
                        }
                    }
                }
                if lane.as_ref().and_then(|id| draft.tracks.get(id)).is_some_and(|t| t.locked)
                    || !move_clip(&mut draft, id, partner.display.from + delta, lane.as_deref()) { return false; }
            }
            *project = draft;
            true
        }
        EditorCommand::CloseGaps => {
            let mut gaps = Vec::new();
            for (id, track) in &project.tracks {
                if track.locked { continue; }
                let mut spans: Vec<_> = project.clips.values().filter(|c| &c.track_id == id)
                    .map(|c| (c.display.from, c.display.to)).collect();
                spans.sort_by(|a, b| a.0.total_cmp(&b.0));
                let mut end: Option<f64> = None;
                let mut regions = Vec::new();
                for (from, to) in spans {
                    if let Some(prev) = end {
                        if from > prev + 1.0 {
                            regions.push(crate::model::TimeRange { from: prev, to: from });
                        }
                    }
                    end = Some(end.map_or(to, |prev| prev.max(to)));
                }
                if !regions.is_empty() { gaps.push((id.clone(), regions)); }
            }
            gaps.sort_by(|a, b| a.0.cmp(&b.0));
            let mut draft = project.clone();
            let mut changed = false;
            for (id, regions) in gaps {
                changed |= crate::ripple_delete::apply_ripple_delete(&mut draft,
                    crate::ripple_delete::RippleOperation {
                        regions, scope: crate::commands::RippleScope::SelectedTracks { trackIds: vec![id] },
                        preserve_linked_sync: false,
                    });
            }
            if changed { *project = draft; }
            changed
        }
        EditorCommand::AddEditAll { timeMs } => {
            if !timeMs.is_finite() { return false; }
            let mut targets = Vec::new();
            let mut groups = std::collections::HashSet::new();
            let mut clips: Vec<_> = project.clips.values().collect();
            clips.sort_by(|a, b| a.id.cmp(&b.id));
            for c in clips {
                if !(c.display.from < timeMs && timeMs < c.display.to) { continue; }
                if project.tracks.get(&c.track_id).is_some_and(|t| t.locked) { continue; }
                if let Some(group) = &c.link_group_id {
                    if !groups.insert(group.clone()) { continue; }
                }
                targets.push(c.id.clone());
            }
            let mut draft = project.clone();
            let mut changed = false;
            for id in targets {
                changed |= reduce(&mut draft, EditorCommand::SplitClip {
                    clipId: id, splitTimeMs: timeMs, temporaryIds: None,
                });
            }
            if changed { *project = draft; }
            changed
        }
        EditorCommand::MakeSubclip { clipId, fromMs, toMs, name } => {
            let Some(src) = project.clips.get(&clipId).cloned() else { return false; };
            if !fromMs.is_finite() || !toMs.is_finite() || fromMs < src.display.from
                || toMs > src.display.to || toMs <= fromMs || name.trim().is_empty()
                || project.tracks.get(&src.track_id).is_none_or(|t| t.locked) { return false; }
            let mut start = src.display.to;
            let duration = toMs - fromMs;
            let mut siblings: Vec<_> = project.clips.values().filter(|c| c.track_id == src.track_id).collect();
            siblings.sort_by(|a, b| a.display.from.total_cmp(&b.display.from));
            for c in siblings {
                if start < c.display.to && start + duration > c.display.from { start = c.display.to; }
            }
            let rate = crate::reducer::clips::clip_source_rate(&src);
            let mut result = src.clone();
            result.id = uuid::Uuid::new_v4().to_string();
            result.name = name.trim().to_string();
            result.link_group_id = None;
            result.is_merged = false;
            result.keyframe_ids.clear();
            if crate::reducer::clips::clip_is_reversed(&src) {
                result.trim = crate::model::TimeRange {
                    from: src.trim.to - (toMs - src.display.from) * rate,
                    to: src.trim.to - (fromMs - src.display.from) * rate,
                };
            } else {
                result.trim = crate::model::TimeRange {
                    from: src.trim.from + (fromMs - src.display.from) * rate,
                    to: src.trim.from + (toMs - src.display.from) * rate,
                };
            }
            result.display = crate::model::TimeRange { from: start, to: start + duration };
            let track = result.track_id.clone();
            reduce(project, EditorCommand::AddClip { clip: result, trackId: Some(track) })
        }
        EditorCommand::ExtractAudio { clipId } => {
            let Some(src) = project.clips.get(&clipId).cloned() else { return false; };
            if src.clip_type != crate::model::ClipType::Video { return false; }
            let target = project.tracks.values().filter(|t|
                t.group == crate::model::TrackGroup::Audio && !t.locked)
                .min_by_key(|t| t.order).map(|t| t.id.clone());
            let Some(track) = target else { return false; };
            let group = src.link_group_id.clone().unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            let mut audio = src.clone();
            audio.id = uuid::Uuid::new_v4().to_string();
            audio.clip_type = crate::model::ClipType::Audio;
            audio.track_id = track.clone();
            audio.name = format!("{} (Audio)", src.name);
            audio.link_group_id = Some(group.clone());
            audio.applied_effects.clear();
            audio.effect_ids.clear();
            audio.keyframe_ids.clear();
            audio.details = serde_json::json!({"audioSourceType": "extracted", "volume": 100});
            for key in ["src", "nativePath", "srcObjectUrl"] {
                if let Some(value) = src.details.get(key) { audio.details[key] = value.clone(); }
            }
            if !reduce(project, EditorCommand::AddClip { clip: audio, trackId: Some(track) }) { return false; }
            if let Some(original) = project.clips.get_mut(&clipId) {
                original.link_group_id = Some(group);
                if original.details.is_object() { original.details["volume"] = Value::from(0); }
            }
            true
        }
        EditorCommand::InsertClipBlock { clips, atMs, durationMs } =>
            crate::source_edit::insert_clip_block(project, &clips, atMs, durationMs).is_ok(),
        EditorCommand::PasteInsert { .. } => false, // handled by Store clipboard
        EditorCommand::RegroupCaptions { clipIds, mode, linesPerCaption, wordWidths, spaceWidth, maxWidth } =>
            super::captions::regroup(project, &clipIds, &mode, linesPerCaption, wordWidths.as_deref(), spaceWidth, maxWidth),
        EditorCommand::SetSpeedRamp { clipId, mode, segments } =>
            super::automation::set_speed_ramp(project, &clipId, &mode, segments),
        EditorCommand::DuckAudio { musicTrackId, voiceTrackId, volumePercent, padMs, rampMs } =>
            super::automation::duck_audio(project, &musicTrackId, &voiceTrackId, volumePercent, padMs, rampMs),
        EditorCommand::EditKeyframe { clipId, property, keyframeId, timeMs, patch, defaultValue } => {
            if !project.clips.contains_key(&clipId) || authored_keyframe_track_is_malformed(project, &clipId, &property) { return false; }
            let mut track = read_keyframe_track(project, &clipId, &property);
            if let Some(v) = defaultValue.filter(|v| v.is_finite()) { track.default_value = v; }
            let id = if let Some(id) = keyframeId {
                if !track.keyframes.iter().any(|k| k.id == id) { return false; }
                if let Some(time) = timeMs {
                    if !time.is_finite() || time < 0.0 { return false; }
                    track = crate::keyframes::move_keyframe(track, &id, time);
                }
                id
            } else {
                let Some(time) = timeMs.filter(|v| v.is_finite() && *v >= 0.0) else { return false; };
                let Some(value) = patch.get("value").cloned() else { return false; };
                let interpolation = patch.get("interpolation").and_then(Value::as_str).unwrap_or("linear");
                if !crate::keyframes::is_known_interpolation(interpolation) { return false; }
                track = crate::keyframes::add_keyframe(track, time, value, interpolation);
                track.keyframes.iter().find(|k| k.time == time).unwrap().id.clone()
            };
            if let Some(v) = patch.get("value") { track = crate::keyframes::update_keyframe_value(track, &id, v.clone()); }
            if let Some(mode) = patch.get("interpolation").and_then(Value::as_str) {
                if !crate::keyframes::is_known_interpolation(mode) { return false; }
                track = crate::keyframes::update_interpolation(track, &id, mode);
            }
            for (key, side) in [("handleIn", "in"), ("handleOut", "out"), ("inHandle", "in"), ("outHandle", "out")] {
                if let Some(handle) = patch.get(key).and_then(|v| serde_json::from_value::<[f64; 2]>(v.clone()).ok()) {
                    if !handle.iter().all(|v| v.is_finite()) { return false; }
                    track = crate::keyframes::update_handle(track, &id, side, handle[0], handle[1]);
                }
            }
            for (key, incoming) in [("interpolationIn", true), ("interpolationOut", false), ("incomingInterpolation", true), ("outgoingInterpolation", false)] {
                if let Some(mode) = patch.get(key).and_then(Value::as_str) {
                    if !crate::keyframes::is_known_interpolation(mode) { return false; }
                    if let Some(k) = track.keyframes.iter_mut().find(|k| k.id == id) {
                        if incoming { k.incoming_interpolation = Some(mode.into()); }
                        else { k.outgoing_interpolation = Some(mode.into()); }
                    }
                }
            }
            if let Some(preset) = patch.get("presetRef") {
                let preset = if preset.is_null() { None } else {
                    let Ok(value) = serde_json::from_value::<crate::keyframes::EasingPresetRef>(preset.clone()) else { return false; };
                    Some(value)
                };
                track = crate::keyframes::update_preset(track, &id, preset);
            }
            write_keyframe_track(project, &clipId, &property, &track);
            true
        }
        EditorCommand::PasteKeyframeTrack { clipId, property, source, offsetMs } => {
            if !project.clips.contains_key(&clipId) || !offsetMs.is_finite() { return false; }
            let Some(mut track) = crate::keyframes::KeyframeTrack::from_json(&property, &source) else { return false; };
            let Some(start) = track.keyframes.iter().map(|k| k.time).reduce(f64::min) else { return false; };
            for key in &mut track.keyframes {
                key.id = uuid::Uuid::new_v4().to_string();
                key.time = (offsetMs.max(0.0) + key.time - start).round().max(0.0);
            }
            if authored_keyframe_track_is_malformed(project, &clipId, &property) { return false; }
            let mut target = read_keyframe_track(project, &clipId, &property);
            if target.keyframes.is_empty() {
                target = track;
                target.property = property.clone();
            } else {
                for key in track.keyframes {
                    target.keyframes.retain(|k| !crate::keyframes::same_key_time(k.time, key.time));
                    target.keyframes.push(key);
                }
                target.keyframes.sort_by(|a, b| a.time.total_cmp(&b.time));
            }
            write_keyframe_track(project, &clipId, &property, &target);
            true
        }
        EditorCommand::FitClipToCanvas { clipId, mode } => {
            let Some(canvas) = project.sequences.get(&project.root_sequence_id).map(|s| s.canvas) else { return false; };
            let Some(clip) = project.clips.get_mut(&clipId) else { return false; };
            let dimension = |key: &str, fallback: f64| clip.details.get(key)
                .and_then(Value::as_f64).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(fallback);
            let (w, h) = (dimension("width", 1920.0), dimension("height", 1080.0));
            let (cw, ch) = (if canvas.width > 0 { canvas.width as f64 } else { 1920.0 },
                            if canvas.height > 0 { canvas.height as f64 } else { 1080.0 });
            let scale = match mode.as_str() {
                "fit" => (cw / w).min(ch / h),
                "scale" | "fill" => (cw / w).max(ch / h),
                _ => return false,
            };
            clip.transform.scale_x = scale;
            clip.transform.scale_y = scale;
            clip.transform.x = if mode == "fill" { (cw - w * scale) / 2.0 } else { 0.0 };
            clip.transform.y = if mode == "fill" { (ch - h * scale) / 2.0 } else { 0.0 };
            true
        }
        EditorCommand::AutoCutSilence { clipId, regions } => {
            let Some(clip) = project.clips.get(&clipId) else { return false; };
            let duration = clip.display.to - clip.display.from;
            let mut ranges: Vec<_> = regions.into_iter()
                .filter(|r| r.from.is_finite() && r.to.is_finite())
                .map(|r| crate::model::TimeRange {
                    from: clip.display.from + r.from.max(0.0),
                    to: clip.display.from + r.to.min(duration),
                }).filter(|r| r.to > r.from).collect();
            if ranges.is_empty() { return false; }
            ranges.sort_by(|a,b| a.from.total_cmp(&b.from));
            let group = crate::reducer::get_linked_clip_ids(project, &clipId);
            let tracks: std::collections::HashSet<_> = group.iter()
                .filter_map(|id| project.clips.get(id).map(|c| c.track_id.clone())).collect();
            if tracks.iter().any(|id| project.tracks.get(id).is_none_or(|t| t.locked)) { return false; }
            let first = ranges[0].from;
            for other in project.clips.values() {
                if !tracks.contains(&other.track_id) || group.contains(&other.id) || other.display.to <= first { continue; }
                if ranges.iter().any(|r| other.display.from < r.to && other.display.to > r.from) { return false; }
                if other.link_group_id.is_some() && crate::reducer::get_linked_clip_ids(project, &other.id)
                    .iter().any(|id| project.clips.get(id).is_some_and(|c| !tracks.contains(&c.track_id))) { return false; }
            }
            crate::ripple_delete::apply_ripple_delete(project, crate::ripple_delete::RippleOperation {
                regions: ranges,
                scope: crate::commands::RippleScope::SelectedTracks { trackIds: tracks.into_iter().collect() },
                preserve_linked_sync: false,
            })
        }
        EditorCommand::ApplyClipAttributes { clipIds, source, flags, remove } => {
            let enabled = |key: &str| flags.get(key).and_then(Value::as_bool).unwrap_or(false);
            let mut transform = serde_json::Map::new();
            let source_transform = source.get("transform");
            if enabled("transform") {
                for key in ["x", "y", "scaleX", "scaleY", "rotate", "flipX", "flipY", "anchorX", "anchorY"] {
                    let default = match key {
                        "scaleX" | "scaleY" => Value::from(1),
                        "flipX" | "flipY" => Value::from(false),
                        "anchorX" | "anchorY" => continue,
                        _ => Value::from(0),
                    };
                    if remove { transform.insert(key.into(), default); }
                    else if let Some(v) = source_transform.and_then(|t| t.get(key)) { transform.insert(key.into(), v.clone()); }
                }
            }
            if enabled("opacity") {
                let value = if remove { None } else { source_transform.and_then(|t| t.get("opacity")) };
                transform.insert("opacity".into(), value.cloned().unwrap_or(Value::from(1)));
            }
            let patch: crate::commands::TransformPatch = serde_json::from_value(Value::Object(transform)).unwrap_or_default();
            let volume = source.get("details").and_then(|d| d.get("volume")).and_then(Value::as_f64);
            let effects = if enabled("effects") {
                if remove { Some(Vec::new()) } else {
                    source.get("appliedEffects").and_then(|v| serde_json::from_value::<Vec<crate::model::AppliedEffect>>(v.clone()).ok()).filter(|v| !v.is_empty())
                }
            } else { None };
            let label = source.get("label").and_then(Value::as_str).map(str::to_owned);
            let mut changed = false;
            let mut seen = std::collections::HashSet::new();
            for id in clipIds {
                if !seen.insert(id.clone()) { continue; }
                if !project.clips.contains_key(&id) { continue; }
                if enabled("transform") || enabled("opacity") || effects.is_some() {
                    changed |= reduce(project, EditorCommand::UpdateClip {
                        clipId: id.clone(), details: None, transform: Some(patch.clone()),
                        display: None, trim: None, name: None, appliedEffects: effects.clone(), assetId: None,
                    });
                }
                if enabled("label") && (remove || label.is_some()) {
                    changed |= reduce(project, EditorCommand::SetClipLabel { clipId: id.clone(), label: if remove { None } else { label.clone() } });
                }
                if enabled("volume") {
                    if let Some(v) = volume {
                        changed |= reduce(project, EditorCommand::UpdateClip {
                            clipId: id, details: Some(serde_json::json!({"volume": if remove { 100.0 } else { v }})),
                            transform: None, display: None, trim: None, name: None, appliedEffects: None, assetId: None,
                        });
                    }
                }
            }
            changed
        }
        EditorCommand::SetClipSpeed { clipIds, speed } => {
            if !speed.is_finite() { return false; }
            let speed = speed.clamp(1.0, 1000.0);
            let mut changed = false;
            let mut seen = std::collections::HashSet::new();
            for id in clipIds {
                if !seen.insert(id.clone()) { continue; }
                let Some(clip) = project.clips.get_mut(&id) else { continue; };
                let source_duration = clip.trim.to - clip.trim.from;
                let playback_rate = clip.details.get("playbackRate").and_then(Value::as_f64).unwrap_or(1.0);
                if source_duration <= 0.0 || !playback_rate.is_finite() { continue; }
                let rate = (speed / 100.0 * playback_rate.max(0.0)).max(0.0625);
                let duration = (source_duration / rate).round().max(1.0);
                let end = clip.display.from + duration;
                if clip.details.get("timeRemap").and_then(Value::as_f64) == Some(speed)
                    && clip.display.to == end { continue; }
                if !clip.details.is_object() { clip.details = Value::Object(Map::new()); }
                clip.details.as_object_mut().unwrap().insert("timeRemap".into(), Value::from(speed));
                clip.display.to = end;
                changed = true;
            }
            changed
        }
        EditorCommand::UpdateClip {
            clipId,
            details,
            transform,
            display,
            trim,
            name,
            appliedEffects,
            assetId,
        } => update_clip(
            project,
            &clipId,
            details.as_ref(),
            transform.as_ref(),
            display.as_ref(),
            trim.as_ref(),
            name.as_deref(),
            appliedEffects.as_ref(),
            assetId.as_deref(),
        ),
        // TS TRIM_CLIP: absolute display (+optional trim) replace.
        EditorCommand::TrimClip {
            clipId,
            display,
            trim,
        } => {
            let Some(c) = project.clips.get_mut(&clipId) else {
                return false;
            };
            c.display = display;
            if let Some(t) = trim {
                c.trim = t;
            }
            true
        }
        EditorCommand::TrimClipEdge {
            clipId,
            edge,
            newTrim,
            ripple,
            recovery,
        } => {
            let (next_clips, next_transitions, removed) =
                compute_trim_edge(project, &clipId, edge, newTrim, ripple, recovery);
            if next_clips.is_empty() && removed.is_empty() {
                return false;
            }
            for (id, c) in next_clips {
                project.clips.insert(id, c);
            }
            for (id, t) in next_transitions {
                project.transitions.insert(id, t);
            }
            for id in removed {
                project.transitions.remove(&id);
            }
            true
        }
        EditorCommand::ApplyEffect { clipId, effect } => {
            // Analysis tools and clip transforms have their own native paths.
            // They cannot be inserted into the audio effect chain.
            if crate::audio::is_audio_effect_kind(&effect.kind)
                && !crate::audio::is_audio_effect_chainable(&effect.kind)
            {
                return false;
            }
            let Some(c) = project.clips.get_mut(&clipId) else {
                return false;
            };
            if matches!(c.clip_type, crate::model::ClipType::Audio)
                && !crate::effects::is_known_chain_effect(&effect.kind)
            {
                return false;
            }
            if c.applied_effects.iter().any(|e| e.id == effect.id) {
                return false;
            }
            c.applied_effects.push(effect);
            true
        }
        EditorCommand::RemoveEffect { clipId, effectId } => {
            let Some(c) = project.clips.get_mut(&clipId) else {
                return false;
            };
            // A missing instance is a no-op, exactly like TS `REMOVE_EFFECT`
            // (reducer.ts:1387-1389): no new state means no undo entry.
            let before = c.applied_effects.len();
            crate::reducer::effects::sync_legacy_adjustment(c, &effectId, true);
            c.applied_effects.retain(|e| e.id != effectId);
            before != c.applied_effects.len()
        }
        EditorCommand::UpdateEffect {
            clipId,
            effectId,
            params,
        } => {
            if let Some(c) = project.clips.get_mut(&clipId) {
                if let Some(e) = c.applied_effects.iter_mut().find(|e| e.id == effectId) {
                    if crate::effects::validate_param_patch(&e.kind, &params).is_err() {
                        return false;
                    }
                    e.params = deep_merge_value(&e.params, &params);
                    crate::reducer::effects::sync_legacy_adjustment(c, &effectId, false);
                    true
                } else {
                    false
                }
            } else {
                false
            }
        }
        EditorCommand::UpdateEffectAt { clipId, effectId, params, keyframes } => {
            crate::reducer::effects::update_effect_at(project, &clipId, &effectId, &params, &keyframes)
        }
        EditorCommand::ToggleEffect {
            clipId,
            effectId,
            enabled,
        } => {
            if let Some(c) = project.clips.get_mut(&clipId) {
                if let Some(e) = c.applied_effects.iter_mut().find(|e| e.id == effectId) {
                    e.enabled = enabled;
                    true
                } else {
                    false
                }
            } else {
                false
            }
        }
        EditorCommand::MoveEffect { clipId, effectId, beforeEffectId } => {
            let Some(clip) = project.clips.get_mut(&clipId) else { return false; };
            let effects = &mut clip.applied_effects;
            let Some(from) = effects.iter().position(|effect| effect.id == effectId) else {
                return false;
            };
            if beforeEffectId.as_deref() == Some(effectId.as_str()) {
                return false;
            }
            let to = match beforeEffectId.as_deref() {
                Some(id) => match effects.iter().position(|effect| effect.id == id) {
                    Some(index) => if index > from { index - 1 } else { index },
                    None => return false,
                },
                None => effects.len() - 1,
            };
            if from == to { return false; }
            let effect = effects.remove(from);
            effects.insert(to, effect);
            true
        }
        EditorCommand::SetClipText { clipId, text } => {
            crate::reducer::text_edit::replace_clip_text(project, &clipId, &text)
        }
        EditorCommand::EditText { clipId, edit } => {
            crate::reducer::semantic_text::edit_text(project, &clipId, edit)
        }
        EditorCommand::SetAdjustment { clipId, key, value } => {
            crate::reducer::effects::set_adjustment(project, &clipId, &key, value)
        }
        EditorCommand::ApplyTransition {
            outgoingClipId,
            incomingClipId,
            kind,
            durationMs,
            transitionId,
            alignment,
            easing,
            params,
            reverse,
            placement,
        } => apply_transition(
            project,
            &outgoingClipId,
            incomingClipId.as_deref(),
            &kind,
            durationMs,
            transitionId.as_deref(),
            alignment,
            easing,
            params.as_ref(),
            reverse,
            placement,
        ),
        EditorCommand::RemoveTransition { transitionId } => {
            let Some(transition) = project.transitions.remove(&transitionId) else {
                return false;
            };
            if let Some(outgoing) = project.clips.get_mut(&transition.outgoing_clip_id) {
                if outgoing.details.get("transition").is_some() {
                    if !outgoing.details.is_object() {
                        outgoing.details = Value::Object(Map::new());
                    }
                    if let Some(obj) = outgoing.details.as_object_mut() {
                        obj.remove("transition");
                    }
                }
            }
            true
        }
        EditorCommand::UpdateTransition {
            transitionId,
            changes,
        } => {
            let Some(existing) = project.transitions.get(&transitionId).cloned() else {
                return false;
            };
            let merged = shallow_merge_value(
                &serde_json::to_value(&existing).unwrap_or(Value::Null),
                &changes,
            );
            let Ok(mut next) = serde_json::from_value::<Transition>(merged) else {
                return false;
            };
            // TS `UPDATE_TRANSITION` clamp parity (engine-core.ts:2396-2416):
            // a duration change must survive the SAME handle clamp and the
            // SAME minimum as `APPLY_TRANSITION`. Without this, resize/drag/
            // AI paths store `durationMs: 0` (or float dust, or more than the
            // handles allow) verbatim, and the native evaluator then reports
            // an unplayable zero-duration transition with zero handles —
            // present on the timeline, never rendered. TS rejects the whole
            // command in that case; so does this branch.
            if changes.get("durationMs").is_some_and(Value::is_number) {
                let Some(outgoing) = project.clips.get(existing.outgoing_clip_id.as_str()) else {
                    return false;
                };
                let incoming = existing
                    .incoming_clip_id
                    .as_deref()
                    .and_then(|id| project.clips.get(id));
                let left = available_outgoing_handle(outgoing);
                let right = incoming.map(available_incoming_handle).unwrap_or(0.0);
                let clip_duration = outgoing.display.to - outgoing.display.from;
                let requested = changes
                    .get("durationMs")
                    .and_then(Value::as_f64)
                    .unwrap_or(existing.duration_ms);
                // Clamp with the STORED placement (TS uses
                // `existing.placement`) and the RESULTING alignment
                // (`changes.alignment ?? existing.alignment`).
                let effective = clamp_transition_duration(
                    requested,
                    existing.placement,
                    next.alignment,
                    left,
                    right,
                    clip_duration,
                );
                if effective < MIN_TRANSITION_DURATION_MS {
                    return false;
                }
                next.duration_ms = effective;
                next.handles = TransitionHandles {
                    left_available_ms: left,
                    right_available_ms: right,
                    warning: requested > effective,
                };
            }
            if let Some(t) = project.transitions.get_mut(&transitionId) {
                *t = next;
                true
            } else {
                false
            }
        }
        EditorCommand::SetSelection { clipIds } => {
            project.ui.selection = clipIds;
            true
        }
        EditorCommand::SetPlayhead { timeMs } => {
            project.ui.playhead_time = clamp_playhead_to_content(project, timeMs);
            true
        }
        EditorCommand::SetPlaying { playing } => {
            project.ui.is_playing = playing;
            true
        }
        EditorCommand::SetPlaybackRate { rate } => {
            project.ui.playback_rate = rate.max(0.1).min(4.0);
            true
        }
        EditorCommand::SetMarkIn { timeMs } => {
            project.ui.mark_in = timeMs.map(|t| t.max(0.0));
            true
        }
        EditorCommand::SetMarkOut { timeMs } => {
            project.ui.mark_out = timeMs.map(|t| t.max(0.0));
            true
        }
        EditorCommand::ClearMarks => {
            project.ui.mark_in = None;
            project.ui.mark_out = None;
            true
        }
        EditorCommand::SetZoom { zoom } => {
            project.ui.zoom = zoom.max(0.00005);
            true
        }
        EditorCommand::SetScroll { scrollX, scrollY } => {
            if let Some(x) = scrollX {
                project.ui.scroll_x = x;
            }
            if let Some(y) = scrollY {
                project.ui.scroll_y = y;
            }
            true
        }
        EditorCommand::SetTool { tool } => {
            project.ui.active_tool = tool;
            true
        }
        EditorCommand::SetCanvas { width, height } => {
            // Phase 4 D2: validate before mutation (same limits as
            // `settings_validation`); invalid dims leave state untouched.
            if width == 0
                || height == 0
                || width > crate::settings_validation::MAX_CANVAS_SIDE
                || height > crate::settings_validation::MAX_CANVAS_SIDE
                || (width as u64) * (height as u64)
                    > crate::settings_validation::MAX_CANVAS_PIXELS
            {
                return false;
            }
            let Some(seq) = project.sequences.get_mut(&project.root_sequence_id) else {
                return false;
            };
            seq.canvas.width = width;
            seq.canvas.height = height;
            true
        }
        EditorCommand::SetFps { fps } => {
            // Phase 4 D1/D2/D11: joint boundary — validate, derive the exact
            // rational, write fps+timebase atomically. Invalid input is
            // rejected (state untouched), never clamped.
            if !fps.is_finite()
                || fps <= 0.0
                || fps > crate::settings_validation::MAX_FPS
            {
                return false;
            }
            let rate = crate::time::FrameRate::from_f64(fps);
            let (Ok(num), Ok(den)) = (u32::try_from(rate.num), u32::try_from(rate.den)) else {
                return false;
            };
            let Ok(timebase) = crate::timebase::SequenceTimebase::canonical(num, den) else {
                return false;
            };
            let Some(seq) = project.sequences.get_mut(&project.root_sequence_id) else {
                return false;
            };
            seq.fps = timebase.num as f64 / timebase.den as f64;
            seq.timebase = Some(timebase);
            true
        }
        EditorCommand::SetSequenceSettings {
            width,
            height,
            fps_num,
            fps_den,
            par_num,
            par_den,
        } => {
            // Phase 4 D2/D8: validate first (fail closed), then
            // gcd-canonicalize both rationals before writing.
            if crate::settings_validation::validate_sequence_settings(
                width, height, fps_num, fps_den, par_num, par_den,
            )
            .is_err()
            {
                return false;
            }
            let (Ok(fps_tb), Ok(par_tb)) = (
                crate::timebase::SequenceTimebase::canonical(fps_num, fps_den),
                crate::timebase::SequenceTimebase::canonical(par_num, par_den),
            ) else {
                return false;
            };
            let Some(seq) = project.sequences.get_mut(&project.root_sequence_id) else {
                return false;
            };
            seq.canvas.width = width;
            seq.canvas.height = height;
            seq.fps = fps_tb.num as f64 / fps_tb.den as f64;
            seq.timebase = Some(fps_tb);
            seq.pixel_aspect = Some(crate::model::PixelAspect {
                num: par_tb.num,
                den: par_tb.den,
            });
            true
        }
        EditorCommand::SetProjectName { name } => {
            let name = name.trim();
            if name.is_empty() {
                return false;
            }
            project.name = name.to_string();
            true
        }
        EditorCommand::SetClipLabel { clipId, label } => {
            let Some(c) = project.clips.get_mut(&clipId) else {
                return false;
            };
            c.label = label.filter(|s| !s.is_empty());
            true
        }
        EditorCommand::SetLayout(patch) => {
            apply_layout_patch(project, &patch);
            true
        }
        EditorCommand::SetGlobalGrading { enabled, params } => {
            if let Some(v) = enabled {
                project.global_grading.enabled = v;
            }
            if let Some(p) = params {
                if !p.is_null() {
                    project.global_grading.params =
                        deep_merge_value(&project.global_grading.params, &p);
                }
            }
            true
        }
        EditorCommand::SetProjectMasterVolume { volume } => {
            project.master_volume = volume.clamp(0.0, 4.0) as f32;
            true
        }
        EditorCommand::SetRotoscopePanelOpen { open } => {
            project.ui.rotoscope_panel_open = open;
            true
        }
        EditorCommand::SetRotoscopePanelPosition { x, y } => {
            project.ui.rotoscope_panel_position = Some(Position { x, y });
            true
        }
        EditorCommand::SetTextBehindRotoscope { enabled } => {
            project.ui.send_text_behind_rotoscope_subject = enabled;
            true
        }
        EditorCommand::SetClipRotoscopeFlags {
            clipId,
            isRotoscopeSubject,
            rotoscopeSourceTrackId,
            rotoscopeMatteSetId,
            rotoscopeMatteVersion,
            rotoscopeMatteQuality,
        } => {
            let Some(clip) = project.clips.get_mut(&clipId) else {
                return false;
            };
            if let Some(v) = isRotoscopeSubject {
                clip.is_rotoscope_subject = v.as_bool().unwrap_or(false);
            }
            if let Some(v) = rotoscopeSourceTrackId {
                clip.rotoscope_source_track_id = v.as_str().map(|s| s.to_string());
            }
            if let Some(v) = rotoscopeMatteSetId {
                clip.rotoscope_matte_set_id = v.as_str().map(|s| s.to_string());
            }
            if let Some(v) = rotoscopeMatteVersion {
                clip.rotoscope_matte_version = v.as_u64();
            }
            if let Some(v) = rotoscopeMatteQuality {
                clip.rotoscope_matte_quality = v.as_str().map(|s| s.to_string());
            }
            true
        }
        EditorCommand::SetAudioGraphPanelOpen { open } => {
            project.ui.audio_graph_panel_open = open;
            true
        }
        EditorCommand::SetAudioGraphPanelPosition { x, y } => {
            project.ui.audio_graph_panel_position = Some(Position { x, y });
            true
        }
        EditorCommand::SetCropTarget { target } => {
            project.ui.crop_target = target;
            true
        }
        EditorCommand::SetCropArea { area } => {
            project.ui.crop_area = area;
            true
        }
        EditorCommand::SetCropSrc { src } => {
            project.ui.crop_src = src;
            true
        }
        EditorCommand::SetCropElement { element } => {
            project.ui.crop_element = element;
            true
        }
        EditorCommand::SetCropState {
            fileLoading,
            step,
            scale,
            size,
        } => {
            if let Some(v) = fileLoading {
                project.ui.crop_file_loading = v;
            }
            if let Some(v) = step {
                project.ui.crop_step = v;
            }
            if let Some(v) = scale {
                project.ui.crop_scale = v;
            }
            if let Some(v) = size {
                project.ui.crop_size = v;
            }
            true
        }
        EditorCommand::ClearCrop => {
            project.ui.crop_target = None;
            project.ui.crop_area = [0.0, 0.0, 0.0, 0.0];
            project.ui.crop_src = String::new();
            project.ui.crop_element = None;
            project.ui.crop_file_loading = false;
            project.ui.crop_step = 0;
            project.ui.crop_scale = 1.0;
            project.ui.crop_size = CropSize {
                width: 0,
                height: 0,
            };
            true
        }
        EditorCommand::SetExportState {
            projectId,
            exporting,
            exportType,
            exportProgress,
            exportOutput,
            displayProgressModal,
            exportStage,
            exportDetail,
            exportElapsedMs,
            exportEstimatedMs,
            exportTotalFrames,
            exportCurrentFrame,
        } => {
            if let Some(v) = projectId {
                project.ui.project_id = v;
            }
            if let Some(v) = exporting {
                project.ui.exporting = v;
            }
            if let Some(v) = exportType {
                project.ui.export_type = v;
            }
            if let Some(v) = exportProgress {
                project.ui.export_progress = v;
            }
            if let Some(v) = exportOutput {
                project.ui.export_output = if v.is_null() { None } else { Some(v) };
            }
            if let Some(v) = displayProgressModal {
                project.ui.display_progress_modal = v;
            }
            if let Some(v) = exportStage {
                project.ui.export_stage = v;
            }
            if let Some(v) = exportDetail {
                project.ui.export_detail = v;
            }
            if let Some(v) = exportElapsedMs {
                project.ui.export_elapsed_ms = v as u64;
            }
            if let Some(v) = exportEstimatedMs {
                project.ui.export_estimated_ms = v as u64;
            }
            if let Some(v) = exportTotalFrames {
                project.ui.export_total_frames = v as u64;
            }
            if let Some(v) = exportCurrentFrame {
                project.ui.export_current_frame = v as u64;
            }
            true
        }
        EditorCommand::SetFolderState {
            valueFolder,
            folderVideos,
        } => {
            if let Some(v) = valueFolder {
                project.ui.value_folder = v;
            }
            if let Some(v) = folderVideos {
                project.ui.folder_videos = v;
            }
            true
        }
        EditorCommand::AddUpload { upload } => {
            project.uploads.insert(0, upload);
            true
        }
        EditorCommand::UpdateUpload { id, patch } => {
            let Some(u) = project.uploads.iter_mut().find(|u| u.id == id) else {
                return false;
            };
            let merged =
                shallow_merge_value(&serde_json::to_value(&*u).unwrap_or(Value::Null), &patch);
            // A patch that cannot deserialize or changes no field is not a
            // change: report false so Store::dispatch pushes no undo entry.
            let Ok(next) = serde_json::from_value::<UploadedFile>(merged) else {
                return false;
            };
            if next == *u {
                return false;
            }
            *u = next;
            true
        }
        EditorCommand::RemoveUpload { id } => {
            let before = project.uploads.len();
            project.uploads.retain(|u| u.id != id);
            before != project.uploads.len()
        }
        EditorCommand::ClearUploads => {
            project.uploads.clear();
            project.folders.clear();
            project.media_assets.clear();
            true
        }
        EditorCommand::AddFolder { folder } => {
            project.folders.push(folder);
            true
        }
        EditorCommand::RemoveFolder { id } => {
            project.folders.retain(|f| f.id != id);
            for u in project.uploads.iter_mut() {
                if u.folder_id.as_deref() == Some(id.as_str()) {
                    u.folder_id = None;
                }
            }
            true
        }
        EditorCommand::RenameFolder { id, name } => {
            let Some(f) = project.folders.iter_mut().find(|f| f.id == id) else {
                return false;
            };
            if f.name == name {
                return false;
            }
            f.name = name;
            true
        }
        EditorCommand::MoveFileToFolder { fileId, folderId } => {
            if let Some(u) = project.uploads.iter_mut().find(|u| u.id == fileId) {
                u.folder_id = folderId;
            }
            true
        }
        EditorCommand::AddMediaAsset { mut asset } => {
            // Idempotent by id + non-destructive merge (MEDIA-N1): if a partial
            // TS mirror re-registers an existing asset, preserve natively
            // populated fields (`probe`, `native_path`, `source_review`,
            // `content_hash`, `size_bytes`, `storage_mode`) when omitted.
            if let Some(existing) = project.media_assets.iter().find(|e| e.id == asset.id) {
                if asset.probe.is_none() {
                    asset.probe = existing.probe.clone();
                }
                if asset.native_path.is_none() {
                    asset.native_path = existing.native_path.clone();
                }
                if asset.source_review.is_none() {
                    asset.source_review = existing.source_review.clone();
                }
                if asset.content_hash.is_none() {
                    asset.content_hash = existing.content_hash.clone();
                }
                if asset.size_bytes.is_none() {
                    asset.size_bytes = existing.size_bytes;
                }
                if asset.storage_mode.is_none() {
                    asset.storage_mode = existing.storage_mode.clone();
                }
            }
            project
                .media_assets
                .retain(|existing| existing.id != asset.id);
            project.media_assets.insert(0, asset);
            true
        }
        EditorCommand::AttachProxy { assetId, proxy } => {
            let Some(asset) = project.media_assets.iter_mut().find(|a| a.id == assetId) else {
                return false;
            };
            // Replace, never duplicate: one asset carries at most one proxy.
            // An identical re-attach is a no-op so it cannot cost an undo entry.
            if asset.proxy.as_ref() == Some(&proxy) {
                return false;
            }
            asset.proxy = Some(proxy);
            true
        }
        EditorCommand::DetachProxy { assetId } => {
            let Some(asset) = project.media_assets.iter_mut().find(|a| a.id == assetId) else {
                return false;
            };
            asset.proxy.take().is_some()
        }
        EditorCommand::SetProxyActive { assetId, active } => {
            let Some(proxy) = project
                .media_assets
                .iter_mut()
                .find(|a| a.id == assetId)
                .and_then(|a| a.proxy.as_mut())
            else {
                return false;
            };
            if proxy.active == active {
                return false;
            }
            proxy.active = active;
            true
        }
        EditorCommand::UpdateMediaAssetSourceReview {
            assetId,
            sourceReview,
        } => {
            // Whole-object review checkpoint replace (Phase 2). Unknown
            // asset is a no-op (false) — never invent an asset record.
            match project.media_assets.iter_mut().find(|a| a.id == assetId) {
                Some(asset) => {
                    asset.source_review = sourceReview;
                    true
                }
                None => false,
            }
        }
        EditorCommand::SetUploadModal { show } => {
            project.show_upload_modal = show;
            true
        }
        EditorCommand::SetFonts { fonts } => {
            project.fonts = fonts;
            true
        }
        EditorCommand::SetKeyframeTrack {
            clipId,
            property,
            track,
        } => {
            // Never mint keyframe data for a clip that does not exist (the TS
            // mirror enforces the same rule), and never report a no-op write as
            // a change - that would cost an undo entry for nothing.
            if !valid_authored_track(project, &clipId, &property, &track) {
                false
            } else {
                let clip_entry = project
                    .keyframes_by_clip
                    .entry(clipId)
                    .or_insert(Value::Object(Map::new()));
                if !clip_entry.is_object() {
                    *clip_entry = Value::Object(Map::new());
                }
                match clip_entry.as_object_mut() {
                    Some(obj) if obj.get(&property) == Some(&track) => false,
                    Some(obj) => {
                        obj.insert(property, track);
                        true
                    }
                    None => false,
                }
            }
        }
        EditorCommand::RemoveKeyframeTrack { clipId, property } => {
            if let Some(entry) = project.keyframes_by_clip.get_mut(&clipId) {
                if let Some(obj) = entry.as_object_mut() {
                    obj.remove(&property);
                    return true;
                }
            }
            false
        }
        EditorCommand::SetKeyframeTracks { clipId, tracks } => {
            apply_keyframe_track_batch(project, &clipId, &tracks)
        }
        EditorCommand::RemoveKeyframeTracks {
            clipId,
            properties,
        } => remove_keyframe_track_batch(project, &clipId, &properties),
        EditorCommand::ClearKeyframesForClip { clipId } => {
            project.keyframes_by_clip.remove(&clipId).is_some()
        }
        EditorCommand::SetBackground { background } => {
            project.background = background;
            true
        }
        EditorCommand::SetViewTimeline { visible } => {
            project.view_timeline = visible;
            true
        }
        EditorCommand::AddMarker { marker } => {
            project.timeline_markers.push(marker);
            true
        }
        EditorCommand::RemoveMarker { id } => {
            let before = project.timeline_markers.len();
            project.timeline_markers.retain(|m| m.id != id);
            before != project.timeline_markers.len()
        }
        EditorCommand::UpdateMarker { id, updates } => {
            let Some(m) = project.timeline_markers.iter_mut().find(|m| m.id == id) else {
                return false;
            };
            let (Some(current), Some(patch)) = (
                serde_json::to_value(&*m)
                    .ok()
                    .and_then(|v| v.as_object().cloned()),
                updates.as_object().cloned(),
            ) else {
                return false;
            };
            let mut next = current;
            for (k, v) in patch {
                next.insert(k, v);
            }
            let Ok(updated) = serde_json::from_value::<crate::model::TimelineMarker>(Value::Object(next))
            else {
                return false;
            };
            if updated == *m {
                return false;
            }
            *m = updated;
            true
        }
        EditorCommand::MoveMarker { id, timeMs } => {
            if let Some(m) = project.timeline_markers.iter_mut().find(|m| m.id == id) {
                m.time_ms = timeMs;
            }
            true
        }
        EditorCommand::ClearMarkers => {
            project.timeline_markers.clear();
            true
        }
        EditorCommand::AddSourceMarker { marker } => {
            project.source_markers.push(marker);
            true
        }
        EditorCommand::RemoveSourceMarker { id } => {
            let before = project.source_markers.len();
            project.source_markers.retain(|m| m.id != id);
            before != project.source_markers.len()
        }
        EditorCommand::UpdateSourceMarker { id, updates } => {
            if let Some(m) = project.source_markers.iter_mut().find(|m| m.id == id) {
                if let (Some(current), Some(patch)) = (
                    serde_json::to_value(&*m)
                        .ok()
                        .and_then(|v| v.as_object().cloned()),
                    updates.as_object().cloned(),
                ) {
                    let mut next = current;
                    for (k, v) in patch {
                        next.insert(k, v);
                    }
                    if let Ok(updated) = serde_json::from_value(Value::Object(next)) {
                        *m = updated;
                    }
                }
            }
            true
        }
        EditorCommand::ApplySegmentCache {
            clipIds,
            cacheId,
            compositionHash,
        } => {
            for clip_id in clipIds {
                if let Some(c) = project.clips.get_mut(&clip_id) {
                    set_clip_detail(c, "previewCacheId", Value::String(cacheId.clone()));
                    set_clip_detail(c, "segmentHash", Value::String(compositionHash.clone()));
                }
            }
            true
        }
        EditorCommand::InvalidateSegmentCache { clipIds } => {
            for clip_id in clipIds {
                if let Some(c) = project.clips.get_mut(&clip_id) {
                    set_clip_detail(c, "previewCacheId", Value::Null);
                    set_clip_detail(c, "segmentHash", Value::Null);
                }
            }
            true
        }
        EditorCommand::SetGuides {
            visible,
            composition,
            aspectRatio,
            safeZone,
            customOverlay,
        } => {
            let mut next = project.ui.guides.as_object().cloned().unwrap_or_default();
            if let Some(v) = visible {
                next.insert("visible".into(), Value::Bool(v));
            }
            merge_partial_object(&mut next, "composition", composition);
            merge_partial_object(&mut next, "aspectRatio", aspectRatio);
            if let Some(safe) = safeZone {
                let mut current_safe = next
                    .get("safeZone")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                for (k, v) in safe.as_object().cloned().unwrap_or_default() {
                    if k != "visibleKinds" {
                        current_safe.insert(k, v);
                    } else {
                        let mut kinds = current_safe
                            .get("visibleKinds")
                            .and_then(Value::as_object)
                            .cloned()
                            .unwrap_or_default();
                        for (kk, vv) in v.as_object().cloned().unwrap_or_default() {
                            kinds.insert(kk, vv);
                        }
                        current_safe.insert("visibleKinds".into(), Value::Object(kinds));
                    }
                }
                next.insert("safeZone".into(), Value::Object(current_safe));
            }
            merge_partial_object(&mut next, "customOverlay", customOverlay);
            project.ui.guides = Value::Object(next);
            true
        }
        EditorCommand::RippleDelete {
            regions,
            scope,
            preserveLinkedSync,
        } => crate::ripple_delete::apply_ripple_delete(
            project,
            crate::ripple_delete::RippleOperation {
                regions,
                scope,
                preserve_linked_sync: preserveLinkedSync,
            },
        ),
        // -------------------------------------------------------------------
        // §10.1 MISSING WIRE COMMANDS (2026-09-18)
        // -------------------------------------------------------------------
        //
        // Store-local commands: their buffers live on `Store`, not in project
        // state (TS keeps `clip-clipboard.ts` module-level and the effect
        // clipboard in a hook), so the reducer cannot own them. `Store::dispatch`
        // intercepts these before the history path; the arms exist only so the
        // match stays exhaustive and so a direct `reduce()` call is a safe no-op.
        EditorCommand::CopySelection { .. }
        | EditorCommand::PasteAtPlayhead { .. }
        | EditorCommand::CutSelection { .. }
        | EditorCommand::EffectCopy { .. }
        | EditorCommand::EffectCopyAll { .. }
        | EditorCommand::EffectPaste { .. } => false,
        EditorCommand::KeyframeAdd {
            clipId,
            property,
            timeMs,
            value,
            interpolation,
            keyframeId,
        } => {
            if !project.clips.contains_key(&clipId)
                || !timeMs.is_finite() || timeMs < 0.0 || value.is_null()
                || authored_keyframe_track_is_malformed(project, &clipId, &property)
            {
                return false;
            }
            if let Some(mode) = interpolation.as_deref() {
                if !crate::keyframes::is_known_interpolation(mode) {
                    return false;
                }
            }
            let track = read_keyframe_track(project, &clipId, &property);
            let mut next = crate::keyframes::add_keyframe(
                track,
                timeMs,
                value,
                interpolation.as_deref().unwrap_or("linear"),
            );
            if !valid_authored_track(project, &clipId, &property, &next.to_json()) {
                return false;
            }
            // Deterministic-id override: TS generates the id internally, but the
            // native editor needs addressable keys for follow-up edits + tests.
            if let Some(id) = keyframeId {
                if let Some(k) = next.keyframes.iter_mut().find(|k| k.time == timeMs) {
                    k.id = id;
                }
            }
            write_keyframe_track(project, &clipId, &property, &next);
            true
        }
        EditorCommand::KeyframeUpdate {
            clipId,
            property,
            keyframeId,
            value,
            interpolation,
        } => {
            if !project.clips.contains_key(&clipId)
                || authored_keyframe_track_is_malformed(project, &clipId, &property)
                || (value.is_none() && interpolation.is_none())
            {
                return false;
            }
            if let Some(mode) = interpolation.as_deref() {
                if !crate::keyframes::is_known_interpolation(mode) {
                    return false;
                }
            }
            let track = read_keyframe_track(project, &clipId, &property);
            if !track.keyframes.iter().any(|k| k.id == keyframeId) {
                return false;
            }
            let mut next = track;
            if let Some(v) = value {
                next = crate::keyframes::update_keyframe_value(next, &keyframeId, v);
            }
            if let Some(i) = interpolation {
                next = crate::keyframes::update_interpolation(next, &keyframeId, &i);
            }
            if !valid_authored_track(project, &clipId, &property, &next.to_json()) {
                return false;
            }
            write_keyframe_track(project, &clipId, &property, &next);
            true
        }
        EditorCommand::KeyframeRemove {
            clipId,
            property,
            keyframeId,
        } => {
            if !project.clips.contains_key(&clipId)
                || authored_keyframe_track_is_malformed(project, &clipId, &property)
            {
                return false;
            }
            let track = read_keyframe_track(project, &clipId, &property);
            if !track.keyframes.iter().any(|k| k.id == keyframeId) {
                return false;
            }
            let next = crate::keyframes::remove_keyframe(track, &keyframeId);
            write_keyframe_track(project, &clipId, &property, &next);
            true
        }
        EditorCommand::KeyframeMove {
            clipId,
            property,
            keyframeId,
            timeMs,
        } => {
            if !timeMs.is_finite() || timeMs < 0.0 || !project.clips.contains_key(&clipId)
                || authored_keyframe_track_is_malformed(project, &clipId, &property)
            {
                return false;
            }
            let track = read_keyframe_track(project, &clipId, &property);
            if !track.keyframes.iter().any(|k| k.id == keyframeId) {
                return false;
            }
            let next = crate::keyframes::move_keyframe(track, &keyframeId, timeMs);
            if !valid_authored_track(project, &clipId, &property, &next.to_json()) {
                return false;
            }
            write_keyframe_track(project, &clipId, &property, &next);
            true
        }
        EditorCommand::MaskAdd {
            clipId,
            mask,
            effectId,
        } => {
            let Some((elem_w, elem_h)) = mask_element_size(project, &clipId) else {
                return false;
            };
            let Some(clip) = project.clips.get_mut(&clipId) else {
                return false;
            };
            match effectId {
                Some(eid) => match clip.applied_effects.iter_mut().find(|e| e.id == eid) {
                    Some(effect) => crate::masks::mask_bag_add(
                        &mut effect.params,
                        "effectMasks",
                        &mask,
                        elem_w,
                        elem_h,
                    ),
                    None => false,
                },
                None => {
                    if !clip.details.is_object() {
                        clip.details = Value::Object(Map::new());
                    }
                    crate::masks::mask_bag_add(&mut clip.details, "masks", &mask, elem_w, elem_h)
                }
            }
        }
        EditorCommand::MaskUpdate {
            clipId,
            maskId,
            mask,
            effectId,
        } => {
            let Some((elem_w, elem_h)) = mask_element_size(project, &clipId) else {
                return false;
            };
            let Some(clip) = project.clips.get_mut(&clipId) else {
                return false;
            };
            // Editing a shared-asset binding edits the asset: every referencing
            // effect sees the same revision (never a silent private fork).
            if let Some(asset_id) =
                crate::mask_assets::bound_asset_id(clip, effectId.as_deref(), &maskId)
            {
                let patch = serde_json::json!({ "mask": mask });
                return crate::mask_assets::update(clip, &asset_id, &patch, elem_w, elem_h);
            }
            match effectId {
                Some(eid) => match clip.applied_effects.iter_mut().find(|e| e.id == eid) {
                    Some(effect) => crate::masks::mask_bag_update(
                        &mut effect.params,
                        "effectMasks",
                        &maskId,
                        &mask,
                        elem_w,
                        elem_h,
                    ),
                    None => false,
                },
                None => {
                    if !clip.details.is_object() {
                        clip.details = Value::Object(Map::new());
                    }
                    crate::masks::mask_bag_update(
                        &mut clip.details,
                        "masks",
                        &maskId,
                        &mask,
                        elem_w,
                        elem_h,
                    )
                }
            }
        }
        EditorCommand::MaskRemove {
            clipId,
            maskId,
            effectId,
        } => {
            let Some(clip) = project.clips.get_mut(&clipId) else {
                return false;
            };
            // Removing a shared binding only unlinks it: the asset and every
            // other effect's binding survive (explicit MASK_ASSET_DELETE owns
            // the reference-confirmation policy).
            if let Some(asset_id) =
                crate::mask_assets::bound_asset_id(clip, effectId.as_deref(), &maskId)
            {
                return crate::mask_assets::unlink(clip, &asset_id, effectId.as_deref());
            }
            match effectId {
                Some(eid) => match clip.applied_effects.iter_mut().find(|e| e.id == eid) {
                    Some(effect) => {
                        crate::masks::mask_bag_remove(&mut effect.params, "effectMasks", &maskId)
                    }
                    None => false,
                },
                None => crate::masks::mask_bag_remove(&mut clip.details, "masks", &maskId),
            }
        }
        EditorCommand::MaskAssetCreate {
            clipId,
            asset,
            effectId,
        } => {
            let Some((elem_w, elem_h)) = mask_element_size(project, &clipId) else {
                return false;
            };
            let Some(clip) = project.clips.get_mut(&clipId) else {
                return false;
            };
            crate::mask_assets::create(clip, &asset, effectId.as_deref(), elem_w, elem_h)
        }
        EditorCommand::MaskAssetUpdate {
            clipId,
            assetId,
            patch,
        } => {
            let Some((elem_w, elem_h)) = mask_element_size(project, &clipId) else {
                return false;
            };
            let Some(clip) = project.clips.get_mut(&clipId) else {
                return false;
            };
            crate::mask_assets::update(clip, &assetId, &patch, elem_w, elem_h)
        }
        EditorCommand::MaskAssetDelete {
            clipId,
            assetId,
            force,
        } => {
            let Some(clip) = project.clips.get_mut(&clipId) else {
                return false;
            };
            crate::mask_assets::delete(clip, &assetId, force)
        }
        EditorCommand::MaskAssetDuplicate {
            clipId,
            assetId,
            newAssetId,
            effectId,
        } => {
            let Some((elem_w, elem_h)) = mask_element_size(project, &clipId) else {
                return false;
            };
            let Some(clip) = project.clips.get_mut(&clipId) else {
                return false;
            };
            crate::mask_assets::duplicate(
                clip,
                &assetId,
                &newAssetId,
                effectId.as_deref(),
                elem_w,
                elem_h,
            )
        }
        EditorCommand::MaskAssetLink {
            clipId,
            assetId,
            effectId,
        } => {
            let Some((elem_w, elem_h)) = mask_element_size(project, &clipId) else {
                return false;
            };
            let Some(clip) = project.clips.get_mut(&clipId) else {
                return false;
            };
            crate::mask_assets::link(clip, &assetId, effectId.as_deref(), elem_w, elem_h)
        }
        EditorCommand::MaskAssetUnlink {
            clipId,
            assetId,
            effectId,
        } => {
            let Some(clip) = project.clips.get_mut(&clipId) else {
                return false;
            };
            crate::mask_assets::unlink(clip, &assetId, effectId.as_deref())
        }
        EditorCommand::ShapeAdd { clip, trackId } => {
            // Guard: this path exists precisely so the rectangle tool emits a
            // REAL Shape clip; anything else must go through ADD_CLIP.
            if clip.clip_type != crate::model::ClipType::Shape {
                return false;
            }
            let tid = trackId.clone().unwrap_or_else(|| clip.track_id.clone());
            let Some(track) = project.tracks.get_mut(&tid) else {
                return false;
            };
            let mut shape = clip;
            shape.track_id = tid.clone();
            // Ensure the fields `render_shape` reads are present, so a shape
            // created from a sparse payload still paints.
            if !shape.details.is_object() {
                shape.details = Value::Object(Map::new());
            }
            if let Some(obj) = shape.details.as_object_mut() {
                obj.entry("backgroundColor".to_string())
                    .or_insert_with(|| Value::String("#808080".into()));
                obj.entry("borderRadius".to_string())
                    .or_insert_with(|| Value::from(0.0));
                obj.entry("width".to_string())
                    .or_insert_with(|| Value::from(100.0));
                obj.entry("height".to_string())
                    .or_insert_with(|| Value::from(100.0));
            }
            let id = shape.id.clone();
            project.clips.insert(id.clone(), shape);
            track.clip_ids.push(id);
            true
        }
        EditorCommand::Undo | EditorCommand::Redo => false, // history.rs owns these
    }
}

#[cfg(test)]
mod clear_all_invariant_tests {
    use super::*;
    use crate::commands::EditorCommand;
    use crate::model::create_empty_project;

    #[test]
    fn clear_all_keeps_the_root_sequence_configurable() {
        let mut project = create_empty_project("clear-all-invariant");
        let root = project.root_sequence_id.clone();

        assert!(reduce(&mut project, EditorCommand::ClearAll));
        let seq = project
            .sequences
            .get(&root)
            .expect("the root sequence must survive ClearAll");
        assert!(seq.track_ids.is_empty());

        // These could not apply after ClearAll emptied `sequences`.
        assert!(reduce(&mut project, EditorCommand::SetFps { fps: 24.0 }));
        assert_eq!(project.sequences[&root].fps, 24.0);
        assert!(reduce(
            &mut project,
            EditorCommand::SetCanvas { width: 640, height: 480 }
        ));
        assert_eq!(project.sequences[&root].canvas.width, 640);
    }

    #[test]
    fn clear_all_recreates_a_missing_root_sequence() {
        let mut project = create_empty_project("clear-all-missing-root");
        let root = project.root_sequence_id.clone();
        project.sequences.clear();

        assert!(reduce(&mut project, EditorCommand::ClearAll));
        assert!(
            project.sequences.contains_key(&root),
            "a valid root sequence must exist after ClearAll"
        );
    }
}
