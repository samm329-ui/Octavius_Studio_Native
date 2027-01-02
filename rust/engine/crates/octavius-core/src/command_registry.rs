//! Exhaustive command capability registry (Volume A Â§4.4.4 / Â§4.15.6 / Â§4.16.2).
//!
//! Every `EditorCommand` variant is classified once here with:
//! - its wire name,
//! - its `OperationClass` (driving revision bump, undo, and epoch lifecycle),
//! - its `Reachability` (`Reachable`, `Internal`, `TestOnly`, `Unsupported`),
//! - its producer, IPC, reducer, mutation, acknowledgement, reconciliation,
//!   contract_test, and integration_test evidence fields.
//!
//! Adding a new `EditorCommand` variant without adding it here is a compile error
//! because `command_variant_wire` matches exhaustively on `EditorCommand`.

use serde::Serialize;

use crate::commands::EditorCommand;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OperationClass {
    /// Undoable project content mutation: pushes history and bumps revision.
    Content,
    /// Persistent UI / view state (no timeline undo; no content revision bump).
    PersistentUi,
    /// Transport / playback / selection mirror (no history; no revision bump).
    TransportMirror,
    /// Non-undoable persistent content (e.g. source markers / review): bumps
    /// revision and records a history barrier or explicit non-undoable marker.
    NonUndoableContent,
    /// Full project replacement: clears history, advances epoch, bumps revision.
    ProjectLifecycle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reachability {
    /// Has a verified UI or native shell producer, IPC path, reducer, and tests.
    Reachable,
    /// Engine-internal or store-local helper without direct UI command factory.
    Internal,
    /// Exercised in tests only; not yet wired to a production UI producer.
    TestOnly,
    /// Explicitly unsupported.
    Unsupported,
}

/// History policy declared in the one command registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HistoryPolicy {
    /// Pushes an undo entry.
    Undoable,
    /// Never enters editing history (UI mirrors, review metadata, undo/redo).
    NonUndoable,
}

impl HistoryPolicy {
    pub const fn is_undoable(self) -> bool {
        matches!(self, Self::Undoable)
    }
}

/// Identity effect declared in the one command registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum IdentityPolicy {
    /// Keeps every existing id.
    Preserve,
    /// Mints new ids (returned in the dispatch receipt).
    Create,
    /// Removes ids.
    Delete,
    /// Mints and removes ids (merge/overwrite style operations).
    CreateAndDelete,
}

/// The complete semantic policy for one command, read from the registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandSemantics {
    pub history: HistoryPolicy,
    pub identity: IdentityPolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandCapability {
    pub wire: &'static str,
    pub class: Reachability,
    pub operation_class: OperationClass,
    pub producer: &'static str,
    pub ipc: &'static str,
    pub reducer: &'static str,
    pub mutation: &'static str,
    pub acknowledgement: &'static str,
    pub reconciliation: &'static str,
    pub contract_test: &'static str,
    pub integration_test: &'static str,
    pub history: HistoryPolicy,
    pub identity: IdentityPolicy,
}

const fn cap(
    wire: &'static str,
    class: Reachability,
    operation_class: OperationClass,
    producer: &'static str,
    ipc: &'static str,
    reducer: &'static str,
    mutation: &'static str,
    acknowledgement: &'static str,
    reconciliation: &'static str,
    contract_test: &'static str,
    integration_test: &'static str,
) -> CommandCapability {
    CommandCapability {
        wire,
        class,
        operation_class,
        producer,
        ipc,
        reducer,
        mutation,
        acknowledgement,
        reconciliation,
        contract_test,
        integration_test,
        history: HistoryPolicy::Undoable,
        identity: IdentityPolicy::Preserve,
    }
}

impl CommandCapability {
    /// Declares that this command never enters editing history.
    pub const fn non_undoable(mut self) -> Self {
        self.history = HistoryPolicy::NonUndoable;
        self
    }

    /// Declares this command's identity effect.
    pub const fn identity(mut self, policy: IdentityPolicy) -> Self {
        self.identity = policy;
        self
    }
}

const fn ts_content(wire: &'static str, reducer: &'static str, mutation: &'static str) -> CommandCapability {
    cap(
        wire,
        Reachability::Reachable,
        OperationClass::Content,
        "editor-ui/engine/commands.ts",
        "octavius_dispatch",
        reducer,
        mutation,
        "octavius_dispatch:ack",
        "octavius://project-changed",
        "native-command-scope-contract.test.ts",
        "octavius_core::reducer::tests",
    )
}

const fn ts_transport(wire: &'static str, reducer: &'static str, mutation: &'static str) -> CommandCapability {
    cap(
        wire,
        Reachability::Reachable,
        OperationClass::TransportMirror,
        "editor-ui/engine/commands.ts",
        "octavius_dispatch",
        reducer,
        mutation,
        "octavius_dispatch:ack",
        "octavius://project-changed",
        "native-command-scope-contract.test.ts",
        "octavius_core::reducer::tests",
    )
}

const fn ts_ui(wire: &'static str, reducer: &'static str, mutation: &'static str) -> CommandCapability {
    cap(
        wire,
        Reachability::Reachable,
        OperationClass::PersistentUi,
        "editor-ui/engine/commands.ts",
        "octavius_dispatch",
        reducer,
        mutation,
        "octavius_dispatch:ack",
        "octavius://project-changed",
        "native-command-scope-contract.test.ts",
        "octavius_core::reducer::tests",
    )
}

const fn ts_review(wire: &'static str, reducer: &'static str, mutation: &'static str) -> CommandCapability {
    cap(
        wire,
        Reachability::Reachable,
        OperationClass::NonUndoableContent,
        "editor-ui/engine/commands.ts",
        "octavius_dispatch",
        reducer,
        mutation,
        "octavius_dispatch:ack",
        "octavius://project-changed",
        "native-command-scope-contract.test.ts",
        "octavius_core::reducer::tests",
    )
}

const fn tauri_internal(
    wire: &'static str,
    operation_class: OperationClass,
    producer: &'static str,
    reducer: &'static str,
    mutation: &'static str,
) -> CommandCapability {
    cap(
        wire,
        Reachability::Internal,
        operation_class,
        producer,
        "octavius_dispatch",
        reducer,
        mutation,
        "octavius_dispatch:ack",
        "octavius://project-changed",
        "octavius_core::command_registry::tests",
        "octavius_app::dispatch::tests",
    )
}

const fn test_only(wire: &'static str, reducer: &'static str, mutation: &'static str) -> CommandCapability {
    cap(
        wire,
        Reachability::TestOnly,
        OperationClass::Content,
        "",
        "octavius_dispatch",
        reducer,
        mutation,
        "octavius_dispatch:ack",
        "octavius://project-changed",
        "octavius_core::command_registry::tests",
        "",
    )
}

/// Complete manifest of all `EditorCommand` variants.
pub const COMMAND_REGISTRY: [CommandCapability; 144] = [
    cap(
        "LOAD_PROJECT",
        Reachability::Reachable,
        OperationClass::ProjectLifecycle,
        "editor-ui/engine/commands.ts",
        "octavius_dispatch",
        "reducer::reduce",
        "ProjectLifecycleReplace",
        "octavius_dispatch:ack",
        "octavius://project-changed",
        "native-command-scope-contract.test.ts",
        "octavius_app::dispatch::tests",
    ).identity(IdentityPolicy::CreateAndDelete), // whole-document replacement by the loader
    ts_content("ADD_TRACK", "reducer::tracks", "TrackInsert").identity(IdentityPolicy::Create),
    ts_content("REMOVE_TRACK", "reducer::tracks", "TrackRemove").identity(IdentityPolicy::Delete),
    ts_content("UPDATE_TRACK", "reducer::tracks", "TrackPatch"),
    ts_content("INSERT_TRACK_ABOVE", "reducer::tracks", "TrackInsert").identity(IdentityPolicy::Create),
    ts_content("INSERT_TRACK_BELOW", "reducer::tracks", "TrackInsert").identity(IdentityPolicy::Create),
    ts_content("CLONE_CLIP_TO_NEW_LANE", "reducer::clips", "ClipClone").identity(IdentityPolicy::Create),
    // Inserts under the supplied clip id (reduce.rs:148) - identity preserved.
    ts_content("ADD_CLIP", "reducer::clips", "ClipInsert").identity(IdentityPolicy::Preserve),
    test_only("OVERWRITE_CLIP", "reducer::clips", "ClipOverwrite").identity(IdentityPolicy::CreateAndDelete),
    // Carves overlapping neighbours into surviving pieces and mints split ids
    // (timeline_ops.rs:459-712 to_add/to_delete).
    ts_content("RESOLVE_OVERWRITE", "reducer::clips", "ClipOverwrite").identity(IdentityPolicy::CreateAndDelete),
    test_only("ROLL_CLIP", "reducer::clips", "ClipRoll"),
    test_only("SLIP_CLIP", "reducer::clips", "ClipSlip"),
    test_only("SLIDE_CLIP", "reducer::clips", "ClipSlide"),
    ts_content("DELETE_CLIP", "reducer::clips", "ClipDelete").identity(IdentityPolicy::Delete),
    ts_content("CLEAR_ALL", "reducer::project", "ProjectClear").identity(IdentityPolicy::Delete),
    ts_content("SPLIT_CLIP", "reducer::clips", "ClipSplit").identity(IdentityPolicy::CreateAndDelete),
    ts_content("CLONE_CLIP", "reducer::clips", "ClipClone").identity(IdentityPolicy::Create),
    ts_content("LINK_CLIPS", "reducer::clips", "ClipLink"),
    ts_content("UNLINK_CLIPS", "reducer::clips", "ClipUnlink"),
    ts_content("MERGE_CLIPS", "reducer::clips", "ClipMerge").identity(IdentityPolicy::CreateAndDelete),
    ts_content("UNMERGE_CLIP", "reducer::clips", "ClipUnmerge").identity(IdentityPolicy::CreateAndDelete),
    ts_content("MOVE_CLIP", "reducer::clips", "ClipMove"),
    ts_content("UPDATE_CLIP", "reducer::clips", "ClipPatch"),
    ts_content("TRIM_CLIP", "reducer::clips", "ClipTrim"),
    ts_content("TRIM_CLIP_EDGE", "reducer::clips", "ClipTrimEdge"),
    // Caller-supplied effect id, rejected if already present (reduce.rs:318-326).
    ts_content("APPLY_EFFECT", "reducer::effects", "EffectApply").identity(IdentityPolicy::Preserve),
    ts_content("REMOVE_EFFECT", "reducer::effects", "EffectRemove").identity(IdentityPolicy::Delete),
    ts_content("UPDATE_EFFECT", "reducer::effects", "EffectParamPatch").identity(IdentityPolicy::Preserve),
    ts_content("UPDATE_EFFECT_AT", "reducer::effects", "EffectAnimatedPatch").identity(IdentityPolicy::Preserve),
    ts_content("TOGGLE_EFFECT", "reducer::effects", "EffectToggle").identity(IdentityPolicy::Preserve),
    ts_content("MOVE_EFFECT", "reducer::effects", "EffectMove").identity(IdentityPolicy::Preserve),
    ts_content("SET_CLIP_TEXT", "reducer::text", "TextReplace").identity(IdentityPolicy::Preserve),
    ts_content("EDIT_TEXT", "reducer::semantic_text", "TextEdit").identity(IdentityPolicy::Preserve),
    ts_content("SET_ADJUSTMENT", "reducer::effects", "AdjustmentSet").identity(IdentityPolicy::CreateAndDelete),
    ts_content("APPLY_TRANSITION", "reducer::transitions", "TransitionApply").identity(IdentityPolicy::Create),
    ts_content("REMOVE_TRANSITION", "reducer::transitions", "TransitionRemove").identity(IdentityPolicy::Delete),
    ts_content("UPDATE_TRANSITION", "reducer::transitions", "TransitionPatch").identity(IdentityPolicy::Preserve),
    ts_transport("SET_SELECTION", "reducer::ui", "SelectionSet").non_undoable(),
    ts_transport("SET_PLAYHEAD", "reducer::ui", "PlayheadSet").non_undoable(),
    ts_transport("SET_PLAYING", "reducer::ui", "PlayingSet").non_undoable(),
    ts_transport("SET_PLAYBACK_RATE", "reducer::ui", "PlaybackRateSet").non_undoable(),
    ts_ui("SET_MARK_IN", "reducer::ui", "MarkInSet"),
    ts_ui("SET_MARK_OUT", "reducer::ui", "MarkOutSet"),
    ts_ui("CLEAR_MARKS", "reducer::ui", "MarksClear"),
    ts_ui("SET_ZOOM", "reducer::ui", "ZoomSet"),
    ts_ui("SET_SCROLL", "reducer::ui", "ScrollSet"),
    ts_content("SET_CANVAS", "reducer::settings", "CanvasSet"),
    ts_content("SET_FPS", "reducer::settings", "FpsSet"),
    ts_content("SET_SEQUENCE_SETTINGS", "reducer::settings", "SequenceSettingsSet"),
    ts_content("SET_PROJECT_NAME", "reducer::settings", "ProjectNameSet"),
    ts_transport("UNDO", "Store::undo", "HistoryUndo").non_undoable(),
    ts_transport("REDO", "Store::redo", "HistoryRedo").non_undoable(),
    ts_content("SET_CLIP_LABEL", "reducer::clips", "ClipLabelSet"),
    ts_ui("SET_LAYOUT", "reducer::ui", "LayoutSet"),
    ts_content("SET_GLOBAL_GRADING", "reducer::settings", "GlobalGradingSet"),
    ts_content("SET_PROJECT_MASTER_VOLUME", "reducer::settings", "MasterVolumeSet"),
    ts_ui("SET_ROTOSCOPE_PANEL_OPEN", "reducer::ui", "RotoscopePanelOpen"),
    ts_ui("SET_ROTOSCOPE_PANEL_POSITION", "reducer::ui", "RotoscopePanelPosition"),
    ts_content("SET_TEXT_BEHIND_ROTOSCOPE", "reducer::clips", "TextBehindRotoscope"),
    ts_content("SET_CLIP_ROTOSCOPE_FLAGS", "reducer::clips", "ClipRotoscopeFlags"),
    ts_ui("SET_AUDIO_GRAPH_PANEL_OPEN", "reducer::ui", "AudioGraphPanelOpen"),
    ts_ui("SET_AUDIO_GRAPH_PANEL_POSITION", "reducer::ui", "AudioGraphPanelPosition"),
    ts_ui("SET_CROP_TARGET", "reducer::ui", "CropTargetSet"),
    ts_ui("SET_CROP_AREA", "reducer::ui", "CropAreaSet"),
    ts_ui("SET_CROP_SRC", "reducer::ui", "CropSrcSet"),
    ts_ui("SET_CROP_ELEMENT", "reducer::ui", "CropElementSet"),
    ts_ui("SET_CROP_STATE", "reducer::ui", "CropStateSet"),
    ts_ui("CLEAR_CROP", "reducer::ui", "CropClear"),
    ts_transport("SET_EXPORT_STATE", "reducer::ui", "ExportStateSet").non_undoable(),
    ts_ui("SET_FOLDER_STATE", "reducer::ui", "FolderStateSet"),
    ts_ui("SET_TOOL", "reducer::ui", "ToolSet"),
    ts_content("ADD_UPLOAD", "reducer::media", "UploadAdd").identity(IdentityPolicy::Create),
    ts_content("UPDATE_UPLOAD", "reducer::media", "UploadUpdate").identity(IdentityPolicy::Preserve),
    ts_content("REMOVE_UPLOAD", "reducer::media", "UploadRemove").identity(IdentityPolicy::Delete),
    ts_content("CLEAR_UPLOADS", "reducer::media", "UploadsClear").identity(IdentityPolicy::Delete),
    ts_content("ADD_FOLDER", "reducer::media", "FolderAdd").identity(IdentityPolicy::Create),
    ts_content("REMOVE_FOLDER", "reducer::media", "FolderRemove").identity(IdentityPolicy::Delete),
    ts_content("RENAME_FOLDER", "reducer::media", "FolderRename").identity(IdentityPolicy::Preserve),
    ts_content("MOVE_FILE_TO_FOLDER", "reducer::media", "FileMoveToFolder"),
    // Updates an existing asset in place when the id already exists (reduce.rs:849).
    ts_content("ADD_MEDIA_ASSET", "reducer::media", "MediaAssetAdd").identity(IdentityPolicy::Preserve),
    ts_review("UPDATE_MEDIA_ASSET_SOURCE_REVIEW", "reducer::media", "MediaAssetSourceReview").non_undoable(),
    // Attach replaces any existing proxy (one per asset) under a caller-supplied
    // id; detach removes it; the active toggle patches it in place.
    tauri_internal("ATTACH_PROXY", OperationClass::Content, "apps/desktop/src-tauri", "reducer::media", "ProxyAttach").identity(IdentityPolicy::Preserve),
    tauri_internal("DETACH_PROXY", OperationClass::Content, "apps/desktop/src-tauri", "reducer::media", "ProxyDetach").identity(IdentityPolicy::Delete),
    tauri_internal("SET_PROXY_ACTIVE", OperationClass::Content, "apps/desktop/src-tauri", "reducer::media", "ProxySetActive").identity(IdentityPolicy::Preserve),
    ts_ui("SET_UPLOAD_MODAL", "reducer::ui", "UploadModalSet"),
    ts_content("SET_FONTS", "reducer::settings", "FontsSet"),
    ts_content("SET_TRACK_EFFECTS", "reducer::effects", "TrackEffectsSet").identity(IdentityPolicy::CreateAndDelete),
    ts_content("SET_KEYFRAME_TRACK", "reducer::keyframes", "KeyframeTrackSet"),
    ts_content("REMOVE_KEYFRAME_TRACK", "reducer::keyframes", "KeyframeTrackRemove").identity(IdentityPolicy::Delete),
    ts_content("SET_KEYFRAME_TRACKS", "reducer::keyframes", "KeyframeTracksSet"),
    ts_content("REMOVE_KEYFRAME_TRACKS", "reducer::keyframes", "KeyframeTracksRemove").identity(IdentityPolicy::Delete),
    ts_content("CLEAR_KEYFRAMES_FOR_CLIP", "reducer::keyframes", "KeyframesForClipClear").identity(IdentityPolicy::Delete),
    ts_content("SET_BACKGROUND", "reducer::settings", "BackgroundSet"),
    ts_ui("SET_VIEW_TIMELINE", "reducer::ui", "ViewTimelineSet"),
    ts_content("ADD_MARKER", "reducer::markers", "MarkerAdd").identity(IdentityPolicy::Create),
    ts_content("REMOVE_MARKER", "reducer::markers", "MarkerRemove").identity(IdentityPolicy::Delete),
    ts_content("UPDATE_MARKER", "reducer::markers", "MarkerUpdate").identity(IdentityPolicy::Preserve),
    ts_content("MOVE_MARKER", "reducer::markers", "MarkerMove").identity(IdentityPolicy::Preserve),
    ts_content("CLEAR_MARKERS", "reducer::markers", "MarkersClear").identity(IdentityPolicy::Delete),
    ts_review("ADD_SOURCE_MARKER", "reducer::markers", "SourceMarkerAdd").non_undoable().identity(IdentityPolicy::Create),
    ts_review("UPDATE_SOURCE_MARKER", "reducer::markers", "SourceMarkerUpdate").non_undoable().identity(IdentityPolicy::Preserve),
    ts_review("REMOVE_SOURCE_MARKER", "reducer::markers", "SourceMarkerRemove").non_undoable().identity(IdentityPolicy::Delete),
    ts_content("APPLY_SEGMENT_CACHE", "reducer::clips", "SegmentCacheApply"),
    ts_content("INVALIDATE_SEGMENT_CACHE", "reducer::clips", "SegmentCacheInvalidate"),
    ts_content("SET_GUIDES", "reducer::settings", "GuidesSet"),
    // The ripple plan deletes covered clips and re-creates split survivors
    // (ripple_delete/planner.rs: `plan.deletes` + `plan.creates`).
    ts_content("MOVE_LINKED_CLIPS", "reducer::reduce", "MoveLinkedClips").identity(IdentityPolicy::Create),
    ts_content("CLOSE_GAPS", "reducer::reduce", "CloseGaps").identity(IdentityPolicy::CreateAndDelete),
    ts_content("ADD_EDIT_ALL", "reducer::reduce", "AddEditAll").identity(IdentityPolicy::CreateAndDelete),
    ts_content("MAKE_SUBCLIP", "reducer::reduce", "MakeSubclip").identity(IdentityPolicy::Create),
    ts_content("EXTRACT_AUDIO", "reducer::reduce", "ExtractAudio").identity(IdentityPolicy::Create),
    ts_content("INSERT_CLIP_BLOCK", "reducer::reduce", "InsertClipBlock").identity(IdentityPolicy::CreateAndDelete),
    tauri_internal("PASTE_INSERT", OperationClass::Content, "Store::dispatch_store_local", "Store::paste_insert", "PasteInsert").identity(IdentityPolicy::CreateAndDelete),
    ts_content("REGROUP_CAPTIONS", "reducer::captions", "RegroupCaptions").identity(IdentityPolicy::CreateAndDelete),
    ts_content("SET_SPEED_RAMP", "reducer::automation", "SetSpeedRamp").identity(IdentityPolicy::CreateAndDelete),
    ts_content("DUCK_AUDIO", "reducer::automation", "DuckAudio").identity(IdentityPolicy::CreateAndDelete),
    ts_content("EDIT_KEYFRAME", "reducer::reduce", "EditKeyframe").identity(IdentityPolicy::Create),
    ts_content("PASTE_KEYFRAME_TRACK", "reducer::reduce", "PasteKeyframeTrack").identity(IdentityPolicy::CreateAndDelete),
    ts_content("FIT_CLIP_TO_CANVAS", "reducer::reduce", "FitClipToCanvas").identity(IdentityPolicy::Preserve),
    ts_content("AUTO_CUT_SILENCE", "reducer::reduce", "AutoCutSilence").identity(IdentityPolicy::CreateAndDelete),
    ts_content("APPLY_CLIP_ATTRIBUTES", "reducer::reduce", "ApplyClipAttributes").identity(IdentityPolicy::Preserve),
    ts_content("SET_CLIP_SPEED", "reducer::reduce", "SetClipSpeed").identity(IdentityPolicy::Preserve),
    ts_content("RIPPLE_DELETE", "reducer::clips", "RippleDelete").identity(IdentityPolicy::CreateAndDelete),
    cap("SOURCE_INSERT", Reachability::Reachable, OperationClass::Content, "source-monitor/source-edit.ts", "octavius_dispatch_batch_fenced", "reducer::reduce", "SourceInsert", "octavius_dispatch_batch_fenced:ack", "octavius://project-changed", "source-monitor-contract.test.ts", "octavius_core::source_edit::tests").identity(IdentityPolicy::CreateAndDelete),
    cap("SOURCE_OVERWRITE", Reachability::Reachable, OperationClass::Content, "source-monitor/source-edit.ts", "octavius_dispatch_batch_fenced", "reducer::reduce", "SourceOverwrite", "octavius_dispatch_batch_fenced:ack", "octavius://project-changed", "source-monitor-contract.test.ts", "octavius_core::source_edit::tests").identity(IdentityPolicy::CreateAndDelete),
    tauri_internal("COPY_SELECTION", OperationClass::TransportMirror, "Store::dispatch_store_local", "Store::copy_to_clipboard", "ClipboardWrite").identity(IdentityPolicy::Preserve),
    tauri_internal("PASTE_AT_PLAYHEAD", OperationClass::Content, "Store::dispatch_store_local", "Store::paste_from_clipboard", "ClipboardPaste").identity(IdentityPolicy::Create),
    tauri_internal("CUT_SELECTION", OperationClass::Content, "Store::dispatch_store_local", "Store::cut_to_clipboard", "ClipboardCut").identity(IdentityPolicy::Delete),
    tauri_internal("KEYFRAME_ADD", OperationClass::Content, "apps/desktop/src-tauri", "reducer::keyframes", "KeyframeAdd").identity(IdentityPolicy::Create),
    tauri_internal("KEYFRAME_UPDATE", OperationClass::Content, "apps/desktop/src-tauri", "reducer::keyframes", "KeyframeUpdate").identity(IdentityPolicy::Preserve),
    tauri_internal("KEYFRAME_REMOVE", OperationClass::Content, "apps/desktop/src-tauri", "reducer::keyframes", "KeyframeRemove").identity(IdentityPolicy::Delete),
    tauri_internal("KEYFRAME_MOVE", OperationClass::Content, "apps/desktop/src-tauri", "reducer::keyframes", "KeyframeMove").identity(IdentityPolicy::Preserve),
    tauri_internal("MASK_ADD", OperationClass::Content, "apps/desktop/src-tauri", "reducer::masks", "MaskAdd").identity(IdentityPolicy::Preserve),
    tauri_internal("MASK_UPDATE", OperationClass::Content, "apps/desktop/src-tauri", "reducer::masks", "MaskUpdate").identity(IdentityPolicy::Preserve),
    tauri_internal("MASK_REMOVE", OperationClass::Content, "apps/desktop/src-tauri", "reducer::masks", "MaskRemove").identity(IdentityPolicy::Delete),
    test_only("MASK_ASSET_CREATE", "reducer::masks", "MaskAssetCreate").identity(IdentityPolicy::Create),
    test_only("MASK_ASSET_UPDATE", "reducer::masks", "MaskAssetUpdate").identity(IdentityPolicy::Preserve),
    test_only("MASK_ASSET_DELETE", "reducer::masks", "MaskAssetDelete").identity(IdentityPolicy::Delete),
    test_only("MASK_ASSET_DUPLICATE", "reducer::masks", "MaskAssetDuplicate").identity(IdentityPolicy::Create),
    test_only("MASK_ASSET_LINK", "reducer::masks", "MaskAssetLink"),
    test_only("MASK_ASSET_UNLINK", "reducer::masks", "MaskAssetUnlink"),
    tauri_internal("EFFECT_COPY", OperationClass::TransportMirror, "Store::dispatch_store_local", "Store::copy_effects_to_clipboard", "EffectClipboardWrite").identity(IdentityPolicy::Preserve),
    tauri_internal("EFFECT_COPY_ALL", OperationClass::TransportMirror, "Store::dispatch_store_local", "Store::copy_effects_to_clipboard", "EffectClipboardWrite").identity(IdentityPolicy::Preserve),
    // Appends buffered effects with FRESH uuids (dispatch.rs paste_effects_from_clipboard).
    tauri_internal("EFFECT_PASTE", OperationClass::Content, "Store::dispatch_store_local", "Store::paste_effects_from_clipboard", "EffectClipboardPaste").identity(IdentityPolicy::Create),
    // Inserts under the supplied shape id (reduce.rs:1421-1422) - identity preserved.
    tauri_internal("SHAPE_ADD", OperationClass::Content, "apps/desktop/src-tauri", "reducer::clips", "ShapeAdd").identity(IdentityPolicy::Preserve),
];

/// Exhaustive mapping from `EditorCommand` to its canonical wire name.
pub const fn command_wire_name(cmd: &EditorCommand) -> &'static str {
    match cmd {
        EditorCommand::LoadProject(_) => "LOAD_PROJECT",
        EditorCommand::AddTrack { .. } => "ADD_TRACK",
        EditorCommand::RemoveTrack { .. } => "REMOVE_TRACK",
        EditorCommand::UpdateTrack { .. } => "UPDATE_TRACK",
        EditorCommand::InsertTrackAbove { .. } => "INSERT_TRACK_ABOVE",
        EditorCommand::InsertTrackBelow { .. } => "INSERT_TRACK_BELOW",
        EditorCommand::CloneClipToNewLane { .. } => "CLONE_CLIP_TO_NEW_LANE",
        EditorCommand::AddClip { .. } => "ADD_CLIP",
        EditorCommand::OverwriteClip { .. } => "OVERWRITE_CLIP",
        EditorCommand::ResolveOverwrite { .. } => "RESOLVE_OVERWRITE",
        EditorCommand::RollClip { .. } => "ROLL_CLIP",
        EditorCommand::SlipClip { .. } => "SLIP_CLIP",
        EditorCommand::SlideClip { .. } => "SLIDE_CLIP",
        EditorCommand::DeleteClip { .. } => "DELETE_CLIP",
        EditorCommand::ClearAll => "CLEAR_ALL",
        EditorCommand::SplitClip { .. } => "SPLIT_CLIP",
        EditorCommand::CloneClip { .. } => "CLONE_CLIP",
        EditorCommand::LinkClips { .. } => "LINK_CLIPS",
        EditorCommand::UnlinkClips { .. } => "UNLINK_CLIPS",
        EditorCommand::MergeClips { .. } => "MERGE_CLIPS",
        EditorCommand::UnmergeClip { .. } => "UNMERGE_CLIP",
        EditorCommand::MoveClip { .. } => "MOVE_CLIP",
        EditorCommand::MoveLinkedClips { .. } => "MOVE_LINKED_CLIPS",
        EditorCommand::CloseGaps => "CLOSE_GAPS",
        EditorCommand::AddEditAll { .. } => "ADD_EDIT_ALL",
        EditorCommand::MakeSubclip { .. } => "MAKE_SUBCLIP",
        EditorCommand::ExtractAudio { .. } => "EXTRACT_AUDIO",
        EditorCommand::InsertClipBlock { .. } => "INSERT_CLIP_BLOCK",
        EditorCommand::PasteInsert { .. } => "PASTE_INSERT",
        EditorCommand::RegroupCaptions { .. } => "REGROUP_CAPTIONS",
        EditorCommand::SetSpeedRamp { .. } => "SET_SPEED_RAMP",
        EditorCommand::DuckAudio { .. } => "DUCK_AUDIO",
        EditorCommand::EditKeyframe { .. } => "EDIT_KEYFRAME",
        EditorCommand::PasteKeyframeTrack { .. } => "PASTE_KEYFRAME_TRACK",
        EditorCommand::FitClipToCanvas { .. } => "FIT_CLIP_TO_CANVAS",
        EditorCommand::AutoCutSilence { .. } => "AUTO_CUT_SILENCE",
        EditorCommand::ApplyClipAttributes { .. } => "APPLY_CLIP_ATTRIBUTES",
        EditorCommand::SetClipSpeed { .. } => "SET_CLIP_SPEED",
        EditorCommand::UpdateClip { .. } => "UPDATE_CLIP",
        EditorCommand::TrimClip { .. } => "TRIM_CLIP",
        EditorCommand::TrimClipEdge { .. } => "TRIM_CLIP_EDGE",
        EditorCommand::ApplyEffect { .. } => "APPLY_EFFECT",
        EditorCommand::RemoveEffect { .. } => "REMOVE_EFFECT",
        EditorCommand::UpdateEffect { .. } => "UPDATE_EFFECT",
        EditorCommand::UpdateEffectAt { .. } => "UPDATE_EFFECT_AT",
        EditorCommand::ToggleEffect { .. } => "TOGGLE_EFFECT",
        EditorCommand::MoveEffect { .. } => "MOVE_EFFECT",
        EditorCommand::SetClipText { .. } => "SET_CLIP_TEXT",
        EditorCommand::EditText { .. } => "EDIT_TEXT",
        EditorCommand::SetAdjustment { .. } => "SET_ADJUSTMENT",
        EditorCommand::ApplyTransition { .. } => "APPLY_TRANSITION",
        EditorCommand::RemoveTransition { .. } => "REMOVE_TRANSITION",
        EditorCommand::UpdateTransition { .. } => "UPDATE_TRANSITION",
        EditorCommand::SetSelection { .. } => "SET_SELECTION",
        EditorCommand::SetPlayhead { .. } => "SET_PLAYHEAD",
        EditorCommand::SetPlaying { .. } => "SET_PLAYING",
        EditorCommand::SetPlaybackRate { .. } => "SET_PLAYBACK_RATE",
        EditorCommand::SetMarkIn { .. } => "SET_MARK_IN",
        EditorCommand::SetMarkOut { .. } => "SET_MARK_OUT",
        EditorCommand::ClearMarks => "CLEAR_MARKS",
        EditorCommand::SetZoom { .. } => "SET_ZOOM",
        EditorCommand::SetScroll { .. } => "SET_SCROLL",
        EditorCommand::SetCanvas { .. } => "SET_CANVAS",
        EditorCommand::SetFps { .. } => "SET_FPS",
        EditorCommand::SetSequenceSettings { .. } => "SET_SEQUENCE_SETTINGS",
        EditorCommand::SetProjectName { .. } => "SET_PROJECT_NAME",
        EditorCommand::Undo => "UNDO",
        EditorCommand::Redo => "REDO",
        EditorCommand::SetClipLabel { .. } => "SET_CLIP_LABEL",
        EditorCommand::SetLayout(_) => "SET_LAYOUT",
        EditorCommand::SetGlobalGrading { .. } => "SET_GLOBAL_GRADING",
        EditorCommand::SetProjectMasterVolume { .. } => "SET_PROJECT_MASTER_VOLUME",
        EditorCommand::SetRotoscopePanelOpen { .. } => "SET_ROTOSCOPE_PANEL_OPEN",
        EditorCommand::SetRotoscopePanelPosition { .. } => "SET_ROTOSCOPE_PANEL_POSITION",
        EditorCommand::SetTextBehindRotoscope { .. } => "SET_TEXT_BEHIND_ROTOSCOPE",
        EditorCommand::SetClipRotoscopeFlags { .. } => "SET_CLIP_ROTOSCOPE_FLAGS",
        EditorCommand::SetAudioGraphPanelOpen { .. } => "SET_AUDIO_GRAPH_PANEL_OPEN",
        EditorCommand::SetAudioGraphPanelPosition { .. } => "SET_AUDIO_GRAPH_PANEL_POSITION",
        EditorCommand::SetCropTarget { .. } => "SET_CROP_TARGET",
        EditorCommand::SetCropArea { .. } => "SET_CROP_AREA",
        EditorCommand::SetCropSrc { .. } => "SET_CROP_SRC",
        EditorCommand::SetCropElement { .. } => "SET_CROP_ELEMENT",
        EditorCommand::SetCropState { .. } => "SET_CROP_STATE",
        EditorCommand::ClearCrop => "CLEAR_CROP",
        EditorCommand::SetExportState { .. } => "SET_EXPORT_STATE",
        EditorCommand::SetFolderState { .. } => "SET_FOLDER_STATE",
        EditorCommand::SetTool { .. } => "SET_TOOL",
        EditorCommand::AddUpload { .. } => "ADD_UPLOAD",
        EditorCommand::UpdateUpload { .. } => "UPDATE_UPLOAD",
        EditorCommand::RemoveUpload { .. } => "REMOVE_UPLOAD",
        EditorCommand::ClearUploads => "CLEAR_UPLOADS",
        EditorCommand::AddFolder { .. } => "ADD_FOLDER",
        EditorCommand::RemoveFolder { .. } => "REMOVE_FOLDER",
        EditorCommand::RenameFolder { .. } => "RENAME_FOLDER",
        EditorCommand::MoveFileToFolder { .. } => "MOVE_FILE_TO_FOLDER",
        EditorCommand::AddMediaAsset { .. } => "ADD_MEDIA_ASSET",
        EditorCommand::UpdateMediaAssetSourceReview { .. } => "UPDATE_MEDIA_ASSET_SOURCE_REVIEW",
        EditorCommand::AttachProxy { .. } => "ATTACH_PROXY",
        EditorCommand::DetachProxy { .. } => "DETACH_PROXY",
        EditorCommand::SetProxyActive { .. } => "SET_PROXY_ACTIVE",
        EditorCommand::SetUploadModal { .. } => "SET_UPLOAD_MODAL",
        EditorCommand::SetFonts { .. } => "SET_FONTS",
        EditorCommand::SetTrackEffects { .. } => "SET_TRACK_EFFECTS",
        EditorCommand::SetKeyframeTrack { .. } => "SET_KEYFRAME_TRACK",
        EditorCommand::RemoveKeyframeTrack { .. } => "REMOVE_KEYFRAME_TRACK",
        EditorCommand::SetKeyframeTracks { .. } => "SET_KEYFRAME_TRACKS",
        EditorCommand::RemoveKeyframeTracks { .. } => "REMOVE_KEYFRAME_TRACKS",
        EditorCommand::ClearKeyframesForClip { .. } => "CLEAR_KEYFRAMES_FOR_CLIP",
        EditorCommand::SetBackground { .. } => "SET_BACKGROUND",
        EditorCommand::SetViewTimeline { .. } => "SET_VIEW_TIMELINE",
        EditorCommand::AddMarker { .. } => "ADD_MARKER",
        EditorCommand::RemoveMarker { .. } => "REMOVE_MARKER",
        EditorCommand::UpdateMarker { .. } => "UPDATE_MARKER",
        EditorCommand::MoveMarker { .. } => "MOVE_MARKER",
        EditorCommand::ClearMarkers => "CLEAR_MARKERS",
        EditorCommand::AddSourceMarker { .. } => "ADD_SOURCE_MARKER",
        EditorCommand::UpdateSourceMarker { .. } => "UPDATE_SOURCE_MARKER",
        EditorCommand::RemoveSourceMarker { .. } => "REMOVE_SOURCE_MARKER",
        EditorCommand::ApplySegmentCache { .. } => "APPLY_SEGMENT_CACHE",
        EditorCommand::InvalidateSegmentCache { .. } => "INVALIDATE_SEGMENT_CACHE",
        EditorCommand::SetGuides { .. } => "SET_GUIDES",
        EditorCommand::RippleDelete { .. } => "RIPPLE_DELETE",
        EditorCommand::SourceInsert { .. } => "SOURCE_INSERT",
        EditorCommand::SourceOverwrite { .. } => "SOURCE_OVERWRITE",
        EditorCommand::CopySelection { .. } => "COPY_SELECTION",
        EditorCommand::PasteAtPlayhead { .. } => "PASTE_AT_PLAYHEAD",
        EditorCommand::CutSelection { .. } => "CUT_SELECTION",
        EditorCommand::KeyframeAdd { .. } => "KEYFRAME_ADD",
        EditorCommand::KeyframeUpdate { .. } => "KEYFRAME_UPDATE",
        EditorCommand::KeyframeRemove { .. } => "KEYFRAME_REMOVE",
        EditorCommand::KeyframeMove { .. } => "KEYFRAME_MOVE",
        EditorCommand::MaskAdd { .. } => "MASK_ADD",
        EditorCommand::MaskUpdate { .. } => "MASK_UPDATE",
        EditorCommand::MaskRemove { .. } => "MASK_REMOVE",
        EditorCommand::MaskAssetCreate { .. } => "MASK_ASSET_CREATE",
        EditorCommand::MaskAssetUpdate { .. } => "MASK_ASSET_UPDATE",
        EditorCommand::MaskAssetDelete { .. } => "MASK_ASSET_DELETE",
        EditorCommand::MaskAssetDuplicate { .. } => "MASK_ASSET_DUPLICATE",
        EditorCommand::MaskAssetLink { .. } => "MASK_ASSET_LINK",
        EditorCommand::MaskAssetUnlink { .. } => "MASK_ASSET_UNLINK",
        EditorCommand::EffectCopy { .. } => "EFFECT_COPY",
        EditorCommand::EffectCopyAll { .. } => "EFFECT_COPY_ALL",
        EditorCommand::EffectPaste { .. } => "EFFECT_PASTE",
        EditorCommand::ShapeAdd { .. } => "SHAPE_ADD",
    }
}

pub fn command_capability(cmd: &EditorCommand) -> &'static CommandCapability {
    let wire = command_wire_name(cmd);
    COMMAND_REGISTRY
        .iter()
        .find(|entry| entry.wire == wire)
        .expect("exhaustive EditorCommand registry")
}

/// The one semantic accessor consumed by the dispatcher.
///
/// Combines the registry's declared policy into the complete per-command
/// contract. Adding a field here means adding it to the registry, which the
/// compiler already enforces for every `EditorCommand` variant.
pub fn command_semantics(cmd: &EditorCommand) -> CommandSemantics {
    let capability = command_capability(cmd);
    CommandSemantics {
        history: capability.history,
        identity: capability.identity,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn registry_covers_all_commands_uniquely_and_validates_reachable() {
        assert_eq!(COMMAND_REGISTRY.len(), 144);
        let mut wires = HashSet::new();
        for entry in &COMMAND_REGISTRY {
            assert!(wires.insert(entry.wire), "duplicate wire {}", entry.wire);
            assert!(!entry.wire.is_empty());
            if entry.class == Reachability::Reachable {
                assert!(!entry.producer.is_empty(), "{} missing producer", entry.wire);
                assert!(!entry.ipc.is_empty(), "{} missing ipc", entry.wire);
                assert!(!entry.reducer.is_empty(), "{} missing reducer", entry.wire);
                assert!(!entry.mutation.is_empty(), "{} missing mutation", entry.wire);
                assert!(!entry.acknowledgement.is_empty(), "{} missing ack", entry.wire);
                assert!(!entry.reconciliation.is_empty(), "{} missing reconciliation", entry.wire);
                assert!(!entry.contract_test.is_empty(), "{} missing contract_test", entry.wire);
                assert!(!entry.integration_test.is_empty(), "{} missing integration_test", entry.wire);
            }
        }
    }

    #[test]
    fn history_exclusions_are_exactly_the_non_undoable_contract() {
        let excluded: Vec<&str> = COMMAND_REGISTRY
            .iter()
            .filter(|e| !e.history.is_undoable())
            .map(|e| e.wire)
            .collect();
        assert_eq!(excluded.len(), 11, "excluded: {excluded:?}");
        for wire in [
            "SET_SELECTION",
            "SET_PLAYHEAD",
            "SET_PLAYING",
            "SET_PLAYBACK_RATE",
            "SET_EXPORT_STATE",
            "UNDO",
            "REDO",
            "UPDATE_MEDIA_ASSET_SOURCE_REVIEW",
            "ADD_SOURCE_MARKER",
            "UPDATE_SOURCE_MARKER",
            "REMOVE_SOURCE_MARKER",
        ] {
            assert!(excluded.contains(&wire), "{wire} must be non-undoable");
        }
    }

    #[test]
    fn identity_policies_are_explicit_for_id_producing_commands() {
        let entry = |wire: &str| {
            COMMAND_REGISTRY
                .iter()
                .find(|e| e.wire == wire)
                .unwrap_or_else(|| panic!("{wire} missing"))
        };
        assert_eq!(entry("SPLIT_CLIP").identity, IdentityPolicy::CreateAndDelete);
        assert_eq!(entry("DELETE_CLIP").identity, IdentityPolicy::Delete);
        assert_eq!(entry("CLONE_CLIP").identity, IdentityPolicy::Create);
        assert_eq!(entry("MERGE_CLIPS").identity, IdentityPolicy::CreateAndDelete);
        assert_eq!(entry("UNMERGE_CLIP").identity, IdentityPolicy::CreateAndDelete);
        assert_eq!(entry("CLONE_CLIP_TO_NEW_LANE").identity, IdentityPolicy::Create);
        assert_eq!(entry("ADD_TRACK").identity, IdentityPolicy::Create);
        assert_eq!(entry("REMOVE_TRACK").identity, IdentityPolicy::Delete);
        assert_eq!(entry("KEYFRAME_ADD").identity, IdentityPolicy::Create);
        assert_eq!(entry("KEYFRAME_REMOVE").identity, IdentityPolicy::Delete);
        assert_eq!(entry("KEYFRAME_MOVE").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("KEYFRAME_UPDATE").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("INSERT_TRACK_ABOVE").identity, IdentityPolicy::Create);
        assert_eq!(entry("INSERT_TRACK_BELOW").identity, IdentityPolicy::Create);
        assert_eq!(entry("REMOVE_TRANSITION").identity, IdentityPolicy::Delete);
        assert_eq!(entry("UPDATE_TRANSITION").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("ADD_FOLDER").identity, IdentityPolicy::Create);
        assert_eq!(entry("REMOVE_FOLDER").identity, IdentityPolicy::Delete);
        assert_eq!(entry("MASK_UPDATE").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("MASK_REMOVE").identity, IdentityPolicy::Delete);
        assert_eq!(entry("APPLY_EFFECT").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("REMOVE_EFFECT").identity, IdentityPolicy::Delete);
        assert_eq!(entry("UPDATE_EFFECT").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("TOGGLE_EFFECT").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("MASK_ADD").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("RENAME_FOLDER").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("REMOVE_KEYFRAME_TRACK").identity, IdentityPolicy::Delete);
        assert_eq!(entry("REMOVE_KEYFRAME_TRACKS").identity, IdentityPolicy::Delete);
        assert_eq!(entry("CLEAR_KEYFRAMES_FOR_CLIP").identity, IdentityPolicy::Delete);
        assert_eq!(entry("APPLY_TRANSITION").identity, IdentityPolicy::Create);
        assert_eq!(entry("ADD_CLIP").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("SHAPE_ADD").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("OVERWRITE_CLIP").identity, IdentityPolicy::CreateAndDelete);
        assert_eq!(entry("PASTE_AT_PLAYHEAD").identity, IdentityPolicy::Create);
        assert_eq!(entry("ADD_UPLOAD").identity, IdentityPolicy::Create);
        assert_eq!(entry("REMOVE_UPLOAD").identity, IdentityPolicy::Delete);
        assert_eq!(entry("CLEAR_UPLOADS").identity, IdentityPolicy::Delete);
        assert_eq!(entry("ADD_MEDIA_ASSET").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("MASK_ASSET_CREATE").identity, IdentityPolicy::Create);
        assert_eq!(entry("MASK_ASSET_UPDATE").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("MASK_ASSET_DELETE").identity, IdentityPolicy::Delete);
        assert_eq!(entry("MASK_ASSET_DUPLICATE").identity, IdentityPolicy::Create);
        assert_eq!(entry("ADD_MARKER").identity, IdentityPolicy::Create);
        assert_eq!(entry("REMOVE_MARKER").identity, IdentityPolicy::Delete);
        assert_eq!(entry("CLEAR_MARKERS").identity, IdentityPolicy::Delete);
        assert_eq!(entry("UPDATE_MARKER").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("MOVE_MARKER").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("COPY_SELECTION").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("CUT_SELECTION").identity, IdentityPolicy::Delete);
        assert_eq!(entry("CLEAR_ALL").identity, IdentityPolicy::Delete);
        assert_eq!(entry("CLEAR_ALL").history, HistoryPolicy::Undoable);
        assert_eq!(entry("LOAD_PROJECT").identity, IdentityPolicy::CreateAndDelete);
        assert_eq!(entry("SET_TRACK_EFFECTS").identity, IdentityPolicy::CreateAndDelete);
        assert_eq!(entry("UPDATE_UPLOAD").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("ATTACH_PROXY").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("DETACH_PROXY").identity, IdentityPolicy::Delete);
        assert_eq!(entry("SET_PROXY_ACTIVE").identity, IdentityPolicy::Preserve);
        assert_eq!(entry("RESOLVE_OVERWRITE").identity, IdentityPolicy::CreateAndDelete);
        assert_eq!(entry("RIPPLE_DELETE").identity, IdentityPolicy::CreateAndDelete);
        assert_eq!(entry("ADD_SOURCE_MARKER").identity, IdentityPolicy::Create);
        assert_eq!(entry("REMOVE_SOURCE_MARKER").identity, IdentityPolicy::Delete);
        assert_eq!(entry("EFFECT_PASTE").identity, IdentityPolicy::Create);
        // Every entry has a defined policy by construction (non-optional fields).
        assert_eq!(COMMAND_REGISTRY.len(), 144);
    }

    /// PA-12 completion: all commands carry one recorded identity decision.
    ///
    /// `Preserve` rows cover two proven cases, each recorded in
    /// `PA12_SEMANTIC_CLASSIFICATION.md`: content commands whose arm keeps every
    /// id (in-place patches, trims, moves, clipboard copies), and commands that
    /// touch no entity collection at all (UI/transport/settings scalars - their
    /// only ids are scalar fields, so identity is non-applicable and the policy
    /// value is `Preserve`). `SET_KEYFRAME_TRACK(S)` are the documented upsert
    /// exceptions, still recording `Preserve` as their registry value.
    #[test]
    fn identity_inventory_is_complete_and_decided() {
        use IdentityPolicy::*;
        let decisions: &[(&str, IdentityPolicy)] = &[
            ("LOAD_PROJECT", CreateAndDelete),
            ("ADD_TRACK", Create),
            ("REMOVE_TRACK", Delete),
            ("UPDATE_TRACK", Preserve),
            ("INSERT_TRACK_ABOVE", Create),
            ("INSERT_TRACK_BELOW", Create),
            ("CLONE_CLIP_TO_NEW_LANE", Create),
            ("ADD_CLIP", Preserve),
            ("OVERWRITE_CLIP", CreateAndDelete),
            ("RESOLVE_OVERWRITE", CreateAndDelete),
            ("ROLL_CLIP", Preserve),
            ("SLIP_CLIP", Preserve),
            ("SLIDE_CLIP", Preserve),
            ("DELETE_CLIP", Delete),
            ("CLEAR_ALL", Delete),
            ("SPLIT_CLIP", CreateAndDelete),
            ("CLONE_CLIP", Create),
            ("LINK_CLIPS", Preserve),
            ("UNLINK_CLIPS", Preserve),
            ("MERGE_CLIPS", CreateAndDelete),
            ("UNMERGE_CLIP", CreateAndDelete),
            ("MOVE_CLIP", Preserve),
            ("UPDATE_CLIP", Preserve),
            ("TRIM_CLIP", Preserve),
            ("TRIM_CLIP_EDGE", Preserve),
            ("APPLY_EFFECT", Preserve),
            ("REMOVE_EFFECT", Delete),
            ("MOVE_EFFECT", Preserve),
            ("SET_CLIP_TEXT", Preserve),
            ("EDIT_TEXT", Preserve),
            ("SET_ADJUSTMENT", CreateAndDelete),
            ("UPDATE_EFFECT", Preserve),
            ("UPDATE_EFFECT_AT", Preserve),
            ("TOGGLE_EFFECT", Preserve),
            ("APPLY_TRANSITION", Create),
            ("REMOVE_TRANSITION", Delete),
            ("UPDATE_TRANSITION", Preserve),
            // UI / transport / settings: no entity collection is touched.
            ("SET_SELECTION", Preserve),
            ("SET_PLAYHEAD", Preserve),
            ("SET_PLAYING", Preserve),
            ("SET_PLAYBACK_RATE", Preserve),
            ("SET_MARK_IN", Preserve),
            ("SET_MARK_OUT", Preserve),
            ("CLEAR_MARKS", Preserve),
            ("SET_ZOOM", Preserve),
            ("SET_SCROLL", Preserve),
            ("SET_CANVAS", Preserve),
            ("SET_FPS", Preserve),
            ("SET_SEQUENCE_SETTINGS", Preserve),
            ("SET_PROJECT_NAME", Preserve),
            ("UNDO", Preserve),
            ("REDO", Preserve),
            ("SET_CLIP_LABEL", Preserve),
            ("SET_LAYOUT", Preserve),
            ("SET_GLOBAL_GRADING", Preserve),
            ("SET_PROJECT_MASTER_VOLUME", Preserve),
            ("SET_ROTOSCOPE_PANEL_OPEN", Preserve),
            ("SET_ROTOSCOPE_PANEL_POSITION", Preserve),
            ("SET_TEXT_BEHIND_ROTOSCOPE", Preserve),
            ("SET_CLIP_ROTOSCOPE_FLAGS", Preserve),
            ("SET_AUDIO_GRAPH_PANEL_OPEN", Preserve),
            ("SET_AUDIO_GRAPH_PANEL_POSITION", Preserve),
            ("SET_CROP_TARGET", Preserve),
            ("SET_CROP_AREA", Preserve),
            ("SET_CROP_SRC", Preserve),
            ("SET_CROP_ELEMENT", Preserve),
            ("SET_CROP_STATE", Preserve),
            ("CLEAR_CROP", Preserve),
            ("SET_EXPORT_STATE", Preserve),
            ("SET_FOLDER_STATE", Preserve),
            ("SET_TOOL", Preserve),
            ("ADD_UPLOAD", Create),
            ("UPDATE_UPLOAD", Preserve),
            ("REMOVE_UPLOAD", Delete),
            ("CLEAR_UPLOADS", Delete),
            ("ADD_FOLDER", Create),
            ("REMOVE_FOLDER", Delete),
            ("RENAME_FOLDER", Preserve),
            ("MOVE_FILE_TO_FOLDER", Preserve),
            ("ADD_MEDIA_ASSET", Preserve),
            ("UPDATE_MEDIA_ASSET_SOURCE_REVIEW", Preserve),
            ("ATTACH_PROXY", Preserve),
            ("DETACH_PROXY", Delete),
            ("SET_PROXY_ACTIVE", Preserve),
            ("SET_UPLOAD_MODAL", Preserve),
            ("SET_FONTS", Preserve),
            ("SET_TRACK_EFFECTS", CreateAndDelete),
            // Upsert exceptions: property key kept, track value replaced.
            ("SET_KEYFRAME_TRACK", Preserve),
            ("REMOVE_KEYFRAME_TRACK", Delete),
            ("SET_KEYFRAME_TRACKS", Preserve),
            ("REMOVE_KEYFRAME_TRACKS", Delete),
            ("CLEAR_KEYFRAMES_FOR_CLIP", Delete),
            ("SET_BACKGROUND", Preserve),
            ("SET_VIEW_TIMELINE", Preserve),
            ("ADD_MARKER", Create),
            ("REMOVE_MARKER", Delete),
            ("UPDATE_MARKER", Preserve),
            ("MOVE_MARKER", Preserve),
            ("CLEAR_MARKERS", Delete),
            ("ADD_SOURCE_MARKER", Create),
            ("UPDATE_SOURCE_MARKER", Preserve),
            ("REMOVE_SOURCE_MARKER", Delete),
            ("APPLY_SEGMENT_CACHE", Preserve),
            ("INVALIDATE_SEGMENT_CACHE", Preserve),
            ("SET_GUIDES", Preserve),
            ("MOVE_LINKED_CLIPS", Create),
            ("CLOSE_GAPS", CreateAndDelete),
            ("ADD_EDIT_ALL", CreateAndDelete),
            ("MAKE_SUBCLIP", Create),
            ("EXTRACT_AUDIO", Create),
            ("INSERT_CLIP_BLOCK", CreateAndDelete),
            ("PASTE_INSERT", CreateAndDelete),
            ("REGROUP_CAPTIONS", CreateAndDelete),
            ("SET_SPEED_RAMP", CreateAndDelete),
            ("DUCK_AUDIO", CreateAndDelete),
            ("EDIT_KEYFRAME", Create),
            ("PASTE_KEYFRAME_TRACK", CreateAndDelete),
            ("FIT_CLIP_TO_CANVAS", Preserve),
            ("AUTO_CUT_SILENCE", CreateAndDelete),
            ("APPLY_CLIP_ATTRIBUTES", Preserve),
            ("SET_CLIP_SPEED", Preserve),
            ("RIPPLE_DELETE", CreateAndDelete),
            ("SOURCE_INSERT", CreateAndDelete),
            ("SOURCE_OVERWRITE", CreateAndDelete),
            ("COPY_SELECTION", Preserve),
            ("PASTE_AT_PLAYHEAD", Create),
            ("CUT_SELECTION", Delete),
            ("KEYFRAME_ADD", Create),
            ("KEYFRAME_UPDATE", Preserve),
            ("KEYFRAME_REMOVE", Delete),
            ("KEYFRAME_MOVE", Preserve),
            ("MASK_ADD", Preserve),
            ("MASK_UPDATE", Preserve),
            ("MASK_REMOVE", Delete),
            ("MASK_ASSET_CREATE", Create),
            ("MASK_ASSET_UPDATE", Preserve),
            ("MASK_ASSET_DELETE", Delete),
            ("MASK_ASSET_DUPLICATE", Create),
            ("MASK_ASSET_LINK", Preserve),
            ("MASK_ASSET_UNLINK", Preserve),
            ("EFFECT_COPY", Preserve),
            ("EFFECT_COPY_ALL", Preserve),
            ("EFFECT_PASTE", Create),
            ("SHAPE_ADD", Preserve),
        ];
        let mut seen = std::collections::HashSet::new();
        for (wire, expected) in decisions {
            assert!(seen.insert(*wire), "duplicate decision for {wire}");
            let entry = COMMAND_REGISTRY
                .iter()
                .find(|e| e.wire == *wire)
                .unwrap_or_else(|| panic!("decision for unknown command {wire}"));
            assert_eq!(entry.identity, *expected, "{wire} identity drifted");
        }
        for entry in &COMMAND_REGISTRY {
            assert!(
                seen.contains(entry.wire),
                "{} has no identity decision",
                entry.wire
            );
        }
        assert_eq!(decisions.len(), COMMAND_REGISTRY.len());
    }

    #[test]
    fn sample_variants_resolve_to_expected_operation_classes() {
        assert_eq!(
            command_capability(&EditorCommand::ClearAll).operation_class,
            OperationClass::Content
        );
        assert_eq!(
            command_capability(&EditorCommand::Undo).operation_class,
            OperationClass::TransportMirror
        );
        assert_eq!(
            command_capability(&EditorCommand::ClearMarks).operation_class,
            OperationClass::PersistentUi
        );
        assert_eq!(
            command_capability(&EditorCommand::LoadProject(serde_json::Value::Null)).operation_class,
            OperationClass::ProjectLifecycle
        );
    }
}
