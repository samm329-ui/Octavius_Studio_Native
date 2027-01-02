//! Central lock guard for authoritative native editing commands.
//! Resolve affected tracks before mutation, including linked clip companions.
//! Track property changes remain available so a locked track can be unlocked.

use crate::commands::EditorCommand;
use crate::model::Project;

/// The id of a locked track that `cmd` would mutate, if any.
///
/// Checks the direct clip targets, their linked companions (deletes and
/// splits cascade across a link group), transition endpoints, and explicit
/// track targets (new clip placement, overwrite, track removal, clip moves).
pub(crate) fn locked_content_target(project: &Project, cmd: &EditorCommand) -> Option<String> {
    let mut clip_ids: Vec<String> = Vec::new();
    let mut track_ids: Vec<String> = Vec::new();

    match cmd {
        // ── Placement: the TARGET track is the one that gains content ──
        EditorCommand::AddClip { clip, trackId }
        | EditorCommand::OverwriteClip { clip, trackId }
        | EditorCommand::ShapeAdd { clip, trackId } => {
            track_ids.push(trackId.clone().unwrap_or_else(|| clip.track_id.clone()));
        }
        EditorCommand::RemoveTrack { trackId } => track_ids.push(trackId.clone()),

        // ── Single-clip mutations ──────────────────────────────────────────
        EditorCommand::CloneClipToNewLane { clipId, .. }
        | EditorCommand::SlipClip { clipId, .. }
        | EditorCommand::SlideClip { clipId, .. }
        | EditorCommand::SplitClip { clipId, .. }
        | EditorCommand::CloneClip { clipId }
        | EditorCommand::UnmergeClip { clipId }
        | EditorCommand::UpdateClip { clipId, .. }
        | EditorCommand::TrimClip { clipId, .. }
        | EditorCommand::TrimClipEdge { clipId, .. }
        | EditorCommand::ApplyEffect { clipId, .. }
        | EditorCommand::RemoveEffect { clipId, .. }
        | EditorCommand::UpdateEffect { clipId, .. }
        | EditorCommand::UpdateEffectAt { clipId, .. }
        | EditorCommand::ToggleEffect { clipId, .. }
        | EditorCommand::MoveEffect { clipId, .. }
        | EditorCommand::SetClipText { clipId, .. }
        | EditorCommand::EditText { clipId, .. }
        | EditorCommand::SetAdjustment { clipId, .. }
        | EditorCommand::SetClipLabel { clipId, .. }
        | EditorCommand::SetSpeedRamp { clipId, .. }
        | EditorCommand::EditKeyframe { clipId, .. }
        | EditorCommand::PasteKeyframeTrack { clipId, .. }
        | EditorCommand::FitClipToCanvas { clipId, .. }
        | EditorCommand::AutoCutSilence { clipId, .. }
        | EditorCommand::MakeSubclip { clipId, .. }
        | EditorCommand::ExtractAudio { clipId }
        | EditorCommand::SetClipRotoscopeFlags { clipId, .. }
        | EditorCommand::SetKeyframeTrack { clipId, .. }
        | EditorCommand::RemoveKeyframeTrack { clipId, .. }
        | EditorCommand::SetKeyframeTracks { clipId, .. }
        | EditorCommand::RemoveKeyframeTracks { clipId, .. }
        | EditorCommand::ClearKeyframesForClip { clipId }
        | EditorCommand::KeyframeAdd { clipId, .. }
        | EditorCommand::KeyframeUpdate { clipId, .. }
        | EditorCommand::KeyframeRemove { clipId, .. }
        | EditorCommand::KeyframeMove { clipId, .. }
        | EditorCommand::MaskAdd { clipId, .. }
        | EditorCommand::MaskUpdate { clipId, .. }
        | EditorCommand::MaskRemove { clipId, .. }
        | EditorCommand::MaskAssetCreate { clipId, .. }
        | EditorCommand::MaskAssetUpdate { clipId, .. }
        | EditorCommand::MaskAssetDelete { clipId, .. }
        | EditorCommand::MaskAssetDuplicate { clipId, .. }
        | EditorCommand::MaskAssetLink { clipId, .. }
        | EditorCommand::MaskAssetUnlink { clipId, .. }
        | EditorCommand::EffectPaste { clipId } => clip_ids.push(clipId.clone()),
        EditorCommand::MoveLinkedClips { clipId, newTrackId, .. }
        | EditorCommand::MoveClip {
            clipId,
            newTrackId,
            ..
        } => {
            clip_ids.push(clipId.clone());
            if let Some(tid) = newTrackId {
                track_ids.push(tid.clone());
            }
        }

        EditorCommand::RollClip { leftClipId, rightClipId, .. } => {
            clip_ids.push(leftClipId.clone());
            clip_ids.push(rightClipId.clone());
        }
        EditorCommand::ApplyTransition { outgoingClipId, incomingClipId, .. } => {
            clip_ids.push(outgoingClipId.clone());
            if let Some(id) = incomingClipId {
                clip_ids.push(id.clone());
            }
        }
        EditorCommand::RemoveTransition { transitionId }
        | EditorCommand::UpdateTransition { transitionId, .. } => {
            if let Some(t) = project.transitions.get(transitionId) {
                clip_ids.push(t.outgoing_clip_id.clone());
                if let Some(id) = &t.incoming_clip_id {
                    clip_ids.push(id.clone());
                }
            }
        }

        EditorCommand::DuckAudio { musicTrackId, .. } => track_ids.push(musicTrackId.clone()),

        // ── Multi-clip mutations ──────────────────────────────────────────
        EditorCommand::RegroupCaptions { clipIds, .. }
        | EditorCommand::ApplyClipAttributes { clipIds, .. }
        | EditorCommand::SetClipSpeed { clipIds, .. }
        | EditorCommand::ResolveOverwrite { clipIds }
        | EditorCommand::DeleteClip { clipIds }
        | EditorCommand::LinkClips { clipIds }
        | EditorCommand::UnlinkClips { clipIds }
        | EditorCommand::MergeClips { clipIds }
        | EditorCommand::CutSelection { clipIds } => clip_ids.extend(clipIds.iter().cloned()),

        // ── Everything else is not track content ─────────────────────────
        _ => {}
    }

    // A delete/split/trim cascades across the link group; a companion on a
    // locked track is locked content even when the named clip is not.
    let mut expanded = clip_ids.clone();
    for cid in &clip_ids {
        if let Some(group) = project
            .clips
            .get(cid)
            .and_then(|c| c.link_group_id.as_deref())
        {
            for (id, c) in &project.clips {
                if c.link_group_id.as_deref() == Some(group) {
                    expanded.push(id.clone());
                }
            }
        }
    }

    for cid in &expanded {
        if let Some(clip) = project.clips.get(cid) {
            if project
                .tracks
                .get(&clip.track_id)
                .is_some_and(|t| t.locked)
            {
                return Some(clip.track_id.clone());
            }
        }
    }
    for tid in &track_ids {
        if project.tracks.get(tid).is_some_and(|t| t.locked) {
            return Some(tid.clone());
        }
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{
        add_clip, add_mask, add_track, apply_effect, delete_clips, link_clips, move_clip,
        remove_track, set_clip_label, set_fps, set_keyframe_track, set_playhead, set_selection,
        set_zoom, split_clip, trim_clip, update_details, update_track,
    };
    use crate::model::{create_empty_project, Clip, ClipType, TimeRange, Transform};
    use serde_json::json;

    fn clip(id: &str, track_id: &str) -> Clip {
        Clip {
            id: id.into(),
            clip_type: ClipType::Video,
            track_id: track_id.into(),
            asset_id: None,
            name: id.into(),
            display: TimeRange { from: 0.0, to: 1000.0 },
            trim: TimeRange { from: 0.0, to: 1000.0 },
            transform: Transform::default(),
            details: json!({}),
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

    fn video_track_id(p: &Project) -> String {
        p.tracks
            .values()
            .find(|t| matches!(t.track_type, crate::model::TrackType::Video))
            .expect("cold-open project has V1")
            .id
            .clone()
    }

    fn track(id: &str, ty: crate::model::TrackType, order: i32) -> crate::model::Track {
        let group = match &ty {
            crate::model::TrackType::Video => crate::model::TrackGroup::Video,
            _ => crate::model::TrackGroup::Audio,
        };
        crate::model::Track {
            id: id.into(),
            track_type: ty,
            group,
            name: id.into(),
            order,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            paired_track_id: None,
            format: None,
            solo: false,
            applied_effects: vec![],
        }
    }

    /// One clip on V1, then V1 locked.
    fn locked_project() -> (Project, String) {
        let mut p = create_empty_project("locks");
        let v1 = video_track_id(&p);
        p.clips.insert("c1".into(), clip("c1", &v1));
        p.tracks.get_mut(&v1).unwrap().locked = true;
        (p, v1)
    }

    #[test]
    fn locked_track_blocks_every_clip_mutation_family() {
        let (p, v1) = locked_project();
        let commands = vec![
            move_clip("c1", 500.0, None),
            split_clip("c1", 500.0),
            trim_clip("c1", TimeRange { from: 0.0, to: 500.0 }, None),
            delete_clips(vec!["c1".into()]),
            update_details("c1", json!({"opacity": 50})),
            apply_effect("c1", "brightness", json!({}), None),
            link_clips(vec!["c1".into(), "c1".into()]),
            set_clip_label("c1", Some("locked".into())),
            set_keyframe_track("c1", "transform.x", json!({"keyframes": []})),
            add_mask("c1", json!({"id": "m1"}), None),
            add_clip(clip("c2", &v1), None),
            remove_track(&v1),
        ];
        for cmd in commands {
            assert_eq!(
                locked_content_target(&p, &cmd),
                Some(v1.clone()),
                "expected this command to be blocked on the locked track: {cmd:?}"
            );
        }
    }

    #[test]
    fn linked_companion_on_a_locked_track_blocks_the_named_clip() {
        let mut p = create_empty_project("locks-linked");
        let v1 = video_track_id(&p);
        assert!(crate::reducer::reduce(
            &mut p,
            add_track(track("a2", crate::model::TrackType::Audio, 5))
        ));
        let mut a = clip("video", &v1);
        a.link_group_id = Some("g1".into());
        let mut b = clip("audio", "a2");
        b.link_group_id = Some("g1".into());
        p.clips.insert("video".into(), a);
        p.clips.insert("audio".into(), b);
        p.tracks.get_mut(&v1).unwrap().locked = true;

        // Deleting the audio clip cascades to its locked video peer.
        assert_eq!(
            locked_content_target(&p, &delete_clips(vec!["audio".into()])),
            Some(v1.clone())
        );
    }

    #[test]
    fn operations_that_must_stay_available_on_a_locked_track() {
        let (p, v1) = locked_project();
        for cmd in [
            // The lock toggle itself is the way OUT of the locked state.
            update_track(&v1, Some(false), None, None, None, None),
            set_selection(vec!["c1".into()]),
            set_playhead(500.0),
            set_zoom(2.0),
            set_fps(24.0),
            add_track(track("v9", crate::model::TrackType::Video, 9)),
        ] {
            assert_eq!(
                locked_content_target(&p, &cmd),
                None,
                "must stay available on a locked track: {cmd:?}"
            );
        }
    }

    #[test]
    fn unlocked_track_is_not_blocked() {
        let mut p = create_empty_project("locks-open");
        let v1 = video_track_id(&p);
        p.clips.insert("c1".into(), clip("c1", &v1));
        assert_eq!(locked_content_target(&p, &move_clip("c1", 500.0, None)), None);
    }
}
