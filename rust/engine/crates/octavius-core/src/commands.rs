//! Command wire format — TS-EXACT `{type, payload}` action objects.
//!
//! TS source: `engine-core.ts` action union (`{type:"ADD_CLIP";payload:{...}}`)
//! + `engine/commands.ts` factories. `#[serde(tag="type",content="payload")]`
//! with SCREAMING_SNAKE variants serializes to the identical JSON the TS
//! store dispatches, so scripted edit sequences yield identical project JSON
//! (N4 acceptance). Factories keep TS names/args (`addClip(clip, trackId?)`,
//! `moveClip(clipId,newStart,newTrackId?)`, `setVolume` percent 0–200…).
//!
//! NOTE: field/binding casing is intentionally TS camelCase for byte-identical
//! project JSON (non_snake_case allowed at file scope for this reason only).

#![allow(non_snake_case)]

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Semantic text edits operate on the current native clip. The surrounding
/// fenced dispatch owns revision checks and transaction history.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum TextEdit {
    FontFace { face_id: String },
    Animation { animation_id: Option<String> },
    CaptionTemplate { template_id: String },
    TextPreset { preset_index: usize },
    QuickStyle { preset_id: String },
    Style { field: TextStyleField, value: Value },
    WordStyle {
        expected_text: String,
        expected_words: Vec<String>,
        indices: Vec<usize>,
        field: TextStyleField,
        value: Value,
    },
    WordRole {
        expected_text: String,
        expected_words: Vec<String>,
        indices: Vec<usize>,
        role: TextWordRole,
        enabled: bool,
    },
    Properties { patch: Value, target: Option<TextWordTarget> },
    Layout { patch: Value },
    UniformScale { percent: f64 },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TextWordTarget {
    pub expected_text: String,
    pub expected_words: Vec<String>,
    pub indices: Vec<usize>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum TextStyleField {
    Color, FontWeight, FontStyle, FontFamily, FontSize, TextDecoration,
    LetterSpacing, WordSpacing, LineHeight, Opacity, TextTransform,
    TextAlign, TextGradient, WordX, WordY, WordRotation, WordScale,
    BoxBackgroundEnabled, BoxColor, BoxOpacity, BoxPaddingX, BoxPaddingY,
    BoxRadius, #[serde(rename = "boxRadiusTL")] BoxRadiusTl,
    #[serde(rename = "boxRadiusTR")] BoxRadiusTr,
    #[serde(rename = "boxRadiusBL")] BoxRadiusBl,
    #[serde(rename = "boxRadiusBR")] BoxRadiusBr,
    BoxRadiusLinked, BoxBorderWidth, BoxBorderColor, BoxStyle, BoxBlur,
    BoxShadow2, BoxGradientColorA, BoxGradientColorB, BoxGradientAngle, BoxGradientType,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum TextWordRole { Power, Keyword }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EffectKeyframeEdit {
    pub clip_id: String,
    pub property: String,
    pub time_ms: f64,
    pub value: Value,
}

use crate::model::{
    AppliedEffect, Background, Clip, CropSize, FontData, MediaAsset, MediaProxy, ProjectFolder,
    SourceMarker, SourceReview, TimeRange, TimelineMarker, Track, TransitionAlignment,
    TransitionEasing,
    TransitionPlacement, UploadedFile,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SplitTemporaryIds {
    pub left: String,
    pub right: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrimEdge {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrimRecovery {
    Soft,
    Full,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub enum RippleScope {
    #[serde(rename = "all-unlocked")]
    AllUnlocked,
    #[serde(rename = "selected-tracks")]
    SelectedTracks { trackIds: Vec<String> },
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartialTimeRange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransformPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flip_x: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flip_y: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_y: Option<f64>,
}

/// Wire-compatible editor command. Variant ↔ TS action string is 1:1.
/// Field casing is intentionally TS camelCase for byte-identical project JSON.
#[allow(non_snake_case)]
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedRampSegment {
    pub from_ms: f64,
    pub to_ms: f64,
    pub rate_percent: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", content = "payload")]
pub enum EditorCommand {
    #[serde(rename = "SOURCE_INSERT")]
    SourceInsert { clips: Vec<Clip>, atMs: f64 },
    #[serde(rename = "SOURCE_OVERWRITE")]
    SourceOverwrite { clips: Vec<Clip> },
    #[serde(rename = "LOAD_PROJECT")]
    LoadProject(serde_json::Value),
    #[serde(rename = "ADD_TRACK")]
    // A NAMED field, not a newtype variant. The TS factory sends
    // `{ type: "ADD_TRACK", payload: { track } }` — and the TS reducer reads
    // `command.payload.track`, so that wrapper is the frozen reference, not a
    // detail Rust may reinterpret. As `AddTrack(Track)` this variant expected
    // the payload to BE a track, so serde rejected every `ADD_TRACK` with
    // `missing field \`id\`` — the lane never reached the native store, and the
    // `ADD_CLIP` that follows was declined because its track did not exist.
    // Every sibling that carries a domain object already uses a named field
    // (`AddMediaAsset { asset }`, `AddFolder { folder }`, `AddClip { clip, .. }`);
    // this was the lone exception, and nothing pinned the shape.
    // `the_ts_facade_payload_shapes_deserialize` now does.
    AddTrack { track: Track },
    #[serde(rename = "REMOVE_TRACK")]
    RemoveTrack { trackId: String },
    #[serde(rename = "UPDATE_TRACK")]
    UpdateTrack {
        trackId: String,
        #[serde(default)]
        locked: Option<bool>,
        #[serde(default)]
        muted: Option<bool>,
        #[serde(default)]
        hidden: Option<bool>,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        order: Option<i32>,
        #[serde(default)]
        pairedTrackId: Option<String>,
        #[serde(default)]
        solo: Option<bool>,
    },
    #[serde(rename = "INSERT_TRACK_ABOVE")]
    InsertTrackAbove { sourceTrackId: String },
    #[serde(rename = "INSERT_TRACK_BELOW")]
    InsertTrackBelow { sourceTrackId: String },
    #[serde(rename = "CLONE_CLIP_TO_NEW_LANE")]
    CloneClipToNewLane { clipId: String, position: String },
    #[serde(rename = "ADD_CLIP")]
    AddClip {
        clip: Clip,
        #[serde(default)]
        trackId: Option<String>,
    },
    #[serde(rename = "OVERWRITE_CLIP")]
    OverwriteClip {
        clip: Clip,
        #[serde(default)]
        trackId: Option<String>,
    },
    #[serde(rename = "RESOLVE_OVERWRITE")]
    ResolveOverwrite { clipIds: Vec<String> },
    #[serde(rename = "ROLL_CLIP")]
    RollClip {
        leftClipId: String,
        rightClipId: String,
        deltaMs: f64,
    },
    #[serde(rename = "SLIP_CLIP")]
    SlipClip {
        clipId: String,
        deltaMediaMs: f64,
    },
    #[serde(rename = "SLIDE_CLIP")]
    SlideClip {
        clipId: String,
        deltaMs: f64,
    },
    #[serde(rename = "DELETE_CLIP")]
    DeleteClip { clipIds: Vec<String> },
    #[serde(rename = "CLEAR_ALL")]
    ClearAll,
    #[serde(rename = "SPLIT_CLIP")]
    SplitClip {
        clipId: String,
        splitTimeMs: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        temporaryIds: Option<SplitTemporaryIds>,
    },
    #[serde(rename = "CLONE_CLIP")]
    CloneClip { clipId: String },
    #[serde(rename = "LINK_CLIPS")]
    LinkClips { clipIds: Vec<String> },
    #[serde(rename = "UNLINK_CLIPS")]
    UnlinkClips { clipIds: Vec<String> },
    #[serde(rename = "MERGE_CLIPS")]
    MergeClips { clipIds: Vec<String> },
    #[serde(rename = "UNMERGE_CLIP")]
    UnmergeClip { clipId: String },
    #[serde(rename = "MOVE_CLIP")]
    MoveClip {
        clipId: String,
        newStart: f64,
        #[serde(default)]
        newTrackId: Option<String>,
    },
    #[serde(rename = "MOVE_LINKED_CLIPS")]
    MoveLinkedClips { clipId: String, newStart: f64, newTrackId: Option<String> },
    #[serde(rename = "CLOSE_GAPS")]
    CloseGaps,
    #[serde(rename = "ADD_EDIT_ALL")]
    AddEditAll { timeMs: f64 },
    #[serde(rename = "MAKE_SUBCLIP")]
    MakeSubclip { clipId: String, fromMs: f64, toMs: f64, name: String },
    #[serde(rename = "EXTRACT_AUDIO")]
    ExtractAudio { clipId: String },
    #[serde(rename = "INSERT_CLIP_BLOCK")]
    InsertClipBlock { clips: Vec<Clip>, atMs: f64, durationMs: f64 },
    #[serde(rename = "PASTE_INSERT")]
    PasteInsert { playheadMs: Option<f64> },
    #[serde(rename = "REGROUP_CAPTIONS")]
    RegroupCaptions { clipIds: Vec<String>, mode: String, linesPerCaption: Option<usize>, wordWidths: Option<Vec<f64>>, spaceWidth: Option<f64>, maxWidth: Option<f64> },
    #[serde(rename = "SET_SPEED_RAMP")]
    SetSpeedRamp { clipId: String, mode: String, segments: Vec<SpeedRampSegment> },
    #[serde(rename = "DUCK_AUDIO")]
    DuckAudio { musicTrackId: String, voiceTrackId: String, volumePercent: f64, padMs: f64, rampMs: f64 },
    #[serde(rename = "EDIT_KEYFRAME")]
    EditKeyframe { clipId: String, property: String, keyframeId: Option<String>, timeMs: Option<f64>, patch: Value, defaultValue: Option<f64> },
    #[serde(rename = "PASTE_KEYFRAME_TRACK")]
    PasteKeyframeTrack { clipId: String, property: String, source: Value, offsetMs: f64 },
    #[serde(rename = "FIT_CLIP_TO_CANVAS")]
    FitClipToCanvas { clipId: String, mode: String },
    #[serde(rename = "AUTO_CUT_SILENCE")]
    AutoCutSilence { clipId: String, regions: Vec<TimeRange> },
    #[serde(rename = "APPLY_CLIP_ATTRIBUTES")]
    ApplyClipAttributes { clipIds: Vec<String>, source: Value, flags: Value, remove: bool },
    #[serde(rename = "SET_CLIP_SPEED")]
    SetClipSpeed { clipIds: Vec<String>, speed: f64 },
    #[serde(rename = "UPDATE_CLIP")]
    UpdateClip {
        clipId: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        details: Option<Value>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        transform: Option<TransformPatch>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        display: Option<PartialTimeRange>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        trim: Option<PartialTimeRange>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        appliedEffects: Option<Vec<AppliedEffect>>,
        /// Repoint the clip at another registered asset (e.g. Audio Lab bake).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        assetId: Option<String>,
    },
    /// TS TRIM_CLIP carries absolute display (+optional trim), NOT a delta.
    #[serde(rename = "TRIM_CLIP")]
    TrimClip {
        clipId: String,
        display: TimeRange,
        #[serde(default)]
        trim: Option<TimeRange>,
    },
    #[serde(rename = "TRIM_CLIP_EDGE")]
    TrimClipEdge {
        clipId: String,
        edge: TrimEdge,
        newTrim: TimeRange,
        ripple: bool,
        #[serde(default)]
        recovery: Option<TrimRecovery>,
    },
    #[serde(rename = "APPLY_EFFECT")]
    ApplyEffect {
        clipId: String,
        effect: crate::model::AppliedEffect,
    },
    #[serde(rename = "REMOVE_EFFECT")]
    RemoveEffect { clipId: String, effectId: String },
    #[serde(rename = "UPDATE_EFFECT")]
    UpdateEffect {
        clipId: String,
        effectId: String,
        params: serde_json::Value,
    },
    #[serde(rename = "UPDATE_EFFECT_AT")]
    UpdateEffectAt {
        clipId: String,
        effectId: String,
        params: Value,
        keyframes: Vec<EffectKeyframeEdit>,
    },
    #[serde(rename = "TOGGLE_EFFECT")]
    ToggleEffect {
        clipId: String,
        effectId: String,
        enabled: bool,
    },
    /// Move an instance relative to another instance. None places it last.
    #[serde(rename = "MOVE_EFFECT")]
    MoveEffect {
        clipId: String,
        effectId: String,
        beforeEffectId: Option<String>,
    },
    #[serde(rename = "SET_CLIP_TEXT")]
    SetClipText { clipId: String, text: String },
    #[serde(rename = "EDIT_TEXT")]
    EditText { clipId: String, edit: TextEdit },
    #[serde(rename = "SET_ADJUSTMENT")]
    SetAdjustment { clipId: String, key: String, value: f64 },
    #[serde(rename = "APPLY_TRANSITION")]
    ApplyTransition {
        outgoingClipId: String,
        #[serde(default)]
        incomingClipId: Option<String>,
        kind: String,
        durationMs: f64,
        /// Transition id minted by the CALLER.
        ///
        /// WHY THIS EXISTS
        /// ---------------
        /// The TS and Rust reducers used to mint their OWN ids: TS used
        /// `nanoid()` and Rust used `uuid::Uuid::new_v4()`. Two different ids
        /// for one logical transition, so a `REMOVE_TRANSITION` carrying the
        /// TS id found nothing in the Rust project - the reducer returned
        /// false ("native declined REMOVE_TRANSITION"), the transition
        /// SURVIVED in the native project, and the facade's decline reconcile
        /// re-hydrated the TS store from Rust truth, so the deleted
        /// transition REAPPEARED in the UI.
        ///
        /// The caller owns the id: it is minted once, put on the wire, and
        /// both reducers adopt it. `None` keeps the old behaviour (Rust
        /// mints one) so a caller that does not care still works.
        #[serde(default)]
        transitionId: Option<String>,
        #[serde(default)]
        alignment: Option<TransitionAlignment>,
        #[serde(default)]
        easing: Option<TransitionEasing>,
        #[serde(default)]
        params: Option<std::collections::HashMap<String, serde_json::Value>>,
        #[serde(default)]
        reverse: Option<bool>,
        #[serde(default)]
        placement: Option<TransitionPlacement>,
    },
    #[serde(rename = "REMOVE_TRANSITION")]
    RemoveTransition { transitionId: String },
    #[serde(rename = "UPDATE_TRANSITION")]
    UpdateTransition {
        transitionId: String,
        changes: Value,
    },
    #[serde(rename = "SET_SELECTION")]
    SetSelection { clipIds: Vec<String> },
    #[serde(rename = "SET_PLAYHEAD")]
    SetPlayhead { timeMs: f64 },
    #[serde(rename = "SET_PLAYING")]
    SetPlaying { playing: bool },
    #[serde(rename = "SET_PLAYBACK_RATE")]
    SetPlaybackRate { rate: f64 },
    #[serde(rename = "SET_MARK_IN")]
    SetMarkIn { timeMs: Option<f64> },
    #[serde(rename = "SET_MARK_OUT")]
    SetMarkOut { timeMs: Option<f64> },
    #[serde(rename = "CLEAR_MARKS")]
    ClearMarks,
    #[serde(rename = "SET_ZOOM")]
    SetZoom { zoom: f64 },
    #[serde(rename = "SET_SCROLL")]
    SetScroll {
        #[serde(default)]
        scrollX: Option<f64>,
        #[serde(default)]
        scrollY: Option<f64>,
    },
    #[serde(rename = "SET_CANVAS")]
    SetCanvas { width: u32, height: u32 },
    #[serde(rename = "SET_FPS")]
    SetFps { fps: f64 },
    #[serde(rename = "SET_SEQUENCE_SETTINGS")]
    SetSequenceSettings {
        width: u32,
        height: u32,
        #[serde(rename = "fpsNum")]
        fps_num: u32,
        #[serde(rename = "fpsDen")]
        fps_den: u32,
        #[serde(rename = "parNum")]
        par_num: u32,
        #[serde(rename = "parDen")]
        par_den: u32,
    },
    #[serde(rename = "SET_PROJECT_NAME")]
    SetProjectName { name: String },
    #[serde(rename = "UNDO")]
    Undo,
    #[serde(rename = "REDO")]
    Redo,
    #[serde(rename = "SET_CLIP_LABEL")]
    SetClipLabel {
        clipId: String,
        label: Option<String>,
    },
    #[serde(rename = "SET_LAYOUT")]
    SetLayout(serde_json::Value),
    #[serde(rename = "SET_GLOBAL_GRADING")]
    SetGlobalGrading {
        #[serde(default)]
        enabled: Option<bool>,
        #[serde(default)]
        params: Option<serde_json::Value>,
    },
    /// Linear session gain applied post-mix (live playback and export).
    /// Persisted on the project; 1.0 = unity. The TS facade dispatches
    /// alongside `octavius_audio_session_set_volume` (same clamp, 0..=4).
    #[serde(rename = "SET_PROJECT_MASTER_VOLUME")]
    SetProjectMasterVolume { volume: f64 },
    #[serde(rename = "SET_ROTOSCOPE_PANEL_OPEN")]
    SetRotoscopePanelOpen { open: bool },
    #[serde(rename = "SET_ROTOSCOPE_PANEL_POSITION")]
    SetRotoscopePanelPosition { x: f64, y: f64 },
    #[serde(rename = "SET_TEXT_BEHIND_ROTOSCOPE")]
    SetTextBehindRotoscope { enabled: bool },
    #[serde(rename = "SET_CLIP_ROTOSCOPE_FLAGS")]
    SetClipRotoscopeFlags {
        clipId: String,
        #[serde(default)]
        isRotoscopeSubject: Option<Value>,
        #[serde(default)]
        rotoscopeSourceTrackId: Option<Value>,
        #[serde(default)]
        rotoscopeMatteSetId: Option<Value>,
        #[serde(default)]
        rotoscopeMatteVersion: Option<Value>,
        #[serde(default)]
        rotoscopeMatteQuality: Option<Value>,
    },
    #[serde(rename = "SET_AUDIO_GRAPH_PANEL_OPEN")]
    SetAudioGraphPanelOpen { open: bool },
    #[serde(rename = "SET_AUDIO_GRAPH_PANEL_POSITION")]
    SetAudioGraphPanelPosition { x: f64, y: f64 },
    #[serde(rename = "SET_CROP_TARGET")]
    SetCropTarget { target: Option<String> },
    #[serde(rename = "SET_CROP_AREA")]
    SetCropArea { area: [f64; 4] },
    #[serde(rename = "SET_CROP_SRC")]
    SetCropSrc { src: String },
    #[serde(rename = "SET_CROP_ELEMENT")]
    SetCropElement { element: Option<String> },
    #[serde(rename = "SET_CROP_STATE")]
    SetCropState {
        #[serde(default)]
        fileLoading: Option<bool>,
        #[serde(default)]
        step: Option<i32>,
        #[serde(default)]
        scale: Option<f64>,
        #[serde(default)]
        size: Option<CropSize>,
    },
    #[serde(rename = "CLEAR_CROP")]
    ClearCrop,
    #[serde(rename = "SET_EXPORT_STATE")]
    SetExportState {
        #[serde(default)]
        projectId: Option<String>,
        #[serde(default)]
        exporting: Option<bool>,
        #[serde(default)]
        exportType: Option<String>,
        #[serde(default)]
        exportProgress: Option<f64>,
        #[serde(default)]
        exportOutput: Option<Value>,
        #[serde(default)]
        displayProgressModal: Option<bool>,
        #[serde(default)]
        exportStage: Option<String>,
        #[serde(default)]
        exportDetail: Option<String>,
        #[serde(default)]
        exportElapsedMs: Option<f64>,
        #[serde(default)]
        exportEstimatedMs: Option<f64>,
        #[serde(default)]
        exportTotalFrames: Option<f64>,
        #[serde(default)]
        exportCurrentFrame: Option<f64>,
    },
    #[serde(rename = "SET_FOLDER_STATE")]
    SetFolderState {
        #[serde(default)]
        valueFolder: Option<String>,
        #[serde(default)]
        folderVideos: Option<Vec<Value>>,
    },
    #[serde(rename = "SET_TOOL")]
    SetTool { tool: crate::model::ActiveTool },
    #[serde(rename = "ADD_UPLOAD")]
    AddUpload { upload: UploadedFile },
    #[serde(rename = "UPDATE_UPLOAD")]
    UpdateUpload { id: String, patch: Value },
    #[serde(rename = "REMOVE_UPLOAD")]
    RemoveUpload { id: String },
    #[serde(rename = "CLEAR_UPLOADS")]
    ClearUploads,
    #[serde(rename = "ADD_FOLDER")]
    AddFolder { folder: ProjectFolder },
    #[serde(rename = "REMOVE_FOLDER")]
    RemoveFolder { id: String },
    #[serde(rename = "RENAME_FOLDER")]
    RenameFolder { id: String, name: String },
    #[serde(rename = "MOVE_FILE_TO_FOLDER")]
    MoveFileToFolder {
        fileId: String,
        folderId: Option<String>,
    },
    #[serde(rename = "ADD_MEDIA_ASSET")]
    AddMediaAsset { asset: MediaAsset },
    /// Source Monitor review checkpoint (Phase 2): whole-object replace
    /// of one asset's `sourceReview`. Non-undoable review metadata
    /// (see `is_undoable`); `None` clears the checkpoint.
    #[serde(rename = "UPDATE_MEDIA_ASSET_SOURCE_REVIEW")]
    UpdateMediaAssetSourceReview {
        assetId: String,
        sourceReview: Option<SourceReview>,
    },
    /// Attach (or replace) one asset's preview proxy. The proxy is a derived
    /// asset: the original's path, hash and storage mode are never replaced.
    #[serde(rename = "ATTACH_PROXY")]
    AttachProxy {
        assetId: String,
        proxy: MediaProxy,
    },
    /// Remove the proxy reference; its blob becomes GC-eligible.
    #[serde(rename = "DETACH_PROXY")]
    DetachProxy { assetId: String },
    /// Toggle preview use of an attached proxy. Export ignores it by contract.
    #[serde(rename = "SET_PROXY_ACTIVE")]
    SetProxyActive { assetId: String, active: bool },
    #[serde(rename = "SET_UPLOAD_MODAL")]
    SetUploadModal { show: bool },
    #[serde(rename = "SET_FONTS")]
    SetFonts { fonts: Vec<FontData> },
    #[serde(rename = "SET_TRACK_EFFECTS")]
    SetTrackEffects {
        trackId: String,
        effects: Vec<crate::model::AppliedEffect>,
    },
    #[serde(rename = "SET_KEYFRAME_TRACK")]
    SetKeyframeTrack {
        clipId: String,
        property: String,
        track: Value,
    },
    #[serde(rename = "REMOVE_KEYFRAME_TRACK")]
    RemoveKeyframeTrack { clipId: String, property: String },
    /// Atomic multi-channel track write: ONE dispatch, ONE undo entry. Mask
    /// path tracking produces six affine channels per run; applying them with
    /// six `SET_KEYFRAME_TRACK`s costs six history entries, so one undo press
    /// leaves a half-rewound affine that the evaluator samples as garbage.
    #[serde(rename = "SET_KEYFRAME_TRACKS")]
    SetKeyframeTracks { clipId: String, tracks: Value },
    #[serde(rename = "REMOVE_KEYFRAME_TRACKS")]
    RemoveKeyframeTracks {
        clipId: String,
        properties: Vec<String>,
    },
    #[serde(rename = "CLEAR_KEYFRAMES_FOR_CLIP")]
    ClearKeyframesForClip { clipId: String },
    #[serde(rename = "SET_BACKGROUND")]
    SetBackground { background: Background },
    #[serde(rename = "SET_VIEW_TIMELINE")]
    SetViewTimeline { visible: bool },
    #[serde(rename = "ADD_MARKER")]
    AddMarker { marker: TimelineMarker },
    #[serde(rename = "REMOVE_MARKER")]
    RemoveMarker { id: String },
    #[serde(rename = "UPDATE_MARKER")]
    UpdateMarker { id: String, updates: Value },
    #[serde(rename = "MOVE_MARKER")]
    MoveMarker { id: String, timeMs: f64 },
    #[serde(rename = "CLEAR_MARKERS")]
    ClearMarkers,
    #[serde(rename = "ADD_SOURCE_MARKER")]
    AddSourceMarker { marker: SourceMarker },
    #[serde(rename = "UPDATE_SOURCE_MARKER")]
    UpdateSourceMarker { id: String, updates: Value },
    #[serde(rename = "REMOVE_SOURCE_MARKER")]
    RemoveSourceMarker { id: String },
    #[serde(rename = "APPLY_SEGMENT_CACHE")]
    ApplySegmentCache {
        clipIds: Vec<String>,
        cacheId: String,
        compositionHash: String,
    },
    #[serde(rename = "INVALIDATE_SEGMENT_CACHE")]
    InvalidateSegmentCache { clipIds: Vec<String> },
    #[serde(rename = "SET_GUIDES")]
    SetGuides {
        #[serde(default)]
        visible: Option<bool>,
        #[serde(default)]
        composition: Option<Value>,
        #[serde(default)]
        aspectRatio: Option<Value>,
        #[serde(default)]
        safeZone: Option<Value>,
        #[serde(default)]
        customOverlay: Option<Value>,
    },
    #[serde(rename = "RIPPLE_DELETE")]
    RippleDelete {
        regions: Vec<TimeRange>,
        scope: RippleScope,
        #[serde(default = "default_true")]
        preserveLinkedSync: bool,
    },

    // -----------------------------------------------------------------------
    // §10.1 MISSING WIRE COMMANDS (created 2026-09-18)
    //
    // The logic already existed in `octavius-app` (`timeline_ops.rs`,
    // `keyframe_ops.rs`) but had no command / endpoint, so the native editor
    // could not reach it. These variants are the first-class surface.
    //
    // Clipboard variants (`COPY_SELECTION` / `PASTE_AT_PLAYHEAD` /
    // `CUT_SELECTION` / `EFFECT_COPY*` / `EFFECT_PASTE`) are STORE-LOCAL:
    // their buffers live on `Store` (TS keeps `clip-clipboard.ts` module-level
    // and the effect clipboard in a hook), so the reducer arms are documented
    // no-ops and `Store::dispatch` handles them before the history path.
    // -----------------------------------------------------------------------
    /// `timeline.tsx` handleCopy / menu-bar Copy. Empty `clipIds` ⇒ the current
    /// selection (TS reads the selection at the call site; native supports both).
    #[serde(rename = "COPY_SELECTION")]
    CopySelection {
        #[serde(default)]
        clipIds: Vec<String>,
    },
    /// Paste at the playhead: offset = playhead − min(from), fresh ids, link
    /// groups stripped, same source lanes, new clips selected.
    /// ONE history entry (TS writes N — shared-contract fix, ledger §10.1 + I.6).
    /// `playheadMs` overrides the store playhead when present.
    #[serde(rename = "PASTE_AT_PLAYHEAD")]
    PasteAtPlayhead {
        #[serde(default)]
        playheadMs: Option<f64>,
    },
    /// Cut = copy + transition-aware delete (`timeline_ops::cut_selection`).
    #[serde(rename = "CUT_SELECTION")]
    CutSelection {
        #[serde(default)]
        clipIds: Vec<String>,
    },
    /// `keyframe-engine.ts` add — same-time replace, then resort.
    #[serde(rename = "KEYFRAME_ADD")]
    KeyframeAdd {
        clipId: String,
        property: String,
        timeMs: f64,
        value: Value,
        #[serde(default)]
        interpolation: Option<String>,
        /// Optional deterministic id (TS generates one internally; the native
        /// editor needs addressable keys for follow-up edits + tests).
        #[serde(default)]
        keyframeId: Option<String>,
    },
    /// `keyframe-engine.ts` update — value and/or interpolation of one key.
    #[serde(rename = "KEYFRAME_UPDATE")]
    KeyframeUpdate {
        clipId: String,
        property: String,
        keyframeId: String,
        #[serde(default)]
        value: Option<Value>,
        #[serde(default)]
        interpolation: Option<String>,
    },
    /// `keyframe-engine.ts` remove — drop one key from the track.
    #[serde(rename = "KEYFRAME_REMOVE")]
    KeyframeRemove {
        clipId: String,
        property: String,
        keyframeId: String,
    },
    /// `keyframe-engine.ts` move — retime one key (resorts the track).
    #[serde(rename = "KEYFRAME_MOVE")]
    KeyframeMove {
        clipId: String,
        property: String,
        keyframeId: String,
        timeMs: f64,
    },
    /// `ai/tools/mask-tools.ts` + `control-item/common/mask-editor.tsx` add.
    /// `effectId` present ⇒ per-effect mask bag, absent ⇒ the clip mask bag.
    #[serde(rename = "MASK_ADD")]
    MaskAdd {
        clipId: String,
        mask: Value,
        #[serde(default)]
        effectId: Option<String>,
    },
    /// Replace the mask carrying `maskId` (canonicalized in place).
    #[serde(rename = "MASK_UPDATE")]
    MaskUpdate {
        clipId: String,
        maskId: String,
        mask: Value,
        #[serde(default)]
        effectId: Option<String>,
    },
    #[serde(rename = "MASK_REMOVE")]
    MaskRemove {
        clipId: String,
        maskId: String,
        #[serde(default)]
        effectId: Option<String>,
    },
    /// Clip-scoped shared mask asset: register the asset and bind it to the
    /// clip bag (`effectId` absent) or the named effect.
    #[serde(rename = "MASK_ASSET_CREATE")]
    MaskAssetCreate {
        clipId: String,
        asset: Value,
        #[serde(default)]
        effectId: Option<String>,
    },
    /// Merge a patch into the shared asset, bump its revision and rewrite every
    /// referencing binding (`patch.mask` replaces the mask payload).
    #[serde(rename = "MASK_ASSET_UPDATE")]
    MaskAssetUpdate {
        clipId: String,
        assetId: String,
        patch: Value,
    },
    /// Delete the asset. Refused while referenced unless `force` (which also
    /// removes the referencing bindings).
    #[serde(rename = "MASK_ASSET_DELETE")]
    MaskAssetDelete {
        clipId: String,
        assetId: String,
        #[serde(default)]
        force: bool,
    },
    /// Fork the asset into an independent copy (fresh revision) and bind it.
    #[serde(rename = "MASK_ASSET_DUPLICATE")]
    MaskAssetDuplicate {
        clipId: String,
        assetId: String,
        newAssetId: String,
        #[serde(default)]
        effectId: Option<String>,
    },
    /// Bind an existing shared asset to another bag.
    #[serde(rename = "MASK_ASSET_LINK")]
    MaskAssetLink {
        clipId: String,
        assetId: String,
        #[serde(default)]
        effectId: Option<String>,
    },
    /// Remove one binding; the shared asset and other references survive.
    #[serde(rename = "MASK_ASSET_UNLINK")]
    MaskAssetUnlink {
        clipId: String,
        assetId: String,
        #[serde(default)]
        effectId: Option<String>,
    },
    /// `hooks/use-effect-clipboard.ts` copy — buffer the named effects.
    #[serde(rename = "EFFECT_COPY")]
    EffectCopy {
        clipId: String,
        effectIds: Vec<String>,
    },
    /// `use-effect-clipboard.ts` copy-all — buffer every effect on the clip.
    #[serde(rename = "EFFECT_COPY_ALL")]
    EffectCopyAll { clipId: String },
    /// `use-effect-clipboard.ts` paste — append buffered effects with FRESH ids,
    /// force-enabled, `__preset` stripped (mirrors TS paste semantics).
    #[serde(rename = "EFFECT_PASTE")]
    EffectPaste { clipId: String },
    /// `§2 rectangle tool` — emit a REAL `ClipType::Shape` carrying the fields
    /// the native `render_shape` reads (`backgroundColor`, `borderRadius`,
    /// `width`, `height`). Replaces the old text-clip-flagged-as-shape path.
    #[serde(rename = "SHAPE_ADD")]
    ShapeAdd {
        clip: Clip,
        #[serde(default)]
        trackId: Option<String>,
    },
}

// ---- Factories: same names/args as TS `commands.ts` ----

/// TS: `addClip(clip, trackId?)`.
pub fn add_clip(clip: Clip, track_id: Option<String>) -> EditorCommand {
    EditorCommand::AddClip {
        clip,
        trackId: track_id,
    }
}
/// Overwrite clip: replaces overlapping material on track.
pub fn overwrite_clip_cmd(clip: Clip, track_id: Option<String>) -> EditorCommand {
    EditorCommand::OverwriteClip {
        clip,
        trackId: track_id,
    }
}
/// Roll edit: moves cut point between two adjacent clips.
pub fn roll_clip(left_clip_id: &str, right_clip_id: &str, delta_ms: f64) -> EditorCommand {
    EditorCommand::RollClip {
        leftClipId: left_clip_id.to_string(),
        rightClipId: right_clip_id.to_string(),
        deltaMs: delta_ms,
    }
}
/// Slip edit: shifts source media offset without moving timeline position.
pub fn slip_clip(clip_id: &str, delta_media_ms: f64) -> EditorCommand {
    EditorCommand::SlipClip {
        clipId: clip_id.to_string(),
        deltaMediaMs: delta_media_ms,
    }
}
/// Slide edit: moves clip between neighbours, adjusting head/tail trims.
pub fn slide_clip(clip_id: &str, delta_ms: f64) -> EditorCommand {
    EditorCommand::SlideClip {
        clipId: clip_id.to_string(),
        deltaMs: delta_ms,
    }
}
/// TS: `deleteClip(clipId)` delegates to `deleteClips([clipId])`.
pub fn delete_clip(clip_id: &str) -> EditorCommand {
    delete_clips(vec![clip_id.to_string()])
}
/// TS: `deleteClips(clipIds)`.
pub fn delete_clips(clip_ids: Vec<String>) -> EditorCommand {
    EditorCommand::DeleteClip { clipIds: clip_ids }
}
/// TS `resolveOverwrite(clipIds)` — drop-overwrite resolve after a drag
/// release. The moved clips (a placed link group) are NOT re-inserted —
/// they are already at their committed position; this command only resolves
/// the now-overlapping neighbours on each moved clip's lane.
pub fn resolve_overwrite(clip_ids: Vec<String>) -> EditorCommand {
    EditorCommand::ResolveOverwrite { clipIds: clip_ids }
}

/// TS: `moveClip(clipId, newStart, newTrackId?)`.
pub fn move_clip(clip_id: &str, new_start: f64, new_track_id: Option<String>) -> EditorCommand {
    EditorCommand::MoveClip {
        clipId: clip_id.to_string(),
        newStart: new_start,
        newTrackId: new_track_id,
    }
}
/// TS: `updateTransform(clipId, patch)` — partial transform on UPDATE_CLIP.
pub fn update_transform(clip_id: &str, patch: TransformPatch) -> EditorCommand {
    EditorCommand::UpdateClip {
        clipId: clip_id.to_string(),
        details: None,
        transform: Some(patch),
        display: None,
        trim: None,
        name: None,
        appliedEffects: None,
        assetId: None,
    }
}
/// TS: `updateDetails(clipId, patch)` — partial details on UPDATE_CLIP.
pub fn update_details(clip_id: &str, patch: Value) -> EditorCommand {
    EditorCommand::UpdateClip {
        clipId: clip_id.to_string(),
        details: Some(patch),
        transform: None,
        display: None,
        trim: None,
        name: None,
        appliedEffects: None,
        assetId: None,
    }
}
/// TS: `setVolume(clipId, percent)` — percent canonical 0–200, 100 = unity.
pub fn set_volume(clip_id: &str, percent_0_200: f64) -> EditorCommand {
    update_details(
        clip_id,
        serde_json::json!({"volume": percent_0_200.max(0.0).min(200.0)}),
    )
}
/// TS: `setOpacity(clipId, value)` — UI value is percent; engine stores 0–1.
pub fn set_opacity(clip_id: &str, value_percent: f64) -> EditorCommand {
    update_transform(
        clip_id,
        TransformPatch {
            opacity: Some((value_percent / 100.0).max(0.0).min(1.0)),
            ..Default::default()
        },
    )
}
/// TS: `setOpacityRaw(clipId, value01)` — already engine units.
pub fn set_opacity_raw(clip_id: &str, value_0_1: f64) -> EditorCommand {
    update_transform(
        clip_id,
        TransformPatch {
            opacity: Some(value_0_1.max(0.0).min(1.0)),
            ..Default::default()
        },
    )
}
/// TS: `applyEffect(clipId, kind, params, effectId?)`.
pub fn apply_effect(
    clip_id: &str,
    kind: &str,
    params: serde_json::Value,
    effect_id: Option<String>,
) -> EditorCommand {
    EditorCommand::ApplyEffect {
        clipId: clip_id.to_string(),
        effect: AppliedEffect {
            id: effect_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
            kind: kind.to_string(),
            params,
            enabled: true,
        },
    }
}
/// TS: `applyTransition(outgoingClipId, incomingClipId, kind, durationMs, params, options?)`.
///
/// The transition id is minted by the REDUCER (the old behaviour). Prefer
/// [`apply_transition_with_id`] when the caller owns the id: the TS command
/// boundary mints it so the TS store and the native store agree on it.
pub fn apply_transition(
    outgoing_clip_id: &str,
    incoming_clip_id: Option<String>,
    kind: &str,
    duration_ms: f64,
    params: std::collections::HashMap<String, serde_json::Value>,
    alignment: Option<TransitionAlignment>,
    easing: Option<TransitionEasing>,
    reverse: Option<bool>,
    placement: Option<TransitionPlacement>,
) -> EditorCommand {
    apply_transition_with_id(
        outgoing_clip_id,
        incoming_clip_id,
        kind,
        duration_ms,
        params,
        alignment,
        easing,
        reverse,
        placement,
        None,
    )
}

/// The same command, carrying the CALLER's transition id.
///
/// WHY THE ID HAS TO TRAVEL
/// ------------------------
/// The TS and Rust reducers used to mint their OWN ids: TS used `nanoid()`
/// and Rust used `uuid::Uuid::new_v4()`. Two different ids for one logical
/// transition, so a `REMOVE_TRANSITION` carrying the TS id found nothing in
/// the Rust project - the reducer returned false ("native declined
/// REMOVE_TRANSITION"), the transition SURVIVED in the native project, and
/// the facade's decline reconcile re-hydrated the TS store from Rust truth,
/// so the deleted transition REAPPEARED in the UI.
///
/// The caller owns the id: it is minted once, put on the wire, and both
/// reducers adopt it.
pub fn apply_transition_with_id(
    outgoing_clip_id: &str,
    incoming_clip_id: Option<String>,
    kind: &str,
    duration_ms: f64,
    params: std::collections::HashMap<String, serde_json::Value>,
    alignment: Option<TransitionAlignment>,
    easing: Option<TransitionEasing>,
    reverse: Option<bool>,
    placement: Option<TransitionPlacement>,
    transition_id: Option<String>,
) -> EditorCommand {
    EditorCommand::ApplyTransition {
        outgoingClipId: outgoing_clip_id.to_string(),
        incomingClipId: incoming_clip_id,
        kind: kind.to_string(),
        durationMs: duration_ms,
        transitionId: transition_id,
        alignment,
        easing,
        params: Some(params),
        reverse,
        placement,
    }
}
/// TS: `setSelection(clipIds)` — never undoable (engine skips history).
pub fn set_selection(clip_ids: Vec<String>) -> EditorCommand {
    EditorCommand::SetSelection { clipIds: clip_ids }
}
/// TS: `setPlayhead(timeMs)` — factory floors at zero; the reducer then
/// applies `clampPlayheadToContent`. Playhead-only, never undoable.
pub fn set_playhead(time_ms: f64) -> EditorCommand {
    EditorCommand::SetPlayhead {
        timeMs: time_ms.max(0.0),
    }
}
/// TS: `setZoom(zoom)`.
pub fn set_zoom(zoom: f64) -> EditorCommand {
    EditorCommand::SetZoom { zoom }
}
/// TS: `splitClip(clipId, splitTimeMs)`.
pub fn split_clip(clip_id: &str, split_time_ms: f64) -> EditorCommand {
    EditorCommand::SplitClip {
        clipId: clip_id.to_string(),
        splitTimeMs: split_time_ms,
        temporaryIds: None,
    }
}
/// TS: `setClipLabel(clipId, label?)` — label color key or undefined.
pub fn set_clip_label(clip_id: &str, label: Option<String>) -> EditorCommand {
    EditorCommand::SetClipLabel {
        clipId: clip_id.to_string(),
        label,
    }
}
/// TS: `linkClips(clipIds)` — assigns shared linkGroupId.
pub fn link_clips(clip_ids: Vec<String>) -> EditorCommand {
    EditorCommand::LinkClips { clipIds: clip_ids }
}
/// TS: `setTool(tool)` — engine tool union (editing-toolbar ids).
pub fn set_tool(tool: crate::model::ActiveTool) -> EditorCommand {
    EditorCommand::SetTool { tool }
}
/// TS: `selectClip(clipId)`.
pub fn select_clip(clip_id: &str) -> EditorCommand {
    set_selection(vec![clip_id.to_string()])
}
/// TS: `clearSelection()`.
pub fn clear_selection() -> EditorCommand {
    set_selection(Vec::new())
}
/// TS: `setScroll(scrollX?, scrollY?)`.
pub fn set_scroll(scroll_x: Option<f64>, scroll_y: Option<f64>) -> EditorCommand {
    EditorCommand::SetScroll {
        scrollX: scroll_x,
        scrollY: scroll_y,
    }
}
/// TS: `addTrack(track)`.
pub fn add_track(track: Track) -> EditorCommand {
    EditorCommand::AddTrack { track }
}
/// TS: `updateTrack(trackId, patch)` — no `pairedTrackId` convenience path.
pub fn update_track(
    track_id: &str,
    locked: Option<bool>,
    muted: Option<bool>,
    hidden: Option<bool>,
    name: Option<String>,
    order: Option<i32>,
) -> EditorCommand {
    EditorCommand::UpdateTrack {
        trackId: track_id.to_string(),
        locked,
        muted,
        hidden,
        name,
        order,
        pairedTrackId: None,
        solo: None,
    }
}
/// TS: `updateTrack(trackId, { solo })` — audio lanes only (enforced at UI;
/// the reducer records whatever it is given).
pub fn update_track_solo(track_id: &str, solo: bool) -> EditorCommand {
    EditorCommand::UpdateTrack {
        trackId: track_id.to_string(),
        locked: None,
        muted: None,
        hidden: None,
        name: None,
        order: None,
        pairedTrackId: None,
        solo: Some(solo),
    }
}
/// TS: `setTrackEffects(trackId, effects)` — replace-array semantics.
pub fn set_track_effects(
    track_id: &str,
    effects: Vec<crate::model::AppliedEffect>,
) -> EditorCommand {
    EditorCommand::SetTrackEffects {
        trackId: track_id.to_string(),
        effects,
    }
}
/// TS: `setCanvas(width, height)`.
pub fn set_canvas(width: u32, height: u32) -> EditorCommand {
    EditorCommand::SetCanvas { width, height }
}
/// TS: `setFps(fps)` — no silent clamping (Phase 4 D11); the reducer
/// validates against the unified bound and derives the rational timebase
/// atomically with the float shadow (D1).
pub fn set_fps(fps: f64) -> EditorCommand {
    EditorCommand::SetFps { fps }
}
/// TS: `setSequenceSettings(values)` — validation lives in the reducer
/// (Phase 4 D2), not in this factory.
#[allow(clippy::too_many_arguments)]
pub fn set_sequence_settings(
    width: u32,
    height: u32,
    fps_num: u32,
    fps_den: u32,
    par_num: u32,
    par_den: u32,
) -> EditorCommand {
    EditorCommand::SetSequenceSettings {
        width,
        height,
        fps_num,
        fps_den,
        par_num,
        par_den,
    }
}
/// TS: `setProjectName(name)`.
pub fn set_project_name(name: &str) -> EditorCommand {
    EditorCommand::SetProjectName {
        name: name.to_string(),
    }
}
/// TS: `cloneClip(clipId)`.
pub fn clone_clip(clip_id: &str) -> EditorCommand {
    EditorCommand::CloneClip {
        clipId: clip_id.to_string(),
    }
}
/// TS: `insertTrackAbove(sourceTrackId)`.
pub fn insert_track_above(source_track_id: &str) -> EditorCommand {
    EditorCommand::InsertTrackAbove {
        sourceTrackId: source_track_id.to_string(),
    }
}
/// TS: `insertTrackBelow(sourceTrackId)`.
pub fn insert_track_below(source_track_id: &str) -> EditorCommand {
    EditorCommand::InsertTrackBelow {
        sourceTrackId: source_track_id.to_string(),
    }
}
/// TS: `cloneClipToNewLane(clipId, position)`.
pub fn clone_clip_to_new_lane(clip_id: &str, position: &str) -> EditorCommand {
    EditorCommand::CloneClipToNewLane {
        clipId: clip_id.to_string(),
        position: position.to_string(),
    }
}
/// TS: `unlinkClips(clipIds)`.
pub fn unlink_clips(clip_ids: Vec<String>) -> EditorCommand {
    EditorCommand::UnlinkClips { clipIds: clip_ids }
}
/// TS: `mergeClips(clipIds)`.
pub fn merge_clips(clip_ids: Vec<String>) -> EditorCommand {
    EditorCommand::MergeClips { clipIds: clip_ids }
}
/// TS: `unmergeClip(clipId)`.
pub fn unmerge_clip(clip_id: &str) -> EditorCommand {
    EditorCommand::UnmergeClip {
        clipId: clip_id.to_string(),
    }
}
/// TS: `trimClip(clipId, display, trim?)`.
pub fn trim_clip(clip_id: &str, display: TimeRange, trim: Option<TimeRange>) -> EditorCommand {
    EditorCommand::TrimClip {
        clipId: clip_id.to_string(),
        display,
        trim,
    }
}
/// TS: `trimClipEdge(clipId, edge, newTrim, opts?)` — defaults to no ripple
/// with soft recovery.
pub fn trim_clip_edge(
    clip_id: &str,
    edge: TrimEdge,
    new_trim: TimeRange,
    ripple: Option<bool>,
    recovery: Option<TrimRecovery>,
) -> EditorCommand {
    EditorCommand::TrimClipEdge {
        clipId: clip_id.to_string(),
        edge,
        newTrim: new_trim,
        ripple: ripple.unwrap_or(false),
        recovery: Some(recovery.unwrap_or(TrimRecovery::Soft)),
    }
}
/// TS: `removeEffect(clipId, effectId)`.
pub fn remove_effect(clip_id: &str, effect_id: &str) -> EditorCommand {
    EditorCommand::RemoveEffect {
        clipId: clip_id.to_string(),
        effectId: effect_id.to_string(),
    }
}
/// TS: `updateEffectParams(clipId, effectId, params)`.
pub fn update_effect_params(
    clip_id: &str,
    effect_id: &str,
    params: serde_json::Value,
) -> EditorCommand {
    EditorCommand::UpdateEffect {
        clipId: clip_id.to_string(),
        effectId: effect_id.to_string(),
        params,
    }
}
/// TS: `toggleEffect(clipId, effectId, enabled)`.
pub fn toggle_effect(clip_id: &str, effect_id: &str, enabled: bool) -> EditorCommand {
    EditorCommand::ToggleEffect {
        clipId: clip_id.to_string(),
        effectId: effect_id.to_string(),
        enabled,
    }
}
/// TS: `removeTransition(transitionId)`.
pub fn remove_transition(transition_id: &str) -> EditorCommand {
    EditorCommand::RemoveTransition {
        transitionId: transition_id.to_string(),
    }
}
/// TS: `updateTransition(transitionId, changes)`.
pub fn update_transition(transition_id: &str, changes: serde_json::Value) -> EditorCommand {
    EditorCommand::UpdateTransition {
        transitionId: transition_id.to_string(),
        changes,
    }
}
/// TS: `setLayout(payload)` — JSON patch with `??` null-preserving semantics.
pub fn set_layout(patch: serde_json::Value) -> EditorCommand {
    EditorCommand::SetLayout(patch)
}
/// TS layout convenience factories; each emits `SET_LAYOUT`.
pub fn set_active_menu_item(menu_item: Option<String>) -> EditorCommand {
    set_layout(serde_json::json!({"activeMenuItem": menu_item}))
}
pub fn set_show_menu_item(show: bool) -> EditorCommand {
    set_layout(serde_json::json!({"showMenuItem": show}))
}
pub fn set_show_control_item(show: bool) -> EditorCommand {
    set_layout(serde_json::json!({"showControlItem": show}))
}
pub fn set_floating_control(control: Option<String>) -> EditorCommand {
    set_layout(serde_json::json!({"floatingControl": control}))
}
pub fn set_drawer_open(open: bool) -> EditorCommand {
    set_layout(serde_json::json!({"drawerOpen": open}))
}
pub fn set_show_video_scopes(show: bool) -> EditorCommand {
    set_layout(serde_json::json!({"showVideoScopes": show}))
}
pub fn set_workspace(workspace: &str) -> EditorCommand {
    set_layout(serde_json::json!({"workspace": workspace}))
}
/// TS: `updateClipProperties(clipId, patch)` — full display/trim ranges.
pub fn update_clip_properties(
    clip_id: &str,
    transform: Option<TransformPatch>,
    details: Option<serde_json::Value>,
    display: Option<TimeRange>,
    trim: Option<TimeRange>,
    name: Option<String>,
) -> EditorCommand {
    EditorCommand::UpdateClip {
        clipId: clip_id.to_string(),
        details,
        transform,
        display: display.map(|r| PartialTimeRange {
            from: Some(r.from),
            to: Some(r.to),
        }),
        trim: trim.map(|r| PartialTimeRange {
            from: Some(r.from),
            to: Some(r.to),
        }),
        name,
        appliedEffects: None,
        assetId: None,
    }
}
/// TS transform convenience builders.
pub fn set_rotation(clip_id: &str, degrees: f64) -> EditorCommand {
    update_transform(
        clip_id,
        TransformPatch {
            rotate: Some(degrees),
            ..Default::default()
        },
    )
}
pub fn set_position(clip_id: &str, x: f64, y: f64) -> EditorCommand {
    update_transform(
        clip_id,
        TransformPatch {
            x: Some(x),
            y: Some(y),
            ..Default::default()
        },
    )
}
pub fn set_scale(clip_id: &str, scale_x: f64, scale_y: f64) -> EditorCommand {
    update_transform(
        clip_id,
        TransformPatch {
            scale_x: Some(scale_x),
            scale_y: Some(scale_y),
            ..Default::default()
        },
    )
}
pub fn set_flip(clip_id: &str, flip_x: bool, flip_y: bool) -> EditorCommand {
    update_transform(
        clip_id,
        TransformPatch {
            flip_x: Some(flip_x),
            flip_y: Some(flip_y),
            ..Default::default()
        },
    )
}
/// TS details convenience builders.
pub fn set_clip_playback_rate(clip_id: &str, rate: f64) -> EditorCommand {
    update_details(
        clip_id,
        serde_json::json!({"playbackRate": rate.max(0.1).min(4.0)}),
    )
}
pub fn set_blur(clip_id: &str, value: f64) -> EditorCommand {
    update_details(clip_id, serde_json::json!({"blur": value}))
}
pub fn set_brightness(clip_id: &str, value: f64) -> EditorCommand {
    update_details(clip_id, serde_json::json!({"brightness": value}))
}
/// TS upload/folder/media/font factories.
pub fn add_upload(upload: UploadedFile) -> EditorCommand {
    EditorCommand::AddUpload { upload }
}
pub fn update_upload(id: &str, patch: serde_json::Value) -> EditorCommand {
    EditorCommand::UpdateUpload {
        id: id.to_string(),
        patch,
    }
}
pub fn remove_upload(id: &str) -> EditorCommand {
    EditorCommand::RemoveUpload { id: id.to_string() }
}
pub fn clear_uploads() -> EditorCommand {
    EditorCommand::ClearUploads
}
pub fn add_folder(folder: ProjectFolder) -> EditorCommand {
    EditorCommand::AddFolder { folder }
}
pub fn remove_folder(id: &str) -> EditorCommand {
    EditorCommand::RemoveFolder { id: id.to_string() }
}
/// TS: `removeTrack(trackId)`.
pub fn remove_track(track_id: &str) -> EditorCommand {
    EditorCommand::RemoveTrack {
        trackId: track_id.to_string(),
    }
}
pub fn rename_folder(id: &str, name: &str) -> EditorCommand {
    EditorCommand::RenameFolder {
        id: id.to_string(),
        name: name.to_string(),
    }
}
pub fn move_file_to_folder(file_id: &str, folder_id: Option<String>) -> EditorCommand {
    EditorCommand::MoveFileToFolder {
        fileId: file_id.to_string(),
        folderId: folder_id,
    }
}
pub fn add_media_asset(asset: MediaAsset) -> EditorCommand {
    EditorCommand::AddMediaAsset { asset }
}
pub fn update_media_asset_source_review(
    asset_id: &str,
    source_review: Option<SourceReview>,
) -> EditorCommand {
    EditorCommand::UpdateMediaAssetSourceReview {
        assetId: asset_id.to_string(),
        sourceReview: source_review,
    }
}
/// Attach (or replace) one asset's preview proxy.
pub fn attach_proxy(asset_id: &str, proxy: MediaProxy) -> EditorCommand {
    EditorCommand::AttachProxy {
        assetId: asset_id.to_string(),
        proxy,
    }
}
/// Remove the proxy reference of one asset.
pub fn detach_proxy(asset_id: &str) -> EditorCommand {
    EditorCommand::DetachProxy {
        assetId: asset_id.to_string(),
    }
}
/// Toggle preview use of an attached proxy.
pub fn set_proxy_active(asset_id: &str, active: bool) -> EditorCommand {
    EditorCommand::SetProxyActive {
        assetId: asset_id.to_string(),
        active,
    }
}
pub fn set_upload_modal(show: bool) -> EditorCommand {
    EditorCommand::SetUploadModal { show }
}
pub fn set_fonts(fonts: Vec<FontData>) -> EditorCommand {
    EditorCommand::SetFonts { fonts }
}
/// TS marker factories.
pub fn add_marker(marker: TimelineMarker) -> EditorCommand {
    EditorCommand::AddMarker { marker }
}
pub fn remove_marker(id: &str) -> EditorCommand {
    EditorCommand::RemoveMarker { id: id.to_string() }
}
pub fn update_marker(id: &str, updates: serde_json::Value) -> EditorCommand {
    EditorCommand::UpdateMarker {
        id: id.to_string(),
        updates,
    }
}
pub fn move_marker(id: &str, time_ms: f64) -> EditorCommand {
    EditorCommand::MoveMarker {
        id: id.to_string(),
        timeMs: time_ms,
    }
}
pub fn clear_markers() -> EditorCommand {
    EditorCommand::ClearMarkers
}
pub fn add_source_marker(marker: SourceMarker) -> EditorCommand {
    EditorCommand::AddSourceMarker { marker }
}
pub fn update_source_marker(id: &str, updates: serde_json::Value) -> EditorCommand {
    EditorCommand::UpdateSourceMarker {
        id: id.to_string(),
        updates,
    }
}
pub fn remove_source_marker(id: &str) -> EditorCommand {
    EditorCommand::RemoveSourceMarker { id: id.to_string() }
}
/// TS keyframe factories.
pub fn set_keyframe_track(
    clip_id: &str,
    property: &str,
    track: serde_json::Value,
) -> EditorCommand {
    EditorCommand::SetKeyframeTrack {
        clipId: clip_id.to_string(),
        property: property.to_string(),
        track,
    }
}
pub fn remove_keyframe_track(clip_id: &str, property: &str) -> EditorCommand {
    EditorCommand::RemoveKeyframeTrack {
        clipId: clip_id.to_string(),
        property: property.to_string(),
    }
}
/// Atomic `property -> track` batch write for one clip (see `SetKeyframeTracks`).
pub fn set_keyframe_tracks(clip_id: &str, tracks: serde_json::Value) -> EditorCommand {
    EditorCommand::SetKeyframeTracks {
        clipId: clip_id.to_string(),
        tracks,
    }
}
pub fn remove_keyframe_tracks(
    clip_id: &str,
    properties: Vec<String>,
) -> EditorCommand {
    EditorCommand::RemoveKeyframeTracks {
        clipId: clip_id.to_string(),
        properties,
    }
}
pub fn clear_keyframes_for_clip(clip_id: &str) -> EditorCommand {
    EditorCommand::ClearKeyframesForClip {
        clipId: clip_id.to_string(),
    }
}
/// TS playback factories.
pub fn set_playing(playing: bool) -> EditorCommand {
    EditorCommand::SetPlaying { playing }
}
pub fn set_mark_in(time_ms: Option<f64>) -> EditorCommand {
    EditorCommand::SetMarkIn { timeMs: time_ms }
}
pub fn set_mark_out(time_ms: Option<f64>) -> EditorCommand {
    EditorCommand::SetMarkOut { timeMs: time_ms }
}
pub fn clear_marks() -> EditorCommand {
    EditorCommand::ClearMarks
}
pub fn set_timeline_playback_rate(rate: f64) -> EditorCommand {
    EditorCommand::SetPlaybackRate { rate }
}
/// TS: `clearAll()`.
pub fn clear_all() -> EditorCommand {
    EditorCommand::ClearAll
}
/// TS: `setBackground(background)`.
pub fn set_background(background: Background) -> EditorCommand {
    EditorCommand::SetBackground { background }
}
/// TS: `setViewTimeline(visible)`.
pub fn set_view_timeline(visible: bool) -> EditorCommand {
    EditorCommand::SetViewTimeline { visible }
}

/// TS: `rippleDelete(regions, scope, opts)` — canonical timeline primitive.
pub fn ripple_delete(
    regions: Vec<TimeRange>,
    scope: RippleScope,
    preserve_linked_sync: bool,
) -> EditorCommand {
    EditorCommand::RippleDelete {
        regions,
        scope,
        preserveLinkedSync: preserve_linked_sync,
    }
}

/// TS `EDIT_MUTATION_COMMANDS`: structural timeline mutations used for
/// edit-driven media warm-up/play stabilization. This is command classification,
/// not UI wiring.
pub fn is_edit_mutation_command(cmd: &EditorCommand) -> bool {
    matches!(
        cmd,
        EditorCommand::SplitClip { .. }
            | EditorCommand::TrimClip { .. }
            | EditorCommand::TrimClipEdge { .. }
            | EditorCommand::MoveClip { .. }
            | EditorCommand::ResolveOverwrite { .. }
            | EditorCommand::CloneClip { .. }
            | EditorCommand::CloneClipToNewLane { .. }
            | EditorCommand::DeleteClip { .. }
            | EditorCommand::AddClip { .. }
            | EditorCommand::UpdateClip { .. }
            | EditorCommand::LinkClips { .. }
            | EditorCommand::UnlinkClips { .. }
            | EditorCommand::MergeClips { .. }
            | EditorCommand::UnmergeClip { .. }
            | EditorCommand::AddTrack { .. }
            | EditorCommand::RemoveTrack { .. }
            | EditorCommand::UpdateTrack { .. }
            | EditorCommand::SetTrackEffects { .. }
            | EditorCommand::InsertTrackAbove { .. }
            | EditorCommand::InsertTrackBelow { .. }
            | EditorCommand::ApplyTransition { .. }
            | EditorCommand::RemoveTransition { .. }
            | EditorCommand::ApplyEffect { .. }
            | EditorCommand::RemoveEffect { .. }
            | EditorCommand::ToggleEffect { .. }
            | EditorCommand::MoveEffect { .. }
            | EditorCommand::RippleDelete { .. }
            | EditorCommand::KeyframeAdd { .. }
            | EditorCommand::KeyframeUpdate { .. }
            | EditorCommand::KeyframeRemove { .. }
            | EditorCommand::KeyframeMove { .. }
            | EditorCommand::MaskAdd { .. }
            | EditorCommand::MaskUpdate { .. }
            | EditorCommand::MaskRemove { .. }
            | EditorCommand::MaskAssetCreate { .. }
            | EditorCommand::MaskAssetUpdate { .. }
            | EditorCommand::MaskAssetDelete { .. }
            | EditorCommand::MaskAssetDuplicate { .. }
            | EditorCommand::MaskAssetLink { .. }
            | EditorCommand::MaskAssetUnlink { .. }
            | EditorCommand::ShapeAdd { .. }
            | EditorCommand::AttachProxy { .. }
            | EditorCommand::DetachProxy { .. }
            | EditorCommand::SetProxyActive { .. }
            | EditorCommand::EffectPaste { .. }
            | EditorCommand::Undo
            | EditorCommand::Redo
            | EditorCommand::LoadProject(_)
    )
}

// ---------------------------------------------------------------------------
// §10.1 factories — the new command surface (2026-09-18).
// ---------------------------------------------------------------------------

/// TS: `handleCopy()` / menu-bar Copy — buffer the given selection (empty ⇒
/// the store's current selection).
pub fn copy_selection(clip_ids: Vec<String>) -> EditorCommand {
    EditorCommand::CopySelection { clipIds: clip_ids }
}
/// TS: `handlePaste()` — paste the clipboard at the playhead.
pub fn paste_at_playhead() -> EditorCommand {
    EditorCommand::PasteAtPlayhead { playheadMs: None }
}
/// TS: `handleCut()` — copy then delete.
pub fn cut_selection(clip_ids: Vec<String>) -> EditorCommand {
    EditorCommand::CutSelection { clipIds: clip_ids }
}
/// TS: `addKeyframe(track, time, value, interpolation?)`.
pub fn add_keyframe_cmd(
    clip_id: &str,
    property: &str,
    time_ms: f64,
    value: Value,
    interpolation: Option<&str>,
) -> EditorCommand {
    EditorCommand::KeyframeAdd {
        clipId: clip_id.to_string(),
        property: property.to_string(),
        timeMs: time_ms,
        value,
        interpolation: interpolation.map(str::to_string),
        keyframeId: None,
    }
}
/// TS: `updateKeyframe(track, id, patch)`.
pub fn update_keyframe(
    clip_id: &str,
    property: &str,
    keyframe_id: &str,
    value: Option<Value>,
    interpolation: Option<&str>,
) -> EditorCommand {
    EditorCommand::KeyframeUpdate {
        clipId: clip_id.to_string(),
        property: property.to_string(),
        keyframeId: keyframe_id.to_string(),
        value,
        interpolation: interpolation.map(str::to_string),
    }
}
/// TS: `removeKeyframe(track, id)`.
pub fn remove_keyframe(clip_id: &str, property: &str, keyframe_id: &str) -> EditorCommand {
    EditorCommand::KeyframeRemove {
        clipId: clip_id.to_string(),
        property: property.to_string(),
        keyframeId: keyframe_id.to_string(),
    }
}
/// TS: `moveKeyframe(track, id, newTime)`.
pub fn move_keyframe_cmd(
    clip_id: &str,
    property: &str,
    keyframe_id: &str,
    time_ms: f64,
) -> EditorCommand {
    EditorCommand::KeyframeMove {
        clipId: clip_id.to_string(),
        property: property.to_string(),
        keyframeId: keyframe_id.to_string(),
        timeMs: time_ms,
    }
}
/// TS: `mask-tools.ts` add — clip mask (`effect_id` None) or per-effect mask.
pub fn add_mask(clip_id: &str, mask: Value, effect_id: Option<String>) -> EditorCommand {
    EditorCommand::MaskAdd {
        clipId: clip_id.to_string(),
        mask,
        effectId: effect_id,
    }
}
/// TS: mask editor commit — replace the mask carrying `mask_id`.
pub fn update_mask(
    clip_id: &str,
    mask_id: &str,
    mask: Value,
    effect_id: Option<String>,
) -> EditorCommand {
    EditorCommand::MaskUpdate {
        clipId: clip_id.to_string(),
        maskId: mask_id.to_string(),
        mask,
        effectId: effect_id,
    }
}
/// TS: mask editor delete.
pub fn remove_mask(clip_id: &str, mask_id: &str, effect_id: Option<String>) -> EditorCommand {
    EditorCommand::MaskRemove {
        clipId: clip_id.to_string(),
        maskId: mask_id.to_string(),
        effectId: effect_id,
    }
}
/// Shared mask asset: create + bind.
pub fn create_mask_asset(
    clip_id: &str,
    asset: Value,
    effect_id: Option<String>,
) -> EditorCommand {
    EditorCommand::MaskAssetCreate {
        clipId: clip_id.to_string(),
        asset,
        effectId: effect_id,
    }
}
/// Shared mask asset: patch + bump revision + rewrite bindings.
pub fn update_mask_asset(clip_id: &str, asset_id: &str, patch: Value) -> EditorCommand {
    EditorCommand::MaskAssetUpdate {
        clipId: clip_id.to_string(),
        assetId: asset_id.to_string(),
        patch,
    }
}
/// Shared mask asset: delete (guarded unless `force`).
pub fn delete_mask_asset(clip_id: &str, asset_id: &str, force: bool) -> EditorCommand {
    EditorCommand::MaskAssetDelete {
        clipId: clip_id.to_string(),
        assetId: asset_id.to_string(),
        force,
    }
}
/// Shared mask asset: fork into an independent copy and bind it.
pub fn duplicate_mask_asset(
    clip_id: &str,
    asset_id: &str,
    new_asset_id: &str,
    effect_id: Option<String>,
) -> EditorCommand {
    EditorCommand::MaskAssetDuplicate {
        clipId: clip_id.to_string(),
        assetId: asset_id.to_string(),
        newAssetId: new_asset_id.to_string(),
        effectId: effect_id,
    }
}
/// Shared mask asset: bind an existing asset to another bag.
pub fn link_mask_asset(clip_id: &str, asset_id: &str, effect_id: Option<String>) -> EditorCommand {
    EditorCommand::MaskAssetLink {
        clipId: clip_id.to_string(),
        assetId: asset_id.to_string(),
        effectId: effect_id,
    }
}
/// Shared mask asset: remove one binding only.
pub fn unlink_mask_asset(clip_id: &str, asset_id: &str, effect_id: Option<String>) -> EditorCommand {
    EditorCommand::MaskAssetUnlink {
        clipId: clip_id.to_string(),
        assetId: asset_id.to_string(),
        effectId: effect_id,
    }
}
/// TS: `use-effect-clipboard.ts` copy.
pub fn copy_effects(clip_id: &str, effect_ids: Vec<String>) -> EditorCommand {
    EditorCommand::EffectCopy {
        clipId: clip_id.to_string(),
        effectIds: effect_ids,
    }
}
/// TS: `use-effect-clipboard.ts` copy-all.
pub fn copy_all_effects(clip_id: &str) -> EditorCommand {
    EditorCommand::EffectCopyAll {
        clipId: clip_id.to_string(),
    }
}
/// TS: `use-effect-clipboard.ts` paste.
pub fn paste_effects(clip_id: &str) -> EditorCommand {
    EditorCommand::EffectPaste {
        clipId: clip_id.to_string(),
    }
}
/// §2 rectangle tool — emit a real `ClipType::Shape`.
pub fn add_shape(clip: Clip, track_id: Option<String>) -> EditorCommand {
    EditorCommand::ShapeAdd {
        clip,
        trackId: track_id,
    }
}

fn default_true() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{TrackGroup, TrackType};

    fn wire_tag(cmd: EditorCommand) -> String {
        serde_json::to_value(&cmd).unwrap()["type"]
            .as_str()
            .unwrap()
            .to_string()
    }

    /// The TS facade sends the adjacently-tagged `{ type, payload }` object that
    /// `engine/commands.ts` builds. **Every one of those shapes must
    /// deserialize**, or the command is rejected at the boundary and the native
    /// store silently never learns about the edit.
    ///
    /// This is the seam that made the native preview black. `AddTrack` used to be
    /// a NEWTYPE variant — `AddTrack(Track)` — so its `payload` **had to be** the
    /// track itself. `commands.ts`'s `addTrack` wraps it as `{ track }` instead,
    /// and the TS reducer reads `command.payload.track`, so TS is the frozen
    /// reference and Rust was the side that was wrong. Serde therefore rejected
    /// every `ADD_TRACK` with `missing field \`id\``. The lane never reached
    /// Rust, and the `ADD_CLIP` that follows was then declined by the reducer
    /// because its track did not exist. The UI showed the clip; Rust had nothing
    /// to render — which is exactly a black native monitor.
    ///
    /// The variant is now a named-field struct, like every sibling that carries a
    /// domain object (`AddMediaAsset { asset }`, `AddFolder { folder }`,
    /// `AddClip { clip, trackId }`). It was the lone exception.
    ///
    /// Nothing pinned this: the TS tests use a fake router (so they never touch
    /// serde) and no Rust test built a command from TS-shaped JSON. The JSON
    /// below is written out **literally**, as `commands.ts` produces it, so a
    /// change on either side that breaks the contract fails here.
    #[test]
    fn the_ts_facade_payload_shapes_deserialize() {
        // `addTrack(track)` -> `{ type: "ADD_TRACK", payload: { track } }`
        let add_track = serde_json::json!({
            "type": "ADD_TRACK",
            "payload": { "track": {
                "id": "t1",
                "type": "video",
                "group": "video",
                "name": "V1",
                "order": 0,
                "locked": false,
                "muted": false,
                "hidden": false,
                "clipIds": [],
            }},
        });
        let parsed: Result<EditorCommand, _> = serde_json::from_value(add_track.clone());
        assert!(
            parsed.is_ok(),
            "ADD_TRACK as `commands.ts` `addTrack` builds it must deserialize, \
             or no lane ever reaches the native store. Error: {:?}\nJSON: {add_track}",
            parsed.err()
        );
        assert_eq!(
            parsed.unwrap(),
            EditorCommand::AddTrack {
                track: Track {
                    id: "t1".into(),
                    track_type: TrackType::Video,
                    group: TrackGroup::Video,
                    name: "V1".into(),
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
            "the wire form must round-trip into the SAME value the reducer expects"
        );

        // `addClip(clip, trackId)` -> `{ type: "ADD_CLIP", payload: { clip, trackId } }`
        let add_clip = serde_json::json!({
            "type": "ADD_CLIP",
            "payload": {
                "clip": {
                    "id": "c1",
                    "type": "video",
                    "trackId": "t1",
                    "name": "clip.mp4",
                    "display": { "from": 0.0, "to": 2000.0 },
                    "trim": { "from": 0.0, "to": 2000.0 },
                    "details": { "src": "http://asset.localhost/C%3A%5Ca.mp4" },
                },
                "trackId": "t1",
            },
        });
        let parsed: EditorCommand = serde_json::from_value(add_clip.clone())
            .unwrap_or_else(|e| panic!("ADD_CLIP must deserialize: {e}\nJSON: {add_clip}"));
        match parsed {
            EditorCommand::AddClip { clip, trackId } => {
                assert_eq!(clip.id, "c1");
                assert_eq!(trackId.as_deref(), Some("t1"));
                // The source is what the native renderer decodes. If it does not
                // survive deserialization the clip renders transparent.
                assert_eq!(
                    clip.details.get("src").and_then(|v| v.as_str()),
                    Some("http://asset.localhost/C%3A%5Ca.mp4"),
                    "`details.src` must survive the command boundary"
                );
            }
            other => panic!("expected AddClip, got {other:?}"),
        }
    }

    /// The two commands that MUST travel together for a drop to land: the lane
    /// first, then the clip on it. `commands.ts` wraps the lane as `{ track }`,
    /// so this asserts the pair as a unit — a shape that deserializes alone but
    /// not in sequence would still drop the clip.
    #[test]
    fn a_drop_batch_carries_the_lane_and_the_clip_with_one_identity() {
        let batch = serde_json::json!([
            { "type": "ADD_TRACK", "payload": { "track": {
                "id": "lane-1", "type": "video", "group": "video", "name": "V1",
                "order": 0, "locked": false, "muted": false, "hidden": false, "clipIds": [],
            }}},
            { "type": "ADD_CLIP", "payload": {
                "clip": {
                    "id": "clip-1", "type": "video", "trackId": "lane-1", "name": "m.mp4",
                    "display": { "from": 0.0, "to": 1000.0 },
                    "trim": { "from": 0.0, "to": 1000.0 },
                    "details": { "src": "http://asset.localhost/C%3A%5Cm.mp4" },
                },
                "trackId": "lane-1",
            }},
        ]);

        let parsed: Vec<EditorCommand> =
            serde_json::from_value(batch).expect("a drop batch must deserialize as a unit");
        assert_eq!(parsed.len(), 2);
        assert!(matches!(parsed[0], EditorCommand::AddTrack { .. }));
        assert!(matches!(parsed[1], EditorCommand::AddClip { .. }));
    }

    /// Wire tags must equal TS action strings byte-for-byte.
    #[test]
    fn wire_tags_match_ts_action_strings() {
        let cases: Vec<(EditorCommand, &str)> = vec![
            (delete_clip("c1"), "DELETE_CLIP"),
            (set_playhead(10.0), "SET_PLAYHEAD"),
            (set_selection(vec!["a".into()]), "SET_SELECTION"),
            (set_zoom(2.0), "SET_ZOOM"),
            (EditorCommand::Undo, "UNDO"),
            (EditorCommand::Redo, "REDO"),
            (
                EditorCommand::SetPlaybackRate { rate: 1.5 },
                "SET_PLAYBACK_RATE",
            ),
            (EditorCommand::ClearMarks, "CLEAR_MARKS"),
            (
                EditorCommand::AddFolder {
                    folder: ProjectFolder {
                        id: "f".into(),
                        name: "F".into(),
                        created_at: 0,
                    },
                },
                "ADD_FOLDER",
            ),
            (
                EditorCommand::SetGuides {
                    visible: Some(true),
                    composition: None,
                    aspectRatio: None,
                    safeZone: None,
                    customOverlay: None,
                },
                "SET_GUIDES",
            ),
        ];
        for (cmd, tag) in cases {
            assert_eq!(wire_tag(cmd), tag, "wire tag for {tag}");
        }
        let v = serde_json::to_value(EditorCommand::RippleDelete {
            regions: vec![crate::model::TimeRange {
                from: 1000.0,
                to: 2000.0,
            }],
            scope: RippleScope::AllUnlocked,
            preserveLinkedSync: true,
        })
        .unwrap();
        assert_eq!(v["type"], "RIPPLE_DELETE");
        assert_eq!(v["payload"]["scope"]["mode"], "all-unlocked");

        // Payload keys are TS camelCase.
        let v = serde_json::to_value(move_clip("c", 500.0, None)).unwrap();
        assert!(v["payload"]["newStart"].is_number());
        assert!(v["payload"]["clipId"].is_string());
        let v = serde_json::to_value(EditorCommand::SetScroll {
            scrollX: Some(10.0),
            scrollY: Some(20.0),
        })
        .unwrap();
        assert_eq!(v["payload"]["scrollX"], 10.0);
        assert_eq!(v["payload"]["scrollY"], 20.0);
    }

    #[test]
    fn delete_clip_payload_matches_ts_clip_ids_array() {
        let v = serde_json::to_value(delete_clip("c1")).unwrap();
        assert_eq!(v["payload"]["clipIds"], serde_json::json!(["c1"]));
    }

    #[test]
    fn set_volume_writes_percent_details() {
        let EditorCommand::UpdateClip {
            details: Some(patch),
            ..
        } = set_volume("c", 150.0)
        else {
            panic!("wrong variant")
        };
        assert_eq!(patch["volume"], 150.0);
    }

    /// §10.1 wire tags — the new command surface must serialize to the exact
    /// SCREAMING_SNAKE `{type}` string the native shell / parity harness sees.
    #[test]
    fn new_command_wire_tags_are_screaming_snake() {
        let cases: Vec<(EditorCommand, &str)> = vec![
            (copy_selection(vec!["a".into()]), "COPY_SELECTION"),
            (paste_at_playhead(), "PASTE_AT_PLAYHEAD"),
            (cut_selection(vec!["a".into()]), "CUT_SELECTION"),
            (
                add_keyframe_cmd("c", "opacity", 0.0, Value::from(1.0), None),
                "KEYFRAME_ADD",
            ),
            (
                update_keyframe("c", "opacity", "k", None, Some("hold")),
                "KEYFRAME_UPDATE",
            ),
            (remove_keyframe("c", "opacity", "k"), "KEYFRAME_REMOVE"),
            (
                move_keyframe_cmd("c", "opacity", "k", 100.0),
                "KEYFRAME_MOVE",
            ),
            (add_mask("c", Value::Null, None), "MASK_ADD"),
            (update_mask("c", "m", Value::Null, None), "MASK_UPDATE"),
            (remove_mask("c", "m", None), "MASK_REMOVE"),
            (copy_effects("c", vec!["e".into()]), "EFFECT_COPY"),
            (copy_all_effects("c"), "EFFECT_COPY_ALL"),
            (paste_effects("c"), "EFFECT_PASTE"),
        ];
        for (cmd, tag) in cases {
            assert_eq!(wire_tag(cmd), tag, "wire tag for {tag}");
        }
    }

    /// The §10.1 payloads must round-trip through serde (the parity harness
    /// deserializes what the shell serializes).
    #[test]
    fn new_command_payloads_round_trip() {
        let cmds = vec![
            copy_selection(vec!["a".into(), "b".into()]),
            paste_at_playhead(),
            cut_selection(vec!["a".into()]),
            add_keyframe_cmd("c", "opacity", 250.0, Value::from(0.5), Some("linear")),
            update_keyframe("c", "opacity", "k1", Some(Value::from(0.25)), None),
            remove_keyframe("c", "opacity", "k1"),
            move_keyframe_cmd("c", "opacity", "k1", 900.0),
            add_mask("c", serde_json::json!({"id": "m1"}), Some("fx1".into())),
            update_mask("c", "m1", serde_json::json!({"id": "m1"}), None),
            remove_mask("c", "m1", None),
            copy_effects("c", vec!["e1".into()]),
            copy_all_effects("c"),
            paste_effects("c"),
        ];
        for cmd in cmds {
            let json = serde_json::to_value(&cmd).unwrap();
            let back: EditorCommand = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(back, cmd, "round trip for {json}");
        }
    }

    /// Keyframe / mask / shape edits are structural edits (media warm-up class).
    #[test]
    fn new_structural_commands_are_edit_mutations() {
        assert!(is_edit_mutation_command(&add_keyframe_cmd(
            "c",
            "opacity",
            0.0,
            Value::from(1.0),
            None
        )));
        assert!(is_edit_mutation_command(&add_mask("c", Value::Null, None)));
        assert!(is_edit_mutation_command(&paste_effects("c")));
        // Copying is not a mutation of committed state.
        assert!(!is_edit_mutation_command(&copy_selection(vec!["a".into()])));
    }
}
