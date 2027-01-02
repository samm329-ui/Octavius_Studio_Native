//! Lock 3 changed-slice classifier (plan V2 Lock 3).
//!
//! WHY THIS EXISTS
//! ---------------
//! `octavius://project-changed` used to carry only *that* something changed
//! (`changed: vec!["project"]` hardcoded). A React mirror therefore had to
//! re-read the whole project after every keystroke, or trust a stale
//! projection. Lock 3 requires the event to say **which** `Project` slices the
//! mutation could have touched, so a mirror can decide what is worth
//! re-reading.
//!
//! WHAT THIS IS, AND WHAT IT IS NOT
//! --------------------------------
//! This is an **over-approximation derived from the command variant alone** —
//! never a diff. A full before/after diff per mutation is exactly the cost Lock
//! 3 forbids (it would serialize the project on every keystroke). So:
//!
//! * **Under-reporting is the only dangerous direction.** A slice that a
//!   reducer arm can write must never be omitted, because a mirror that skips
//!   re-reading it would show stale state. Over-reporting is harmless: the
//!   slice simply re-reads to an identical value.
//! * The table below is therefore written as the union of everything the arm
//!   (or the helper it delegates to) can touch, not the fields a particular
//!   payload happens to write.
//! * [`SLICE_PROJECT`] means "the whole project may differ" and is used for
//!   mutations that replace state wholesale (load / undo / redo / batch close /
//!   restore / ripple) where no slice may be assumed intact.
//!
//! `is_transport_mirror` and `is_view_only` live here too, so the shell's
//! frame-cache filter and this classifier can never disagree about what counts
//! as "not a content change" (the shell imports
//! `changed_slices::is_transport_mirror` for exactly that reason).
//!
//! Slice names are the **serde (camelCase) `Project` field names**, because
//! that is the shape the UI mirrors: `octavius_get_project` returns the serde
//! form, so a mirror comparing slice names against project keys sees the same
//! spelling.

use octavius_core::commands::EditorCommand;

/// The whole-project slice token: every other slice must be assumed stale.
pub const SLICE_PROJECT: &str = "project";

// Project slice names (serde camelCase `Project` fields).
const SLICE_CLIPS: &str = "clips";
const SLICE_TRACKS: &str = "tracks";
const SLICE_SEQUENCES: &str = "sequences";
const SLICE_TRANSITIONS: &str = "transitions";
const SLICE_EFFECTS: &str = "effects";
const SLICE_UI: &str = "ui";
const SLICE_UPLOADS: &str = "uploads";
const SLICE_FOLDERS: &str = "folders";
const SLICE_MEDIA_ASSETS: &str = "mediaAssets";
const SLICE_FONTS: &str = "fonts";
const SLICE_KEYFRAMES_BY_CLIP: &str = "keyframesByClip";
const SLICE_TIMELINE_MARKERS: &str = "timelineMarkers";
const SLICE_SOURCE_MARKERS: &str = "sourceMarkers";
const SLICE_MARKERS: &str = "markers";
const SLICE_BACKGROUND: &str = "background";
const SLICE_VIEW_TIMELINE: &str = "viewTimeline";
const SLICE_SHOW_UPLOAD_MODAL: &str = "showUploadModal";
const SLICE_GLOBAL_GRADING: &str = "globalGrading";

/// Union used by every timeline-geometry mutation: a clip edit can move a
/// clip between lanes (`clips` + `tracks`), and a lane membership change can
/// change the root sequence's extent (`sequences`).
const CLIP_GEOMETRY: &[&str] = &[SLICE_CLIPS, SLICE_TRACKS, SLICE_SEQUENCES];

/// Union used by effect/transition placement: both live on the clip *and* in
/// the project's own registries, so both slices travel.
const CLIP_EFFECTS: &[&str] = &[SLICE_CLIPS, SLICE_EFFECTS];

/// Union used by transition placement (`clips` carry the placement, the
/// `transitions` registry carries the definition).
const CLIP_TRANSITIONS: &[&str] = &[SLICE_CLIPS, SLICE_TRANSITIONS];

/// Union used by every marker mutation. `Project` carries markers twice
/// (`timelineMarkers` on the project, `markers` as a registry map); the
/// reducer writes `timeline_markers`, and the registry is included because
/// over-reporting is free and under-reporting is not.
const MARKERS: &[&str] = &[SLICE_TIMELINE_MARKERS, SLICE_MARKERS];

/// Classify one command into the `Project` slices it **may** write.
///
/// Never returns an empty list: a command that writes no project slice is a
/// bug in this table, not a legitimate answer (an empty list would let a mirror
/// conclude "nothing changed", the one direction that loses data). Store-local
/// commands that never reach the reducer — the clipboard family — are handled
/// by `Store::dispatch_store_local` before this is consulted, so they are
/// classified as [`SLICE_PROJECT`] to stay safe if that ever changes.
pub fn changed_slices(cmd: &EditorCommand) -> Vec<String> {
    let slices: &[&str] = match cmd {
        // ── Whole-project mutations ────────────────────────────────────────
        // Load replaces state; ClearAll empties it; Undo/Redo restore a
        // snapshot; ripple rewrites the plan's whole projection. No slice may
        // be assumed intact after any of these.
        EditorCommand::LoadProject(_)
        | EditorCommand::ClearAll
        | EditorCommand::Undo
        | EditorCommand::Redo
        | EditorCommand::RippleDelete { .. }
        | EditorCommand::SourceInsert { .. }
        | EditorCommand::SourceOverwrite { .. } => &[SLICE_PROJECT],

        // ── Tracks / lanes ────────────────────────────────────────────────
        // Lane membership is stored on the track AND mirrored into the root
        // sequence's `track_ids`, so both slices travel with every lane edit.
        EditorCommand::AddTrack { .. }
        | EditorCommand::InsertTrackAbove { .. }
        | EditorCommand::InsertTrackBelow { .. } => &[SLICE_TRACKS, SLICE_SEQUENCES],
        EditorCommand::RemoveTrack { .. } => {
            // Removing a lane can drop the clips it carried (and any
            // transitions those clips owned).
            &[
                SLICE_TRACKS,
                SLICE_SEQUENCES,
                SLICE_CLIPS,
                SLICE_TRANSITIONS,
            ]
        }
        EditorCommand::UpdateTrack { .. } | EditorCommand::SetTrackEffects { .. } => &[SLICE_TRACKS],

        // ── Clips ─────────────────────────────────────────────────────────
        EditorCommand::AddClip { .. } | EditorCommand::ShapeAdd { .. } => CLIP_GEOMETRY,
        EditorCommand::CloneClip { .. } | EditorCommand::CloneClipToNewLane { .. } => CLIP_GEOMETRY,
        EditorCommand::SplitClip { .. } => {
            &[SLICE_CLIPS, SLICE_TRACKS, SLICE_KEYFRAMES_BY_CLIP, SLICE_UI]
        }
        EditorCommand::DeleteClip { .. } => &[
            SLICE_CLIPS,
            SLICE_TRACKS,
            SLICE_KEYFRAMES_BY_CLIP,
            SLICE_TRANSITIONS,
            SLICE_UI,
        ],
        EditorCommand::MoveClip { .. } => CLIP_GEOMETRY,
        EditorCommand::RegroupCaptions { .. } | EditorCommand::AutoCutSilence { .. } | EditorCommand::MoveLinkedClips { .. } | EditorCommand::CloseGaps | EditorCommand::AddEditAll { .. } | EditorCommand::MakeSubclip { .. }
        | EditorCommand::ExtractAudio { .. } | EditorCommand::PasteInsert { .. } | EditorCommand::InsertClipBlock { .. } => &[SLICE_PROJECT],
        EditorCommand::EditKeyframe { .. } | EditorCommand::PasteKeyframeTrack { .. }
        | EditorCommand::DuckAudio { .. } => &[SLICE_KEYFRAMES_BY_CLIP],
        EditorCommand::SetSpeedRamp { .. } => &[SLICE_KEYFRAMES_BY_CLIP, SLICE_CLIPS],
        EditorCommand::FitClipToCanvas { .. } | EditorCommand::ApplyClipAttributes { .. } | EditorCommand::SetClipSpeed { .. } | EditorCommand::UpdateClip { .. } | EditorCommand::SetClipText { .. } | EditorCommand::EditText { .. } => &[SLICE_CLIPS],
        EditorCommand::TrimClip { .. } | EditorCommand::TrimClipEdge { .. } => {
            &[SLICE_CLIPS, SLICE_TRACKS, SLICE_TRANSITIONS]
        }
        EditorCommand::OverwriteClip { .. } => &[
            SLICE_CLIPS,
            SLICE_TRACKS,
            SLICE_KEYFRAMES_BY_CLIP,
            SLICE_TRANSITIONS,
            SLICE_UI,
        ],
        EditorCommand::ResolveOverwrite { .. } => &[
            SLICE_CLIPS,
            SLICE_TRACKS,
            SLICE_SEQUENCES,
            SLICE_KEYFRAMES_BY_CLIP,
            SLICE_TRANSITIONS,
            SLICE_UI,
        ],
        EditorCommand::RollClip { .. } => &[SLICE_CLIPS, SLICE_TRACKS, SLICE_TRANSITIONS],
        EditorCommand::SlipClip { .. } => &[SLICE_CLIPS],
        EditorCommand::SlideClip { .. } => &[SLICE_CLIPS, SLICE_TRACKS, SLICE_TRANSITIONS],
        EditorCommand::SetClipLabel { .. } => &[SLICE_CLIPS],
        EditorCommand::LinkClips { .. } | EditorCommand::UnlinkClips { .. } => &[SLICE_CLIPS],
        EditorCommand::MergeClips { .. } | EditorCommand::UnmergeClip { .. } => {
            &[SLICE_CLIPS, SLICE_TRACKS, SLICE_UI]
        }
        EditorCommand::ApplySegmentCache { .. } | EditorCommand::InvalidateSegmentCache { .. } => {
            &[SLICE_CLIPS]
        }
        EditorCommand::SetClipRotoscopeFlags { .. } => &[SLICE_CLIPS],
        EditorCommand::MaskAdd { .. }
        | EditorCommand::MaskUpdate { .. }
        | EditorCommand::MaskRemove { .. }
        | EditorCommand::MaskAssetCreate { .. }
        | EditorCommand::MaskAssetUpdate { .. }
        | EditorCommand::MaskAssetDelete { .. }
        | EditorCommand::MaskAssetDuplicate { .. }
        | EditorCommand::MaskAssetLink { .. }
        | EditorCommand::MaskAssetUnlink { .. } => &[SLICE_CLIPS],

        // ── Effects (state only — Lock 8 keeps DSP in TS) ──────────────────
        EditorCommand::ApplyEffect { .. }
        | EditorCommand::RemoveEffect { .. }
        | EditorCommand::UpdateEffect { .. }
        | EditorCommand::ToggleEffect { .. }
        | EditorCommand::MoveEffect { .. }
        | EditorCommand::SetAdjustment { .. }
        | EditorCommand::EffectPaste { .. } => CLIP_EFFECTS,
        EditorCommand::UpdateEffectAt { .. } => &[SLICE_CLIPS, SLICE_EFFECTS, SLICE_KEYFRAMES_BY_CLIP],

        // ── Transitions (state only — Lock 8 keeps shaders in TS) ──────────
        EditorCommand::ApplyTransition { .. } => CLIP_TRANSITIONS,
        EditorCommand::RemoveTransition { .. } => &[SLICE_CLIPS, SLICE_TRANSITIONS],
        EditorCommand::UpdateTransition { .. } => &[SLICE_TRANSITIONS],

        // ── Keyframes ─────────────────────────────────────────────────────
        // The per-clip keyframe bag is the authority; the `keyframes` registry
        // map is included because the reducer's clip arms can reach it too.
        EditorCommand::SetKeyframeTrack { .. }
        | EditorCommand::RemoveKeyframeTrack { .. }
        | EditorCommand::SetKeyframeTracks { .. }
        | EditorCommand::RemoveKeyframeTracks { .. }
        | EditorCommand::ClearKeyframesForClip { .. }
        | EditorCommand::KeyframeAdd { .. }
        | EditorCommand::KeyframeUpdate { .. }
        | EditorCommand::KeyframeRemove { .. }
        | EditorCommand::KeyframeMove { .. } => &[SLICE_KEYFRAMES_BY_CLIP, SLICE_CLIPS],

        // ── Transport / view state (never pixels) ──────────────────────────
        EditorCommand::SetSelection { .. } => &[SLICE_UI],
        EditorCommand::SetPlayhead { .. } => &[SLICE_UI],
        EditorCommand::SetPlaying { .. } => &[SLICE_UI],
        EditorCommand::SetPlaybackRate { .. } => &[SLICE_UI],
        EditorCommand::SetMarkIn { .. }
        | EditorCommand::SetMarkOut { .. }
        | EditorCommand::ClearMarks => &[SLICE_UI],
        EditorCommand::SetZoom { .. } | EditorCommand::SetScroll { .. } => &[SLICE_UI],
        EditorCommand::SetTool { .. } => &[SLICE_UI],
        EditorCommand::SetLayout(_) => &[SLICE_UI],
        EditorCommand::SetGuides { .. } => &[SLICE_UI],
        EditorCommand::SetExportState { .. } => &[SLICE_UI],
        EditorCommand::SetRotoscopePanelOpen { .. }
        | EditorCommand::SetRotoscopePanelPosition { .. }
        | EditorCommand::SetTextBehindRotoscope { .. }
        | EditorCommand::SetAudioGraphPanelOpen { .. }
        | EditorCommand::SetAudioGraphPanelPosition { .. } => &[SLICE_UI],
        EditorCommand::SetCropTarget { .. }
        | EditorCommand::SetCropArea { .. }
        | EditorCommand::SetCropSrc { .. }
        | EditorCommand::SetCropElement { .. }
        | EditorCommand::SetCropState { .. }
        | EditorCommand::ClearCrop => &[SLICE_UI],

        // ── Canvas / fps (root sequence geometry) ─────────────────────────
        EditorCommand::SetCanvas { .. }
        | EditorCommand::SetFps { .. }
        | EditorCommand::SetSequenceSettings { .. } => &[SLICE_SEQUENCES, SLICE_UI],
        EditorCommand::SetProjectName { .. } => &[SLICE_PROJECT],

        // ── Media library ─────────────────────────────────────────────────
        EditorCommand::AddMediaAsset { .. }
        | EditorCommand::UpdateMediaAssetSourceReview { .. }
        | EditorCommand::AttachProxy { .. }
        | EditorCommand::DetachProxy { .. }
        | EditorCommand::SetProxyActive { .. } => &[SLICE_MEDIA_ASSETS],
        EditorCommand::AddUpload { .. }
        | EditorCommand::UpdateUpload { .. }
        | EditorCommand::RemoveUpload { .. } => &[SLICE_UPLOADS],
        EditorCommand::ClearUploads => &[SLICE_UPLOADS, SLICE_FOLDERS, SLICE_MEDIA_ASSETS],
        EditorCommand::AddFolder { .. }
        | EditorCommand::RenameFolder { .. }
        | EditorCommand::RemoveFolder { .. }
        | EditorCommand::MoveFileToFolder { .. } => &[SLICE_FOLDERS, SLICE_UPLOADS],
        EditorCommand::SetFolderState { .. } => &[SLICE_UI, SLICE_FOLDERS],
        EditorCommand::SetUploadModal { .. } => &[SLICE_SHOW_UPLOAD_MODAL],

        // ── Project-level presentation ────────────────────────────────────
        EditorCommand::SetFonts { .. } => &[SLICE_FONTS],
        EditorCommand::SetBackground { .. } => &[SLICE_BACKGROUND],
        EditorCommand::SetViewTimeline { .. } => &[SLICE_VIEW_TIMELINE],
        EditorCommand::SetGlobalGrading { .. } => &[SLICE_GLOBAL_GRADING],
        EditorCommand::SetProjectMasterVolume { .. } => &[SLICE_PROJECT],

        // ── Markers ───────────────────────────────────────────────────────
        EditorCommand::AddMarker { .. }
        | EditorCommand::RemoveMarker { .. }
        | EditorCommand::UpdateMarker { .. }
        | EditorCommand::MoveMarker { .. }
        | EditorCommand::ClearMarkers => MARKERS,
        EditorCommand::AddSourceMarker { .. }
        | EditorCommand::UpdateSourceMarker { .. }
        | EditorCommand::RemoveSourceMarker { .. } => &[SLICE_SOURCE_MARKERS],

        // ── Store-local clipboard family ──────────────────────────────────
        // These never reach the reducer (`Store::dispatch_store_local` consumes
        // them first). `PasteAtPlayhead` and `CutSelection` DO write clips —
        // through the store-local path, which bumps the revision and reports
        // the whole project — so they are classified as whole-project rather
        // than as a specific slice, because their fan-out is not a single arm.
        EditorCommand::PasteAtPlayhead { .. } | EditorCommand::CutSelection { .. } => {
            &[SLICE_PROJECT]
        }
        EditorCommand::CopySelection { .. }
        | EditorCommand::EffectCopy { .. }
        | EditorCommand::EffectCopyAll { .. } => &[SLICE_PROJECT],
    };
    slices.iter().map(|s| (*s).to_string()).collect()
}

/// Does this command change the *structural* audio plan (clip media, timeline
/// geometry, effect/transition topology, track membership) rather than only a
/// continuous parameter that the active `AudioSession` accepts live?
///
/// This is deliberately a separate question from [`changed_slices`]: a volume
/// or effect-parameter update must still publish a content revision so the
/// project mirror and undo history stay correct, but it must **not** make the
/// current audio session structurally stale — its live parameter RPC already
/// reached the active plan. Conversely a split/delete/effect add must never be
/// mistaken for a continuous ack.
///
/// The fallback is conservative (`true`): a command nobody has classified is
/// assumed to change the plan, so a future audio-relevant command cannot
/// silently leave stale audio playing.
pub fn audio_plan_changed(cmd: &EditorCommand) -> bool {
    use EditorCommand::*;
    match cmd {
        // Continuous live paths. Keyframe edits and effect parameter updates
        // are reconciled by `AudioParamSyncController`; the plan's topology is
        // unchanged.
        UpdateEffect { .. }
        | UpdateEffectAt { .. }
        | SetKeyframeTrack { .. }
        | RemoveKeyframeTrack { .. }
        | SetKeyframeTracks { .. }
        | RemoveKeyframeTracks { .. }
        | ClearKeyframesForClip { .. }
        | KeyframeAdd { .. }
        | KeyframeUpdate { .. }
        | KeyframeRemove { .. }
        | KeyframeMove { .. } => false,

        // An `UpdateClip` is continuous only when its payload is limited to
        // live audio fields. Geometry, source identity and the applied-effect
        // list are structural.
        UpdateClip {
            display,
            trim,
            appliedEffects,
            assetId,
            details,
            ..
        } => {
            display.is_some()
                || trim.is_some()
                || appliedEffects.is_some()
                || assetId.is_some()
                || details.as_ref().is_some_and(|d| {
                    d.as_object().is_none_or(|o| {
                        o.keys()
                            .any(|k| !matches!(k.as_str(), "volume" | "pan"))
                    })
                })
        }

        // Clipboard-buffer operations do not mutate the project.
        CopySelection { .. } | EffectCopy { .. } | EffectCopyAll { .. } => false,

        // Non-audio view/project metadata. These may republish a content
        // revision, but the native mix plan stays byte-for-byte valid.
        | SetSelection { .. }
        | SetZoom { .. }
        | SetScroll { .. }
        | SetProjectName { .. }
        | SetLayout(_)
        | SetGlobalGrading { .. }
        | SetClipRotoscopeFlags { .. }
        | SetRotoscopePanelOpen { .. }
        | SetRotoscopePanelPosition { .. }
        | SetTextBehindRotoscope { .. }
        | SetAudioGraphPanelOpen { .. }
        | SetAudioGraphPanelPosition { .. }
        | SetCropTarget { .. }
        | SetCropArea { .. }
        | SetCropSrc { .. }
        | SetCropElement { .. }
        | SetCropState { .. }
        | ClearCrop
        | SetExportState { .. }
        | SetFolderState { .. }
        | SetTool { .. }
        | AddUpload { .. }
        | UpdateUpload { .. }
        | RemoveUpload { .. }
        | ClearUploads
        | AddFolder { .. }
        | RemoveFolder { .. }
        | RenameFolder { .. }
        | MoveFileToFolder { .. }
        | AddMediaAsset { .. }
        | AttachProxy { .. }
        | DetachProxy { .. }
        | SetProxyActive { .. }
        | SetUploadModal { .. }
        | SetFonts { .. }
        | SetBackground { .. }
        | SetViewTimeline { .. }
        | SetClipLabel { .. }
        | AddMarker { .. }
        | RemoveMarker { .. }
        | UpdateMarker { .. }
        | MoveMarker { .. }
        | ClearMarkers
        | AddSourceMarker { .. }
        | UpdateSourceMarker { .. }
        | RemoveSourceMarker { .. }
        | ApplySegmentCache { .. }
        | InvalidateSegmentCache { .. }
        | SetGuides { .. }
        | MaskAdd { .. }
        | MaskUpdate { .. }
        | MaskRemove { .. }
        | MaskAssetCreate { .. }
        | MaskAssetUpdate { .. }
        | MaskAssetDelete { .. }
        | MaskAssetDuplicate { .. }
        | MaskAssetLink { .. }
        | MaskAssetUnlink { .. }
        | ShapeAdd { .. }
        | SetCanvas { .. }
        | SetFps { .. } => false,

        // Audio-plan structure: clip/source/geometry/topology, track
        // membership and inserts, effect-chain membership and transitions.
        AddTrack { .. }
        | RemoveTrack { .. }
        | UpdateTrack { .. }
        | InsertTrackAbove { .. }
        | InsertTrackBelow { .. }
        | SetTrackEffects { .. }
        | CloneClipToNewLane { .. }
        | AddClip { .. }
        | OverwriteClip { .. }
        | ResolveOverwrite { .. }
        | RollClip { .. }
        | SlipClip { .. }
        | SlideClip { .. }
        | DeleteClip { .. }
        | ClearAll
        | SplitClip { .. }
        | CloneClip { .. }
        | LinkClips { .. }
        | UnlinkClips { .. }
        | MergeClips { .. }
        | UnmergeClip { .. }
        | MoveClip { .. }
        | TrimClip { .. }
        | TrimClipEdge { .. }
        | ApplyEffect { .. }
        | RemoveEffect { .. }
        | ToggleEffect { .. }
        | MoveEffect { .. }
        | SetAdjustment { .. }
        | ApplyTransition { .. }
        | RemoveTransition { .. }
        | UpdateTransition { .. }
        | RippleDelete { .. }
        | PasteAtPlayhead { .. }
        | CutSelection { .. }
        | EffectPaste { .. }
        | UpdateMediaAssetSourceReview { .. }
        | SetProjectMasterVolume { .. }
        | SetSequenceSettings { .. }
        | LoadProject(_)
        | Undo
        | Redo => true,
        SetClipText { .. } => false,
        EditText { .. } => false,

        // Unknown/new commands are conservatively structural.
        _ => true,
    }
}

/// Commands that mirror transport/view state at frame rate and therefore must
/// **not** invalidate the frame cache or publish `octavius://project-changed`.
///
/// The playback clock dispatches `SetPlayhead` every ~16 ms; flushing the cache
/// on each tick would destroy it, and publishing a revision event per tick
/// would make every mirror re-read continuously. These commands cannot change
/// rendered pixels, so neither action is owed.
///
/// Deliberately TIGHT: a command that is not certain to be pixel-neutral stays
/// out, because the cost of being wrong here is a stale frame, while the cost
/// of being over-inclusive is only a cache flush.
pub fn is_transport_mirror(cmd: &EditorCommand) -> bool {
    matches!(
        cmd,
        EditorCommand::SetPlayhead { .. }
            | EditorCommand::SetPlaying { .. }
            | EditorCommand::SetPlaybackRate { .. }
            | EditorCommand::SetSelection { .. }
            | EditorCommand::SetMarkIn { .. }
            | EditorCommand::SetMarkOut { .. }
            | EditorCommand::ClearMarks
    )
}

/// Commands that only write presentation state (`ui` / panel visibility /
/// tool selection) and so cannot change the program-monitor pixels.
///
/// Superset of [`is_transport_mirror`]; exported so any surface that wants
/// "is this a real content change?" shares one definition instead of growing a
/// second, drifting list.
pub fn is_view_only(cmd: &EditorCommand) -> bool {
    is_transport_mirror(cmd)
        || matches!(
            cmd,
            EditorCommand::SetZoom { .. }
                | EditorCommand::SetScroll { .. }
                | EditorCommand::SetTool { .. }
                | EditorCommand::SetLayout(_)
                | EditorCommand::SetGuides { .. }
                | EditorCommand::SetExportState { .. }
                | EditorCommand::SetRotoscopePanelOpen { .. }
                | EditorCommand::SetRotoscopePanelPosition { .. }
                | EditorCommand::SetTextBehindRotoscope { .. }
                | EditorCommand::SetAudioGraphPanelOpen { .. }
                | EditorCommand::SetAudioGraphPanelPosition { .. }
                | EditorCommand::SetCropTarget { .. }
                | EditorCommand::SetCropElement { .. }
                | EditorCommand::SetCropState { .. }
                | EditorCommand::ClearCrop
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use octavius_core::commands::{add_clip, set_playhead, set_selection, EditorCommand, TrimEdge};
    use octavius_core::model::{Clip, MediaAsset, TimeRange};

    /// Build a clip through serde rather than a struct literal: `Clip` grows
    /// fields as the TS type does, and a literal would make this fixture break
    /// (or worse, silently drift) on every addition.
    fn sample_clip() -> Clip {
        serde_json::from_value(serde_json::json!({
            "id": "c1",
            "type": "video",
            "trackId": "t1",
            "name": "clip",
            "display": { "from": 0.0, "to": 1000.0 },
            "trim": { "from": 0.0, "to": 1000.0 },
        }))
        .expect("sample clip must deserialize")
    }

    /// A clip edit must report the geometry union: `clips`, `tracks`,
    /// `sequences` — never a subset. Skipping `tracks` is the exact shape of
    /// bug this classifier exists to prevent (a mirror would keep a stale lane
    /// membership).
    #[test]
    fn clip_mutations_report_the_geometry_union() {
        let slices = changed_slices(&add_clip(sample_clip(), Some("t1".into())));
        assert!(slices.contains(&SLICE_CLIPS.to_string()));
        assert!(slices.contains(&SLICE_TRACKS.to_string()));
        assert!(slices.contains(&SLICE_SEQUENCES.to_string()));
    }

    /// Deleting a clip can also drop the transitions it owned and the
    /// keyframes addressed by its id.
    #[test]
    fn delete_clip_reports_clips_tracks_keyframes_and_transitions() {
        let slices = changed_slices(&EditorCommand::DeleteClip {
            clipIds: vec!["c1".into()],
        });
        for expected in ["clips", "tracks", "keyframesByClip", "transitions", "ui"] {
            assert!(
                slices.contains(&expected.to_string()),
                "delete_clip must report {expected}; got {slices:?}"
            );
        }
    }

    /// Whole-project mutations must degrade to the single project token, which
    /// every mirror reads as "assume nothing is intact".
    #[test]
    fn whole_project_mutations_report_the_project_token() {
        for cmd in [
            EditorCommand::ClearAll,
            EditorCommand::Undo,
            EditorCommand::Redo,
            EditorCommand::LoadProject(serde_json::Value::Null),
        ] {
            assert_eq!(
                changed_slices(&cmd),
                vec![SLICE_PROJECT.to_string()],
                "{cmd:?} must report the whole-project token"
            );
        }
    }

    /// The classifier must never answer "nothing changed": an empty list would
    /// let a mirror skip every re-read, which is the data-losing direction.
    #[test]
    fn no_command_reports_an_empty_slice_list() {
        let commands: Vec<EditorCommand> = vec![
            add_clip(sample_clip(), Some("t1".into())),
            set_playhead(10.0),
            set_selection(vec!["c1".into()]),
            EditorCommand::ClearAll,
            EditorCommand::Undo,
            EditorCommand::Redo,
            EditorCommand::SetZoom { zoom: 2.0 },
            EditorCommand::SetUploadModal { show: true },
            EditorCommand::SetFonts { fonts: vec![] },
        ];
        for cmd in commands {
            let slices = changed_slices(&cmd);
            assert!(!slices.is_empty(), "{cmd:?} produced an empty slice list");
        }
    }

    /// The playback clock's per-tick trio must be classified as transport
    /// mirrors, or the frame cache is flushed every ~16 ms during playback.
    #[test]
    fn playback_clock_commands_are_transport_mirrors() {
        assert!(is_transport_mirror(&set_playhead(1.0)));
        assert!(is_transport_mirror(&EditorCommand::SetPlaying {
            playing: true
        }));
        assert!(is_transport_mirror(&EditorCommand::SetPlaybackRate {
            rate: 1.0
        }));
    }

    /// Content edits must NOT be transport mirrors: classifying one as such
    /// would leave stale frames in the cache after a real edit.
    #[test]
    fn content_edits_are_not_transport_mirrors() {
        assert!(!is_transport_mirror(&add_clip(
            sample_clip(),
            Some("t1".into())
        )));
        assert!(!is_transport_mirror(&EditorCommand::DeleteClip {
            clipIds: vec!["c1".into()]
        }));
        assert!(!is_transport_mirror(&EditorCommand::AddMediaAsset {
            asset: serde_json::from_value::<MediaAsset>(serde_json::json!({
                "id": "a1",
                "name": "a",
                "kind": "video",
            }))
            .expect("sample asset must deserialize")
        }));
    }

    /// Stage 1: structural audio changes and continuous live parameter updates
    /// must remain different classes even though both publish a project revision.
    #[test]
    fn audio_plan_classifier_separates_structure_from_continuous_updates() {
        assert!(audio_plan_changed(&add_clip(sample_clip(), Some("t1".into()))));
        assert!(audio_plan_changed(&EditorCommand::DeleteClip {
            clipIds: vec!["c1".into()],
        }));
        assert!(audio_plan_changed(&EditorCommand::SplitClip {
            clipId: "c1".into(),
            splitTimeMs: 500.0,
            temporaryIds: None,
        }));
        assert!(audio_plan_changed(&EditorCommand::ApplyEffect {
            clipId: "c1".into(),
            effect: serde_json::from_value(serde_json::json!({
                "id": "e1",
                "kind": "gain",
                "enabled": true,
                "params": {}
            }))
            .expect("effect"),
        }));
        assert!(audio_plan_changed(&EditorCommand::RemoveEffect {
            clipId: "c1".into(),
            effectId: "e1".into(),
        }));
        assert!(audio_plan_changed(&EditorCommand::ToggleEffect {
            clipId: "c1".into(),
            effectId: "e1".into(),
            enabled: false,
        }));
        assert!(audio_plan_changed(&EditorCommand::SetTrackEffects {
            trackId: "t1".into(),
            effects: vec![],
        }));
        assert!(audio_plan_changed(&EditorCommand::TrimClip {
            clipId: "c1".into(),
            display: TimeRange {
                from: 0.0,
                to: 500.0,
            },
            trim: None,
        }));
        assert!(audio_plan_changed(&EditorCommand::TrimClipEdge {
            clipId: "c1".into(),
            edge: TrimEdge::Right,
            newTrim: TimeRange {
                from: 0.0,
                to: 500.0,
            },
            ripple: false,
            recovery: None,
        }));

        assert!(!audio_plan_changed(&EditorCommand::UpdateEffect {
            clipId: "c1".into(),
            effectId: "e1".into(),
            params: serde_json::json!({ "gain": 0.5 }),
        }));
        assert!(!audio_plan_changed(&EditorCommand::SetKeyframeTrack {
            clipId: "c1".into(),
            property: "volume".into(),
            track: serde_json::json!([]),
        }));
    }

    /// A volume-only clip patch is continuous; a geometry or source patch is
    /// structural. Treating the former as structure would pause audio on every
    /// slider move.
    #[test]
    fn update_clip_is_classified_by_its_written_fields() {
        let continuous: EditorCommand = serde_json::from_value(serde_json::json!({
            "type": "UPDATE_CLIP",
            "payload": { "clipId": "c1", "details": { "volume": 80 } }
        }))
        .expect("continuous clip update");
        assert!(!audio_plan_changed(&continuous));

        let structural: EditorCommand = serde_json::from_value(serde_json::json!({
            "type": "UPDATE_CLIP",
            "payload": {
                "clipId": "c1",
                "display": { "from": 0.0, "to": 2000.0 }
            }
        }))
        .expect("structural clip update");
        assert!(audio_plan_changed(&structural));
    }

    /// `is_view_only` is documented as a superset of `is_transport_mirror`;
    /// if that ever stops holding, a surface picking the broader predicate
    /// would silently start skipping cache invalidation it needs.
    #[test]
    fn view_only_is_a_superset_of_transport_mirror() {
        let probes = [
            set_playhead(1.0),
            EditorCommand::SetPlaying { playing: false },
            EditorCommand::SetPlaybackRate { rate: 2.0 },
            EditorCommand::SetZoom { zoom: 1.0 },
            EditorCommand::SetScroll {
                scrollX: Some(1.0),
                scrollY: None,
            },
            EditorCommand::SetTool {
                tool: octavius_core::model::ActiveTool::Select,
            },
        ];
        for cmd in probes {
            if is_transport_mirror(&cmd) {
                assert!(
                    is_view_only(&cmd),
                    "{cmd:?} is a transport mirror but not view-only"
                );
            }
        }
    }
}
