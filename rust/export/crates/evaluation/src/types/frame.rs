use super::*;
use std::collections::HashMap;

#[derive(Clone)]
pub struct MergedClipEntry {
    pub id: String,
    pub clip_type: ClipType,
    pub display: ner_protocol::snapshot::TimeRange,
    pub trim: ner_protocol::snapshot::TimeRange,
    pub transform: ner_protocol::snapshot::Transform,
    pub details: HashMap<String, serde_json::Value>,
    pub effects: Vec<ner_protocol::snapshot::Effect>,
    pub keyframe_ids: Vec<String>,
}

pub struct FrameContext {
    pub frame_index: u64,
    pub time_ms: f64,
    pub fps: f64,
    pub width: u32,
    pub height: u32,
    pub cancellation: CancellationToken,
    /// Optional font-backed text measurer (ab_glyph) used for layout parity
    /// with the browser preview. When `None`, `HeuristicTextMeasurer` is used.
    pub measurer: Option<std::sync::Arc<dyn TextMeasurer + Send + Sync>>,
}

pub struct CancellationToken {
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl CancellationToken {
    pub fn new() -> Self {
        Self {
            cancelled: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }
    pub fn cancel(&self) {
        self.cancelled
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl Default for CancellationToken {
    fn default() -> Self {
        Self::new()
    }
}

pub struct EvaluatedFrame {
    pub time_ms: f64,
    pub frame_index: u64,
    pub clips: Vec<EvaluatedClip>,
    pub global_grading: crate::grading::GlobalGradingParams,
    pub background_color: Option<[u8; 4]>,
}

impl Default for EvaluatedFrame {
    fn default() -> Self {
        Self {
            time_ms: 0.0,
            frame_index: 0,
            clips: Vec::new(),
            global_grading: GlobalGradingParams::default(),
            background_color: Some([0, 0, 0, 255]),
        }
    }
}

#[derive(Clone)]
pub struct EvaluatedClip {
    pub clip_id: String,
    pub clip_type: ClipType,
    pub visible: bool,
    pub z_index: i32,
    pub transform: EvaluatedTransform,
    pub compositing: EvaluatedCompositing,
    pub effects: Vec<EvaluatedEffect>,
    pub crop: Option<Crop>,
    pub typography: Option<EvaluatedTypography>,
    pub media: Option<MediaRef>,
    pub transition_opacity: f64,
    pub additive_blend: bool,
    pub is_adjustment: bool,
    pub is_colormatte: bool,
    pub colormatte_color: Option<[u8; 4]>,
    pub shape: Option<ShapeStyle>,
    pub merged_clip_data: Option<Vec<MergedClipEntry>>,
    pub track_type: String,
    pub track_order: u32,
    pub masks: Vec<Mask>,
    /// Non-dissolve transition kind this clip is part of (None = no transition or dissolve).
    pub transition_kind: Option<String>,
    /// Parameters for the non-dissolve transition (e.g., direction for push).
    pub transition_params: HashMap<String, f64>,
    /// The paired clip ID for this transition (outgoing clip has incoming ID, and vice versa).
    pub transition_pair_clip_id: Option<String>,
    /// Transition progress [0,1] — 0 = all A visible, 1 = all B visible.
    pub transition_progress: f64,
    /// Edge-placement role: true when this clip is the INCOMING side (IN
    /// placement, black → clip) of an edge transition; false when it is the
    /// OUTGOING side (OUT placement, clip → black). Ignored for BETWEEN.
    pub transition_is_incoming: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ClipType {
    Video,
    Image,
    Text,
    Caption,
    Audio,
    Adjustment,
    ColorMatte,
    Merged,
    Shape,
    MotionGraphic,
    Illustration,
    Overlay,
}

/// Canonical shape-clip style parsed from `clip.details` — a faithful port of
/// the preview's `player/items/shape.tsx` (solid rect + background color +
/// border radius via `calculateContainerStyles`).

#[derive(Clone)]
pub struct Crop {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

/// Opaque provider-map token naming a clip's decoder cursor.
///
/// This is a stable IDENTITY (`(source, clip)`), not an allocation decision:
/// the provider cache separately decides how many physical decoder cursors
/// exist and aliases clips that never need independent positions. The token is
/// never a filesystem path — the cache resolves the real file from the `src`,
/// never from this key.
pub fn provider_key_for(src: &str, clip_id: &str) -> String {
    // The src is NORMALISED here, so that EVERY site that names a decoder
    // cursor derives the SAME key: the evaluator, the conflict-based slot
    // allocator, the export runtime's provider map, and the fast path.
    //
    // Without this, a clip whose `details.src` carried a stray space produced
    // a key the provider map did not hold — the renderer fell back to the
    // bare-`src` alias, which is the source's PRIMARY cursor, and the shared
    // cursor the per-clip key exists to avoid. The mismatch was silent: the
    // fallback is a documented, logged path.
    let src = src.trim();
    // `\u{1}` cannot occur in a file path, so a derived key can never collide
    // with a bare-`src` alias.
    format!("{src}\u{1}{clip_id}")
}

#[derive(Clone)]
pub struct MediaRef {
    pub src: String,
    /// Opaque provider-map token naming the decoder CURSOR for this clip. Stable
    /// identity, produced by [`provider_key_for`]; the provider cache decides
    /// how many physical cursors exist and aliases non-conflicting clips to one.
    pub provider_key: String,
    pub local_time_ms: f64,
    pub width: f64,
    pub height: f64,
    /// Frame Blend % (Phase 6 temporal foundation, `details.frameBlend` 0–100):
    /// how much neighbouring source frames cross-fade into the current one
    /// during speed changes. 0 = nearest-frame sampling (identity); > 0 runs
    /// `vendor::temporal::blend_frames` against the adjacent source frame.
    pub frame_blend: f64,
    /// FilmCraft Time Interpolation (`details.timeInterpolation`). Frame
    /// Sampling keeps the donor's nearest-frame behaviour; the other two
    /// modes cross-fade the two source frames around the exact media time.
    pub time_interpolation: TimeInterpolation,
    /// True when the effective playback rate differs from 100 %. FilmCraft's
    /// interpolation blend skips 100 % speed entirely. Keyframed speed always
    /// counts as changed.
    pub speed_changed: bool,
    /// True when `details.reverse` mirrored this source time. The renderer
    /// uses it to pick a direction-consistent Frame Blend neighbour.
    pub source_reversed: bool,
    /// Valid source trim interval `[trim_from_ms, trim_to_ms)` (end-exclusive).
    /// Frame Blend neighbours are clamped inside it.
    pub trim_from_ms: f64,
    pub trim_to_ms: f64,
}
