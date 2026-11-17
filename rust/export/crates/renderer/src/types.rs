use ner_evaluation::text_renderer::FontStore;
use std::sync::{atomic::AtomicBool, Arc};

#[derive(Clone)]
pub struct RenderedFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub texture: Option<Arc<wgpu::Texture>>,
    pub before_texture: Option<Arc<wgpu::Texture>>,
    /// Process-unique identity of the device that created `texture`/
    /// `before_texture` (see `GpuDevice::generation`). `None` for CPU frames
    /// and for frame sources that do not know their device. A consumer that
    /// holds a presenter with its own device MUST refuse a frame whose
    /// generation disagrees with the presenter's — the texture cannot be
    /// sampled legally by another device.
    pub device_generation: Option<u64>,
}

impl std::fmt::Debug for RenderedFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RenderedFrame")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("rgba_len", &self.rgba.len())
            .field("has_texture", &self.texture.is_some())
            .field("has_before_texture", &self.before_texture.is_some())
            .field("device_generation", &self.device_generation)
            .finish()
    }
}

/// PREVIEW_FIX 0.3: checked RGBA8 buffer length. Frame sizes derive from
/// user/media dimensions; overflow must become a useful error before any
/// allocation, never a panicking multiplication.
pub fn rgba8_len(width: u32, height: u32) -> anyhow::Result<usize> {
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(|| anyhow::anyhow!("frame dimensions overflow: {width}x{height}"))?;
    pixels
        .checked_mul(4)
        .ok_or_else(|| anyhow::anyhow!("RGBA buffer length overflow: {width}x{height}"))
}

/// Cooperative cancellation for interactive preview rendering.
///
/// Returned when a preview request is superseded while rasterization is still
/// running. This is distinct from `anyhow` rendering failures: callers must
/// drop the partial frame and serve the newer request, not report an error.
#[derive(thiserror::Error, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewRenderCancelled {
    #[error("preview render cancelled")]
    Cancelled,
}

/// Per-stage wall times (microseconds) for one `render_frame_timed` call.
/// Diagnostic only: attributes raster cost to media fetch vs effects vs
/// compositing vs grading vs everything else, without changing any of them.
///
/// `other_us` covers background fill, canvas checksums, loop overhead, and the
/// text/shape/colormatte/adjustment dispatch arms. Merged/transition interior
/// overhead beyond their media legs (which attribute normally via pass-through)
/// is unattributed remainder — negligible for single-clip fixtures and called
/// out here so the fields summing to the raster total stays checkable.
///
/// On the GPU path the pipeline fills these from the executor's per-kind
/// node timings instead: `media_fetch_us` is the Media-node span (provider
/// wait included), `transition_us` the Transition-node span, `readback_us`
/// the GPU→CPU readback, and `other_us` every remaining node plus graph
/// construction.
#[derive(Debug, Clone, Copy, Default)]
pub struct RasterStageTimings {
    /// `provider.get_frame` across media clips (all paths).
    pub media_fetch_us: u64,
    /// `apply_effects` across media clips.
    pub effects_us: u64,
    /// `composite_clip` across media clips.
    pub composite_us: u64,
    /// `grading::apply_global_grading` full-frame post pass.
    pub grading_us: u64,
    /// Transition-node span (GPU path) / merged-transition interior (CPU
    /// path, currently unattributed remainder — see the doc above).
    pub transition_us: u64,
    /// GPU→CPU readback of the composited frame (GPU path only; the CPU
    /// renderer holds pixels in memory and reports 0).
    pub readback_us: u64,
    /// Everything else in the raster span (see docs above).
    pub other_us: u64,
    /// `composite_clip` inner breakdown (setup vs loop + per-branch counts).
    pub composite_detail: CompositeDetail,
    /// Clips the evaluator produced for this frame (visible or not).
    pub evaluated_clips: u32,
    /// Of those, the ones the evaluator marked visible, excluding audio
    /// (kept for the mixer, never painted).
    pub visible_clips: u32,
    /// Clips that reached a compositing branch (`rendered_count`).
    ///
    /// `visible > rendered` means the evaluator expected video the canvas
    /// never received (fetch failure, skip, or early-out) — the first-order
    /// black-frame signal surfaced on the preview `done` line.
    pub rendered_clips: u32,
}

/// Inner breakdown of one `composite_clip` call. Diagnostic only: counts are
/// cheap integer increments alongside the float work (negligible perturbation).
///
/// Per-section *times* (`*_ns`, nanoseconds) accumulate only while section
/// diagnosis is enabled via `set_composite_section_diagnosis` (off by
/// default: production runs pay a single predictable branch per pixel and
/// nothing else). When enabled, per-pixel `Instant` reads slow the loop by an
/// amount comparable to small sections, so gross section values must be used
/// as *ratios* scaled to an untimed truth (interleaved on/off frames) — never
/// as absolute costs, and never via additive per-section calibration, which
/// the timer/pipeline interaction renders invalid (it can exceed small
/// sections' gross totals).
#[derive(Debug, Clone, Copy, Default)]
pub struct CompositeDetail {
    /// Transform geometry + `checksum_before` span (outside the pixel loop).
    pub setup_us: u64,
    /// The `dy`/`dx` pixel-loop nest span.
    pub loop_us: u64,
    /// Destination pixels iterated.
    pub visited: u64,
    /// Rejected by the crop test.
    pub crop_reject: u64,
    /// Rejected by the mask test.
    pub mask_reject: u64,
    /// Rejected: sampled alpha zero.
    pub alpha0: u64,
    /// Rejected: outside canvas or destination bounds.
    pub oob_reject: u64,
    /// Pixels taking the additive path.
    pub blend_additive: u64,
    /// Pixels taking the dissolve path.
    pub blend_dissolve: u64,
    /// Pixels taking the normal `composite_blend` path.
    pub blend_normal: u64,
    /// Gated section times below: coordinate/inverse transform per pixel.
    pub xform_ns: u64,
    /// Crop test + mask coverage + alpha-zero early-outs per pixel.
    pub clip_ns: u64,
    /// `sample_bilinear_zero_pad` (LUT fetches + interpolation + the 3
    /// `linear_to_srgb_lut` encodes) per pixel.
    pub sample_ns: u64,
    /// Canvas coords + OOB tests + destination index per pixel.
    pub bounds_ns: u64,
    /// Opacity + u8/f64 converts + `composite_blend` + stores per pixel.
    pub blend_ns: u64,
}

/// One-shot switch for `CompositeDetail` section timing. Process-global so the
/// timing harness can interleave diagnosed/undiagnosed frames in one run;
/// production never enables it. Relaxed load: cached per `composite_clip`
/// call into one predictable branch per pixel.
pub(crate) static DIAGNOSE_SECTIONS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Enable or disable `composite_clip` per-section timing (measurement only).
/// Not for production use: while enabled every pixel pays six `Instant` reads.
pub fn set_composite_section_diagnosis(on: bool) {
    DIAGNOSE_SECTIONS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Per-pixel section stopwatch. When diagnosis is off this holds `None` and
/// each `split` is a single branch — the production loop is untouched.
pub(crate) struct SectionTimer {
    t0: Option<std::time::Instant>,
}

impl SectionTimer {
    #[inline]
    pub(crate) fn start(diagnose: bool) -> Self {
        Self {
            t0: if diagnose {
                Some(std::time::Instant::now())
            } else {
                None
            },
        }
    }

    /// Close the current section into `slot` and open the next one. The
    /// closing timestamp doubles as the next section's opening timestamp, so
    /// N sections cost N+1 `Instant::now` reads per pixel.
    #[inline]
    pub(crate) fn split(&mut self, diagnose: bool, slot: &mut u64) {
        if diagnose {
            let t1 = std::time::Instant::now();
            // `t0` is always `Some` when `diagnose` is true (`start` above).
            if let Some(t0) = self.t0 {
                *slot += t1.duration_since(t0).as_nanos() as u64;
            }
            self.t0 = Some(t1);
        }
    }
}

pub struct TimelineRenderer {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) font_store: std::sync::Arc<FontStore>,
    /// Resolves per-frame mattes referenced by mask entries. `None` means any
    /// matte-bearing mask resolves as missing (default policy: fail).
    pub(crate) matte_provider: Option<std::sync::Arc<dyn ner_mask_intel::MatteFrameProvider>>,
    pub(crate) cancel: Option<Arc<AtomicBool>>,
    /// Shared temporal frame-access (Phase 6 foundation). See `TemporalFrameCache`.
    pub(crate) temporal_frame_cache: std::sync::Mutex<TemporalFrameCache>,
    /// Primary-frame fetch failures for the CURRENT frame (cleared at the
    /// start of every `render_frame_timed`). Optional neighbour fetches
    /// (frame blend, echo, posterize-time) never record here: a missing
    /// neighbour leaves the primary untouched by construction, so only a
    /// failed PRIMARY can blacken a frame — and that is what this records.
    pub(crate) fetch_failures: std::sync::Mutex<Vec<FrameFetchFailure>>,
    /// Live-playback non-blocking mode. When true, primary media fetches use
    /// `try_get_frame` (never wait on FFmpeg seek/decode/recovery) and a
    /// miss records a live underrun instead of blocking. Paused stills leave
    /// this false so exact-position renders can wait for the exact frame.
    pub(crate) live_nonblocking: std::sync::atomic::AtomicBool,
    /// Live underruns for the CURRENT frame (cleared at frame start like
    /// `fetch_failures`). The live worker holds its last published frame
    /// when this is non-zero, keeping the playback clock moving.
    pub(crate) live_underruns: std::sync::Mutex<u64>,
    /// Correlated live-tick identifier (see `FrameProvider::note_live_tick`):
    /// the render worker's per-tick counter, carried into fetch logs so a
    /// slow fetch names the worker tick it belongs to.
    pub(crate) live_tick: std::sync::atomic::AtomicU64,
}

/// One primary-frame fetch that failed while rendering a frame.
///
/// Recorded, never thrown: the CALLER chooses the policy. The playing worker
/// holds its last frame, one-shot stills fail loudly with clip + source +
/// timestamp, export keeps its own degradation. Without this record a failed
/// decode degrades to `Ok` with unwritten (black) pixels and no caller can
/// tell "valid black frame" from "decode failed".
#[derive(Debug, Clone)]
pub struct FrameFetchFailure {
    /// Timeline clip that owns the failed fetch.
    pub clip_id: String,
    /// Graph node that owns the failed fetch (`RenderNode::Media::node_id`),
    /// when the failure came from the GPU executor. Empty on the CPU path,
    /// which has no graph nodes (its `clip_id` is already per-clip).
    ///
    /// Decisive when two clips share one `src`: `clip_for_src` cannot separate
    /// them, but the node id can.
    pub node_id: String,
    /// Media source id handed to the provider map.
    pub src: String,
    /// Source timestamp requested from the provider.
    pub local_time_ms: f64,
    pub reason: FrameFetchFailureReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameFetchFailureReason {
    /// No provider for the source (missing/offline media). Surfaced through
    /// the skip list; stills stay tolerant of it.
    NoProvider,
    /// A provider exists but `get_frame` failed (corrupt/unreadable media,
    /// dead-zone seek, timed-out fetch). Actionable: clip + src + time.
    DecodeError,
    /// Decoded bytes do not match the advertised frame dimensions.
    /// Actionable: byte counts travel in the log line at the push site.
    SizeMismatch,
    /// The request was cancelled by a newer preview generation. This is
    /// expected during seeks and must not be reported as a media failure.
    Cancelled,
}

// ─── Shared temporal frame-access foundation (Phase 6) ────────────────────

/// Maximum frames the per-renderer temporal cache retains. Posterize-time on
/// a 30 fps clip needs ≤1 neighbour per frame; echo with 30 echoes needs 30;
/// frame blend needs 2. 64 covers every current consumer with headroom while
/// bounding memory (a 1080p frame is ~8 MB, so the cap is ~512 MB worst case
/// at the absolute ceiling — the LRU keeps real usage far below it).
pub(crate) const TEMPORAL_CACHE_CAPACITY: usize = 64;

/// LRU cache of decoded frames keyed by (source id, source time in ms).
/// Time is quantized to whole milliseconds so repeated identical seeks hit.
pub(crate) struct TemporalFrameCache {
    pub(crate) entries: std::collections::VecDeque<((String, i64), ner_decoder::VideoFrame)>,
    pub(crate) capacity: usize,
}

impl TemporalFrameCache {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            entries: std::collections::VecDeque::new(),
            capacity,
        }
    }

    pub(crate) fn get(&mut self, key: &(String, i64)) -> Option<ner_decoder::VideoFrame> {
        // Move-to-back LRU: find, pop, re-push, clone out.
        let idx = self.entries.iter().position(|(k, _)| k == key)?;
        let entry = self.entries.remove(idx)?;
        self.entries.push_back(entry.clone());
        Some(entry.1)
    }

    pub(crate) fn put(&mut self, key: (String, i64), frame: ner_decoder::VideoFrame) {
        if self.entries.len() >= self.capacity {
            self.entries.pop_front();
        }
        self.entries.push_back((key, frame));
    }
}

/// Every effect `kind` the CPU renderer can dispatch, i.e. the complete set
/// of string literals matched in [`TimelineRenderer::apply_effects`] (the
/// `_ =>` catch-all excluded).
///
/// This is the authoritative "what can actually render" list. Preflight
/// (`CapabilityRegistry::with_currently_supported()`) must cover all of it,
/// and `preflight/tests/export_capability_parity.rs` enforces exactly that:
/// a kind that renders but is missing from the live export preflight aborts
/// the export at Phase 0 with `PIPELINE_ERROR`.
///
/// When you add a dispatch arm, add its literal here too.
pub const CPU_EFFECT_KINDS: &[&str] = &[
    // Color / adjust / blur / keying (color_matrix, lumetri, vendor/blur, vendor/keying)
    "blur",
    "gaussian-blur",
    "brightness",
    "contrast",
    "saturate",
    "saturation",
    "hue-rotate",
    "sepia",
    "grayscale",
    "invert",
    "sharpen",
    "tint",
    "color-balance",
    "extract",
    "lumetri-color",
    "asc-cdl",
    "brightness-contrast",
    "levels",
    "procamp",
    "posterize",
    "video-limiter",
    "lighting-effects",
    "glow",
    "camera-blur",
    "directional-blur",
    "unsharp-mask",
    "reduce-interlace-flicker",
    "bokeh-blur",
    "channel-blur",
    "compound-blur",
    "focus-blur",
    "ultra-key",
    "color-key",
    "luma-key",
    // vendor/color.rs — Wave 1 + Batch 4
    "black-white",
    "color-pass",
    "gamma-correction",
    "channel-mix",
    "color-replace",
    "alpha-adjust",
    "horizontal-flip",
    "vertical-flip",
    "logo-cutout",
    "vignette",
    "cineon-converter",
    "noise",
    // vendor/rounded_crop.rs, vendor/clone.rs, vendor/auto_align.rs — Batch 4
    "rounded-crop",
    "clone",
    "auto-align",
    // vendor/adopted.rs — Batch 5 donor ports (grid/circle/replicate/median/ramp)
    "grid",
    "circle",
    "replicate",
    "median",
    "ramp",
    // vendor/adopted.rs — Batch 6 donor ports (crop/edge-feather/leave/change/transform)
    "crop",
    "edge-feather",
    "leave-color",
    "change-to-color",
    "transform",
    // vendor/adopted.rs — Batch 7 donor ports (ellipse/checkerboard/cell/paint/bevel/glow/dissolve)
    "ellipse",
    "checkerboard",
    "cell-pattern",
    "paint-bucket",
    "bevel-alpha",
    "alpha-glow",
    "block-dissolve",
    // vendor/adopted.rs — Batch 8 text burn-in (simple-text/timecode)
    "simple-text",
    "timecode",
    "clip-name",
    "metadata-burnin",
    // vendor/adopted.rs — Lightning (stylize)
    "lightning",
    // vendor/temporal.rs — Phase 6 temporal adoptions
    "posterize-time",
    "echo",
    // vendor/adopted.rs — Linear Wipe (stylize legacy)
    "linear-wipe",
    // vendor/stylize.rs
    "brush-strokes",
    "color-emboss",
    "roughen-edges",
    "mosaic",
    "find-edges",
    "strobe",
    "stroke",
    // vendor/lights.rs
    "echo-glow",
    "edge-glow",
    "glint",
    "light-leaks",
    "rgb-split",
    "volumetric-rays",
    "wonder-glow",
    "lens-flare",
    // vendor/generate.rs, vendor/perspective.rs
    "gradient",
    "four-color-gradient",
    "long-shadow",
    "drop-shadow",
    "basic-3d",
    // vendor/transform.rs
    "grow",
    "shrink",
    "move",
    "spin",
    "wiggle",
    "camera-shake",
    "rotate-3d",
    "spacer",
    // vendor/distort family
    "twirl",
    "lens-distortion",
    "magnify",
    "mirror",
    "offset",
    "spherize",
    "turbulent-displace",
    "wave-warp",
    "corner-pin",
    // CSS-FX family
    "fi-camera-shake-fx",
    "fi-alpha-fx",
    "fi-blur-fx",
    "fi-vignette-fx",
    "fi-mosaic-fx",
    "fi-rounded-crop-fx",
    "fi-stroke-fx",
    "fi-long-shadow-fx",
    "fi-echo-glow-fx",
    "fi-edge-glow-fx",
    "fi-rgb-split-fx",
    "fi-bokeh-blur-fx",
    "fi-focus-blur-fx",
    "fi-glint-fx",
    "fi-light-leaks-fx",
    "fi-volumetric-rays-fx",
    "fi-wonder-glow-fx",
];
