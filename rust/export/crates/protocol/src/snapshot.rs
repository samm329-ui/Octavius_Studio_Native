use serde::{Deserialize, Serialize};

/// Current snapshot format version.
/// v2 — contract freeze: canonical keyframe property names, canonical audio
/// block, canonical crop, canonical mask, canonical effect-param keys.
pub const SNAPSHOT_VERSION: u32 = 2;

// ─── Canonical render contract ──────────────────────────────────────────────
//
// These names are the SINGLE source of truth shared with the editor snapshot
// writer (see video-editor/.../render/export/types.ts). `from_snapshot` in the
// snapshot crate consumes ONLY these names. Legacy editor names are migrated
// at the writer boundary and never flow into the snapshot. The `#[serde(alias)]`
// attrs below exist only for backward compatibility with hand-written fixtures.

/// Canonical keyframe property names.
pub mod canonical {
    pub const OPACITY: &str = "opacity";
    pub const X: &str = "x";
    pub const Y: &str = "y";
    pub const SCALE_X: &str = "scaleX";
    pub const SCALE_Y: &str = "scaleY";
    pub const ROTATE: &str = "rotate";
    pub const ANCHOR_X: &str = "anchorX";
    pub const ANCHOR_Y: &str = "anchorY";
    pub const VOLUME: &str = "volume";
    pub const CROP_TOP: &str = "cropTop";
    pub const CROP_RIGHT: &str = "cropRight";
    pub const CROP_BOTTOM: &str = "cropBottom";
    pub const CROP_LEFT: &str = "cropLeft";
    pub const BLUR: &str = "blur";
    pub const BRIGHTNESS: &str = "brightness";
    pub const CONTRAST: &str = "contrast";
    pub const SATURATION: &str = "saturation";
    pub const TIME_REMAP: &str = "timeRemap";

    /// Canonical effect-param keyframe prefix: `effect.{effectId}.{param}`.
    pub const EFFECT_PARAM_KEY_PREFIX: &str = "effect.";

    /// Canonical mask-tracking keyframe prefix: `mask.{maskId}.{a|b|c|d|tx|ty}`.
    /// Values are the seed→frame affine in element-fraction space.
    pub const MASK_TRACK_KEY_PREFIX: &str = "mask.";
}

/// Canonical audio block keys (clip details.audio). Volume is 0..1.
pub mod audio_keys {
    pub const VOLUME: &str = "volume";
    pub const FADE_IN_MS: &str = "fadeInMs";
    pub const FADE_OUT_MS: &str = "fadeOutMs";
    pub const PLAYBACK_RATE: &str = "playbackRate";
    pub const MUTED: &str = "muted";
}

/// Canonical mask keys (clip details.mask).
pub mod mask_keys {
    pub const TYPE: &str = "type"; // "oval" | "rect" | "custom"
    pub const FEATHER: &str = "feather"; // px
    pub const PATH: &str = "path"; // custom polygon [[x,y], ...] fractions 0..1
}

/// Canonical crop keys (clip details.crop, fractions 0..1).
pub mod crop_keys {
    pub const TOP: &str = "cropTop";
    pub const RIGHT: &str = "cropRight";
    pub const BOTTOM: &str = "cropBottom";
    pub const LEFT: &str = "cropLeft";
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportSnapshot {
    pub version: u32,
    pub evaluator_version: u32,
    pub scene_revision: u32,
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub fps: f64,
    pub width: u32,
    pub height: u32,
    pub duration_ms: f64,
    pub start_frame: u32,
    pub end_frame: u32,
    pub total_frames: u32,
    #[serde(default)]
    pub background: Background,
    #[serde(default)]
    pub tracks: Vec<ExportTrack>,
    #[serde(default)]
    pub clips: Vec<ExportClip>,
    #[serde(default)]
    pub transitions: Vec<ExportTransition>,
    #[serde(default)]
    pub keyframes_by_clip:
        std::collections::HashMap<String, std::collections::HashMap<String, ExportKeyframeTrack>>,
    #[serde(default)]
    pub fonts: Vec<Font>,
    #[serde(default)]
    pub global_grading: GlobalGrading,
    /// Project master gain applied post-mix (live session + export), 1.0 = unity.
    #[serde(default = "default_master_volume")]
    pub master_volume: f32,
}

fn default_master_volume() -> f32 {
    1.0
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Background {
    #[serde(rename = "type")]
    pub bg_type: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportTrack {
    pub id: String,
    #[serde(rename = "type")]
    pub track_type: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub order: u32,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default)]
    pub clip_ids: Vec<String>,
    /// Audio channel format on the audio lane (TS/Project Track["format"]).
    /// Absent = stereo. Wire literals: "stereo" | "mono" | "adaptive" | "5.1".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// Track solo. Ignored unless the track type is audio. Audible iff no audio
    /// track is soloed, or this track is soloed. Mute always wins.
    #[serde(default)]
    pub solo: bool,
    /// Track-scoped insert chain (the "Core Console" slots and the track rack).
    /// Ordered; processed post-mix per track in both live and export paths.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Effect>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportClip {
    pub id: String,
    #[serde(rename = "type")]
    pub clip_type: String,
    pub track_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub display: TimeRange,
    #[serde(default)]
    pub trim: TimeRange,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default)]
    pub details: std::collections::HashMap<String, serde_json::Value>,
    #[serde(default)]
    pub applied_effects: Vec<Effect>,
    #[serde(default)]
    pub keyframe_ids: Vec<String>,
    #[serde(default)]
    pub source_fps: Option<f64>,
    #[serde(default)]
    pub source_duration: Option<f64>,
    #[serde(default)]
    pub is_merged: Option<bool>,
    #[serde(default)]
    pub merged_clip_data: Option<Vec<ExportClip>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TimeRange {
    pub from: f64,
    pub to: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Transform {
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default = "default_scale", alias = "scaleX")]
    pub scale_x: f64,
    #[serde(default = "default_scale", alias = "scaleY")]
    pub scale_y: f64,
    #[serde(default)]
    pub rotate: f64,
    #[serde(default = "default_opacity")]
    pub opacity: f64,
    #[serde(default)]
    pub flip_x: bool,
    #[serde(default)]
    pub flip_y: bool,
    #[serde(default = "default_anchor", alias = "anchorX")]
    pub anchor_x: f64,
    #[serde(default = "default_anchor", alias = "anchorY")]
    pub anchor_y: f64,
}

fn default_scale() -> f64 {
    1.0
}
fn default_opacity() -> f64 {
    1.0
}
fn default_anchor() -> f64 {
    0.5
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Effect {
    pub id: String,
    pub kind: String,
    pub params: std::collections::HashMap<String, serde_json::Value>,
    pub enabled: bool,
}

impl Effect {
    #[inline]
    pub fn is_enabled(&self) -> bool {
        self.enabled
            && !self
                .params
                .get("__muted")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportTransition {
    pub id: String,
    pub kind: String,
    /// Canonical family, resolved by the editor (single source of truth).
    #[serde(default)]
    pub family: String,
    /// Shader program key used to render this transition (equals `kind` in JS).
    #[serde(default)]
    pub shader: String,
    pub outgoing_clip_id: String,
    pub incoming_clip_id: Option<String>,
    pub duration_ms: f64,
    pub alignment: String,
    pub easing: String,
    #[serde(default)]
    pub params: std::collections::HashMap<String, f64>,
    /// Defaults merged with overrides — the exact controls the renderer must use.
    /// The editor resolves these so the runtime never guesses defaults.
    #[serde(default)]
    pub resolved_controls: std::collections::HashMap<String, f64>,
    pub reverse: bool,
    /// Editor placement: "IN" (clip fades in from black), "OUT" (clip fades
    /// out to black), or "BETWEEN" (two real clips). The editor UI infers
    /// OUT when incoming_clip_id is null (transition-panel.tsx:1995), so a
    /// missing field must ALSO mean OUT — never BETWEEN.
    #[serde(default)]
    pub placement: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExportKeyframeTrack {
    pub property: String,
    pub keyframes: Vec<Keyframe>,
    #[serde(alias = "defaultValue")]
    pub default_value: f64,
    /// Value domain hint from the editor property registry
    /// ("number" | "color" | "boolean" | "enum"). Discrete domains must be
    /// evaluated with hold semantics.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_type_name: Option<String>,
}

/// Bezier control handle as [dx, dy] offsets (normalized segment space).
pub type KeyframeHandle = [f64; 2];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Keyframe {
    pub id: String,
    pub time: f64,
    pub value: f64,
    pub interpolation: String,
    /// Legacy whole-keyframe bezier handles.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handles: Option<crate::snapshot::KeyframeHandles>,
    /// Explicit outgoing interpolation for the segment starting here.
    #[serde(
        default,
        alias = "outgoingInterpolation",
        skip_serializing_if = "Option::is_none"
    )]
    pub outgoing_interpolation: Option<String>,
    /// Explicit incoming interpolation for the segment ending here.
    #[serde(
        default,
        alias = "incomingInterpolation",
        skip_serializing_if = "Option::is_none"
    )]
    pub incoming_interpolation: Option<String>,
    /// Per-segment outgoing bezier handle [dx, dy].
    #[serde(default, alias = "outHandle", skip_serializing_if = "Option::is_none")]
    pub out_handle: Option<KeyframeHandle>,
    /// Per-segment incoming bezier handle [dx, dy].
    #[serde(default, alias = "inHandle", skip_serializing_if = "Option::is_none")]
    pub in_handle: Option<KeyframeHandle>,
    /// Preset-based easing for the segment starting here.
    #[serde(default, alias = "presetId", skip_serializing_if = "Option::is_none")]
    pub preset_id: Option<String>,
    #[serde(
        default,
        alias = "presetParams",
        skip_serializing_if = "Option::is_none"
    )]
    pub preset_params: Option<std::collections::HashMap<String, f64>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KeyframeHandles {
    #[serde(default)]
    pub r#in: Option<KeyframeHandle>,
    #[serde(default)]
    pub out: Option<KeyframeHandle>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Font {
    #[serde(default, alias = "family")]
    pub name: String,
    #[serde(default, alias = "postScriptName")]
    pub post_script_name: String,
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GlobalGrading {
    pub enabled: bool,
    #[serde(default)]
    pub params: std::collections::HashMap<String, serde_json::Value>,
}
