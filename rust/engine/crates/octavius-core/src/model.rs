//! Project model — TS-EXACT port of `engine/engine-core.ts` interfaces.
//!
//! TS source: `video-editor/src/features/editor/engine/engine-core.ts`
//! (2710 lines). Field names, types, and defaults below mirror the TS
//! interfaces 1:1 so project JSON round-trips byte-identically (N4
//! acceptance). Divergences from the TS runtime are documented with
//! `DIVERGENCE:` markers and never silent.
//!
//! Key TS facts encoded here:
//! - Clip time = `display {from,to}` (timeline) + `trim {from,to}` (source);
//!   there are NO `start_ms/duration_ms` fields (audit corrected N0 seed).
//! - Clip identity = `trackId`, `type` unions, `linkGroupId` (linking is a
//!   shared group id, not a sibling-id vec).
//! - Volume canonical = percent in `details.volume`, 100 = unity, 0–200
//!   (legacy 0–2 multipliers migrated on load; editor.tsx `loadProjectFromStorage`).
//! - Opacity canonical = `transform.opacity` 0–1 (never details.opacity).
//! - Transform = {x,y,scaleX,scaleY,rotate,opacity,flipX,flipY,anchorX,anchorY}.
//! - UI state (selection/playhead/tool/layout/crop/export/scopes/workspace)
//!   lives in `UiState`; `activeTool` is the exact 8-union from editing-toolbar.
//! - Transitions are top-level records with placement/align/easing/handles.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Clip / Track / Sequence
// ---------------------------------------------------------------------------

/// TS `Clip["type"]` union (engine-core.ts:191).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ClipType {
    #[default]
    Video,
    Audio,
    Image,
    Text,
    Caption,
    Transition,
    Shape,
    Overlay,
    #[serde(rename = "colormatte")]
    ColorMatte,
    Adjustment,
    #[serde(rename = "motion-graphic")]
    MotionGraphic,
}

/// TS `Transform` (engine-core.ts:240). Opacity 0–1 canonical.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Transform {
    pub x: f64,
    pub y: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub rotate: f64,
    pub opacity: f64,
    pub flip_x: bool,
    pub flip_y: bool,
    pub anchor_x: f64,
    pub anchor_y: f64,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotate: 0.0,
            opacity: 1.0,
            flip_x: false,
            flip_y: false,
            anchor_x: 0.5,
            anchor_y: 0.5,
        }
    }
}

/// TS `AppliedEffect` — {id, kind, params, enabled} (engine-core.ts:408).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AppliedEffect {
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub params: serde_json::Value,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
}

/// `skip_serializing_if` predicate for default-false flags.
///
/// TS declares `isMerged?: boolean` / `isRotoscopeSubject?: boolean`, so a clip
/// that is *not* merged/subject simply omits the key (`undefined`); TS never
/// writes `isMerged: false`. Emitting `false` explicitly was one of the 58 shape
/// diffs. Omitting `false` matches the TS writer exactly, and `#[serde(default)]`
/// turns the absent key back into `false` on load.
fn is_false(b: &bool) -> bool {
    !*b
}

/// TS `Clip` (engine-core.ts:189). `details` is an open record; volume
/// percent + text/caption fields ride there (see `volume_percent()`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: String,
    #[serde(rename = "type")]
    pub clip_type: ClipType,
    pub track_id: String,
    // ── Optional fields: OMITTED when absent, matching TS `JSON.stringify` ──
    // The frozen TS `Clip` (engine-core.ts:189) declares these as `field?: T`
    // (undefined-able), and `JSON.stringify` DROPS `undefined` properties. So a
    // clip saved by the web editor simply has no `assetId`/`label`/… key when
    // unset. Serde, by default, emits `None` as `null` — which made the native
    // project JSON 58 shape-diffs away from the web's (measured in
    // `verify/parity/PARITY_REPORT.md`). Plan N4's acceptance is *identical*
    // project JSON, so each of these 15 fields skips serialization when absent.
    //
    // This is deliberately field-selective: fields the TS type declares as
    // `T | null` (e.g. `Transition.incomingClipId`, `UiState.markIn`) must KEEP
    // emitting `null`, so they are NOT given `skip_serializing_if`. Deserialization
    // is unaffected — `#[serde(default)]` already turns a missing key into the
    // default, so files written by either editor still load in the other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_id: Option<String>,
    #[serde(default)]
    pub name: String,
    pub display: TimeRange,
    pub trim: TimeRange,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default)]
    pub details: serde_json::Value,
    #[serde(default)]
    pub applied_effects: Vec<AppliedEffect>,
    #[serde(default)]
    pub effect_ids: Vec<String>,
    #[serde(default)]
    pub keyframe_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_group_id: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_rotoscope_subject: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotoscope_source_track_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotoscope_matte_set_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotoscope_matte_version: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotoscope_matte_quality: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_merged: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_clip_data: Option<Vec<Clip>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_fps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insertion_in: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insertion_out: Option<f64>,
}

/// TS `{ from, to }` millisecond range (display + trim).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub struct TimeRange {
    pub from: f64,
    pub to: f64,
}

impl Clip {
    /// Timeline start = `display.from` (ms).
    pub fn start_ms(&self) -> f64 {
        self.display.from
    }
    /// Timeline end = `display.to` (ms).
    pub fn end_ms(&self) -> f64 {
        self.display.to
    }
    /// Timeline duration = `display.to - display.from` (ms).
    pub fn duration_ms(&self) -> f64 {
        (self.display.to - self.display.from).max(0.0)
    }
    /// TS percent-canonical volume: `details.volume`, 100 = unity, 0–200.
    /// Missing → 100 (audible default; extraction-muted videos carry 0).
    pub fn volume_percent(&self) -> f64 {
        self.details
            .get("volume")
            .and_then(|v| v.as_f64())
            .unwrap_or(100.0)
    }
}

/// TS `Track["type"]` union (engine-core.ts:160).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum TrackType {
    #[default]
    Video,
    Audio,
    Text,
    Caption,
    Overlay,
    #[serde(rename = "motion-graphic")]
    MotionGraphic,
}

/// TS `Track["group"]` union.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum TrackGroup {
    #[default]
    Video,
    Audio,
    Text,
    Subtitle,
}

/// TS `Track["format"]` union. Present only on audio lanes; absent = stereo.
/// Wire literals match TS and the Add Tracks dialog exactly.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum AudioTrackFormat {
    #[serde(rename = "stereo")]
    Stereo,
    #[serde(rename = "mono")]
    Mono,
    #[serde(rename = "adaptive")]
    Adaptive,
    #[serde(rename = "5.1")]
    FivePointOne,
}

/// TS `Track` (engine-core.ts:158). `clipIds` is authoritative membership;
/// `pairedTrackId` pairs V↔A (never derived from names).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    #[serde(rename = "type")]
    pub track_type: TrackType,
    pub group: TrackGroup,
    pub name: String,
    pub order: i32,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub clip_ids: Vec<String>,
    #[serde(default)]
    pub paired_track_id: Option<String>,
    /// Audio channel format on an audio lane (`stereo` default when absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<AudioTrackFormat>,
    /// Track solo. Audible iff no soloed track exists, or this track is soloed.
    /// Mute always wins over solo. Honored by live session and export.
    #[serde(default, skip_serializing_if = "is_false")]
    pub solo: bool,
    /// Track-scoped insert chain (Core Console slots + the track rack).
    /// Ordered; processed post-mix per track in live playback and export.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub applied_effects: Vec<AppliedEffect>,
}

pub use crate::timebase::{SequenceTimebase, TimebaseError};

/// TS `Sequence` (engine-core.ts:146).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Sequence {
    pub id: String,
    pub name: String,
    /// Total timeline duration in ms.
    pub duration: f64,
    /// Timeline fps — all clips conform to this.
    pub fps: f64,
    pub canvas: CanvasSize,
    pub track_ids: Vec<String>,
    pub background: Background,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timebase: Option<SequenceTimebase>,
}

impl Sequence {
    /// Exact rate. Errors with ZeroNumerator, ZeroDenominator, or LegacyAmbiguousRate (§C3).
    pub fn timebase(&self) -> Result<crate::time::FrameRate, TimebaseError> {
        if let Some(tb) = self.timebase {
            if tb.num == 0 {
                return Err(TimebaseError::ZeroNumerator);
            }
            if tb.den == 0 {
                return Err(TimebaseError::ZeroDenominator);
            }
            return Ok(crate::time::FrameRate {
                num: tb.num as i64,
                den: tb.den as i64,
            });
        }
        Self::derive_timebase_from_fps(self.fps)
    }

    pub fn derive_timebase_from_fps(fps: f64) -> Result<crate::time::FrameRate, TimebaseError> {
        crate::timebase::derive_timebase_from_fps(fps)
    }

    /// Display/legacy only. Never feeds conform, export or VCS hashing decisions.
    pub fn fps_f64(&self) -> f64 {
        if let Some(tb) = self.timebase {
            if tb.den > 0 {
                return tb.num as f64 / tb.den as f64;
            }
        }
        self.fps
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub struct CanvasSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub struct Background {
    #[serde(rename = "type")]
    pub bg_type: String,
    pub value: String,
}

// ---------------------------------------------------------------------------
// Transitions / markers
// ---------------------------------------------------------------------------

/// TS `TransitionPlacement` = IN | OUT | BETWEEN.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "UPPERCASE")]
pub enum TransitionPlacement {
    #[default]
    #[serde(rename = "IN")]
    In,
    #[serde(rename = "OUT")]
    Out,
    #[serde(rename = "BETWEEN")]
    Between,
}

/// TS `Transition` (engine-core.ts:260). Stored top-level in
/// `project.transitions`, keyed by id (NOT on the clip).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Transition {
    pub id: String,
    pub kind: String,
    pub outgoing_clip_id: String,
    #[serde(default)]
    pub incoming_clip_id: Option<String>,
    pub placement: TransitionPlacement,
    pub duration_ms: f64,
    pub alignment: TransitionAlignment,
    pub easing: TransitionEasing,
    #[serde(default)]
    pub params: HashMap<String, serde_json::Value>,
    #[serde(default)]
    pub reverse: bool,
    pub handles: TransitionHandles,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum TransitionAlignment {
    #[default]
    Center,
    Start,
    End,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub enum TransitionEasing {
    #[default]
    #[serde(rename = "linear")]
    Linear,
    #[serde(rename = "ease-in")]
    EaseIn,
    #[serde(rename = "ease-out")]
    EaseOut,
    #[serde(rename = "ease-in-out")]
    EaseInOut,
    #[serde(rename = "ease-in-out-cubic")]
    EaseInOutCubic,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct TransitionHandles {
    pub left_available_ms: f64,
    pub right_available_ms: f64,
    pub warning: bool,
}

/// Single mapping of placement+alignment → timeline interval (TS
/// `transitionIntervalMs`, engine-core.ts:299). Renderer + overlap
/// validation share this (N7).
pub fn transition_interval_ms(
    placement: TransitionPlacement,
    alignment: TransitionAlignment,
    duration_ms: f64,
    outgoing: &Clip,
    incoming: Option<&Clip>,
) -> (f64, f64) {
    match placement {
        TransitionPlacement::In => (outgoing.display.from, outgoing.display.from + duration_ms),
        TransitionPlacement::Out => (outgoing.display.to - duration_ms, outgoing.display.to),
        TransitionPlacement::Between => {
            let cut = outgoing.display.to;
            let _ = incoming;
            match alignment {
                TransitionAlignment::Start => (cut, cut + duration_ms),
                TransitionAlignment::End => (cut - duration_ms, cut),
                TransitionAlignment::Center => {
                    let half = duration_ms / 2.0;
                    (cut - half, cut + half)
                }
            }
        }
    }
}

/// TS `MarkerColor` — 10 named colors (timeline-markers.tsx, N4).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum MarkerColor {
    #[default]
    #[serde(rename = "color1")]
    Color1,
    #[serde(rename = "color2")]
    Color2,
    #[serde(rename = "color3")]
    Color3,
    #[serde(rename = "color4")]
    Color4,
    #[serde(rename = "color5")]
    Color5,
    #[serde(rename = "color6")]
    Color6,
    #[serde(rename = "color7")]
    Color7,
    #[serde(rename = "color8")]
    Color8,
    #[serde(rename = "color9")]
    Color9,
    #[serde(rename = "color10")]
    Color10,
}

/// TS `TimelineMarker` (engine-core.ts:328).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TimelineMarker {
    pub id: String,
    pub time_ms: f64,
    #[serde(default)]
    pub end_time_ms: Option<f64>,
    #[serde(default)]
    pub label: String,
    pub color: MarkerColor,
    #[serde(rename = "type")]
    pub marker_type: String,
    #[serde(default)]
    pub clip_id: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

// ---------------------------------------------------------------------------
// UI state (shell + layout + tool + crop + export + scopes + workspace)
// ---------------------------------------------------------------------------

/// TS `UIState["activeTool"]` 8-union (engine-core.ts:392). Matches
/// editing-toolbar `EditorTool` ids exactly (select/trackSelect/rippleEdit/
/// razor/pen/rectangle/hand/text). NOTE: timeline-toolbar uses local `cut`
/// + `slip` ids — those are toolbar-local, NOT engine tools (N14).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub enum ActiveTool {
    #[default]
    Select,
    TrackSelect,
    RippleEdit,
    Razor,
    Pen,
    Rectangle,
    Hand,
    Text,
}

/// TS `UIState` (engine-core.ts:339). Layout/crop/export/folder/scope/
/// workspace/rotoscope/audio-graph fields transcribed 1:1; guides +
/// keyframe-adjacent blobs stay JSON until their nodes (N5/N11).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UiState {
    #[serde(default)]
    pub selection: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_track_id: Option<String>,
    #[serde(default)]
    pub playhead_time: f64,
    #[serde(default)]
    pub is_playing: bool,
    #[serde(default = "default_playback_rate")]
    pub playback_rate: f64,
    #[serde(default)]
    pub mark_in: Option<f64>,
    #[serde(default)]
    pub mark_out: Option<f64>,
    #[serde(default = "default_zoom")]
    pub zoom: f64,
    #[serde(default)]
    pub scroll_x: f64,
    #[serde(default)]
    pub scroll_y: f64,
    #[serde(default = "default_true")]
    pub timeline_visible: bool,
    // Layout (use-layout-store setters map here 1:1)
    #[serde(default)]
    pub active_menu_item: Option<String>,
    #[serde(default)]
    pub show_menu_item: bool,
    #[serde(default)]
    pub show_control_item: bool,
    #[serde(default)]
    pub show_toolbox_item: bool,
    #[serde(default)]
    pub active_toolbox_item: Option<String>,
    #[serde(default)]
    pub floating_control: Option<String>,
    #[serde(default)]
    pub drawer_open: bool,
    #[serde(default)]
    pub contro_item_drawer_open: bool,
    #[serde(default)]
    pub type_control_item: String,
    #[serde(default)]
    pub label_control_item: String,
    // Crop (crop-modal/, N11)
    #[serde(default)]
    pub crop_target: Option<String>,
    #[serde(default = "default_crop_area")]
    pub crop_area: [f64; 4],
    #[serde(default)]
    pub crop_src: String,
    #[serde(default)]
    pub crop_element: Option<String>,
    #[serde(default)]
    pub crop_file_loading: bool,
    #[serde(default)]
    pub crop_step: i32,
    #[serde(default = "default_crop_scale")]
    pub crop_scale: f64,
    #[serde(default = "default_crop_size")]
    pub crop_size: CropSize,
    // Export/download (use-download-state + N13)
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub exporting: bool,
    #[serde(default = "default_export_type")]
    pub export_type: String,
    #[serde(default)]
    pub export_progress: f64,
    #[serde(default)]
    pub export_output: Option<serde_json::Value>,
    #[serde(default)]
    pub display_progress_modal: bool,
    #[serde(default)]
    pub export_stage: String,
    #[serde(default)]
    pub export_detail: String,
    #[serde(default)]
    pub export_elapsed_ms: u64,
    #[serde(default)]
    pub export_estimated_ms: u64,
    #[serde(default)]
    pub export_total_frames: u64,
    #[serde(default)]
    pub export_current_frame: u64,
    // Folders
    #[serde(default)]
    pub value_folder: String,
    #[serde(default)]
    pub folder_videos: Vec<serde_json::Value>,
    // Tool
    #[serde(default)]
    pub active_tool: ActiveTool,
    // Scopes / workspace / rotoscope / audio-graph
    #[serde(default)]
    pub show_video_scopes: bool,
    #[serde(default = "default_workspace")]
    pub workspace: String,
    #[serde(default)]
    pub rotoscope_panel_open: bool,
    #[serde(default)]
    pub send_text_behind_rotoscope_subject: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotoscope_panel_position: Option<Position>,
    #[serde(default)]
    pub audio_graph_panel_open: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_graph_panel_position: Option<Position>,
    /// Preview guide overlays (composition/aspect/safe/custom) — N5.
    /// Defaults to the full TS `ui.guides` object, never `null`.
    #[serde(default = "default_guides")]
    pub guides: serde_json::Value,
}

fn default_playback_rate() -> f64 {
    1.0
}
/// TS `createEmptyProject` `ui.zoom: 0.1` (engine-core.ts:525).
/// NOTE: this is the *project* default. It is NOT the same as the timeline
/// metrics' zoom clamp range — see N4.
fn default_zoom() -> f64 {
    0.1
}
fn default_true() -> bool {
    true
}
/// TS `ui.cropArea: [0, 0, 0, 0]` (engine-core.ts:532).
fn default_crop_area() -> [f64; 4] {
    [0.0, 0.0, 0.0, 0.0]
}
fn default_crop_scale() -> f64 {
    1.0
}
/// TS `ui.cropSize: { width: 0, height: 0 }` (engine-core.ts:538).
fn default_crop_size() -> CropSize {
    CropSize {
        width: 0,
        height: 0,
    }
}
/// TS `ui.exportType: "mp4"` (engine-core.ts:543).
fn default_export_type() -> String {
    "mp4".to_string()
}
/// TS `ui.guides` (engine-core.ts:566-599) — the full default guide object.
/// The frozen editor always ships a populated `guides` object, never `null`;
/// a `null` here would make the Guides panel read `undefined` and render no
/// overlays at all.
fn default_guides() -> serde_json::Value {
    serde_json::json!({
        "visible": true,
        "composition": {
            "enabled": false,
            "type": "none",
            "opacity": 0.55,
            "lineWidth": 1,
            "color": "rgba(255,255,255,0.85)"
        },
        "aspectRatio": {
            "enabled": false,
            "preset": null,
            "ratio": null,
            "customRatio": null,
            "maskOpacity": 0.45,
            "borderEnabled": true
        },
        "safeZone": {
            "enabled": false,
            "presetId": null,
            "visibleKinds": { "action": true, "title": true, "subtitle": false, "platform": false },
            "opacity": 0.55
        },
        "customOverlay": {
            "enabled": false,
            "assetId": null,
            "opacity": 1,
            "scale": 1,
            "position": { "x": 0.5, "y": 0.5 }
        }
    })
}
fn default_workspace() -> String {
    "edit".to_string()
}

impl Default for UiState {
    fn default() -> Self {
        serde_json::from_value(serde_json::Value::Object(Default::default())).unwrap_or_else(|_| {
            UiState {
                selection: Vec::new(),
                active_track_id: None,
                playhead_time: 0.0,
                is_playing: false,
                playback_rate: 1.0,
                mark_in: None,
                mark_out: None,
                zoom: 1.0,
                scroll_x: 0.0,
                scroll_y: 0.0,
                timeline_visible: true,
                active_menu_item: None,
                show_menu_item: false,
                show_control_item: false,
                show_toolbox_item: false,
                active_toolbox_item: None,
                floating_control: None,
                drawer_open: false,
                contro_item_drawer_open: false,
                type_control_item: String::new(),
                label_control_item: String::new(),
                crop_target: None,
                crop_area: [0.0, 0.0, 100.0, 100.0],
                crop_src: String::new(),
                crop_element: None,
                crop_file_loading: false,
                crop_step: 0,
                crop_scale: 1.0,
                crop_size: CropSize {
                    width: 1920,
                    height: 1080,
                },
                project_id: String::new(),
                exporting: false,
                export_type: "mp4".to_string(),
                export_progress: 0.0,
                export_output: None,
                display_progress_modal: false,
                export_stage: String::new(),
                export_detail: String::new(),
                export_elapsed_ms: 0,
                export_estimated_ms: 0,
                export_total_frames: 0,
                export_current_frame: 0,
                value_folder: String::new(),
                folder_videos: Vec::new(),
                active_tool: ActiveTool::Select,
                show_video_scopes: false,
                workspace: "edit".to_string(),
                rotoscope_panel_open: false,
                send_text_behind_rotoscope_subject: false,
                rotoscope_panel_position: None,
                audio_graph_panel_open: false,
                audio_graph_panel_position: None,
                guides: default_guides(),
            }
        })
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub struct CropSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
pub struct Position {
    pub x: f64,
    pub y: f64,
}

// ---------------------------------------------------------------------------
// Uploads / folders / media assets / fonts / grading
// ---------------------------------------------------------------------------

/// TS `UploadedFile["type"]` union.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum UploadType {
    #[default]
    Video,
    Image,
    Audio,
    Adjustment,
    #[serde(rename = "colormatte")]
    ColorMatte,
}

/// TS `UploadedFile` (engine-core.ts:75). Probe/persist/assetRef/decode
/// fields ride here; browser-only `File` handle is `#[serde(skip)]` None
/// natively (N12 replaces object URLs with FS paths + rfd).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UploadedFile {
    pub id: String,
    pub file_name: String,
    pub file_path: String,
    pub file_size: u64,
    pub content_type: String,
    #[serde(rename = "type")]
    pub upload_type: UploadType,
    /// Natively: FS path (TS: blob objectUrl; replaced per plan §2).
    pub object_url: String,
    pub status: String,
    #[serde(default)]
    pub progress: f64,
    pub created_at: i64,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fps: Option<f64>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub folder_id: Option<String>,
    #[serde(default)]
    pub probe: Option<serde_json::Value>,
    #[serde(default)]
    pub persist_status: Option<String>,
    #[serde(default)]
    pub asset_ref: Option<String>,
    #[serde(default)]
    pub decode_strategy: Option<String>,
    #[serde(default)]
    pub native_path: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
}

/// TS `ProjectFolder` (engine-core.ts:105).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFolder {
    pub id: String,
    pub name: String,
    pub created_at: i64,
}

/// TS `MediaAsset` (engine-core.ts:111).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssetProvenance {
    pub source_url: Option<String>,
    pub source_domain: Option<String>,
    pub original_url: Option<String>,
    pub creator: Option<String>,
    pub license_name: Option<String>,
    pub license_url: Option<String>,
    pub attribution_required: Option<bool>,
    pub commercial_use: Option<bool>,
    pub retrieved_at_ms: i64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MediaAsset {
    pub id: String,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    #[serde(default)]
    pub fps: Option<f64>,
    #[serde(default)]
    pub probe: Option<serde_json::Value>,
    #[serde(default)]
    pub persist_status: Option<String>,
    #[serde(default)]
    pub asset_ref: Option<String>,
    #[serde(default)]
    pub decode_strategy: Option<String>,
    #[serde(default)]
    pub native_path: Option<String>,
    #[serde(default)]
    pub source_url: Option<String>,
    #[serde(default)]
    pub provenance: Option<AssetProvenance>,
}

/// TS `FontData` (engine-core.ts:131). Canonical family in `name`; snapshot
/// writer strips UI-only `preview` (N8).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FontData {
    pub name: String,
    pub post_script_name: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub preview: Option<String>,
}

/// TS `GlobalGradingState` (engine-core.ts:70). Params transcribed in N9.
///
/// `params` is a non-optional `Record<string, unknown>` in TS, initialised to
/// `{}` (engine-core.ts:612) — so the web writer ALWAYS emits `params: {}` when
/// ungraded. `serde_json::Value::default()` is `Null`, which made the native
/// emit `params: null` and showed up as a shape diff in the parity harness. The
/// manual `Default` below emits `{}` instead, matching the TS writer. (`enabled`
/// keeps its `false` default; TS emits it, so it is not skipped.)
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GlobalGradingState {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "empty_json_object")]
    pub params: serde_json::Value,
}

fn empty_json_object() -> serde_json::Value {
    serde_json::json!({})
}

impl Default for GlobalGradingState {
    fn default() -> Self {
        Self {
            enabled: false,
            params: empty_json_object(),
        }
    }
}

// ---------------------------------------------------------------------------
// Project root
// ---------------------------------------------------------------------------

/// TS `Project` (engine-core.ts:35). `playerRef/sceneMoveableRef` are
/// non-serializable runtime refs — natively owned by the playback/wgpu
/// layer (N5), never serialized.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: u32,
    pub root_sequence_id: String,
    #[serde(default)]
    pub sequences: HashMap<String, Sequence>,
    #[serde(default)]
    pub tracks: HashMap<String, Track>,
    #[serde(default)]
    pub clips: HashMap<String, Clip>,
    #[serde(default)]
    pub assets: HashMap<String, serde_json::Value>,
    #[serde(default)]
    pub effects: HashMap<String, serde_json::Value>,
    #[serde(default)]
    pub transitions: HashMap<String, Transition>,
    #[serde(default)]
    pub captions: HashMap<String, serde_json::Value>,
    #[serde(default)]
    pub keyframes: HashMap<String, serde_json::Value>,
    #[serde(default)]
    pub markers: HashMap<String, serde_json::Value>,
    #[serde(default)]
    pub ui: UiState,
    #[serde(default)]
    pub uploads: Vec<UploadedFile>,
    #[serde(default)]
    pub folders: Vec<ProjectFolder>,
    #[serde(default)]
    pub media_assets: Vec<MediaAsset>,
    #[serde(default)]
    pub show_upload_modal: bool,
    #[serde(default)]
    pub fonts: Vec<FontData>,
    #[serde(default)]
    pub keyframes_by_clip: HashMap<String, serde_json::Value>,
    #[serde(default)]
    pub background: Background,
    #[serde(default = "default_true")]
    pub view_timeline: bool,
    #[serde(default)]
    pub timeline_markers: Vec<TimelineMarker>,
    #[serde(default)]
    pub global_grading: GlobalGradingState,
    /// Master gain applied post-mix (live session + export), 1.0 = unity.
    #[serde(default = "default_master_volume")]
    pub master_volume: f32,
}

fn default_master_volume() -> f32 {
    1.0
}

/// Mirrors TS `createEmptyProject()` (engine-core.ts:484-615) exactly.
///
/// Cold-open parity is observable, not cosmetic: the frozen editor opens on a
/// 1080x1920 vertical canvas named "Main" with a paired V1/A1 track pair and a
/// `transparent` project background. Every one of those was previously
/// divergent here (1920x1080, "Sequence 1", no tracks, `#000000`), which is why
/// the native app opened looking nothing like the web editor.
pub fn create_empty_project(name: &str) -> Project {
    let seq_id = uuid::Uuid::new_v4().to_string();

    // TS `createTrack("video", { name: "V1", order: 0 })` (engine-core.ts:618-640).
    let video_track_id = uuid::Uuid::new_v4().to_string();
    let audio_track_id = uuid::Uuid::new_v4().to_string();

    let video_track = Track {
        id: video_track_id.clone(),
        track_type: TrackType::Video,
        group: TrackGroup::Video,
        name: "V1".to_string(),
        order: 0,
        locked: false,
        muted: false,
        hidden: false,
        clip_ids: Vec::new(),
        // TS pairs by stable track identity, never by name (names are UI).
        paired_track_id: Some(audio_track_id.clone()),
        format: None,
        solo: false,
        applied_effects: vec![],
    };
    let audio_track = Track {
        id: audio_track_id.clone(),
        track_type: TrackType::Audio,
        group: TrackGroup::Audio,
        name: "A1".to_string(),
        order: 1,
        locked: false,
        muted: false,
        hidden: false,
        clip_ids: Vec::new(),
        paired_track_id: Some(video_track_id.clone()),
        format: None,
    solo: false,
    applied_effects: vec![],
    };

    let sequence = Sequence {
        id: seq_id.clone(),
        // TS name: "Main" (engine-core.ts:498).
        name: "Main".to_string(),
        duration: 10_000.0,
        fps: 30.0,
        // TS canvas: 1080x1920 (engine-core.ts:500) — vertical, not landscape.
        canvas: CanvasSize {
            width: 1080,
            height: 1920,
        },
        // Video above, Audio at bottom (engine-core.ts:501).
        track_ids: vec![video_track_id.clone(), audio_track_id.clone()],
        background: Background {
            bg_type: "color".to_string(),
            value: "#000000".to_string(),
        },
        timebase: Some(SequenceTimebase { num: 30, den: 1 }),
    };

    Project {
        id: uuid::Uuid::new_v4().to_string(),
        name: name.to_string(),
        version: 1,
        root_sequence_id: seq_id.clone(),
        sequences: HashMap::from([(seq_id.clone(), sequence)]),
        tracks: HashMap::from([(video_track_id, video_track), (audio_track_id, audio_track)]),
        clips: HashMap::new(),
        assets: HashMap::new(),
        effects: HashMap::new(),
        transitions: HashMap::new(),
        captions: HashMap::new(),
        keyframes: HashMap::new(),
        markers: HashMap::new(),
        ui: UiState::default(),
        uploads: Vec::new(),
        folders: Vec::new(),
        media_assets: Vec::new(),
        show_upload_modal: false,
        fonts: Vec::new(),
        keyframes_by_clip: HashMap::new(),
        // TS project background: "transparent" (engine-core.ts:604), which is
        // distinct from the SEQUENCE background "#000000" above.
        background: Background {
            bg_type: "color".to_string(),
            value: "transparent".to_string(),
        },
        view_timeline: true,
        timeline_markers: Vec::new(),
        global_grading: GlobalGradingState::default(),
        master_volume: 1.0,
    }
}

/// Test helper: [`create_empty_project`] with the cold-open V1/A1 pair
/// removed, for tests that lay out exactly the lanes they declare.
///
/// `create_empty_project` now correctly seeds the TS V1+A1 pair, so tests that
/// add their own `v1`/`a1` would otherwise see doubled lane counts.
#[cfg(test)]
pub fn create_empty_project_without_lanes(name: &str) -> Project {
    let mut p = create_empty_project(name);
    p.tracks.clear();
    for seq in p.sequences.values_mut() {
        seq.track_ids.clear();
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A clip with every optional field absent/default — the shape TS produces
    /// for a freshly created clip.
    fn bare_clip() -> Clip {
        Clip {
            id: "c1".into(),
            clip_type: ClipType::Video,
            track_id: "v1".into(),
            asset_id: None,
            name: "c1".into(),
            display: TimeRange {
                from: 0.0,
                to: 1000.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 1000.0,
            },
            transform: Transform::default(),
            details: serde_json::json!({}),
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

    /// The 15 fields TS declares as `field?: T` and therefore OMITS via
    /// `JSON.stringify` when unset. Plan N4's acceptance is *identical* project
    /// JSON (PARITY_REPORT.md), so none of these may appear as `null`/`false`.
    const TS_OMITTED_CLIP_KEYS: [&str; 15] = [
        "assetId",
        "metadata",
        "linkGroupId",
        "isRotoscopeSubject",
        "rotoscopeSourceTrackId",
        "rotoscopeMatteSetId",
        "rotoscopeMatteVersion",
        "rotoscopeMatteQuality",
        "label",
        "isMerged",
        "mergedClipData",
        "sourceFps",
        "sourceDuration",
        "insertionIn",
        "insertionOut",
    ];

    #[test]
    fn absent_optional_clip_fields_are_omitted_like_ts_json_stringify() {
        let v = serde_json::to_value(bare_clip()).unwrap();
        let obj = v.as_object().unwrap();
        for key in TS_OMITTED_CLIP_KEYS {
            assert!(
                !obj.contains_key(key),
                "absent `{key}` must be OMITTED (TS JSON.stringify drops undefined), \
                 but native emitted {:?}",
                obj.get(key)
            );
        }
    }

    #[test]
    fn present_optional_clip_fields_are_still_emitted() {
        // The other half: setting a field must make it appear (no over-omission).
        let mut clip = bare_clip();
        clip.asset_id = Some("asset-1".into());
        clip.label = Some("blue".into());
        clip.is_merged = true;
        clip.is_rotoscope_subject = true;
        clip.source_fps = Some(30.0);
        clip.insertion_in = Some(0.0);
        let v = serde_json::to_value(&clip).unwrap();
        let obj = v.as_object().unwrap();
        assert_eq!(obj["assetId"], serde_json::json!("asset-1"));
        assert_eq!(obj["label"], serde_json::json!("blue"));
        assert_eq!(obj["isMerged"], serde_json::json!(true));
        assert_eq!(obj["isRotoscopeSubject"], serde_json::json!(true));
        assert_eq!(obj["sourceFps"], serde_json::json!(30.0));
        assert_eq!(obj["insertionIn"], serde_json::json!(0.0));
    }

    #[test]
    fn omitted_optional_fields_still_round_trip() {
        // Deserialization is unaffected: a TS-shaped clip that omits the keys
        // loads back to the same defaults, so files stay interchangeable.
        let clip = bare_clip();
        let v = serde_json::to_value(&clip).unwrap();
        let back: Clip = serde_json::from_value(v).unwrap();
        assert_eq!(back, clip);
    }

    #[test]
    fn null_nullable_fields_are_not_affected() {
        // Guard against over-application: a field TS declares as `T | null`
        // (here a transition's incomingClipId for an edge transition) must KEEP
        // emitting null — `skip_serializing_if` must NOT have been added to it.
        let t = Transition {
            id: "t1".into(),
            kind: "crossDissolve".into(),
            outgoing_clip_id: "c1".into(),
            incoming_clip_id: None,
            placement: TransitionPlacement::Out,
            duration_ms: 500.0,
            alignment: TransitionAlignment::Center,
            easing: TransitionEasing::Linear,
            params: std::collections::HashMap::new(),
            reverse: false,
            handles: TransitionHandles {
                left_available_ms: 0.0,
                right_available_ms: 0.0,
                warning: false,
            },
        };
        let v = serde_json::to_value(&t).unwrap();
        assert_eq!(
            v.get("incomingClipId"),
            Some(&serde_json::Value::Null),
            "a nullable-by-design field must still serialize as null (TS emits null here)"
        );
    }

    #[test]
    fn absent_optional_ui_fields_are_omitted_like_ts_json_stringify() {
        // TS `UiState` declares these `?` (engine-core.ts:341,400,403) → omitted.
        let v = serde_json::to_value(UiState::default()).unwrap();
        let obj = v.as_object().unwrap();
        for key in [
            "activeTrackId",
            "rotoscopePanelPosition",
            "audioGraphPanelPosition",
        ] {
            assert!(
                !obj.contains_key(key),
                "absent ui.{key} must be OMITTED, got {:?}",
                obj.get(key)
            );
        }
    }

    #[test]
    fn global_grading_params_serialize_as_empty_object_not_null() {
        // TS initialises `globalGrading.params` to `{}` (engine-core.ts:612) and
        // always emits it — `null` here was a shape diff in the parity harness.
        let v = serde_json::to_value(GlobalGradingState::default()).unwrap();
        assert_eq!(v["params"], serde_json::json!({}));
        assert_eq!(v["enabled"], serde_json::json!(false));
    }

    /// N1/N3 parity: empty project matches TS `createEmptyProject` shape.
    #[test]
    fn empty_project_matches_ts_shape() {
        let p = create_empty_project("Untitled");
        assert_eq!(p.sequences.len(), 1);
        assert_eq!(
            p.root_sequence_id,
            p.sequences.keys().next().unwrap().as_str()
        );
        let seq = &p.sequences[&p.root_sequence_id];
        // TS createEmptyProject: canvas {width:1080,height:1920}, name "Main".
        assert_eq!((seq.canvas.width, seq.canvas.height), (1080, 1920));
        assert_eq!(seq.name, "Main");
        assert_eq!(seq.fps, 30.0);
        assert_eq!(p.ui.active_tool, ActiveTool::Select);
        assert_eq!(p.ui.workspace, "edit");
        assert!(p.ui.timeline_visible);

        // Cold-open parity: zoom 0.1, transparent project background, full
        // guides object, empty crop, and a paired V1/A1 track pair.
        assert_eq!(p.ui.zoom, 0.1, "TS ui.zoom is 0.1");
        assert_eq!(p.background.value, "transparent");
        assert_eq!(p.ui.crop_area, [0.0, 0.0, 0.0, 0.0]);
        assert_eq!((p.ui.crop_size.width, p.ui.crop_size.height), (0, 0));
        assert_eq!(p.ui.export_type, "mp4");
        assert!(
            !p.ui.guides.is_null(),
            "guides must default to the TS object"
        );
        assert_eq!(p.ui.guides["visible"], serde_json::json!(true));

        assert_eq!(p.tracks.len(), 2);
        let v1 = p.tracks.values().find(|t| t.name == "V1").expect("V1");
        let a1 = p.tracks.values().find(|t| t.name == "A1").expect("A1");
        assert_eq!(v1.track_type, TrackType::Video);
        assert_eq!(v1.order, 0);
        assert_eq!(a1.track_type, TrackType::Audio);
        assert_eq!(a1.order, 1);
        // Mutual pairing by stable id, not by name.
        assert_eq!(v1.paired_track_id.as_deref(), Some(a1.id.as_str()));
        assert_eq!(a1.paired_track_id.as_deref(), Some(v1.id.as_str()));
        assert_eq!(seq.track_ids, vec![v1.id.clone(), a1.id.clone()]);
        // JSON keys must be TS camelCase (byte-parity for N4 project-JSON test).
        let v = serde_json::to_value(&p).unwrap();
        assert!(v.get("rootSequenceId").is_some());
        assert!(v.get("timelineMarkers").is_some());
        let clip = serde_json::to_value(&Clip {
            id: "c".into(),
            clip_type: ClipType::Video,
            track_id: "t".into(),
            asset_id: None,
            name: "c".into(),
            display: TimeRange {
                from: 0.0,
                to: 1000.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 1000.0,
            },
            transform: Transform::default(),
            details: serde_json::json!({"volume": 100}),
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
        })
        .unwrap();
        assert_eq!(clip["trackId"], "t");
        assert_eq!(clip["display"]["to"], 1000.0);
        assert_eq!(clip["type"], "video");
    }

    #[test]
    fn volume_percent_defaults_to_100_unity() {
        let mut c = Clip {
            id: "c".into(),
            clip_type: ClipType::Audio,
            track_id: "t".into(),
            asset_id: None,
            name: "c".into(),
            display: TimeRange {
                from: 0.0,
                to: 500.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 500.0,
            },
            transform: Transform::default(),
            details: serde_json::Value::Object(Default::default()),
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
        };
        assert_eq!(c.volume_percent(), 100.0);
        c.details = serde_json::json!({"volume": 0});
        assert_eq!(c.volume_percent(), 0.0);
    }

    #[test]
    fn between_center_transition_interval_is_symmetric() {
        let mk = |from: f64, to: f64| Clip {
            id: "x".into(),
            clip_type: ClipType::Video,
            track_id: "t".into(),
            asset_id: None,
            name: "x".into(),
            display: TimeRange { from, to },
            trim: TimeRange {
                from: 0.0,
                to: to - from,
            },
            transform: Transform::default(),
            details: serde_json::Value::Null,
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
        };
        let out = mk(0.0, 2000.0);
        let (s, e) = transition_interval_ms(
            TransitionPlacement::Between,
            TransitionAlignment::Center,
            500.0,
            &out,
            None,
        );
        assert_eq!((s, e), (1750.0, 2250.0));
    }
}
