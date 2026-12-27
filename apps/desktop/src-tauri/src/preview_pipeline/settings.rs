use super::*;

// ---------------------------------------------------------------------------
// Preview geometry, quality, timing, and run state
// ---------------------------------------------------------------------------

/// Interactive preview quality, independent of the sequence resolution.
///
/// Quality scales the sequence canvas before the transport budget is applied:
/// `Full` performs no quality reduction, `Half` renders at 1/2 resolution and
/// `Quarter` at 1/4. The transport budget can still downsample further, so
/// `Full` means “no additional quality reduction”, not “full sequence pixels
/// over IPC”.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewQuality {
    #[default]
    Full,
    Half,
    Quarter,
}

impl PreviewQuality {
    pub(crate) fn scale(self) -> f64 {
        match self {
            Self::Full => 1.0,
            Self::Half => 0.5,
            Self::Quarter => 0.25,
        }
    }

    // Playback has no hidden `Half` policy: its raster follows the display
    // need, with the render governor responsible for deliberate under-load
    // reduction. Paused stills use Full via the still-quality path.
}

/// Sequence geometry: the timeline’s resolution and frame rate.
///
/// This is intentionally separate from preview settings. Changing preview
/// quality must never mutate the sequence itself.
#[derive(Debug, Clone, PartialEq)]
pub struct SequenceGeometry {
    sequence_id: String,
    width: u32,
    height: u32,
    fps: f64,
}

impl SequenceGeometry {
    pub(crate) fn new(sequence_id: String, width: u32, height: u32, fps: f64) -> Self {
        Self {
            sequence_id,
            width,
            height,
            fps,
        }
    }

    pub(crate) fn sequence_id(&self) -> &str {
        &self.sequence_id
    }

    pub(crate) fn width(&self) -> u32 {
        self.width
    }

    pub(crate) fn height(&self) -> u32 {
        self.height
    }

    pub(crate) fn fps(&self) -> f64 {
        self.fps
    }
}

/// Interactive preview settings: quality reduction plus the longest transport
/// edge. The sequence stays authoritative; these settings only choose the
/// renderer target.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreviewSettings {
    quality: PreviewQuality,
    max_edge: u32,
}

impl PreviewSettings {
    pub(crate) fn new(quality: PreviewQuality, max_edge: u32) -> Self {
        Self {
            quality,
            max_edge: max_edge.clamp(
                super::PreviewConfig::MIN_DIMENSION,
                super::PreviewConfig::MAX_DIMENSION,
            ),
        }
    }

    pub(crate) fn quality(&self) -> PreviewQuality {
        self.quality
    }

    pub(crate) fn max_edge(&self) -> u32 {
        self.max_edge
    }
}

/// Choose a renderer target from sequence geometry and preview settings.
///
/// The sequence aspect is preserved. Quality reduction happens first; the
/// transport budget is then applied to the longest edge. `(0, 0)` means
/// “canvas unknown” and falls back to 16:9, matching the legacy helper.
pub(crate) fn preview_size(geometry: &SequenceGeometry, settings: &PreviewSettings) -> (u32, u32) {
    let (sequence_width, sequence_height) = if geometry.width() == 0 || geometry.height() == 0 {
        (16, 9)
    } else {
        (geometry.width(), geometry.height())
    };
    let scale = settings.quality().scale();
    let mut width = ((sequence_width as f64 * scale).round() as u32).max(1);
    let mut height = ((sequence_height as f64 * scale).round() as u32).max(1);
    let longest = width.max(height);
    if longest > settings.max_edge() {
        let budget_scale = settings.max_edge() as f64 / longest as f64;
        width = ((width as f64 * budget_scale).round() as u32).max(1);
        height = ((height as f64 * budget_scale).round() as u32).max(1);
    }
    (width, height)
}

/// Viewport rectangle for presentation-layer fitting.
///
/// The renderer owns sequence/crop/scale/transform decisions. The monitor only
/// needs this final fit: scale the preview source uniformly and center it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContainedRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl ContainedRect {
    pub fn x(&self) -> f64 {
        self.x
    }

    pub fn y(&self) -> f64 {
        self.y
    }

    pub fn width(&self) -> f64 {
        self.width
    }

    pub fn height(&self) -> f64 {
        self.height
    }
}

/// Fit a preview source inside a monitor viewport while preserving aspect
/// ratio. Returns `None` for a degenerate source or viewport.
pub fn contain_size(
    source_width: u32,
    source_height: u32,
    viewport_width: u32,
    viewport_height: u32,
) -> Option<ContainedRect> {
    if source_width == 0 || source_height == 0 || viewport_width == 0 || viewport_height == 0 {
        return None;
    }
    let scale = (viewport_width as f64 / source_width as f64)
        .min(viewport_height as f64 / source_height as f64);
    let width = source_width as f64 * scale;
    let height = source_height as f64 * scale;
    Some(ContainedRect {
        x: (viewport_width as f64 - width) / 2.0,
        y: (viewport_height as f64 - height) / 2.0,
        width,
        height,
    })
}

/// Frame budget for the exact rational rate: 33.3 ms at 30 fps (1001/24000 s
/// at 23.976). The renderer may finish slower, but this is the deadline
/// playback uses to decide whether it missed its presentation window.
pub(crate) fn frame_deadline_rate(rate: octavius_core::time::FrameRate) -> Duration {
    Duration::from_nanos(rate.frame_duration_ns().max(1_000_000))
}

/// Frame budget from a floating-point rate — kept for existing callers and
/// tests; clamps out-of-range rates to [1, 120] as the historical behavior,
/// then delegates to the rational computation.
pub(crate) fn frame_deadline(fps: f64) -> Duration {
    // A malformed 0/NaN fps gets the documented minimum, never infinity.
    let clamped = if fps.is_finite() { fps.clamp(1.0, 120.0) } else { 1.0 };
    frame_deadline_rate(octavius_core::time::FrameRate::from_f64(clamped))
}

/// True when rendering started at `start` has already missed `rate`'s frame
/// budget.
pub(crate) fn deadline_exceeded_rate(start: Instant, rate: octavius_core::time::FrameRate) -> bool {
    start.elapsed() >= frame_deadline_rate(rate)
}

/// How many frames the render target leads the scheduler's desired frame by
/// (PR2 Stage B).
///
/// `lead_us` is the measured pipeline delay: render EMA + sink EMA + the
/// present slack the monitor adds. Pixels paint AFTER they render, so the
/// monitor trails audio by exactly this much; leading the render target by it
/// is what puts the presented frame back on the playhead.
///
/// Two rules make the lead safe rather than optimistic:
///
/// * **Quantized DOWN to whole frames.** The lead target must remain a frame
///   identity — a fractional lead would ask for a position that is not a frame
///   boundary, which no cache key or source seek can name.
/// * **Collapsed while starved.** After an underrun, `collapsed` is true and
///   the lead is 0: the decoder has not produced the leaded positions yet, so
///   asking for them guarantees a permanent hold (frozen picture) instead of a
///   stutter. The lead re-arms only once a leaded target is actually served.
///   Trailing audio by a frame or two is strictly better than freezing.
/// * **Zero while a play preroll is armed (PRA-06).** Preroll readiness is
///   defined on the exact start frame (`preroll_frame_ready`: ring timestamp
///   within one frame cell of the start playhead). A leaded target sits
///   `lead_frames` cells ahead, so with any lead ≥ 2 frames the ready check
///   can never pass and every play silently pays the full `PREROLL_MAX_WAIT`
///   forced-start deadline. While armed, the worker renders the start frame
///   itself; the lead resumes at promotion, where it belongs.
pub(crate) fn lead_frames_for(
    lead_us: f64,
    rate: octavius_core::time::FrameRate,
    collapsed: bool,
    max_frames: u64,
    preroll_armed: bool,
) -> u64 {
    if preroll_armed || collapsed || lead_us <= 0.0 {
        return 0;
    }
    let frame_ms = rate.frame_duration_ns() as f64 / 1_000_000.0;
    if frame_ms <= 0.0 {
        return 0;
    }
    let whole = (lead_us / (frame_ms * 1000.0)).floor().max(0.0) as u64;
    // The cap belongs HERE, not in the worker: a leaded target more than
    // `max_frames` ahead is never right (it would be a different shot), and
    // the decision must be provable in one place.
    whole.min(max_frames)
}

/// Resolve the frame index the worker should actually render: the desired
/// frame led by `lead_frames`, except near the timeline tail where a leaded
/// target would run past the duration — there the lead is dropped so nothing
/// ever renders past the end.
pub(crate) fn leaded_target_index(
    desired_index: u64,
    lead_frames: u64,
    rate: octavius_core::time::FrameRate,
    duration_ms: f64,
) -> u64 {
    let target = desired_index.saturating_add(lead_frames);
    if lead_frames == 0 {
        return desired_index;
    }
    let frame_ms = rate.frame_duration_ns() as f64 / 1_000_000.0;
    if frame_ms > 0.0 && rate.time_ms_of_frame(target) + frame_ms > duration_ms {
        desired_index
    } else {
        target
    }
}

