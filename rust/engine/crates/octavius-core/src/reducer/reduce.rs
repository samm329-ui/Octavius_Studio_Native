#![allow(non_snake_case)]

use super::*;
use crate::commands::EditorCommand;
use crate::model::{CropSize, Position, Project, Transition, TransitionHandles, UploadedFile};
use serde_json::{Map, Value};

/// Applies one command. Returns true if state changed.
pub fn reduce(project: &mut Project, cmd: EditorCommand) -> bool {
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
            project.sequences.clear();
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
            true
        }
        EditorCommand::SplitClip {
            clipId,
            splitTimeMs,
        } => split_clip(project, &clipId, splitTimeMs),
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
        EditorCommand::UpdateClip {
            clipId,
            details,
            transform,
            display,
            trim,
            name,
            appliedEffects,
        } => update_clip(
            project,
            &clipId,
            details.as_ref(),
            transform.as_ref(),
            display.as_ref(),
            trim.as_ref(),
            name.as_deref(),
            appliedEffects.as_ref(),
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
            let Some(c) = project.clips.get_mut(&clipId) else {
                return false;
            };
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
            c.applied_effects.retain(|e| e.id != effectId);
            true
        }
        EditorCommand::UpdateEffect {
            clipId,
            effectId,
            params,
        } => {
            if let Some(c) = project.clips.get_mut(&clipId) {
                if let Some(e) = c.applied_effects.iter_mut().find(|e| e.id == effectId) {
                    e.params = deep_merge_value(&e.params, &params);
                    true
                } else {
                    false
                }
            } else {
                false
            }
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
            let Some(seq) = project.sequences.get_mut(&project.root_sequence_id) else {
                return false;
            };
            seq.canvas.width = width;
            seq.canvas.height = height;
            true
        }
        EditorCommand::SetFps { fps } => {
            if let Some(seq) = project.sequences.get_mut(&project.root_sequence_id) {
                seq.fps = fps;
            }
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
            if let Some(u) = project.uploads.iter_mut().find(|u| u.id == id) {
                let merged =
                    shallow_merge_value(&serde_json::to_value(&*u).unwrap_or(Value::Null), &patch);
                if let Ok(next) = serde_json::from_value::<UploadedFile>(merged) {
                    *u = next;
                }
            }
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
            if let Some(f) = project.folders.iter_mut().find(|f| f.id == id) {
                f.name = name;
            }
            true
        }
        EditorCommand::MoveFileToFolder { fileId, folderId } => {
            if let Some(u) = project.uploads.iter_mut().find(|u| u.id == fileId) {
                u.folder_id = folderId;
            }
            true
        }
        EditorCommand::AddMediaAsset { asset } => {
            // Idempotent by id: the same import arrives twice by design — the
            // native command registers the asset in the authoritative store,
            // then the webview mirrors the identical row back through
            // `octavius_dispatch` so the TS store can show it. Blindly
            // prepending produced two entries per import. Replace-in-place
            // keeps the newest-first ordering for a genuinely new asset while
            // making a re-registration a no-op instead of a duplicate.
            project
                .media_assets
                .retain(|existing| existing.id != asset.id);
            project.media_assets.insert(0, asset);
            true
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
            let clip_entry = project
                .keyframes_by_clip
                .entry(clipId)
                .or_insert(Value::Object(Map::new()));
            if !clip_entry.is_object() {
                *clip_entry = Value::Object(Map::new());
            }
            if let Some(obj) = clip_entry.as_object_mut() {
                obj.insert(property, track);
            }
            true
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
            if let Some(m) = project.timeline_markers.iter_mut().find(|m| m.id == id) {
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
            if !project.clips.contains_key(&clipId) {
                return false;
            }
            let track = read_keyframe_track(project, &clipId, &property);
            let mut next = crate::keyframes::add_keyframe(
                track,
                timeMs,
                value,
                interpolation.as_deref().unwrap_or("linear"),
            );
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
            if !project.clips.contains_key(&clipId) || (value.is_none() && interpolation.is_none())
            {
                return false;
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
            write_keyframe_track(project, &clipId, &property, &next);
            true
        }
        EditorCommand::KeyframeRemove {
            clipId,
            property,
            keyframeId,
        } => {
            if !project.clips.contains_key(&clipId) {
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
            if !project.clips.contains_key(&clipId) {
                return false;
            }
            let track = read_keyframe_track(project, &clipId, &property);
            if !track.keyframes.iter().any(|k| k.id == keyframeId) {
                return false;
            }
            let next = crate::keyframes::move_keyframe(track, &keyframeId, timeMs);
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
