//! Common data types, configuration, and geometry helpers for the GPU executor.

use super::*;

/// Scale a `WordBox`'s geometry by the SSAA factor so the red box hugs the text
/// identically after the raster is downsampled. Without this the box padding /
/// border / radius / shadow came out `rsÃ—` too tight relative to Preview.
pub(crate) fn scale_box_geometry(b: &mut ner_evaluation::types::WordBox, rs: f64) {
    b.padding_x *= rs;
    b.padding_y *= rs;
    b.radius_tl *= rs;
    b.radius_tr *= rs;
    b.radius_bl *= rs;
    b.radius_br *= rs;
    b.blur *= rs;
    if let Some(bd) = b.border.as_mut() {
        bd.width *= rs;
    }
    if let Some(sh) = b.shadow.as_mut() {
        sh.x *= rs;
        sh.y *= rs;
        sh.blur *= rs;
    }
}

pub(crate) fn diag_enabled() -> bool {
    std::env::var("EXPORT_DIAG")
        .map(|v| v == "1")
        .unwrap_or(false)
}

/// Rounded-rect containment test in pixel coordinates. `radius_px` is the
/// corner radius; matches the CPU renderer's shape geometry (radius is a
/// fraction of half the smaller rect dimension).
pub(crate) fn rounded_rect_hit(px: f64, py: f64, w: f64, h: f64, radius_px: f64) -> bool {
    let hw = w / 2.0;
    let hh = h / 2.0;
    let r = (radius_px / hw.min(hh)).clamp(0.0, 1.0);
    if r <= 0.0 {
        return px >= 0.0 && px <= w && py >= 0.0 && py <= h;
    }
    let ax = ((px - hw) / hw).abs();
    let ay = ((py - hh) / hh).abs();
    if ax <= 1.0 - r && ay <= 1.0 - r {
        return true;
    }
    if ax > 1.0 || ay > 1.0 {
        return false;
    }
    let dx = ax - (1.0 - r);
    let dy = ay - (1.0 - r);
    dx * dx + dy * dy <= r * r
}

pub(crate) fn should_log_frame(frame_idx: u64) -> bool {
    frame_idx == 0 || frame_idx % 15 == 0
}

/// Stable identity of a media node's held (last-good) frame.
///
/// The graph's node ids are POSITIONAL: `render-graph`'s builder numbers the
/// visible clips of THIS frame (`__node_7` = "the 7th visible clip"), so the
/// same id denotes a different clip the moment the visible-clip set changes.
/// Keying the held frame by node id would therefore let one clip replay
/// another clip's pixels.
///
/// The provider key IS the clip's identity (`{src}\u{1}{clip_id}`, built by
/// `ner_evaluation::types::provider_key_for`) and is stable across frames, so
/// it is the correct hold key. The node id remains the fallback for graphs
/// that carry no provider key (legacy snapshots and unit-test graphs).
pub(crate) fn media_hold_key(provider_key: &str, node_id: &str) -> String {
    if provider_key.is_empty() {
        node_id.to_string()
    } else {
        provider_key.to_string()
    }
}

pub(crate) fn full_checksum(data: &[u8]) -> u32 {
    let mut hash: u32 = 0x811c9dc5;
    for &byte in data.iter() {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(0x01000193);
    }
    hash
}

pub(crate) fn average_rgba(data: &[u8]) -> (u8, u8, u8, u8) {
    if data.is_empty() {
        return (0, 0, 0, 0);
    }
    let mut r: u64 = 0;
    let mut g: u64 = 0;
    let mut b: u64 = 0;
    let mut a: u64 = 0;
    let pixels = data.len() / 4;
    for chunk in data.chunks_exact(4) {
        r += chunk[0] as u64;
        g += chunk[1] as u64;
        b += chunk[2] as u64;
        a += chunk[3] as u64;
    }
    (
        (r / pixels as u64) as u8,
        (g / pixels as u64) as u8,
        (b / pixels as u64) as u8,
        (a / pixels as u64) as u8,
    )
}

pub(crate) fn log_texture_diag(
    frame_idx: u64,
    label: &str,
    node_id: &str,
    rgba: &[u8],
    width: u32,
    height: u32,
) {
    if !diag_enabled() || !should_log_frame(frame_idx) {
        return;
    }
    let checksum = full_checksum(rgba);
    let (ar, ag, ab, aa) = average_rgba(rgba);
    tracing::info!(
        "[GPU] Texture: frame={} node={}\n  Checkpoint: {}\n  Resolution: {}x{}\n  Checksum: 0x{:06X}\n  Average RGB: ({}, {}, {})\n  Average Alpha: {}\n  Total Bytes: {}",
        frame_idx, node_id, label, width, height, checksum, ar, ag, ab, aa, rgba.len(),
    );
}

pub(crate) type PipelinePair = (wgpu::RenderPipeline, wgpu::BindGroupLayout);

/// Helper: compute min/max RGBA from a pixel buffer.
pub(crate) fn min_max_rgba(pixels: &[u8]) -> (u8, u8, u8, u8, u8, u8, u8, u8) {
    let (mut r_min, mut r_max) = (255u8, 0u8);
    let (mut g_min, mut g_max) = (255u8, 0u8);
    let (mut b_min, mut b_max) = (255u8, 0u8);
    let (mut a_min, mut a_max) = (255u8, 0u8);
    for chunk in pixels.chunks(4) {
        r_min = r_min.min(chunk[0]);
        r_max = r_max.max(chunk[0]);
        g_min = g_min.min(chunk[1]);
        g_max = g_max.max(chunk[1]);
        b_min = b_min.min(chunk[2]);
        b_max = b_max.max(chunk[2]);
        a_min = a_min.min(chunk[3]);
        a_max = a_max.max(chunk[3]);
    }
    (r_min, r_max, g_min, g_max, b_min, b_max, a_min, a_max)
}

/// Executes a RenderGraph on the GPU using real wgpu render pipelines.
///
/// Each node type produces a GPU texture. Intermediate render targets are
/// created on demand. All shaders are compiled once and cached. Uniform
/// buffers are written per-frame via Queue write_buffer.
/// One primary-frame media fetch that failed while executing a graph.
///
/// Recorded, never thrown: the CALLER chooses the policy (the playing worker
/// holds its last frame, one-shot stills fail loudly). Without this record a
/// held-last-good texture or a blank fallback degrades to `Ok` pixels and no
/// caller can tell "valid frame" from "media missing". This is the GPU
/// equivalent of the CPU renderer's `FrameFetchFailure`.
#[derive(Debug, Clone)]

pub struct GpuFetchFailure {
    /// Graph node that owns the failed fetch (`RenderNode::Media::node_id`).
    ///
    /// This is the DECISIVE identity when two clips share one `src`: the
    /// provider key is the `src`, so `src` alone cannot say which of two
    /// concurrent Media nodes missed. The node id is unique per Media node and
    /// survives into the failure record, so attribution is never ambiguous.
    pub node_id: String,
    /// Source identifier matching the FrameProvider map key.
    pub src: String,
    /// Media-local time in ms requested from the provider.
    pub local_time_ms: f64,
    pub reason: GpuFetchFailureReason,
}

/// Why a GPU media fetch failed. Mirrors the CPU renderer's
/// `FrameFetchFailureReason` so the pipeline can convert losslessly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuFetchFailureReason {
    /// No provider for the source (missing/offline media).
    ProviderNotFound,
    /// A provider exists but `get_frame` failed, or it returned the
    /// decoder's gray-16 fallback pixels (the outgoing-tail dead zone).
    DecodeFailed,
    /// A preview request was cancelled because a newer generation replaced it.
    /// This is control flow, not media corruption, and must never be surfaced
    /// to the editor as a decoder failure.
    Cancelled,
    /// The provider returned a frame whose PAYLOAD is unusable: a zero
    /// dimension, a byte count that does not match `width * height * 4`, or an
    /// explicitly synthetic placeholder.
    ///
    /// This is a genuine provider fault, unlike a live miss: a frame that is
    /// "not ready yet" is a timing outcome, while a frame that arrives with
    /// the wrong shape is broken data and must be reported as such.
    InvalidFrame,
}

/// Per-kind wall times (microseconds) accumulated over one [`RenderGraphExecutor::execute`] call.
///
/// Diagnostic only: this is what lets a frame summary report a nonzero
/// `decode=` on the GPU path. Before it existed the pipeline filled GPU
/// frames with a zeroed stage struct, so a summary could show `decode=0.0`
/// while the Media node had waited hundreds of milliseconds on the provider
/// — the single most misleading number in the playback logs.
///
/// Attribution is per graph NODE, not per subsystem: a Transition node that
/// internally waits on a provider attributes that wait to `transition_us`,
/// not `media_us`. Node-level honesty first; the split inside a node comes
/// later if transition frames dominate the misses.
#[derive(Debug, Clone, Copy, Default)]
pub struct GpuNodeTimings {
    /// CPU wall time converting media into the linear FP16 working format.
    pub media_convert_us: u64,
    /// CPU wall time finishing and submitting the batched command encoder.
    pub submit_us: u64,
    /// `Media` nodes: provider `get_frame` + decode + texture upload.
    pub media_us: u64,
    /// Sub-span of `media_us`: provider fetch only (`try_get_frame_for` /
    /// `get_frame`, incl. payload validation).
    pub media_fetch_us: u64,
    /// Sub-span of `media_us`: render-target texture creation (pool pop or
    /// device allocation).
    pub media_alloc_us: u64,
    /// Sub-span of `media_us`: CPU->GPU texture upload (`write_texture_aligned`).
    pub media_upload_us: u64,
    /// `EffectStack` / `Adjustment` / `MaskNode` nodes.
    pub effect_us: u64,
    /// `Transition` nodes (both media legs + blend).
    pub transition_us: u64,
    /// `Composite` nodes.
    pub composite_us: u64,
    /// `GlobalGrading` nodes.
    pub grading_us: u64,
    /// Final `readback_texture` of the output texture (presentation span).
    pub readback_us: u64,
    /// Every other node kind (Copy/SolidColor/Shape/Transform/Crop/Text/Output).
    pub other_us: u64,
    /// GPU pipelines (and therefore shader variants) compiled during THIS
    /// execute call. wgpu compiles a pipeline on first use, so a non-zero
    /// value is the first-frame-for-this-variant signature — the honest
    /// explanation for a hundreds-of-milliseconds GPU outlier that is NOT
    /// "the GPU is slow". Steady-state frames report 0.
    pub pipeline_builds: usize,
}

/// Identity of one uploaded matte texture. Content for a given identity is
/// frame-immutable, so sharing within an execute call is safe. `refine` is part
/// of the identity because two mask entries can sample the same stored frame
/// with different feather/expansion.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(crate) struct MatteTextureKey {
    pub set_id: String,
    pub pts_us: i64,
    pub format: u8,
    pub width: u32,
    pub height: u32,
    pub refine: (i64, i64),
}

pub struct RenderGraphExecutor {
    pub device: GpuDevice,
    pub shaders: ShaderCache,
    /// The bounded pool of GPU-mappable readback buffers.
    ///
    /// The retired path allocated a fresh buffer for every readback and
    /// dropped it right after unmapping. The ring keeps a small, bounded set
    /// alive and reuses them, so the steady state allocates nothing and the
    /// GPU memory footprint does not grow with the frame rate.
    pub(crate) readback_ring: ReadbackRing,
    pub(crate) sampler: wgpu::Sampler,
    /// Font store for CPU text rasterization. Text nodes are rasterized on
    /// CPU (ab_glyph) and uploaded as GPU textures â€” the executor composites
    /// them like any other node. The render graph is identical; only the
    /// texture source differs.
    pub(crate) font_store: std::sync::Arc<ner_evaluation::text_renderer::FontStore>,
    // Cached pipelines (created on first use, wrapped in Arc since Clone is not
    // available on wgpu 0.19's RenderPipeline / BindGroupLayout)
    pub(crate) copy_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) transform_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) fp16_transform_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) crop_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) fp16_crop_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) dissolve_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) additive_dissolve_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) push_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) wipe_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) iris_circle_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) iris_box_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) clock_wipe_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) dip_to_black_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) dip_to_white_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) star_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) page_peel_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) page_turn_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) iris_diamond_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) iris_cross_pipeline: Option<Arc<PipelinePair>>,
    // â”€â”€ Blend family (Phase 5B port) â”€â”€
    pub(crate) non_additive_dissolve_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) film_dissolve_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) fi_mosaic_impact_pipeline: Option<Arc<PipelinePair>>,
    // â”€â”€ Wipe family (Mask-Wipe Core) â”€â”€
    pub(crate) mask_wipe_pipeline: Option<Arc<PipelinePair>>,
    // â”€â”€ Transform family (Transform Core) â”€â”€
    pub(crate) transform_core_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) mask_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) fp16_mask_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) mask_zero: Option<Arc<wgpu::Texture>>,
    /// Resolves matte sets for mask entries that carry a `MatteInput`.
    pub(crate) matte_provider: Option<Arc<dyn ner_mask_intel::MatteFrameProvider>>,
    /// Matte textures uploaded during THIS execute call. Cleared per frame
    /// (frames are the invalidation unit) and shared by every effect/mask
    /// referencing the same asset + timestamp within the frame.
    pub(crate) matte_textures: HashMap<MatteTextureKey, Arc<wgpu::Texture>>,
    pub(crate) over_blend_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) composite_pipeline: Option<Arc<PipelinePair>>,
    /// Separate linear-premultiplied FP16 compositor; RGBA8 shader cache is untouched.
    pub(crate) fp16_composite_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) fp16_preview_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) grading_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) fp16_grading_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) effect_pipelines: HashMap<String, Arc<PipelinePair>>,
    /// FP16 transition pipelines keyed by resolved transition kind.
    pub(crate) fp16_transition_pipelines: HashMap<String, Arc<PipelinePair>>,
    /// FP16 temporal neighbour blend (Time Interpolation / Frame Blend %).
    pub(crate) fp16_temporal_pipeline: Option<Arc<PipelinePair>>,
    pub(crate) perspective_pipelines: HashMap<String, Arc<PipelinePair>>,
    pub(crate) distortion_pipelines: HashMap<String, Arc<PipelinePair>>,
    pub(crate) overlay_pipelines: HashMap<String, Arc<PipelinePair>>,
    pub(crate) wipe_pipelines: HashMap<String, Arc<PipelinePair>>,
    pub(crate) transform_pipelines: HashMap<String, Arc<PipelinePair>>,
    pub(crate) cancellation: Option<tokio_util::sync::CancellationToken>,
    pub(crate) debug_first_frame: bool,
    /// Last successfully decoded media texture keyed by the media node's
    /// STABLE identity — the provider key (`{src}\u{1}{clip_id}`), i.e. the
    /// clip's own cursor identity.
    ///
    /// Keyed by clip, NOT src: two clips that reference the same source share
    /// one decoder, so a src key would let the outgoing clip's held frame
    /// silently become the incoming clip's frame during an additive-dissolve.
    /// Per-clip isolation guarantees a miss on one side can only ever replay
    /// that side's own previous frame.
    ///
    /// NOT keyed by the graph's node id: those are POSITIONAL (`__node_7` is
    /// "the 7th visible clip in THIS frame"), so a node key lets whichever
    /// clip happens to land on that index inherit a different clip's pixels
    /// the moment the visible-clip set changes.
    pub(crate) last_good_media: HashMap<String, Arc<wgpu::Texture>>,
    /// LRU order for `last_good_media`: front = least recently used.
    ///
    /// The map used to be UNBOUNDED, so a project with many media sources
    /// grew VRAM without limit — each entry is a full-resolution GPU texture
    /// (~8.3 MB at 1920×1080) that was never released.
    pub(crate) last_good_media_order: VecDeque<String>,
    /// The bytes of GPU texture memory currently held by `last_good_media`.
    pub(crate) last_good_media_bytes: usize,
    pub(crate) held_media_accounting: ner_protocol::resource_pressure::SubsystemAccounting,
    pub(crate) pool_accounting: ner_protocol::resource_pressure::SubsystemAccounting,
    /// Primary-frame fetch failures for the CURRENT `execute` call (cleared
    /// at the start of every call). Drained via
    /// [`RenderGraphExecutor::take_fetch_failures`].
    pub(crate) fetch_failures: Vec<GpuFetchFailure>,
    /// Live-playback non-blocking mode. When true, `decode_and_upload` peeks
    /// via `try_get_frame` and holds last-good on a miss instead of waiting
    /// on FFmpeg. Paused stills leave this false for exact-frame behavior.
    pub live_nonblocking: bool,
    /// Live underruns for the CURRENT `execute` call (cleared at start).
    /// Drained via [`RenderGraphExecutor::take_live_underruns`].
    ///
    /// Public so the underrun telemetry can be asserted directly: a live miss
    /// is an UNDERRUN (a timing outcome), not a decode failure, and this
    /// counter is the evidence of that.
    pub live_underruns: u64,
    /// Cold-start first-frame wait budget (F6). A live media node that misses
    /// AND has no held frame AND whose provider reports it has never pushed a
    /// frame will peek for at most this long before blanking. `0` disables it.
    /// Tunable via `NER_COLD_FIRST_FRAME_WAIT_MS`; mid-stream underruns never
    /// use it (they hold the last good frame).
    pub(crate) cold_first_frame_wait: std::time::Duration,
    /// Per-clip instant of the FIRST cold-start peek miss. A clip gets exactly
    /// one bounded warm window: after the budget is spent, normal underrun
    /// handling resumes instead of waiting again on every tick.
    pub(crate) cold_wait_started: HashMap<String, std::time::Instant>,
    /// Clips that have successfully published at least one decoded frame in
    /// this executor session, keyed by the same stable `hold_key` as the held
    /// frame cache. This is the PER-CLIP cold signal. `StreamDiagnostics::
    /// frames_pushed` cannot serve: both providers sum it over every live
    /// window, so a cold clip sharing an already-warm provider looks warm.
    pub(crate) cold_ever_published: HashSet<String>,
    /// Clips whose cold-start warm window has already logged its one-time
    /// expiry, so the timeout line is emitted once per clip rather than every
    /// tick after the budget elapses.
    pub(crate) cold_warm_expired: HashSet<String>,
    /// Correlated live-tick identifier (see `FrameProvider::note_live_tick`):
    /// the render worker's per-tick counter, carried into Media-node logs so
    /// a slow fetch names the worker tick it belongs to.
    pub(crate) live_tick: u64,
    /// Per-kind node wall times for the CURRENT `execute` call (cleared at
    /// the start of every call). Read via
    /// [`RenderGraphExecutor::last_node_timings`].
    pub(crate) node_timings: GpuNodeTimings,
    /// Renderer quality setting: text supersample factor (SSAA). This is a
    /// RENDERING-QUALITY concern owned by the executor — the render graph and
    /// every other subsystem never see it (Round 5 layering: scene geometry vs
    /// raster quality are separate). `1.0` = 1x; `2.0` = 2× sharper raster
    /// downsampled back to the base rect. Read from `NER_RASTER_SCALE`; the
    /// bisect default is `1.0` (flip to `2.0` for production sharpness once the
    /// bounds math is trusted).
    pub(crate) text_supersample: f64,
    /// Pipelines compiled during the current `execute` call (see
    /// [`GpuNodeTimings::pipeline_builds`]). Interior mutability: the pipeline
    /// builders take `&self` because a cached pipeline is shared, which is the
    /// whole point of caching them.
    pub(crate) pipeline_builds: std::cell::Cell<usize>,
    /// Reusable CPU staging buffer for row-aligned `write_texture` uploads,
    /// avoiding per-frame multi-MB heap allocations on unaligned widths.
    pub(crate) upload_scratch: std::cell::RefCell<Vec<u8>>,
    /// Bounded transient texture pool keyed by `(width, height)`.
    /// Only textures with `Arc::strong_count == 1` (not retained by
    /// `last_good_media`, `output_texture`, or `before_texture`) are returned
    /// at the end of `execute_to_textures`, guaranteeing zero aliasing.
    pub(crate) texture_pool: std::cell::RefCell<HashMap<TexturePoolKey, Vec<Arc<wgpu::Texture>>>>,
    // None means newly pooled textures await a fence after batch submission.
    pub(crate) pool_fence: std::cell::RefCell<Option<Arc<std::sync::atomic::AtomicBool>>>,
    /// Batched submission state (Phase 5) behind `Arc<Mutex>` so the RAII
    /// batch guard can hold the state without borrowing the executor
    /// (execute helpers take `&mut self`) while keeping the executor
    /// `Send` (runtime pipelines hold it across awaits). While depth > 0,
    /// pass helpers record into the state's encoder instead of submitting
    /// per pass; the batch flushes as ONE submit on commit / before
    /// CPU readback.
    pub(crate) batch: Arc<std::sync::Mutex<SubmissionBatchState>>,
    /// Bounded uniform-data ring (Phase 5): one lazily created buffer whose
    /// aligned slots are handed out round-robin by `next_uniform_slot`.
    pub(crate) uniform_ring: std::cell::RefCell<Option<UniformRingState>>,
}

/// State of the uniform ring buffer: fixed-size slots at a device-aligned
/// stride, handed out in rotation. Queue FIFO ordering makes slot reuse
/// safe ACROSS submissions (a later `write_buffer` cannot affect an
/// already-submitted draw); within one unsubmitted batch,
/// `next_uniform_slot` flushes at capacity instead of wrapping (Phase 5.1).
pub(crate) struct UniformRingState {
    pub buffer: Arc<wgpu::Buffer>,
    pub stride: u64,
    pub capacity: u64,
    pub next_offset: u64,
}

/// Texture-pool bounds shared by both refill paths (end-of-execute drain
/// and `recycle_texture_if_unused`) so admission policy cannot diverge.
pub(crate) const MAX_POOL_PER_SIZE: usize = 4;
pub(crate) const MAX_POOL_TOTAL: usize = 16;
pub(crate) const MAX_POOL_BYTES: usize = 64 * 1024 * 1024;

/// Pressure- and device-adjusted pool byte budget: full at Normal,
/// halved at Elevated, zero (clear/hold nothing) at Critical; integrated
/// GPUs (shared system memory) halve again at every tier (Phase 7).
pub(crate) fn pool_max_bytes(
    tier: ner_protocol::resource_pressure::ResourcePressureTier,
    integrated_gpu: bool,
) -> usize {
    use ner_protocol::resource_pressure::ResourcePressureTier;
    let base = match tier {
        ResourcePressureTier::Normal => MAX_POOL_BYTES,
        ResourcePressureTier::Elevated => MAX_POOL_BYTES / 2,
        ResourcePressureTier::Critical => 0,
    };
    if integrated_gpu {
        base / 2
    } else {
        base
    }
}

/// Mutable batched-submission state (Phase 5), shared between the executor
/// and its RAII guard via `Arc` (see the `batch` field).
#[derive(Default)]
pub(crate) struct SubmissionBatchState {
    pub encoder: Option<wgpu::CommandEncoder>,
    pub depth: usize,
    /// Uniform-ring slots handed out to draws in the CURRENT unsubmitted
    /// batch. Queue writes land BEFORE the batch submit executes, so a
    /// slot must never be re-handed within the same batch — earlier
    /// recorded draws would read the later values. `next_uniform_slot`
    /// flushes the batch at ring capacity (the proven-safe boundary)
    /// instead of wrapping inside one batch. Reset on every submit.
    pub uniform_slots_used: usize,
    /// Lifetime submissions through this state (batched + standalone).
    /// Diagnostic/test observability for the batching guarantee; not a
    /// performance claim by itself.
    pub submissions: u64,
}

/// Lock the shared batch state, recovering from poison like every other
/// lock in this subsystem (a panicked holder must not wedge execution).
pub(crate) fn lock_batch(
    state: &Arc<std::sync::Mutex<SubmissionBatchState>>,
) -> std::sync::MutexGuard<'_, SubmissionBatchState> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// RAII submission-batch scope for one `execute` call (Phase 5).
///
/// Holds shared batch state by `Arc` clone — deliberately NOT a borrow of
/// the executor, whose node helpers take `&mut self`. `begin` opens (or
/// nests) a batch; `commit` closes it, submitting the accumulated encoder
/// at depth zero. Dropping without commit discards the encoder
/// unsubmitted — the failing execute returns `Err` and its frame is never
/// presented, so no half-built work can leak into a later frame.
pub(crate) struct SubmissionBatchGuard {
    state: Arc<std::sync::Mutex<SubmissionBatchState>>,
    /// Cloned device handle (wgpu 0.19 `Queue` is not `Clone`; `GpuDevice`
    /// shares one inner device) so commit can submit without borrowing the
    /// executor.
    device: crate::device::GpuDevice,
    committed: bool,
}

impl SubmissionBatchGuard {
    pub(crate) fn begin(executor: &RenderGraphExecutor) -> Self {
        lock_batch(&executor.batch).depth += 1;
        Self {
            state: Arc::clone(&executor.batch),
            device: executor.device.clone(),
            committed: false,
        }
    }

    pub(crate) fn commit(mut self) {
        let mut state = lock_batch(&self.state);
        state.depth = state.depth.saturating_sub(1);
        if state.depth == 0 {
            state.uniform_slots_used = 0;
            if let Some(encoder) = state.encoder.take() {
                self.device.queue.submit(Some(encoder.finish()));
                state.submissions += 1;
            }
        }
        self.committed = true;
    }
}

impl Drop for SubmissionBatchGuard {
    fn drop(&mut self) {
        if !self.committed {
            let mut state = lock_batch(&self.state);
            state.depth = 0;
            state.uniform_slots_used = 0;
            let _ = state.encoder.take();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TexturePoolKey {
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
    pub usage: wgpu::TextureUsages,
}

impl TexturePoolKey {
    pub fn from_texture(texture: &wgpu::Texture) -> Self {
        let size = texture.size();
        Self { width: size.width, height: size.height, format: texture.format(), usage: texture.usage() }
    }
    pub fn bytes(self) -> Option<usize> {
        let bpp = match self.format {
            wgpu::TextureFormat::Rgba8UnormSrgb => 4usize,
            wgpu::TextureFormat::Rgba16Float => 8,
            _ => return None,
        };
        (self.width as usize).checked_mul(self.height as usize)?.checked_mul(bpp)
    }
}

pub(crate) const RENDER_TARGET_USAGE: wgpu::TextureUsages = wgpu::TextureUsages::TEXTURE_BINDING
    .union(wgpu::TextureUsages::RENDER_ATTACHMENT)
    .union(wgpu::TextureUsages::COPY_SRC)
    .union(wgpu::TextureUsages::COPY_DST);

#[cfg(test)]
mod precision_resource_tests {
    use super::*;

    #[test]
    fn pool_keys_isolate_format_and_usage_and_count_bytes() {
        let rgba8 = TexturePoolKey { width: 1920, height: 1080, format: wgpu::TextureFormat::Rgba8UnormSrgb, usage: RENDER_TARGET_USAGE };
        let fp16 = TexturePoolKey { format: wgpu::TextureFormat::Rgba16Float, ..rgba8 };
        let other_usage = TexturePoolKey { usage: wgpu::TextureUsages::TEXTURE_BINDING, ..rgba8 };
        assert_ne!(rgba8, fp16);
        assert_ne!(rgba8, other_usage);
        assert_eq!(rgba8.bytes(), Some(1920 * 1080 * 4));
        assert_eq!(fp16.bytes(), Some(1920 * 1080 * 8));
    }
}

/// Wipe-family kinds rendered by the parameterized Mask-Wipe Core
/// (`MASK_WIPE_FRAGMENT`). Each maps to a core `variant` + default params.
pub(crate) const CORE_WIPE_KINDS: &[&str] = &[
    "inset",
    "pinwheel",
    "radial-wipe",
    "spiral-boxes",
    "wedge-wipe",
    "center-split",
];

/// Maps a core-wipe kind to (variant, softness, direction, angle, bands,
/// blocks, orientation, blades, feather) defaults. User-supplied `params`
/// override these in `render_transition`.
pub(crate) fn mask_wipe_variant(kind: &str) -> (u32, f32, f32, f32, f32, f32, f32, f32, f32) {
    // (variant, softness, direction, angle, bands, blocks, orientation, blades, feather)
    match kind {
        "checkerboard" => (3, 0.0, 0.0, 0.0, 0.0, 50.0, 0.0, 0.0, 1.0),
        "inset" => (5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
        "pinwheel" => (7, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4.0, 0.0),
        "radial-wipe" => (4, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
        "random-blocks" => (8, 0.0, 0.0, 0.0, 0.0, 30.0, 0.0, 0.0, 0.0),
        "random-wipe" => (9, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
        "spiral-boxes" => (10, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
        "wedge-wipe" => (12, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
        "center-split" => (14, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
        // fi-/vr- aliases with no separate Preview shader: best-effort directional wipe.
        _ => (0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0),
    }
}

/// Transform-family kinds rendered by the parameterized Transform Core.
pub(crate) const CORE_TRANSFORM_KINDS: &[&str] = &[
    "whip",
    "band-slide",
    "cross-zoom",
    "ocx-block-motion",
    "ocx-pop-motion",
    "ocx-pull-motion",
    "ocx-spring-motion",
    "ocx-stretch-impact",
    "ocx-motion-camera",
    "ocx-motion-tween",
    "ocx-film-roll",
    "ocx-mirror-impact",
    "ocx-slice",
    "ocx-split-impact",
];

/// Perspective-family kinds rendered by faithful, one-shader-per-kind ports of
/// the Preview GLSL (NOT a parameterized core â€” see `shaders::PERSPECTIVE_FRAGMENT`).
/// Each entry point is the exact algorithm from `transition-shaders.ts`, so these
/// are tracked as **verified** (preview-accurate), never approximated.
pub(crate) const PERSPECTIVE_KINDS: &[&str] = &[
    "ocx-flip-motion",
    "ocx-fold-motion",
    "ocx-spin-motion",
    "ocx-3d-roll",
    "ocx-3d-spin",
    "ocx-louver",
    "ocx-page-peel-impact",
];

/// Distortion-family kinds rendered by faithful, one-shader-per-kind ports of
/// the Preview GLSL (see `shaders::DISTORTION_FRAGMENT`). Each entry point is the
/// exact algorithm from `transition-shaders.ts`, so these are tracked as
/// **verified** (preview-accurate), never approximated. Kinds whose GLSL is a
/// hard cut, a uniform brightness/noise modulation, or requires a third
/// displacement texture are intentionally NOT registered here (left unsupported).
pub(crate) const DISTORTION_KINDS: &[&str] = &[
    "ocx-glitch-2",
    "ocx-blur-to-color",
    "vr-spherical-blur",
    "ocx-earthquake",
    "ocx-flicker",
    "ocx-liquid-distortion",
    "ocx-vhs-damage",
];

/// Maps a perspective kind to its WGSL entry point in `PERSPECTIVE_FRAGMENT`.
pub(crate) fn perspective_entry_point(kind: &str) -> &'static str {
    match kind {
        "ocx-flip-motion" => "fs_fi_flip_motion",
        "ocx-fold-motion" => "fs_fi_fold_motion",
        "ocx-spin-motion" => "fs_fi_spin_motion",
        "ocx-3d-roll" => "fs_fi_3d_roll",
        "ocx-3d-spin" => "fs_fi_3d_spin",
        "ocx-louver" => "fs_fi_louver",
        "ocx-page-peel-impact" => "fs_fi_page_peel_impact",
        _ => "fs_fi_flip_motion",
    }
}

/// Maps a distortion kind to its WGSL entry point in `DISTORTION_FRAGMENT`.
pub(crate) fn distortion_entry_point(kind: &str) -> &'static str {
    match kind {
        "ocx-glitch-2" => "fs_fi_glitch_2",
        "ocx-blur-to-color" => "fs_fi_blur_to_color",
        "vr-spherical-blur" => "fs_vr_spherical_blur",
        "ocx-earthquake" => "fs_fi_earthquake",
        "ocx-flicker" => "fs_fi_flicker",
        "ocx-liquid-distortion" => "fs_fi_liquid_distortion",
        "ocx-vhs-damage" => "fs_fi_vhs_damage",
        _ => "fs_fi_glitch_2",
    }
}

/// Editor-exposed Overlay family kinds (canonical picker). These are faithful,
/// bespoke ports of the Preview GLSL â€” see `shaders::OVERLAY_FRAGMENT`.
pub(crate) const OVERLAY_KINDS: &[&str] = &["vr-chroma-leaks"];

/// Maps an overlay kind to its WGSL entry point in `OVERLAY_FRAGMENT`.
pub(crate) fn overlay_entry_point(kind: &str) -> &'static str {
    match kind {
        "vr-chroma-leaks" => "fs_vr_chroma_leaks",
        _ => "fs_vr_chroma_leaks",
    }
}

/// Editor-exposed Wipe-family kinds ported faithfully (bespoke per-kind GLSL).
/// See `shaders::WIPE_FRAGMENT`. These were previously on the parameterized
/// Mask-Wipe Core and are now preview-accurate.
pub(crate) const WIPE_KINDS: &[&str] = &[
    "ocx-checkerboard",
    "ocx-random-blocks",
    "ocx-vr-random-blocks",
    "ocx-random-wipe",
    "ocx-linear-wipe",
    "ocx-soft-wipe",
    "ocx-neon-wipe",
];

/// Maps a wipe kind to its WGSL entry point in `WIPE_FRAGMENT`.
pub(crate) fn wipe_entry_point(kind: &str) -> &'static str {
    match kind {
        "ocx-checkerboard" => "fs_checkerboard",
        "ocx-random-blocks" => "fs_random_blocks",
        "ocx-vr-random-blocks" => "fs_vr_random_blocks",
        "ocx-random-wipe" => "fs_random_wipe",
        "ocx-linear-wipe" => "fs_linear_wipe",
        "ocx-soft-wipe" => "fs_soft_wipe",
        "ocx-neon-wipe" => "fs_neon_wipe",
        _ => "fs_checkerboard",
    }
}

/// Maps a core-transform kind to (variant, softness/blur, direction, angle/zoom, bands).
pub(crate) fn transform_variant(kind: &str) -> (u32, f32, f32, f32, f32) {
    // (variant, softness, direction, angle, bands)
    match kind {
        "ocx-whip" => (2, 30.0, 1.0, 0.0, 0.0),
        "ocx-band-slide" => (3, 0.0, 0.0, 0.0, 4.0),
        "ocx-cross-zoom" => (4, 0.0, 0.0, 200.0, 0.0),
        "ocx-film-roll" => (3, 0.0, 1.0, 0.0, 8.0),
        "ocx-pull-motion" => (1, 0.0, 1.0, 0.0, 0.0),
        // fi-* motion kinds without a bespoke port map to a translate (slide) variant.
        _ => (0, 0.0, 0.0, 0.0, 0.0),
    }
}

/// Maps a transform kind to its WGSL entry point in `TRANSFORM_TRANSITION_FRAGMENT`.
pub(crate) fn transform_entry_point(kind: &str) -> &'static str {
    match kind {
        "slide" => "fs_slide",
        "ocx-whip" => "fs_whip",
        "ocx-cross-zoom" => "fs_cross_zoom",
        "ocx-pop-motion" => "fs_fi_pop_motion",
        "ocx-pull-motion" => "fs_fi_pull_motion",
        "ocx-spring-motion" => "fs_fi_spring_motion",
        "ocx-stretch-impact" => "fs_fi_stretch",
        "ocx-motion-camera" => "fs_fi_motion_camera",
        "ocx-motion-tween" => "fs_fi_motion_tween",
        "ocx-film-roll" => "fs_fi_film_roll",
        "ocx-mirror-impact" => "fs_fi_mirror_impact",
        "ocx-slice" => "fs_fi_slice",
        "ocx-split-impact" => "fs_fi_split_impact",
        "ocx-block-motion" => "fs_fi_block_motion",
        "ocx-stretch-wipe" => "fs_fi_stretch_wipe",
        "ocx-panel-wipe" => "fs_fi_panel_wipe",
        "ocx-plateau-wipe" => "fs_fi_plateau_wipe",
        "ocx-shape-flow" => "fs_fi_shape_flow",
        "ocx-wave-impact" => "fs_fi_wave",
        "ocx-vr-gradient-wipe" => "fs_fi_vr_gradient_wipe",
        "ocx-vr-iris-wipe" => "fs_fi_vr_iris_wipe",
        "ocx-burn-chroma" => "fs_fi_burn_chroma",
        "ocx-star-wipe-impact" => "fs_fi_star_wipe",
        "ocx-typewriter-impact" => "fs_fi_typewriter",
        "ocx-chaos" => "fs_fi_chaos",
        _ => "fs_slide",
    }
}

pub(crate) fn adjustment_below_layers<'a>(
    graph: &'a ner_render_graph::RenderGraph,
    adjustment_id: &str,
) -> Result<&'a [CompositeLayer]> {
    graph.nodes.iter().find_map(|node| match node {
        RenderNode::Composite { layers, .. } => layers
            .iter()
            .position(|layer| layer.input.node_id == adjustment_id)
            .map(|index| &layers[..index]),
        _ => None,
    }).with_context(|| format!("Adjustment '{adjustment_id}' has no composite layer"))
}

pub(crate) fn topological_order(graph: &ner_render_graph::RenderGraph) -> Result<Vec<&str>> {
    let n = graph.nodes.len();
    let mut in_degree: HashMap<&str, u32> = HashMap::new();
    let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();

    for node in &graph.nodes {
        let nid = node.node_id();
        in_degree.entry(nid).or_insert(0);
        adj.entry(nid).or_default();
    }

    for node in &graph.nodes {
        let nid = node.node_id();
        let targets: Vec<&str> = match node {
            RenderNode::Transform { input, .. } => vec![&input.node_id],
            RenderNode::Crop { input, .. } => vec![&input.node_id],
            RenderNode::Copy { input, .. } => vec![&input.node_id],
            RenderNode::EffectStack { input, .. } => vec![&input.node_id],
            RenderNode::Transition {
                input_a, input_b, ..
            } => {
                vec![&input_a.node_id, &input_b.node_id]
            }
            RenderNode::Composite { layers, .. } => {
                layers.iter().map(|l| l.input.node_id.as_str()).collect()
            }
            RenderNode::Adjustment { node_id, input, .. }
                if input.node_id == "__composite_accumulator" =>
            {
                adjustment_below_layers(graph, node_id)?
                    .iter()
                    .map(|layer| layer.input.node_id.as_str())
                    .collect()
            }
            RenderNode::Adjustment { input, .. } => vec![&input.node_id],
            RenderNode::MaskNode { input, .. } => vec![&input.node_id],
            RenderNode::GlobalGrading { input, .. } | RenderNode::Output { input, .. } => {
                vec![&input.node_id]
            }
            _ => vec![],
        };

        for target in &targets {
            if let Some(edges) = adj.get_mut(target) {
                edges.push(nid);
                *in_degree.entry(nid).or_insert(0) += 1;
            }
        }
    }

    let mut queue: Vec<&str> = in_degree
        .iter()
        .filter(|(_, &deg)| deg == 0)
        .map(|(&id, _)| id)
        .collect();
    let mut sorted = Vec::with_capacity(n);
    let mut visited = HashSet::new();

    while let Some(id) = queue.pop() {
        if !visited.insert(id) {
            continue;
        }
        sorted.push(id);
        if let Some(neighbors) = adj.get(id) {
            for &next in neighbors {
                if let Some(deg) = in_degree.get_mut(next) {
                    *deg -= 1;
                    if *deg == 0 {
                        queue.push(next);
                    }
                }
            }
        }
    }

    if sorted.len() != n {
        anyhow::bail!(
            "Cycle in RenderGraph: sorted {} of {} nodes",
            sorted.len(),
            n
        );
    }
    Ok(sorted)
}

pub(crate) fn blend_mode_to_f32(mode: &BlendMode) -> f32 {
    match mode {
        BlendMode::Normal => 0.0,
        BlendMode::Dissolve => 16.0,
        BlendMode::Multiply => 1.0,
        BlendMode::Screen => 2.0,
        BlendMode::Overlay => 3.0,
        BlendMode::Darken => 4.0,
        BlendMode::Lighten => 5.0,
        BlendMode::ColorDodge => 6.0,
        BlendMode::ColorBurn => 7.0,
        BlendMode::HardLight => 8.0,
        BlendMode::SoftLight => 9.0,
        BlendMode::Difference => 10.0,
        BlendMode::Exclusion => 11.0,
        BlendMode::Hue => 12.0,
        BlendMode::Saturation => 13.0,
        BlendMode::Color => 14.0,
        BlendMode::Luminosity => 15.0,
        BlendMode::LinearBurn => 17.0,
        BlendMode::DarkerColor => 18.0,
        BlendMode::LinearDodge => 19.0,
        BlendMode::LighterColor => 20.0,
        BlendMode::VividLight => 21.0,
        BlendMode::LinearLight => 22.0,
        BlendMode::PinLight => 23.0,
        BlendMode::HardMix => 24.0,
        BlendMode::Subtract => 25.0,
        BlendMode::Divide => 26.0,
    }
}

/// Crop an RGBA region out of a full-frame buffer, matching the bounding-box
/// arithmetic used by `render_text_node` (`w = (bx1 - bx0).max(1.0)` etc.) so
/// the crop has the exact same dimensions as the `cpu_raster` record for the
/// same node. Returns `None` when the region lies entirely outside the frame.
/// Forensic-only â€” never touches rendering.

pub(crate) fn crop_rgba(
    frame: &[u8],
    frame_w: u32,
    frame_h: u32,
    bounds: (f64, f64, f64, f64),
) -> Option<(Vec<u8>, u32, u32)> {
    let (bx0, by0, bx1, by1) = bounds;
    let w = ((bx1 - bx0).max(1.0)) as u32;
    let h = ((by1 - by0).max(1.0)) as u32;
    let x0 = bx0.max(0.0) as usize;
    let y0 = by0.max(0.0) as usize;
    let x1 = ((x0 as u32 + w).min(frame_w)) as usize;
    let y1 = ((y0 as u32 + h).min(frame_h)) as usize;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let cw = (x1 - x0) as u32;
    let ch = (y1 - y0) as u32;
    let row_bytes = cw as usize * 4;
    // Fallible allocation: forensic-only, so pressure degrades to `None`
    // (no crop recorded) instead of aborting the process.
    let total = row_bytes.checked_mul(ch as usize)?;
    let mut crop = ner_protocol::resource_pressure::try_zeroed_bytes("gpu_crop_rgba", total)
        .ok()?;
    for row in 0..ch as usize {
        let src_start = ((y0 + row) * frame_w as usize + x0) * 4;
        let dst_start = row * row_bytes;
        crop[dst_start..dst_start + row_bytes]
            .copy_from_slice(&frame[src_start..src_start + row_bytes]);
    }
    Some((crop, cw, ch))
}
