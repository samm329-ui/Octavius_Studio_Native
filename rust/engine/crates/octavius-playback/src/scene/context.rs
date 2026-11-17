use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ner_evaluation::types::EvaluatedFrame;
use ner_evaluation::EvaluationEngine;
use ner_renderer::{
    Backend as RenderBackend, FontStore, FrameFetchFailure, PreviewRenderCancelled, RenderPipeline,
    RenderedFrame, SharedGpuDevice, TimelineRenderer,
};

use super::projection::*;
use super::rendering::{raster_size, scale_rgba_cancellable, SceneStageTimings};
use super::warming::{decode_warm_targets, WarmRequestQueue};

/// Which renderer produced a preview frame.
///
/// Carried out of the render as [`SceneStageTimings::backend`] and logged as
/// `path=cpu|gpu` on the preview `done` line. `Gpu` means the GPU executor
/// returned the pixels for THAT frame; an executor that failed per frame and
/// fell back to its own CPU renderer reports `Cpu`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PreviewBackend {
    /// The software [`TimelineRenderer`] (pre-integration behaviour).
    #[default]
    Cpu,
    /// The wgpu-backed [`RenderPipeline`] executor.
    Gpu,
}

impl PreviewBackend {
    /// Stable log spelling for `path=...`.
    pub fn as_str(&self) -> &'static str {
        match self {
            PreviewBackend::Cpu => "cpu",
            PreviewBackend::Gpu => "gpu",
        }
    }
}

/// Whether a preview context may build a GPU renderer.
///
/// This is the explicit backend selection the GPU integration hangs off:
/// nothing initializes wgpu unless a context was constructed for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GpuBackendPolicy {
    /// Never attempt GPU initialization — the CPU path, exactly as before the
    /// integration. One-shot and throwaway contexts use this: a wgpu device
    /// costs hundreds of milliseconds to create and no single frame justifies
    /// owning one (export builds its own [`RenderPipeline`] per job).
    #[default]
    Disabled,
    /// Attempt initialization once, lazily on the first rendered frame, and
    /// reuse the pipeline for the context's lifetime. No adapter or an init
    /// failure falls back to the CPU renderer for the whole session (no
    /// per-frame retry storm); a per-frame executor failure falls back for
    /// that frame only.
    Auto,
    /// Never initialize: use the [`SharedGpuDevice`] only when it already
    /// holds a warm device, otherwise render on CPU. This is the paused-still
    /// policy — a one-shot seek must never pay the hundreds-of-milliseconds
    /// cold acquisition, but once the live worker has warmed the shared
    /// device, stills reuse it for free.
    Shared,
}

impl GpuBackendPolicy {
    /// `OCTAVIUS_PREVIEW_BACKEND` override.
    ///
    /// `cpu` / `off` / `0` → [`GpuBackendPolicy::Disabled`],
    /// `gpu` / `auto` / `1` → [`GpuBackendPolicy::Auto`],
    /// `shared` / `warm` → [`GpuBackendPolicy::Shared`],
    /// unset or unrecognized → `fallback` (what the caller would have chosen
    /// without the variable). Read per construction, never cached, so tests
    /// and support engineers can flip it without rebuilding.
    pub fn from_env(fallback: GpuBackendPolicy) -> GpuBackendPolicy {
        match std::env::var("OCTAVIUS_PREVIEW_BACKEND") {
            Ok(value) => Self::parse(&value, fallback),
            Err(_) => fallback,
        }
    }

    /// Parse one `OCTAVIUS_PREVIEW_BACKEND` value. Split out from
    /// [`GpuBackendPolicy::from_env`] so the mapping is testable without
    /// touching process-global environment state (tests run in parallel).
    pub(crate) fn parse(value: &str, fallback: GpuBackendPolicy) -> GpuBackendPolicy {
        match value.trim().to_ascii_lowercase().as_str() {
            "cpu" | "off" | "0" => GpuBackendPolicy::Disabled,
            "gpu" | "auto" | "1" => GpuBackendPolicy::Auto,
            "shared" | "warm" => GpuBackendPolicy::Shared,
            _ => fallback,
        }
    }

    /// Stable log spelling.
    pub fn as_str(&self) -> &'static str {
        match self {
            GpuBackendPolicy::Disabled => "disabled",
            GpuBackendPolicy::Auto => "auto",
            GpuBackendPolicy::Shared => "shared",
        }
    }
}

/// Outcome of one GPU-route attempt — see
/// [`PreviewRenderContext::render_on_gpu`].
enum GpuRender {
    /// The GPU pipeline produced the frame (its reported backend may still be
    /// `Cpu` if the executor fell back for this frame).
    Frame(RenderedFrame),
    /// The request was superseded; the caller must serve the newer one.
    Cancelled,
    /// No GPU in play (policy, no adapter, or executor error): use the CPU
    /// renderer.
    Unavailable,
}

/// How long a FAILED device-loss recovery keeps the context on CPU before it
/// tries to acquire a replacement device again. Bounds the cost of a machine
/// whose GPU cannot come back: without it, an adapter-less re-init would run
/// every frame (a per-frame rebuild loop). A SUCCESSFUL recovery clears the
/// cooldown immediately. Losses detected on a healthy machine never reach it
/// — the first post-loss rebuild attempt happens on the very next frame.
const GPU_RECOVERY_COOLDOWN: Duration = Duration::from_secs(5);

/// Persistent per-worker render resources for the live preview.
///
/// WHY THIS EXISTS
/// ---------------
/// The per-frame path used to construct an [`EvaluationEngine`] and a
/// [`TimelineRenderer`] on every frame. The engine is stateless and the
/// renderer is (size, font store, cancel flag) — rebuilding them 30-60×/s
/// redoes identical setup, including one throwaway `FontStore::new()` per
/// frame that the real snapshot store immediately replaces. The render worker
/// owns one of these for its lifetime; export and one-shot callers keep
/// using [`render_preview_cancellable_with_state`], which builds a throwaway
/// context per call with pixels identical to the reused path by construction.
///
/// A context is valid across frames unconditionally: the raster size
/// recreates the renderer only when it changes, and the font store / cancel
/// flag are re-seated on every render (snapshot fonts change; generations
/// bump the flag). Nothing frame-specific is retained.
#[derive(Default)]
pub struct PreviewRenderContext {
    engine: Option<EvaluationEngine>,
    renderer: Option<TimelineRenderer>,
    raster_w: u32,
    raster_h: u32,
    /// Backend selection for this context (see [`GpuBackendPolicy`]).
    gpu_policy: GpuBackendPolicy,
    /// The GPU pipeline, once initialization succeeded. `None` +
    /// `gpu_init_attempted == false` means "not tried yet"; `None` + `true`
    /// means "tried, no adapter" — never retried for this context (the one
    /// exception is device-loss recovery below, which resets the flag so a
    /// replacement device can be acquired).
    gpu: Option<GpuPreviewSlot>,
    gpu_init_attempted: bool,
    /// Device-loss recovery state. `gpu_recovering` is true from the frame
    /// a lost device was detected and retired until a replacement device is
    /// successfully attached; while it is set, a FAILED re-initialization
    /// arms `gpu_recover_after` (a cooldown) so a machine whose GPU cannot
    /// come back retries at most once per cooldown instead of rebuilding —
    /// and paying a failed acquisition — every frame. A healthy first-frame
    /// failure (no adapter at all) keeps the pre-recovery behaviour:
    /// permanent CPU for this context, no cooldown, no retry.
    gpu_recovering: bool,
    gpu_recover_after: Option<Instant>,
    /// How many recovery re-initializations this context has attempted.
    /// Diagnostic: the cooldown test reads it to prove the retry cadence.
    gpu_recovery_attempts: u64,
    /// Handle to the process-wide warm device, when this context
    /// participates in sharing. Read (clone-or-nothing) on first frame;
    /// published into after a successful cold init. Never blocks on I/O.
    shared_device: Option<SharedGpuDevice>,
    /// Wall time of the one-time GPU initialization (diagnostic: proves init
    /// happened once, not per frame).
    gpu_init_us: Option<u64>,
    /// Last backend handed to [`PreviewRenderContext::backend_changed`].
    last_reported_backend: Option<PreviewBackend>,
    /// Live-playback non-blocking acquisition. Set by the live worker via
    /// [`PreviewRenderContext::set_live_nonblocking`]; stills leave it false
    /// for exact-frame behavior.
    live_nonblocking: bool,
    /// Correlated live-tick identifier: the render worker's per-tick counter
    /// (see `FrameProvider::note_live_tick`), forwarded to both renderers
    /// and every provider each render so fetch logs name the worker tick.
    live_tick: u64,
    /// The TRANSPORT frame index of the frame being rendered. Fanned out to
    /// every provider so a decoder-side log line names the same frame the
    /// shell's lines do.
    frame_index: u64,
    /// Decode-warm sink, installed only by the live worker. When present the
    /// render path notes which frames will be needed next (and which sources
    /// are entering their dead tail) so a background thread can decode them
    /// off the render loop. `None` = no warming (stills, tests, harnesses).
    warm_sink: Option<Arc<WarmRequestQueue>>,
    /// Matte provider for mask entries that reference a matte sequence — the
    /// SAME seam export installs (`PipelineInput::matte_provider`), so a
    /// matte-backed mask resolves to identical coverage in preview and in the
    /// exported file. `None` means "nothing staged for this project yet": a
    /// matte mask then follows its authored missing-frame policy (the default
    /// fails the render loudly) rather than silently degrading to geometry,
    /// which is what makes preview↔export divergence impossible to hide.
    matte_provider: Option<Arc<dyn ner_mask_intel::MatteFrameProvider>>,
    /// Whether preview rendering reads back GPU textures to CPU `rgba`.
    /// Defaults to false for native WGPU direct presentation (zero CPU readback).
    readback_enabled: bool,
}

/// A [`RenderPipeline`] sized to the current raster, plus the font store it
/// was last given (so a snapshot-font change is detected by pointer compare
/// instead of being re-seated — and re-cloned — every frame).
struct GpuPreviewSlot {
    pipeline: RenderPipeline,
    raster_w: u32,
    raster_h: u32,
    font_store: Arc<FontStore>,
}

impl PreviewRenderContext {
    /// Empty context: the engine and renderer materialize on first render.
    ///
    /// GPU policy is [`GpuBackendPolicy::Disabled`] — every existing caller
    /// (one-shot renders, harnesses, tests) keeps the exact CPU behaviour it
    /// had before the GPU integration. The live render worker opts in through
    /// [`PreviewRenderContext::new_live_preview`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Context with an explicit backend policy (see [`GpuBackendPolicy`]).
    pub fn new_with_gpu_policy(gpu_policy: GpuBackendPolicy) -> Self {
        Self {
            gpu_policy,
            ..Self::default()
        }
    }

    /// Context for the LIVE render worker: the one long-lived preview context
    /// that renders 30–60 frames/s and therefore the only one where GPU
    /// initialization pays for itself. Defaults to
    /// [`GpuBackendPolicy::Auto`] and honours `OCTAVIUS_PREVIEW_BACKEND`.
    /// Paused stills use [`PreviewRenderContext::new_paused_preview`]
    /// instead (warm-device reuse, never cold acquisition).
    pub fn new_live_preview() -> Self {
        Self::new_with_gpu_policy(GpuBackendPolicy::from_env(GpuBackendPolicy::Auto))
    }

    /// Live-worker context that publishes its cold-initialized device into
    /// `shared` (and reuses whatever is already there). Same policy as
    /// [`PreviewRenderContext::new_live_preview`]; the slot is only ever
    /// cloned-or-stored, so sharing adds no blocking and no new failure mode.
    pub fn new_live_preview_shared(shared: SharedGpuDevice) -> Self {
        let mut ctx = Self::new_live_preview();
        ctx.shared_device = Some(shared);
        ctx
    }

    /// Context for PAUSED stills (seek/scrub/effect-drag renders): policy
    /// [`GpuBackendPolicy::Shared`], so stills render on the GPU exactly when
    /// a warm device already exists and stay on the identical CPU path
    /// otherwise — a one-shot seek never pays cold acquisition. The
    /// `OCTAVIUS_PREVIEW_BACKEND=cpu` kill switch still forces `Disabled`.
    pub fn new_paused_preview(shared: SharedGpuDevice) -> Self {
        let policy = match GpuBackendPolicy::from_env(GpuBackendPolicy::Shared) {
            GpuBackendPolicy::Disabled => GpuBackendPolicy::Disabled,
            _ => GpuBackendPolicy::Shared,
        };
        Self {
            gpu_policy: policy,
            shared_device: Some(shared),
            ..Self::default()
        }
    }

    /// The backend policy this context was constructed with.
    pub fn gpu_policy(&self) -> GpuBackendPolicy {
        self.gpu_policy
    }

    /// Whether this context ever attempted GPU initialization (once per
    /// context, first rendered frame).
    pub fn gpu_initialization_attempted(&self) -> bool {
        self.gpu_init_attempted
    }

    /// Whether a GPU pipeline is live and can serve the next frame.
    pub fn gpu_pipeline_ready(&self) -> bool {
        self.gpu.is_some()
    }

    /// Wall time of the one-time GPU init, when one happened.
    pub fn gpu_init_elapsed_us(&self) -> Option<u64> {
        self.gpu_init_us
    }

    /// How many device-loss recovery re-initializations were attempted.
    /// Zero unless a lost device was detected and retired by this context.
    pub fn gpu_recovery_attempts(&self) -> u64 {
        self.gpu_recovery_attempts
    }

    pub fn set_readback_enabled(&mut self, enabled: bool) {
        self.readback_enabled = enabled;
        if let Some(slot) = &mut self.gpu {
            slot.pipeline.set_readback_enabled(enabled);
        }
    }

    pub fn is_readback_enabled(&self) -> bool {
        self.readback_enabled
    }

    /// True while a FAILED device-loss recovery is still inside its cooldown:
    /// re-initialization is withheld for this frame so a GPU that cannot
    /// come back is retried at most once per [`GPU_RECOVERY_COOLDOWN`].
    fn gpu_recovery_cooldown_active(&self) -> bool {
        self.gpu_recover_after
            .is_some_and(|until| Instant::now() < until)
    }

    /// Feed the backend a frame rendered on; returns `true` the first time and
    /// after every flip, `false` when it is unchanged. Lets the desktop log
    /// one line per backend transition instead of one per frame.
    pub fn backend_changed(&mut self, backend: PreviewBackend) -> bool {
        if self.last_reported_backend == Some(backend) {
            return false;
        }
        self.last_reported_backend = Some(backend);
        true
    }

    /// The GPU route: initialize once, keep the pipeline sized to the current
    /// raster, render the SAME evaluated frame the CPU path would consume.
    ///
    /// Everything that can go wrong maps to [`GpuRender::Unavailable`] so the
    /// caller falls through to the CPU renderer — the integration adds a fast
    /// path, never a new way to fail a frame. The only error that propagates
    /// is one the CPU fallback also could not serve.
    #[allow(clippy::too_many_arguments)]
    fn render_on_gpu(
        &mut self,
        frame: &EvaluatedFrame,
        providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>,
        font_store: &Arc<FontStore>,
        cancel: &Arc<AtomicBool>,
        raster_w: u32,
        raster_h: u32,
        stages: &mut SceneStageTimings,
    ) -> anyhow::Result<GpuRender> {
        use std::sync::atomic::Ordering;

        // The GPU pipeline is created lazily below. The caller configures an
        // already-existing GPU slot before entering this function, but on the
        // first live frame there is no slot yet, so that configuration cannot
        // reach the newly constructed pipeline. Reapply the context's live
        // policy after lazy initialization and after any size reseat. Without
        // this, the first GPU render uses still-frame (blocking) decode and
        // reports live_tick=0, which can stall Play on the exact frame that
        // should preroll playback.
        let live_nonblocking = self.live_nonblocking;
        let live_tick = self.live_tick;

        if self.gpu_policy == GpuBackendPolicy::Disabled {
            return Ok(GpuRender::Unavailable);
        }
        if self.gpu.is_none() {
            // Warm-device reuse first: cloning a handle out of the shared
            // slot builds a pipeline synchronously — no acquisition, no
            // blocking, and `gpu_init_us` stays `None` so warm reuse is
            // distinguishable from a cold init in diagnostics.
            let warm = self.shared_device.clone().and_then(|shared| shared.get());
            if let Some(device) = warm {
                let mut pipeline = RenderPipeline::with_device(raster_w, raster_h, device);
                pipeline.set_font_store(Arc::clone(font_store));
                pipeline.set_matte_provider(self.matte_provider.clone());
                pipeline.set_readback_enabled(self.readback_enabled);
                self.gpu = Some(GpuPreviewSlot {
                    pipeline,
                    raster_w,
                    raster_h,
                    font_store: Arc::clone(font_store),
                });
                self.gpu_recovering = false;
                self.gpu_recover_after = None;
            } else if self.gpu_policy == GpuBackendPolicy::Shared {
                // `Shared` stills never pay cold acquisition: without a warm
                // device this frame is a CPU frame, with the same fail-loudly
                // verdict the still path has always had.
                return Ok(GpuRender::Unavailable);
            } else if self.gpu_recovery_cooldown_active() {
                // Device-loss recovery failed recently: stay CPU this frame
                // instead of paying another failed acquisition every frame.
                return Ok(GpuRender::Unavailable);
            } else if !self.gpu_init_attempted || self.gpu_recovering {
                // First-frame init (the `!attempted` arm — attempted flips
                // true below before the build, so a failed first init never
                // retries), or a device-loss recovery attempt: the cooldown
                // gate above already throttled the retry cadence.
                // One-time, first-frame cold initialization. Deliberately
                // lazy: a context that renders once never owns a device, and
                // a context that never renders never pays the (hundreds of
                // ms) adapter/device acquisition.
                //
                // Single-flight through the shared slot when one exists: a
                // concurrent warm worker (or another context's first frame)
                // may already own the build, in which case this frame JOINS
                // it and receives the same shared device instead of paying a
                // second acquisition and racing to publish. Contexts without
                // a shared slot (tests, one-shot harnesses) initialize
                // directly, exactly as before.
                if self.gpu_recovering {
                    // Attempt bookkeeping for the recovery path: the cooldown
                    // test (and the field log) reads this to prove a failed
                    // recovery retries at cooldown cadence, not per frame.
                    self.gpu_recovery_attempts += 1;
                }
                self.gpu_init_attempted = true;
                let t0 = Instant::now();
                let device = match self.shared_device.clone() {
                    Some(shared) => shared.get_or_init_blocking(|| {
                        RenderPipeline::with_backend_blocking(raster_w, raster_h, None).gpu_device()
                    }),
                    None => {
                        RenderPipeline::with_backend_blocking(raster_w, raster_h, None).gpu_device()
                    }
                };
                self.gpu_init_us = Some(t0.elapsed().as_micros() as u64);
                if let Some(device) = device {
                    // The device is already published set-if-empty by
                    // `get_or_init_blocking` (or owned outright when there is
                    // no shared slot): build the sized pipeline around it.
                    // Seat the snapshot fonts at construction: the reseat
                    // check below compares by pointer, so without this the
                    // first snapshot's frames would render with default
                    // fonts on both the GPU text path and the CPU fallback.
                    let mut pipeline = RenderPipeline::with_device(raster_w, raster_h, device);
                    pipeline.set_font_store(Arc::clone(font_store));
                    pipeline.set_matte_provider(self.matte_provider.clone());
                    pipeline.set_readback_enabled(self.readback_enabled);
                    self.gpu = Some(GpuPreviewSlot {
                        pipeline,
                        raster_w,
                        raster_h,
                        font_store: Arc::clone(font_store),
                    });
                    // Recovery succeeded: a replacement device is live, so
                    // clear the cooldown and let healthy-device behaviour
                    // resume from here.
                    self.gpu_recovering = false;
                    self.gpu_recover_after = None;
                } else if self.gpu_recovering {
                    // A recovery rebuild failed (no adapter to replace a lost
                    // device with). Arm the cooldown so the next attempt is
                    // at most one per `GPU_RECOVERY_COOLDOWN` instead of one
                    // per frame. A FIRST-frame failure does NOT enter
                    // recovery — `gpu_init_attempted` stays true and the
                    // session stays CPU exactly as before this integration.
                    self.gpu_recover_after = Some(Instant::now() + GPU_RECOVERY_COOLDOWN);
                }
                // No adapter: `self.gpu` stays `None` with `gpu_init_attempted`
                // set, so the session stays on CPU without retrying every frame.
            }
        }
        // Device-loss recovery boundary, checked every frame the slot
        // exists. wgpu's lost callback (see `GpuDevice::new`) is the signal;
        // when it fires, everything built from that device — pipelines,
        // readback buffers, held media textures — is invalid and must never
        // render again. Retire the whole slot, remove the lost device from
        // the shared slot (so stills and the next rebuild cannot clone it),
        // and let THIS frame fall through to the CPU renderer below. The
        // next frame re-enters the lazy-init path above as if uninitialized
        // (warm-reuse first, then a cold acquisition through the existing
        // single-flight primitive). The loss itself is logged by the device
        // callback, the shared-slot retirement by `retire_if_lost`, and the
        // resulting GPU→CPU path flip by the shell's backend transition line.
        if self
            .gpu
            .as_ref()
            .is_some_and(|slot| slot.pipeline.gpu_device_lost())
        {
            let lost_generation = self.gpu.as_ref().map(|slot| slot.pipeline.gpu_device_generation());
            if let Some(shared) = &self.shared_device {
                shared.retire_if_lost();
            }
            self.gpu = None;
            self.gpu_init_attempted = false;
            self.gpu_recovering = true;
            eprintln!(
                "[GPU] preview device lost mid-session: lost_generation={lost_generation:?} recovery_attempts={}",
                self.gpu_recovery_attempts
            );
            return Ok(GpuRender::Unavailable);
        }
        let Some(slot) = self.gpu.as_mut() else {
            return Ok(GpuRender::Unavailable);
        };
        // Raster size and fonts move with the quality governor and the
        // snapshot; both are reseated in place. The device — the expensive
        // part — is initialized exactly once.
        if slot.raster_w != raster_w || slot.raster_h != raster_h {
            slot.pipeline.set_size(raster_w, raster_h);
            slot.raster_w = raster_w;
            slot.raster_h = raster_h;
        }
        if !Arc::ptr_eq(&slot.font_store, font_store) {
            slot.pipeline.set_font_store(Arc::clone(font_store));
            slot.font_store = Arc::clone(font_store);
        }
        slot.pipeline.set_live_nonblocking(live_nonblocking);
        slot.pipeline.set_live_tick(live_tick);
        slot.pipeline.set_readback_enabled(self.readback_enabled);
        if cancel.load(Ordering::Acquire) {
            return Ok(GpuRender::Cancelled);
        }
        // Sub-stage wall time of the raster pass only: the one-time init above
        // is reported separately (`gpu_init_elapsed_us`) so it cannot masquerade
        // as a steady-state frame cost in the percentile window.
        let t0 = Instant::now();
        let outcome = slot
            .pipeline
            .render_frame_cancellable(frame, providers, cancel);
        stages.raster_us = t0.elapsed().as_micros() as u64;
        match outcome? {
            None => Ok(GpuRender::Cancelled),
            Some((rendered, raster, backend)) => {
                stages.raster = raster;
                stages.backend = match backend {
                    RenderBackend::Gpu => PreviewBackend::Gpu,
                    RenderBackend::Cpu => PreviewBackend::Cpu,
                };
                Ok(GpuRender::Frame(rendered))
            }
        }
    }

    /// [`render_preview_cancellable_with_state`] with the engine and renderer
    /// reused across calls. Same stages, same pixels, same cancellation
    /// points — only the construction moves out of the per-frame path.
    #[allow(clippy::too_many_arguments)]
    pub fn render_preview_cancellable_with_state(
        &mut self,
        state: &ProjectState,
        fps: f64,
        time_ms: f64,
        width: u32,
        height: u32,
        providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>,
        font_store: &Arc<FontStore>,
        cancel: &Arc<AtomicBool>,
        raster_scale: f64,
    ) -> anyhow::Result<Option<(RenderedFrame, SceneStageTimings)>> {
        use std::sync::atomic::Ordering;

        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        let mut stages = SceneStageTimings::default();
        // Correlated live tick (Task 1): note the worker's per-tick counter
        // on every provider before any fetch, so worker, graph, Media node,
        // and decoder logs name the same tick. Atomic stores only —
        // negligible next to a frame render. Renderer-side forwarding happens
        // below next to the live-flag seating (both renderers may be created
        // lazily there). Stills (tick 0, never set) keep clean logs.
        if self.live_nonblocking {
            let tick = self.live_tick;
            for provider in providers.values() {
                provider.note_live_tick(tick);
            }
        }
        // The TRANSPORT frame index, fanned out to every provider (live AND
        // still). A provider-side log line then names the same frame the
        // shell's lines do — the join that makes "was the frame produced?"
        // and "was it presented?" answerable from ONE log.
        {
            let frame_index = self.frame_index;
            for provider in providers.values() {
                provider.note_frame_index(frame_index);
            }
        }
        // `project_to_state_us` stays 0 by construction: that work moved to
        // snapshot-build time (a non-zero reading here would mean the hoist
        // was undone).
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        let full_w = state.width.max(1);
        let full_h = state.height.max(1);
        // The INTERNAL raster target. At scale 1.0 this is the project canvas
        // (the historical behaviour); at 0.5 the renderer does ~1/4 of the pixel
        // work and the transport downsample below is usually skipped entirely.
        let (raster_w, raster_h) = raster_size(full_w, full_h, raster_scale);
        stages.internal_width = raster_w;
        stages.internal_height = raster_h;
        let ctx = monitor_frame_context(full_w, full_h, fps, time_ms, font_store);
        let engine = self.engine.get_or_insert_with(EvaluationEngine::new);
        engine.set_cancel_flag(Arc::clone(cancel));
        let t0 = Instant::now();
        let Some(mut frame) = engine.evaluate_cancellable(state, &ctx) else {
            return Ok(None);
        };
        stages.eval_us = t0.elapsed().as_micros() as u64;
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        // Project space → raster space, BEFORE the renderer allocates its canvas.
        // The renderer then works exactly as before, only smaller.
        ner_evaluation::raster_scale::apply_raster_scale(&mut frame, raster_scale);
        // Decode warming (live only): note the frames this scene will need
        // NEXT, and any source entering its dead tail, so the background
        // warmer thread can decode them while the render loop stays free.
        // Runs before the render so the requests are issued even for a frame
        // that ends up superseded — the work is useful regardless.
        if let Some(warm) = self.warm_sink.as_ref() {
            if !cancel.load(Ordering::Acquire) {
                for (key, time) in decode_warm_targets(&frame, state, providers, time_ms, fps) {
                    warm.push(&key, time);
                }
            }
        }
        // GPU route first (live-preview policy only): the SAME evaluated frame
        // the CPU renderer below would consume, handed to the existing
        // GPU-capable `RenderPipeline`. The pipeline is initialized once, on
        // this frame, and reseated — never rebuilt — when the raster size or
        // the snapshot fonts change. Policy disabled, no adapter, or an
        // executor error all fall through to the CPU renderer, which is
        // byte-for-byte the pre-integration path.
        let live = self.live_nonblocking;
        let live_tick = self.live_tick;
        let matte_provider = self.matte_provider.clone();
        if let Some(slot) = self.gpu.as_mut() {
            slot.pipeline.set_live_nonblocking(live);
            slot.pipeline.set_live_tick(live_tick);
        }
        let rendered = match self.render_on_gpu(
            &frame,
            providers,
            font_store,
            cancel,
            raster_w,
            raster_h,
            &mut stages,
        )? {
            GpuRender::Frame(rendered) => rendered,
            GpuRender::Cancelled => return Ok(None),
            GpuRender::Unavailable => {
                let renderer = match self.renderer.as_mut() {
                    Some(renderer) if self.raster_w == raster_w && self.raster_h == raster_h => {
                        renderer
                    }
                    _ => {
                        self.renderer = Some(TimelineRenderer::new(raster_w, raster_h));
                        self.raster_w = raster_w;
                        self.raster_h = raster_h;
                        self.renderer.as_mut().expect("renderer just created")
                    }
                };
                renderer.set_font_store(Arc::clone(font_store));
                renderer.set_cancel_flag(Arc::clone(cancel));
                renderer.set_matte_provider(matte_provider);
                renderer.set_live_nonblocking(live);
                renderer.set_live_tick(live_tick);
                let t0 = Instant::now();
                let (rendered, raster) = match renderer.render_frame_timed(&frame, providers) {
                    Ok(output) => output,
                    Err(error) => {
                        return if error.is::<PreviewRenderCancelled>() {
                            Ok(None)
                        } else {
                            Err(error)
                        };
                    }
                };
                stages.raster_us = t0.elapsed().as_micros() as u64;
                stages.raster = raster;
                stages.backend = PreviewBackend::Cpu;
                rendered
            }
        };
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        if (width, height) == (raster_w, raster_h) || width == 0 || height == 0 {
            return Ok(Some((rendered, stages)));
        }
        if rendered.texture.is_some() {
            // GPU-backed frame: direct native preview presentation handles arbitrary display/monitor
            // scaling on the GPU via bilinear shader sampling. Never attempt CPU downsampling when
            // zero-readback GPU presentation is active (rendered.rgba is empty).
            return Ok(Some((rendered, stages)));
        }
        let t0 = Instant::now();
        let Some(scaled) =
            scale_rgba_cancellable(&rendered.rgba, raster_w, raster_h, width, height, cancel)?
        else {
            return Ok(None);
        };
        stages.scale_us = t0.elapsed().as_micros() as u64;
        Ok(Some((scaled, stages)))
    }

    /// Drain the last render's primary-frame fetch failures (clears the
    /// record). Empty when no renderer has materialized yet or the last
    /// frame fetched cleanly. Drains BOTH the CPU renderer and the GPU
    /// slot's pipeline, so a still that rendered on the GPU fails loudly on
    /// missing media exactly like a CPU still does. The still path drains
    /// this after every successful render and fails loudly on
    /// provider-present failures; the worker never drains (its
    /// hold-last-frame policy is unchanged).
    pub fn take_fetch_failures(&mut self) -> Vec<FrameFetchFailure> {
        let mut failures = self
            .renderer
            .as_mut()
            .map(|renderer| renderer.take_fetch_failures())
            .unwrap_or_default();
        if let Some(slot) = self.gpu.as_mut() {
            failures.extend(slot.pipeline.take_fetch_failures());
        }
        failures
    }

    /// Enable/disable live non-blocking frame acquisition for this context.
    /// The live worker sets this true once; paused stills never set it, so
    /// exact-position renders keep blocking behavior.
    pub fn set_live_nonblocking(&mut self, live: bool) {
        self.live_nonblocking = live;
    }

    /// Install (`Some`) or clear (`None`) the matte provider for this context.
    ///
    /// Both renderers get it immediately, and every later lazily-created
    /// renderer or GPU pipeline picks it up from this field — so the shell can
    /// call it once per matte-staging event, before the renderers exist, and
    /// never has to re-seat it. Pointer identity decides nothing here: a new
    /// provider (a freshly staged version of a matte set) replaces the old one
    /// even when the type is the same.
    pub fn set_matte_provider(
        &mut self,
        provider: Option<Arc<dyn ner_mask_intel::MatteFrameProvider>>,
    ) {
        if let Some(renderer) = self.renderer.as_mut() {
            renderer.set_matte_provider(provider.clone());
        }
        if let Some(slot) = self.gpu.as_mut() {
            slot.pipeline.set_matte_provider(provider.clone());
        }
        self.matte_provider = provider;
    }

    /// Store the render worker's per-tick counter for correlated fetch
    /// logging (Task 1). The worker sets this every tick; the value fans
    /// out to both renderers and every provider on the next render.
    pub fn set_live_tick(&mut self, tick: u64) {
        self.live_tick = tick;
    }

    /// Store the TRANSPORT frame index of the frame being rendered.
    ///
    /// The provider-side log lines (a peek miss, a tail resolution, a prime)
    /// carry it, so a decoder line and the shell's line for the same frame can
    /// be read as ONE story. The worker tick counter is a different number and
    /// cannot be joined with the shell's `frame=` lines — which is why the
    /// decoder's lines and the renderer's lines could never be correlated.
    pub fn set_frame_index(&mut self, frame_index: u64) {
        self.frame_index = frame_index;
    }

    /// Install the decode-warm sink. Only the live worker installs one: the
    /// warmer thread decodes off the render loop, which is exactly what a
    /// paused one-shot still must not have (it wants the exact frame NOW).
    pub fn set_warm_sink(&mut self, sink: Arc<WarmRequestQueue>) {
        self.warm_sink = Some(sink);
    }

    /// Drain this frame's live-underrun count from both renderers (clears).
    pub fn take_live_underruns(&mut self) -> u64 {
        let cpu = self
            .renderer
            .as_mut()
            .map(|renderer| renderer.take_live_underruns())
            .unwrap_or(0);
        let gpu = self
            .gpu
            .as_mut()
            .map(|slot| slot.pipeline.take_live_underruns())
            .unwrap_or(0);
        cpu + gpu
    }
}
