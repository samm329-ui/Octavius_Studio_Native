use ner_color::frame::{AlphaMode, PixelFormat};
use ner_color::ColorInfo;
use ner_evaluation::text_renderer::FontStore;
use ner_protocol::rendering_profile::RenderingProfile;
use std::sync::{atomic::AtomicBool, Arc};

/// A rendered frame together with the rendering profile that produced it.
///
/// `profile` is the single authoritative description of the pixel payload:
/// * [`RenderingProfile::Rgba8Fast`] — `rgba` holds tightly packed RGBA8
///   sRGB-encoded, full-range, straight-alpha pixels (4 bytes/pixel).
/// * [`RenderingProfile::Rgba16FloatQuality`] — `rgba` holds tightly packed
///   RGBA16F linear-light, full-range, premultiplied pixels (8 bytes/pixel);
///   `texture` is an `Rgba16Float` working texture.
///
/// Consumers that require another representation (preview presentation,
/// video encoding) must convert explicitly through the documented boundaries
/// (`RenderPipeline::preview_boundary_rgba8`, `ner_color::frame`).
#[derive(Clone)]
pub struct RenderedFrame {
    pub width: u32,
    pub height: u32,
    /// Pixel payload in the working representation named by `profile`.
    pub rgba: Vec<u8>,
    /// Authoritative rendering profile that produced this frame.
    pub profile: RenderingProfile,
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

impl RenderedFrame {
    /// Pixel format of the `rgba` payload.
    pub fn pixel_format(&self) -> PixelFormat {
        match self.profile {
            RenderingProfile::Rgba8Fast => PixelFormat::Rgba8,
            RenderingProfile::Rgba16FloatQuality => PixelFormat::Rgba16Float,
        }
    }

    /// Alpha semantics of the `rgba` payload.
    pub fn alpha_mode(&self) -> AlphaMode {
        match self.profile {
            RenderingProfile::Rgba8Fast => AlphaMode::Straight,
            RenderingProfile::Rgba16FloatQuality => AlphaMode::Premultiplied,
        }
    }

    /// Colour metadata of the `rgba` payload.
    pub fn color_info(&self) -> ColorInfo {
        match self.profile {
            RenderingProfile::Rgba8Fast => ColorInfo::SRGB_FULL,
            RenderingProfile::Rgba16FloatQuality => ColorInfo::LINEAR_REC709_FULL,
        }
    }

    /// Bytes per pixel of the `rgba` payload.
    pub fn bytes_per_pixel(&self) -> usize {
        self.pixel_format().bytes_per_pixel() as usize
    }

    /// True for the linear FP16 quality profile.
    pub fn is_fp16(&self) -> bool {
        self.profile.is_quality()
    }
}

impl std::fmt::Debug for RenderedFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RenderedFrame")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("rgba_len", &self.rgba.len())
            .field("profile", &self.profile)
            .field("pixel_format", &self.pixel_format())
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

/// Fallible zero-filled frame buffer. `vec![0u8; n]` aborts the process
/// under commit exhaustion; this records allocation pressure and returns
/// an ordinary error the render caller already handles (drop the frame).
pub(crate) fn try_zeroed_rgba(tag: &'static str, len: usize) -> anyhow::Result<Vec<u8>> {
    ner_protocol::resource_pressure::try_zeroed_bytes(tag, len).map_err(|p| {
        anyhow::anyhow!(
            "allocation pressure allocating {tag} ({requested} bytes)",
            requested = p.requested_bytes
        )
    })
}

/// Fallible clone of a frame-sized byte slice (same contract as
/// [`try_zeroed_rgba`]). The reserve is exact, so the extend cannot grow.
pub(crate) fn try_clone_bytes(tag: &'static str, src: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut buf =
        ner_protocol::resource_pressure::try_bytes_with_capacity(tag, src.len()).map_err(|p| {
            anyhow::anyhow!(
                "allocation pressure allocating {tag} ({requested} bytes)",
                requested = p.requested_bytes
            )
        })?;
    buf.extend_from_slice(src);
    Ok(buf)
}

/// Fallible zero-filled `f32` plane (same contract as [`try_zeroed_rgba`]).
pub(crate) fn try_zeroed_f32(tag: &'static str, len: usize) -> anyhow::Result<Vec<f32>> {
    let mut buf: Vec<f32> = Vec::new();
    buf.try_reserve_exact(len).map_err(|_| {
        let p = ner_protocol::resource_pressure::AllocationPressure {
            tag,
            requested_bytes: len.saturating_mul(std::mem::size_of::<f32>()),
        };
        ner_protocol::resource_pressure::record_allocation_pressure(p);
        anyhow::anyhow!(
            "allocation pressure allocating {tag} ({requested} bytes)",
            requested = p.requested_bytes
        )
    })?;
    buf.resize(len, 0.0);
    Ok(buf)
}

/// Fallible zero-filled `f64` plane (same contract as [`try_zeroed_rgba`]).
pub(crate) fn try_zeroed_f64(tag: &'static str, len: usize) -> anyhow::Result<Vec<f64>> {
    let mut buf: Vec<f64> = Vec::new();
    buf.try_reserve_exact(len).map_err(|_| {
        let p = ner_protocol::resource_pressure::AllocationPressure {
            tag,
            requested_bytes: len.saturating_mul(std::mem::size_of::<f64>()),
        };
        ner_protocol::resource_pressure::record_allocation_pressure(p);
        anyhow::anyhow!(
            "allocation pressure allocating {tag} ({requested} bytes)",
            requested = p.requested_bytes
        )
    })?;
    buf.resize(len, 0.0);
    Ok(buf)
}

/// Fallible clone of an `f32` plane (same contract as [`try_zeroed_rgba`]).
pub(crate) fn try_clone_f32(tag: &'static str, src: &[f32]) -> anyhow::Result<Vec<f32>> {
    let mut buf: Vec<f32> = Vec::new();
    buf.try_reserve_exact(src.len()).map_err(|_| {
        let p = ner_protocol::resource_pressure::AllocationPressure {
            tag,
            requested_bytes: src.len().saturating_mul(std::mem::size_of::<f32>()),
        };
        ner_protocol::resource_pressure::record_allocation_pressure(p);
        anyhow::anyhow!(
            "allocation pressure allocating {tag} ({requested} bytes)",
            requested = p.requested_bytes
        )
    })?;
    buf.extend_from_slice(src);
    Ok(buf)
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
    /// Subspan of media work spent converting to the working format.
    pub convert_us: u64,
    /// CPU time spent submitting the GPU command batch.
    pub submit_us: u64,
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
    /// Sub-span of `other_us` (GPU path): `RenderGraphBuilder` construction.
    /// Zero on the CPU path.
    pub graph_build_us: u64,
    /// Sub-span of `media_fetch_us` (GPU path): texture creation for media
    /// uploads. Zero on the CPU path.
    pub alloc_us: u64,
    /// Sub-span of `media_fetch_us` (GPU path): CPU->GPU texture upload.
    /// Zero on the CPU path.
    pub upload_us: u64,
    /// Sub-span of `media_fetch_us` (GPU path): provider fetch only
    /// (excludes alloc + upload). Zero on the CPU path.
    pub fetch_only_us: u64,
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

/// Byte budget for retained temporal frames (Phase 2 / Increment 2A).
/// The count cap alone is not a memory bound: 64 frames are ~4 KiB at
/// test geometry and ~512 MiB at 1080p RGBA8. 128 MiB mirrors the
/// shared preview `FrameCache` budget precedent; under Critical
/// pressure the effective budget halves (owner-side eviction in
/// `put`, mirroring `FrameCache`).
pub(crate) const TEMPORAL_CACHE_BYTE_BUDGET: usize = 128 * 1024 * 1024;

/// LRU cache of decoded frames keyed by (source id, source time in ms).
/// Time is quantized to whole milliseconds so repeated identical seeks hit.
///
/// Byte accounting (Increment 2A): every retained entry contributes
/// its actual allocation (`VideoFrame::data.capacity()`) to the
/// process-global `TemporalFrameCache` subsystem counter via an RAII
/// `SubsystemAccounting`; clones handed out by `get` are caller-owned
/// and not counted. Insertion is admission-gated on growth and
/// deduplicates by key (latest allocation wins, counted once).
pub(crate) struct TemporalFrameCache {
    pub(crate) entries: std::collections::VecDeque<((String, i64), ner_decoder::VideoFrame)>,
    pub(crate) capacity: usize,
    pub(crate) byte_budget: usize,
    resident_bytes: usize,
    pub(crate) accounting: ner_protocol::resource_pressure::SubsystemAccounting,
}

impl TemporalFrameCache {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            entries: std::collections::VecDeque::new(),
            capacity,
            byte_budget: TEMPORAL_CACHE_BYTE_BUDGET,
            resident_bytes: 0,
            accounting: ner_protocol::resource_pressure::SubsystemAccounting::new(
                ner_protocol::resource_pressure::SubsystemMemory::TemporalFrameCache,
            ),
        }
    }

    /// Exact bytes currently retained (sum of entry allocations).
    pub(crate) fn resident_bytes(&self) -> usize {
        self.resident_bytes
    }

    pub(crate) fn get(&mut self, key: &(String, i64)) -> Option<ner_decoder::VideoFrame> {
        // Move-to-back LRU: find, pop, re-push, clone out. The retained
        // set is unchanged, so accounting is unchanged; the clone is
        // caller-owned and deliberately not counted.
        let idx = self.entries.iter().position(|(k, _)| k == key)?;
        let entry = self.entries.remove(idx)?;
        self.entries.push_back(entry.clone());
        Some(entry.1)
    }

    /// Insert (or replace) a frame. Returns false without mutating the
    /// cache or its accounting when growth is rejected at the hard
    /// memory ceiling; the caller still holds its own frame copy.
    pub(crate) fn put(&mut self, key: (String, i64), frame: ner_decoder::VideoFrame) -> bool {
        use ner_protocol::resource_pressure::try_reserve_foreground;
        let incoming = frame.data.capacity();
        let replaced_bytes = self
            .entries
            .iter()
            .find(|(k, _)| *k == key)
            .map_or(0, |(_, f)| f.data.capacity());
        let delta = incoming.saturating_sub(replaced_bytes);
        // Hold admission until retained-byte accounting has been published.
        let _permit = if delta > 0 {
            let Some(permit) = try_reserve_foreground(delta as u64) else {
                return false;
            };
            Some(permit)
        } else {
            None
        };
        if let Some(pos) = self.entries.iter().position(|(k, _)| k == &key) {
            self.entries.remove(pos);
        }
        self.resident_bytes = self
            .resident_bytes
            .saturating_sub(replaced_bytes)
            .saturating_add(incoming);
        self.entries.push_back((key, frame));
        self.evict_if_needed();
        true
    }

    /// Drop all retained frames; accounting returns to zero.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.resident_bytes = 0;
        self.accounting.set(0);
    }

    fn evict_if_needed(&mut self) {
        use ner_protocol::resource_pressure::{
            current_pressure_tier, ResourcePressureTier,
        };
        let effective_budget = match current_pressure_tier() {
            ResourcePressureTier::Critical => self.byte_budget / 2,
            _ => self.byte_budget,
        };
        while self.entries.len() > self.capacity || self.resident_bytes > effective_budget {
            let Some((_, evicted)) = self.entries.pop_front() else {
                break;
            };
            self.resident_bytes = self.resident_bytes.saturating_sub(evicted.data.capacity());
        }
        self.accounting.set(self.resident_bytes as u64);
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
    "ocx-color-grade",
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
    "ocx-fx-tempest-shake",
    "ocx-fx-alpha-regal",
    "ocx-fx-velvet-blur",
    "ocx-fx-noir-vignette",
    "ocx-fx-marble-mosaic",
    "ocx-fx-arched-crop",
    "ocx-fx-gilded-stroke",
    "ocx-fx-regal-shadow",
    "ocx-fx-echo-halo",
    "ocx-fx-halo-edge",
    "ocx-fx-prism-split",
    "ocx-fx-bokeh-velvet",
    "ocx-fx-velvet-focus",
    "ocx-fx-diamond-glint",
    "ocx-fx-aurora-leaks",
    "ocx-fx-celestial-rays",
    "ocx-fx-stardust-glow",
];

#[cfg(test)]
mod alloc_failure_tests {
    use super::*;

    #[test]
    fn try_zeroed_rgba_rejects_impossible_allocation() {
        // Deterministic allocation-failure path: an impossible length must
        // return Err (pressure recorded by the shared helper), never abort.
        let err = try_zeroed_rgba("test_zeroed", usize::MAX).unwrap_err();
        assert!(err.to_string().contains("allocation pressure"));
    }

    #[test]
    fn try_clone_bytes_roundtrips() {
        let src = vec![7u8; 4096];
        let cloned = try_clone_bytes("test_clone", &src).expect("clone succeeds");
        assert_eq!(cloned, src);
    }
}

#[cfg(test)]
mod temporal_cache_accounting_tests {
    use super::*;
    use ner_protocol::resource_pressure::{
        aggregate_memory_snapshot, set_memory_ceilings, set_subsystem_bytes, SubsystemMemory,
        DEFAULT_HARD_CEILING_BYTES, DEFAULT_SOFT_CEILING_BYTES,
    };

    fn frame(capacity: usize) -> ner_decoder::VideoFrame {
        // Vec::with_capacity gives an exact, known allocation size.
        let mut data = Vec::with_capacity(capacity);
        data.resize(capacity, 7);
        ner_decoder::VideoFrame {
            width: 4,
            height: 4,
            data,
            pts_ms: 0.0,
            synthetic: false,
        }
    }

    fn retained_bytes(cache: &TemporalFrameCache) -> usize {
        cache.entries.iter().map(|(_, f)| f.data.capacity()).sum()
    }

    /// Serializes tests that assert on process-global counters.
    fn accounting_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
        LOCK.get_or_init(|| std::sync::Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn empty_cache_accounts_zero() {
        let cache = TemporalFrameCache::new(4);
        assert_eq!(cache.accounting.get(), 0);
        assert_eq!(cache.resident_bytes(), 0);
    }

    #[test]
    fn single_insertion_accounts_actual_capacity() {
        let mut cache = TemporalFrameCache::new(4);
        let f = frame(1000);
        let cap = f.data.capacity();
        assert!(cache.put(("src".to_string(), 0), f));
        assert_eq!(cache.accounting.get() as usize, cap);
        assert_eq!(cache.resident_bytes(), cap);
        assert_eq!(cache.resident_bytes(), retained_bytes(&cache));
    }

    #[test]
    fn multiple_sizes_sum_exactly() {
        let mut cache = TemporalFrameCache::new(8);
        let caps: Vec<usize> = [100usize, 2500, 40]
            .iter()
            .map(|&n| {
                let f = frame(n);
                let c = f.data.capacity();
                assert!(cache.put((format!("s{n}"), 0), f));
                c
            })
            .collect();
        assert_eq!(cache.resident_bytes(), caps.iter().sum::<usize>());
        assert_eq!(cache.accounting.get() as usize, retained_bytes(&cache));
    }

    #[test]
    fn replacement_counts_latest_allocation_once() {
        let mut cache = TemporalFrameCache::new(4);
        assert!(cache.put(("src".to_string(), 7), frame(1000)));
        let second = frame(300);
        let cap2 = second.data.capacity();
        assert!(cache.put(("src".to_string(), 7), second));
        assert_eq!(cache.entries.len(), 1, "same key must not duplicate");
        assert_eq!(cache.resident_bytes(), cap2);
        let got = cache.get(&("src".to_string(), 7)).expect("hit");
        assert_eq!(got.data.capacity(), cap2, "latest frame wins");
    }

    #[test]
    fn eviction_by_count_and_bytes() {
        let mut cache = TemporalFrameCache::new(2);
        assert!(cache.put(("a".to_string(), 0), frame(500)));
        assert!(cache.put(("b".to_string(), 0), frame(500)));
        assert!(cache.put(("c".to_string(), 0), frame(500)));
        assert_eq!(cache.entries.len(), 2, "count cap evicts oldest");
        assert_eq!(cache.resident_bytes(), retained_bytes(&cache));
        assert_eq!(cache.accounting.get() as usize, retained_bytes(&cache));

        // Byte budget binds below the count cap.
        let mut cache = TemporalFrameCache::new(64);
        cache.byte_budget = 1200;
        assert!(cache.put(("a".to_string(), 0), frame(500)));
        assert!(cache.put(("b".to_string(), 0), frame(500)));
        assert!(cache.put(("c".to_string(), 0), frame(500)));
        assert_eq!(cache.entries.len(), 2, "byte budget evicts oldest");
        assert!(cache.resident_bytes() <= 1200);
        assert_eq!(cache.accounting.get() as usize, retained_bytes(&cache));
    }

    #[test]
    fn clear_and_drop_return_accounting_to_zero() {
        let _lock = accounting_lock();
        let mut cache = TemporalFrameCache::new(4);
        assert!(cache.put(("src".to_string(), 0), frame(800)));
        assert!(cache.accounting.get() > 0);
        cache.clear();
        assert_eq!(cache.accounting.get(), 0);
        assert_eq!(cache.resident_bytes(), 0);
        assert!(cache.entries.is_empty());

        let before = aggregate_memory_snapshot().temporal_frame_cache_bytes;
        {
            let mut scoped = TemporalFrameCache::new(4);
            assert!(scoped.put(("src".to_string(), 0), frame(800)));
            assert!(scoped.accounting.get() > 0);
        }
        let after = aggregate_memory_snapshot().temporal_frame_cache_bytes;
        assert_eq!(after, before, "destruction returns the global counter");
    }

    #[test]
    fn rejected_insertion_leaks_no_accounting() {
        let _lock = accounting_lock();
        set_memory_ceilings(1, 1);
        let mut cache = TemporalFrameCache::new(4);
        let inserted = cache.put(("src".to_string(), 0), frame(500));
        set_memory_ceilings(DEFAULT_SOFT_CEILING_BYTES, DEFAULT_HARD_CEILING_BYTES);
        assert!(!inserted, "admission must reject at a 1-byte ceiling");
        assert_eq!(cache.accounting.get(), 0);
        assert_eq!(cache.resident_bytes(), 0);
        assert!(cache.entries.is_empty());
    }

    #[test]
    fn clone_out_is_not_double_counted() {
        let mut cache = TemporalFrameCache::new(4);
        let f = frame(1000);
        let cap = f.data.capacity();
        assert!(cache.put(("src".to_string(), 0), f));
        let cloned = cache.get(&("src".to_string(), 0)).expect("hit");
        assert_eq!(cache.accounting.get() as usize, cap, "clone-out not counted");
        drop(cloned);
        assert_eq!(cache.accounting.get() as usize, cap, "clone drop not counted");
        assert_eq!(cache.resident_bytes(), retained_bytes(&cache));
    }

    #[test]
    fn concurrent_put_get_reconciles_exactly() {
        let cache = std::sync::Arc::new(std::sync::Mutex::new(TemporalFrameCache::new(32)));
        let mut handles = Vec::new();
        for t in 0..4 {
            let cache = std::sync::Arc::clone(&cache);
            handles.push(std::thread::spawn(move || {
                for i in 0..50i64 {
                    let mut guard = cache.lock().unwrap();
                    let _ = guard.put((format!("t{t}"), i), frame(200));
                    let _ = guard.get(&(format!("t{t}"), i.saturating_sub(1)));
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        let guard = cache.lock().unwrap();
        assert_eq!(guard.accounting.get() as usize, retained_bytes(&guard));
        assert_eq!(guard.resident_bytes(), retained_bytes(&guard));
        assert!(guard.entries.len() <= 32);
    }

    #[test]
    fn critical_tier_halves_byte_budget() {
        let _lock = accounting_lock();
        let mut cache = TemporalFrameCache::new(64);
        cache.byte_budget = 1200;
        assert!(cache.put(("a".to_string(), 0), frame(500)));
        assert!(cache.put(("b".to_string(), 0), frame(500)));
        // Critical pressure denies new foreground reservations. Existing
        // retained frames still obey the reduced cache budget.
        let dry = ner_protocol::resource_pressure::SystemHeadroom {
            total_physical_bytes: 8 * 1024 * 1024 * 1024,
            available_physical_bytes: 0,
            commit_available_bytes: 0,
        };
        let critical = ner_protocol::resource_pressure::ResourcePressureTier::Critical;
        ner_protocol::resource_pressure::publish_system_headroom_with(dry, Some(critical));
        let tier = ner_protocol::resource_pressure::publish_system_headroom_with(
            dry, Some(critical),
        );
        let inserted = cache.put(("c".to_string(), 0), frame(500));
        cache.evict_if_needed();
        // Fall back to Normal (4 samples) before any assert.
        let healthy = ner_protocol::resource_pressure::SystemHeadroom {
            total_physical_bytes: 8 * 1024 * 1024 * 1024,
            available_physical_bytes: 8 * 1024 * 1024 * 1024,
            commit_available_bytes: 8 * 1024 * 1024 * 1024,
        };
        for _ in 0..4 {
            ner_protocol::resource_pressure::publish_system_headroom_with(
                healthy,
                Some(ner_protocol::resource_pressure::ResourcePressureTier::Normal),
            );
        }
        assert_eq!(tier, critical);
        assert!(!inserted, "critical pressure must reject growth");
        assert!(
            cache.resident_bytes() <= 600,
            "Critical halves the byte budget, resident={}",
            cache.resident_bytes()
        );
        assert_eq!(cache.accounting.get() as usize, retained_bytes(&cache));
    }

    #[test]
    fn retained_bytes_visible_in_global_snapshot() {
        let _lock = accounting_lock();
        let mut cache = TemporalFrameCache::new(4);
        let f = frame(1000);
        let cap = f.data.capacity() as u64;
        assert!(cache.put(("src".to_string(), 0), f));
        let snap = aggregate_memory_snapshot();
        assert!(
            snap.temporal_frame_cache_bytes >= cap,
            "instance bytes must be visible in the aggregate: {} < {cap}",
            snap.temporal_frame_cache_bytes
        );
        assert!(snap.total_bytes >= snap.temporal_frame_cache_bytes);
    }

    // ─── Increment 2A.1: replacement admission + budget verification ───

    /// Position the global accounted total exactly `headroom` bytes
    /// below a fresh hard ceiling (FrameCache bytes as filler).
    /// Caller holds `accounting_lock` and must call `restore_globals`
    /// before asserting (panic-safe ordering).
    fn position_below_ceiling(hard: u64, headroom: u64) {
        set_memory_ceilings(hard, hard);
        let snap = aggregate_memory_snapshot();
        let others = snap.total_bytes - snap.frame_cache_bytes;
        set_subsystem_bytes(
            SubsystemMemory::FrameCache,
            hard - headroom - others,
        );
    }

    fn restore_globals() {
        set_subsystem_bytes(SubsystemMemory::FrameCache, 0);
        set_memory_ceilings(DEFAULT_SOFT_CEILING_BYTES, DEFAULT_HARD_CEILING_BYTES);
    }

    fn publish_system_tier(tier: ner_protocol::resource_pressure::ResourcePressureTier) {
        use ner_protocol::resource_pressure::{
            publish_system_headroom_with, SystemHeadroom,
        };
        let avail = match tier {
            ner_protocol::resource_pressure::ResourcePressureTier::Critical => 0,
            _ => 8 * 1024 * 1024 * 1024,
        };
        let headroom = SystemHeadroom {
            total_physical_bytes: 8 * 1024 * 1024 * 1024,
            available_physical_bytes: avail,
            commit_available_bytes: avail,
        };
        // 4 samples satisfy both the rise (2) and fall (4) latch streaks.
        for _ in 0..4 {
            publish_system_headroom_with(headroom, Some(tier));
        }
    }

    #[test]
    fn replacement_equal_capacity_admitted_at_threshold() {
        let _lock = accounting_lock();
        let mut cache = TemporalFrameCache::new(4);
        assert!(cache.put(("src".to_string(), 0), frame(1000)));
        // Headroom 500 < full incoming 1000: a gross-size check would
        // reject; the net delta is 0, so admission must not gate it.
        position_below_ceiling(1_000_000, 500);
        let admitted = cache.put(("src".to_string(), 0), frame(1000));
        restore_globals();
        assert!(admitted, "zero net delta must not be admission-gated");
        assert_eq!(cache.resident_bytes(), 1000);
        assert_eq!(cache.accounting.get() as usize, retained_bytes(&cache));
    }

    #[test]
    fn replacement_smaller_shrinks_accounting() {
        let _lock = accounting_lock();
        let mut cache = TemporalFrameCache::new(4);
        assert!(cache.put(("src".to_string(), 0), frame(1000)));
        position_below_ceiling(1_000_000, 0);
        let admitted = cache.put(("src".to_string(), 0), frame(300));
        restore_globals();
        assert!(admitted, "shrinking replacement has zero net delta");
        assert_eq!(cache.resident_bytes(), 300);
        assert_eq!(cache.accounting.get() as usize, retained_bytes(&cache));
    }

    #[test]
    fn replacement_larger_admitted_within_headroom() {
        let _lock = accounting_lock();
        let mut cache = TemporalFrameCache::new(4);
        assert!(cache.put(("src".to_string(), 0), frame(1000)));
        position_below_ceiling(1_000_000, 500);
        // Net delta 400 <= headroom 500.
        let admitted = cache.put(("src".to_string(), 0), frame(1400));
        restore_globals();
        assert!(admitted);
        assert_eq!(cache.resident_bytes(), 1400);
        assert_eq!(cache.accounting.get() as usize, retained_bytes(&cache));
    }

    #[test]
    fn replacement_larger_rejected_preserves_existing_entry() {
        let _lock = accounting_lock();
        let mut cache = TemporalFrameCache::new(4);
        assert!(cache.put(("src".to_string(), 0), frame(1000)));
        position_below_ceiling(1_000_000, 500);
        // Net delta 800 > headroom 500: genuine insufficient capacity.
        let admitted = cache.put(("src".to_string(), 0), frame(1800));
        let kept = cache.get(&("src".to_string(), 0)).map(|f| f.data.capacity());
        restore_globals();
        assert!(!admitted);
        assert_eq!(kept, Some(1000), "existing entry survives rejection intact");
        assert_eq!(cache.resident_bytes(), 1000);
        assert_eq!(cache.accounting.get() as usize, retained_bytes(&cache));
        assert_eq!(cache.entries.len(), 1);
    }

    #[test]
    fn critical_budget_restores_when_pressure_falls() {
        let _lock = accounting_lock();
        let mut cache = TemporalFrameCache::new(64);
        cache.byte_budget = 1200;
        assert!(cache.put(("a".to_string(), 0), frame(500)));
        assert!(cache.put(("b".to_string(), 0), frame(500)));
        publish_system_tier(ner_protocol::resource_pressure::ResourcePressureTier::Critical);
        let inserted_c = cache.put(("c".to_string(), 0), frame(500));
        cache.evict_if_needed();
        publish_system_tier(ner_protocol::resource_pressure::ResourcePressureTier::Normal);
        assert!(!inserted_c, "critical pressure rejects growth");
        assert_eq!(cache.resident_bytes(), 500, "halved budget evicted a");
        assert!(cache.put(("d".to_string(), 0), frame(500)));
        assert!(cache.put(("e".to_string(), 0), frame(500)));
        // Budget restored to 1200: b+d+e=1500 evicts only b, leaving 1000.
        // (Still-halved 600 would leave at most 500.)
        assert_eq!(cache.resident_bytes(), 1000);
        assert_eq!(cache.entries.len(), 2);
        assert_eq!(cache.accounting.get() as usize, retained_bytes(&cache));
    }

    #[test]
    fn oversized_single_frame_evicts_without_corrupting_accounting() {
        let mut cache = TemporalFrameCache::new(64);
        cache.byte_budget = 100;
        assert!(cache.put(("big".to_string(), 0), frame(500)));
        // Admitted globally, then immediately evicted by the byte
        // budget (sole entry over budget; mirrors FrameCache).
        assert_eq!(cache.resident_bytes(), 0);
        assert_eq!(cache.accounting.get(), 0);
        assert_eq!(cache.resident_bytes(), retained_bytes(&cache));
        assert!(cache.get(&("big".to_string(), 0)).is_none());
    }
}
