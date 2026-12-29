use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use ner_decoder::FrameProvider;
use ner_evaluation::types::{transition_requires_cpu_renderer, ClipType, EvaluatedFrame};
use ner_gpu::GpuFetchFailureReason;
use ner_protocol::rendering_profile::RenderingProfile;
use ner_render_graph::builder::RenderGraphBuilder;
use ner_render_graph::types::WorkingFormat;

use crate::{
    FrameFetchFailure, FrameFetchFailureReason, RasterStageTimings, RenderedFrame, TimelineRenderer,
};

use ner_forensic::StageKind;

fn diag_enabled() -> bool {
    std::env::var("EXPORT_DIAG")
        .map(|v| v == "1")
        .unwrap_or(false)
}

fn should_log_frame(frame_idx: u64) -> bool {
    frame_idx == 0 || frame_idx % 15 == 0
}

fn gpu_failure_reason(reason: GpuFetchFailureReason) -> FrameFetchFailureReason {
    match reason {
        GpuFetchFailureReason::ProviderNotFound => FrameFetchFailureReason::NoProvider,
        GpuFetchFailureReason::DecodeFailed => FrameFetchFailureReason::DecodeError,
        GpuFetchFailureReason::Cancelled => FrameFetchFailureReason::Cancelled,
        // A frame that arrived with the wrong shape or a broken byte count is
        // a genuine provider fault, exactly like a decode error: it must fail
        // the frame loudly instead of being published as pixels.
        GpuFetchFailureReason::InvalidFrame => FrameFetchFailureReason::DecodeError,
    }
}

/// One warm GPU device shared by preview contexts, with single-flight
/// initialization.
///
/// `None` means "no warm device": not yet initialized, or initialization
/// failed (callers fall back to CPU and never retry through this handle).
/// Cloning the contained device shares the SAME underlying wgpu device — it
/// never creates a second one — so a context that finds it set skips the
/// hundreds-of-milliseconds acquisition entirely.
///
/// Concurrent warm kicks and cold first-frames rendezvous on the claim/wait
/// protocol below instead of each paying acquisition and racing to publish:
/// exactly one initializer runs, every waiter receives the same shared
/// result. A set-if-empty publish alone could prevent two DEVICES from being
/// published but never the duplicate 2–3 s initializations themselves (three
/// warm starts in the 15 Oct capture).
///
/// Locking never blocks on I/O except inside [`SharedGpuDevice::wait_for_warm`]
/// / [`SharedGpuDevice::get_or_init_blocking`], which park on a [`Condvar`]
/// (never on device acquisition) while one designated initializer builds
/// outside the lock. Plain `get`/`publish` holders only clone-or-store the
/// handle.
#[derive(Clone, Default)]
pub struct SharedGpuDevice {
    inner: Arc<SharedGpuDeviceInner>,
}

#[derive(Default)]
struct SharedGpuDeviceInner {
    slot: Mutex<Option<ner_gpu::GpuDevice>>,
    /// True while one initializer owns the build. Waiters park on `cvar`
    /// until it flips back; a waiter that observes it false with an empty
    /// slot claims the build itself (self-heals a died-without-finishing
    /// owner instead of hanging).
    warming: Mutex<bool>,
    cvar: Condvar,
}

/// How long one waiter parks per round while another build owns the init.
/// Slices (not one shot to a deadline) so a lost wake costs one slice, and
/// the whole wait stays bounded by the caller's patience below.
const WARM_WAIT_SLICE: Duration = Duration::from_millis(100);
/// Upper bound for joining an in-progress warm build. Ten times the slowest
/// observed cold init (~3 s): a genuine build always finishes inside it, a
/// wedged owner stops blocking the playback loop at it.
const WARM_WAIT_BUDGET: Duration = Duration::from_secs(30);

impl SharedGpuDevice {
    /// Clone the warm device without ever initializing (`None` = not warm
    /// yet). Never blocks on I/O.
    pub fn get(&self) -> Option<ner_gpu::GpuDevice> {
        self.inner
            .slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// True when a warm device is already published. A poisoned slot reads as
    /// filled (conservative): sharing is best-effort, and a warm must never
    /// be rebuilt over a lock-reporting disagreement.
    pub fn is_warm(&self) -> bool {
        self.inner
            .slot
            .lock()
            .map(|slot| slot.is_some())
            .unwrap_or(true)
    }

    /// Set-if-empty publish (best-effort sharing). Returns true when this
    /// call published; false when the slot already held a device (the
    /// loser's device drops here — exactly one device survives per process).
    pub fn publish(&self, device: ner_gpu::GpuDevice) -> bool {
        let mut slot = self
            .inner
            .slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if slot.is_none() {
            *slot = Some(device);
            true
        } else {
            // The loser's drop would otherwise log as a device loss.
            device.mark_expected_drop();
            false
        }
    }

    /// Claim the single warm build. True = the caller now owns the init and
    /// must run it, then call [`SharedGpuDevice::finish_warm`] (success or
    /// failure — waiters are woken either way). False = the slot is already
    /// warm or another build owns it; the caller must not initialize.
    pub fn try_claim_warm(&self) -> bool {
        // Slot check runs under the warming lock (order warming → slot,
        // everywhere) so observe-and-claim is one critical section: two
        // concurrent claims cannot both see "free".
        let mut warming = self
            .inner
            .warming
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if *warming {
            return false;
        }
        let filled = self
            .inner
            .slot
            .lock()
            .map(|slot| slot.is_some())
            .unwrap_or(true);
        if filled {
            return false;
        }
        *warming = true;
        true
    }

    /// Release a claim from [`SharedGpuDevice::try_claim_warm`] and wake all
    /// waiters. Always call after claiming, even when the build failed, so a
    /// failed warm never parks the next first-frame behind a stale claim.
    pub fn finish_warm(&self) {
        *self
            .inner
            .warming
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = false;
        self.inner.cvar.notify_all();
    }

    /// Park until an in-progress warm finishes (or the budget expires), then
    /// return whatever is published. Never initializes. `None` on timeout or
    /// when the build published nothing (no adapter) — the caller stays CPU.
    pub fn wait_for_warm(&self) -> Option<ner_gpu::GpuDevice> {
        let budget = std::time::Instant::now() + WARM_WAIT_BUDGET;
        let mut warming = self
            .inner
            .warming
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        loop {
            if let Some(device) = self
                .inner
                .slot
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .clone()
            {
                return Some(device);
            }
            if !*warming {
                return None;
            }
            if std::time::Instant::now() >= budget {
                return None;
            }
            let (guard, _) = self
                .inner
                .cvar
                .wait_timeout(warming, WARM_WAIT_SLICE)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            warming = guard;
        }
    }

    /// Single-flight get-or-init: a warm slot clones immediately; a build in
    /// flight is joined (same shared result, zero extra acquisition);
    /// otherwise THIS caller becomes the initializer — `init` runs OUTSIDE
    /// the lock, its result publishes set-if-empty, waiters wake, and the
    /// shared slot's content returns. `init` runs at most once across all
    /// concurrent callers.
    pub fn get_or_init_blocking(
        &self,
        init: impl FnOnce() -> Option<ner_gpu::GpuDevice>,
    ) -> Option<ner_gpu::GpuDevice> {
        if let Some(device) = self.get() {
            return Some(device);
        }
        {
            let mut warming = self
                .inner
                .warming
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if !*warming {
                if let Some(device) = self
                    .inner
                    .slot
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .clone()
                {
                    return Some(device);
                }
                *warming = true;
            } else {
                // Another build owns it: join it instead of initializing.
                drop(warming);
                return self.wait_for_warm();
            }
        }
        // Owner path: build outside the lock, then publish + release + wake.
        let device = init();
        if let Some(ref ready) = device {
            self.publish(ready.clone());
        }
        self.finish_warm();
        self.get()
    }

    /// Remove the shared device when wgpu has reported it lost. Returns true
    /// when a lost device was removed, leaving the slot empty so a later
    /// warm or recovery rebuild can publish a replacement (publication is
    /// set-if-empty, so a healthy device is never overwritten and a
    /// concurrent build is unaffected). A healthy slot — or an empty or
    /// poisoned one — is never touched and reads false.
    pub fn retire_if_lost(&self) -> bool {
        let mut slot = self
            .inner
            .slot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match slot.as_ref() {
            Some(device) if device.is_lost() => {
                *slot = None;
                tracing::warn!(
                    target: "native_preview",
                    "[NATIVE-PREVIEW][GPU] shared device lost: slot retired, playback falls back to CPU until a replacement device is acquired"
                );
                true
            }
            _ => false,
        }
    }
}

/// Backend selection: GPU (wgpu) when available, CPU (software) fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    Gpu,
    Cpu,
}

impl Backend {
    /// Stable log spelling (`path=cpu` / `path=gpu`).
    pub fn as_str(&self) -> &'static str {
        match self {
            Backend::Gpu => "gpu",
            Backend::Cpu => "cpu",
        }
    }
}

/// Whether the CPU compositor must produce this frame because of a transition.
///
/// An adopted (FilmCraft) transition can have a donor CPU kernel and no WGSL
/// shader (`CPU_ONLY_TRANSITION_KINDS`). The evaluator stamps `transition_kind`
/// only on the frames inside a transition's window, so testing it per frame
/// keeps just that window — typically 15-30 frames — on the CPU renderer
/// instead of the whole timeline. Without this, a single 0.5 s adopted
/// transition put a multi-minute export entirely on the CPU backend.
fn cpu_only_transition_in_frame(evaluated: &EvaluatedFrame) -> bool {
    evaluated.clips.iter().any(|clip| {
        clip.visible
            && clip
                .transition_kind
                .as_deref()
                .is_some_and(transition_requires_cpu_renderer)
    })
}

/// A CPU-only effect (temporal or text burn-in) is visible on this frame.
///
/// The GPU executor has no single-sample shader for these kinds. Routing just
/// their frames through the CPU compositor keeps the rest of a mixed project
/// on the GPU; forcing whole-session CPU would cost every frame.
fn cpu_only_effect_in_frame(evaluated: &EvaluatedFrame) -> bool {
    evaluated.clips.iter().any(|clip| {
        clip.visible
            && clip
                .effects
                .iter()
                .any(|fx| ner_protocol::effect_backends::is_gpu_unsupported_effect(&fx.kind))
    })
}

/// Time Interpolation blends two decoded source frames before compositing.
/// The GPU media executor decodes one frame per media node, so any frame with
/// a non-sampling mode routes to the CPU compositor — the same mechanism used
/// for CPU-only transitions.
fn time_interpolation_requires_cpu(evaluated: &EvaluatedFrame) -> bool {
    evaluated.clips.iter().any(|clip| {
        clip.visible
            && clip.media.as_ref().is_some_and(|media| {
                media.time_interpolation != ner_evaluation::types::TimeInterpolation::FrameSampling
            })
    })
}

/// The adopted FilmCraft Input LUT transform exists only in the CPU Lumetri
/// path: the WGSL executor has no LUT stage and would silently ignore it. Route
/// frames with an active Input LUT to the CPU compositor instead of letting
/// GPU and CPU exports disagree. Unsupported legacy slots resolve to identity
/// in `ner_color::builtin`, so they do not force a CPU frame.
fn input_lut_requires_cpu(evaluated: &EvaluatedFrame) -> bool {
    evaluated.clips.iter().any(|clip| {
        clip.visible
            && clip.effects.iter().any(|fx| {
                fx.params.lumetri_input_lut > 0.5
                    && ner_color::builtin::input_lut_color_space(
                        fx.params.lumetri_input_lut as u32,
                    )
                    .is_some()
            })
    })
}

/// Legacy Frame Blend % cross-fades a neighbour source frame. The RGBA8 GPU
/// executor decodes one frame per media node, so frames with a non-zero blend
/// route to the CPU compositor (which applies `temporal_neighbour`). The FP16
/// executor blends the neighbour canonical frame natively.
fn frame_blend_requires_cpu(evaluated: &EvaluatedFrame) -> bool {
    evaluated.clips.iter().any(|clip| {
        clip.visible
            && clip.media.as_ref().is_some_and(|media| {
                media.time_interpolation == ner_evaluation::types::TimeInterpolation::FrameSampling
                    && media.frame_blend > 0.0
            })
    })
}

/// Why this frame carries a feature the RGBA8 GPU executor cannot render.
///
/// The legacy RGBA8 profile routes such frames to the CPU compositor. The
/// FP16 quality profile rejects the unsupported ones explicitly instead of
/// rendering a different picture or silently downgrading to CPU; temporal
/// blending is implemented natively by the FP16 executor and is therefore not
/// in `fp16_unsupported_feature_in_frame`.
fn cpu_only_feature_in_frame(evaluated: &EvaluatedFrame) -> Option<&'static str> {
    if cpu_only_transition_in_frame(evaluated) {
        Some("CPU-only transition")
    } else if cpu_only_effect_in_frame(evaluated) {
        Some("CPU-only effect")
    } else if time_interpolation_requires_cpu(evaluated) {
        Some("time interpolation")
    } else if frame_blend_requires_cpu(evaluated) {
        Some("frame blend")
    } else if input_lut_requires_cpu(evaluated) {
        Some("input LUT")
    } else {
        None
    }
}

/// Why this frame carries a feature the FP16 quality profile cannot render
/// (if any). The FP16 profile has no CPU fallback, so these are rejected
/// explicitly before any graph is built or executed.
///
/// Temporal blending (Time Interpolation and legacy Frame Blend %) is NOT
/// listed here: the FP16 executor blends the neighbour canonical frame in
/// linear premultiplied working space (`RenderNode::Media::temporal_blend`).
fn fp16_unsupported_feature_in_frame(evaluated: &EvaluatedFrame) -> Option<&'static str> {
    if cpu_only_transition_in_frame(evaluated) {
        Some("CPU-only transition")
    } else if cpu_only_effect_in_frame(evaluated) {
        Some("CPU-only effect")
    } else if input_lut_requires_cpu(evaluated) {
        Some("input LUT")
    } else {
        None
    }
}

/// Attach evaluated temporal neighbour blends to the graph's Media nodes for
/// the FP16 quality profile. The graph builder is provider-agnostic; source
/// frame rate (needed for neighbour selection) lives on the provider, so the
/// attachment happens here where both are available. Uses the same
/// `temporal_neighbour` helper as the CPU temporal pre-pass, so CPU and FP16
/// blend the same neighbour at the same weight.
fn attach_temporal_blends(
    graph: &mut ner_render_graph::types::RenderGraph,
    evaluated: &EvaluatedFrame,
    providers: &HashMap<String, Arc<dyn FrameProvider>>,
) {
    use ner_render_graph::types::{MediaTemporalBlend, RenderNode};
    for node in &mut graph.nodes {
        let RenderNode::Media {
            provider_key,
            local_time_ms,
            temporal_blend,
            ..
        } = node
        else {
            continue;
        };
        let Some(media) = evaluated
            .clips
            .iter()
            .filter_map(|clip| clip.media.as_ref())
            .find(|media| {
                media.local_time_ms.to_bits() == local_time_ms.to_bits()
                    && media.provider_key.as_str() == provider_key.as_str()
            })
        else {
            continue;
        };
        let source_fps = providers
            .get(&media.provider_key)
            .or_else(|| providers.get(&media.src))
            .map(|provider| provider.fps())
            .filter(|fps| *fps > 0.0)
            .unwrap_or(30.0);
        if let Some((neighbour_time_ms, weight)) =
            crate::timeline::effects::temporal_neighbour(media, source_fps)
        {
            *temporal_blend = Some(MediaTemporalBlend {
                neighbour_time_ms,
                weight,
            });
        }
    }
}

/// RenderPipeline: GPU-first, CPU-fallback render orchestrator.
///
/// At initialization, attempts to create a wgpu device. If successful,
/// future frames render via the GPU. Otherwise the CPU TimelineRenderer
/// is used as a fallback.
///
/// Accepts an optional `Backend` preference. When `prefer_backend` is
/// `Some(Backend::Cpu)` the GPU is never initialized regardless of
/// adapter availability — use this when preflight determines the GPU
/// executor cannot support the required project features.
pub struct RenderPipeline {
    width: u32,
    height: u32,
    gpu: Option<ner_gpu::RenderGraphExecutor>,
    cpu: TimelineRenderer,
    backend: Backend,
    /// Fonts installed via [`RenderPipeline::set_font_store`], retained so a
    /// later [`RenderPipeline::set_size`] can rebuild the CPU fallback without
    /// silently reverting to the default font set.
    font_store: Option<Arc<crate::FontStore>>,
    /// Matte provider installed via [`RenderPipeline::set_matte_provider`],
    /// retained so [`RenderPipeline::set_size`] keeps the CPU fallback wired.
    matte_provider: Option<Arc<dyn ner_mask_intel::MatteFrameProvider>>,
    /// Cooperative cancel for callers that render on behalf of a superseded
    /// request (the native preview). `None` — export and the harnesses — never
    /// cancels, so their behaviour is unchanged.
    cancel: Option<Arc<AtomicBool>>,
    /// Which backend produced the pixels of the LAST `render_frame*` call.
    ///
    /// This is the only trustworthy evidence of GPU execution: `backend()`
    /// says what was *initialized*, this says what *rendered*. The GPU can
    /// fail per frame and fall back to the CPU renderer inside `render_frame`,
    /// which would otherwise still be reported as a GPU frame.
    last_backend: Backend,
    /// Source → owning-clip index of the LAST rendered frame, rebuilt on
    /// every `render_frame_timed` from the evaluated clips. The GPU executor
    /// reports failures keyed by provider `src`; this map restores the
    /// `clip_id` the still fail-loudly verdict needs without the executor
    /// having to know about timeline clips.
    last_src_clips: Vec<(String, String)>,
    /// Whether THIS pipeline records the per-frame performance samples.
    ///
    /// The desktop shell records them itself — it has the queue and delivery
    /// stages the renderer cannot see — so it claims the producer role at
    /// startup and the renderer stays quiet. In the EXPORT runtime there is
    /// no shell, so the renderer claims the role and the bake is measured by
    /// the same schema the preview uses.
    perf_producer: bool,
    /// Whether GPU execution reads back rendered textures to CPU `rgba: Vec<u8>`.
    /// True by default (for export/encoding). False for direct GPU presentation (native preview).
    readback_enabled: bool,
    /// Authoritative rendering profile for this pipeline. Fixed at
    /// construction: graph working format, GPU execution path and
    /// `RenderedFrame` metadata are all derived from it, never from separate
    /// per-subsystem format settings.
    profile: RenderingProfile,
}

impl RenderPipeline {
    /// Create a new pipeline, attempting GPU initialization.
    /// Falls back to CPU if no GPU adapter is available or init fails.
    ///
    /// When `prefer_backend` is `Some(Backend::Cpu)`, the GPU is
    /// unconditionally skipped — use this when preflight has determined
    /// that the GPU executor lacks support for required features.
    pub async fn new(width: u32, height: u32) -> Self {
        Self::with_backend(width, height, None).await
    }

    /// Create a new pipeline with an explicit backend preference.
    ///
    /// * `None` — auto-detect (GPU preferred, CPU fallback on failure).
    /// * `Some(Backend::Gpu)` — require GPU; fail if unavailable.
    /// * `Some(Backend::Cpu)` — skip GPU unconditionally.
    pub async fn with_backend(width: u32, height: u32, prefer_backend: Option<Backend>) -> Self {
        match Self::with_backend_profile(
            width,
            height,
            prefer_backend,
            RenderingProfile::Rgba8Fast,
        )
        .await
        {
            Ok(pipeline) => pipeline,
            Err(error) => {
                // The default profile construction is infallible; if that
                // ever changes, preserve the historical CPU fallback.
                tracing::error!(
                    "[PIPELINE] default profile initialization failed: {error:#} — using CPU renderer"
                );
                Self::cpu_pipeline(width, height)
            }
        }
    }

    /// Fallible profile-aware construction. `Rgba8Fast` keeps the historical
    /// behaviour (GPU preferred, CPU fallback). `Rgba16FloatQuality` requires
    /// a GPU whose adapter actually supports the FP16 working format and
    /// fails explicitly otherwise — it never downgrades to RGBA8 or CPU.
    pub async fn with_backend_profile(
        width: u32,
        height: u32,
        prefer_backend: Option<Backend>,
        profile: RenderingProfile,
    ) -> Result<Self> {
        let force_cpu = matches!(prefer_backend, Some(Backend::Cpu));

        if force_cpu {
            if profile.is_quality() {
                anyhow::bail!(
                    "rendering profile '{}' requires the GPU renderer, but the backend was forced to CPU",
                    profile
                );
            }
            tracing::info!("[PIPELINE] Backend forced to CPU by preflight — GPU skipped");
            return Ok(Self::cpu_pipeline(width, height));
        }

        match ner_gpu::GpuDevice::new().await {
            Ok(Some(gpu_device)) => {
                tracing::info!(
                    "[PIPELINE] GPU initialized: {} ({:?})",
                    gpu_device.adapter_info.name,
                    gpu_device.adapter_info.device_type,
                );
                let executor = ner_gpu::RenderGraphExecutor::new(gpu_device);
                Self::gpu_pipeline(width, height, executor, profile)
            }
            Ok(None) => {
                if profile.is_quality() {
                    anyhow::bail!(
                        "rendering profile '{}' requires a GPU adapter, but none is available",
                        profile
                    );
                }
                tracing::info!("[PIPELINE] No GPU adapter — using CPU renderer");
                Ok(Self::cpu_pipeline(width, height))
            }
            Err(e) => {
                if profile.is_quality() {
                    anyhow::bail!(
                        "rendering profile '{}' requires a GPU device, but initialization failed: {e:?}",
                        profile
                    );
                }
                tracing::warn!("[PIPELINE] GPU init failed: {:?} — using CPU renderer", e);
                Ok(Self::cpu_pipeline(width, height))
            }
        }
    }

    /// CPU-only pipeline for the default profile (no adapter or CPU forced).
    fn cpu_pipeline(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            gpu: None,
            cpu: TimelineRenderer::new(width, height),
            backend: Backend::Cpu,
            font_store: None,
            matte_provider: None,
            cancel: None,
            last_backend: Backend::Cpu,
            last_src_clips: Vec::new(),
            // The renderer is the sample producer only when nothing
            // else claimed the role first (the desktop shell does,
            // because it owns the queue and delivery stages).
            perf_producer: ner_protocol::perf::perf().claim_producer(),
            readback_enabled: true,
            profile: RenderingProfile::Rgba8Fast,
        }
    }

    /// GPU pipeline around a ready executor, validating the profile's
    /// working-format capability against the actual adapter.
    fn gpu_pipeline(
        width: u32,
        height: u32,
        executor: ner_gpu::RenderGraphExecutor,
        profile: RenderingProfile,
    ) -> Result<Self> {
        let format = WorkingFormat::from_profile(profile);
        if format == WorkingFormat::Rgba16FloatLinear {
            executor
                .check_working_format_support(wgpu::TextureFormat::Rgba16Float)
                .map_err(|e| {
                    anyhow::anyhow!("rendering profile '{}' is not supported: {e:#}", profile)
                })?;
        }
        Ok(Self {
            width,
            height,
            gpu: Some(executor),
            cpu: TimelineRenderer::new(width, height),
            backend: Backend::Gpu,
            font_store: None,
            matte_provider: None,
            cancel: None,
            last_backend: Backend::Gpu,
            last_src_clips: Vec::new(),
            // The renderer is the sample producer only when nothing
            // else claimed the role first (the desktop shell does,
            // because it owns the queue and delivery stages).
            perf_producer: ner_protocol::perf::perf().claim_producer(),
            readback_enabled: true,
            profile,
        })
    }

    /// Synchronous [`RenderPipeline::with_backend`] for callers that are not
    /// inside an async runtime — the native preview's render worker is a plain
    /// `std::thread` and its render entry point is synchronous.
    ///
    /// Only wgpu adapter/device acquisition is async, and those futures are
    /// woken by wgpu's own dispatch thread rather than by any reactor, so a
    /// park/unpark waker on the calling thread drives them to completion (see
    /// [`block_on`]). Same result, same fallbacks, no runtime required.
    pub fn with_backend_blocking(width: u32, height: u32, prefer_backend: Option<Backend>) -> Self {
        block_on(Self::with_backend(width, height, prefer_backend))
    }

    /// Fallible, profile-aware synchronous constructor.
    pub fn with_backend_profile_blocking(
        width: u32,
        height: u32,
        prefer_backend: Option<Backend>,
        profile: RenderingProfile,
    ) -> Result<Self> {
        block_on(Self::with_backend_profile(
            width,
            height,
            prefer_backend,
            profile,
        ))
    }

    /// Build a GPU pipeline around an ALREADY-INITIALIZED device (typically
    /// cloned out of a [`SharedGpuDevice`]).
    ///
    /// Fully synchronous: no adapter probe, no acquisition wait, no failure
    /// mode beyond what per-frame execution already handles. The caller must
    /// still seat fonts/cancel flags as usual. Prefer this over
    /// `with_backend_blocking` wherever a warm device exists — it is the same
    /// GPU path with the one-time cost removed.
    pub fn with_device(width: u32, height: u32, device: ner_gpu::GpuDevice) -> Self {
        match Self::with_device_profile(width, height, device, RenderingProfile::Rgba8Fast) {
            Ok(pipeline) => pipeline,
            Err(error) => {
                // The default profile construction is infallible; preserve a
                // CPU fallback only if that ever changes.
                tracing::error!(
                    "[PIPELINE] default profile device attachment failed: {error:#} — using CPU renderer"
                );
                Self::cpu_pipeline(width, height)
            }
        }
    }

    /// Build a GPU pipeline around an existing device with an explicit
    /// profile. `Rgba16FloatQuality` validates the adapter's FP16 working
    /// format capability and fails explicitly when unsupported.
    pub fn with_device_profile(
        width: u32,
        height: u32,
        device: ner_gpu::GpuDevice,
        profile: RenderingProfile,
    ) -> Result<Self> {
        tracing::info!(
            "[PIPELINE] GPU attached (shared warm device): {} ({:?})",
            device.adapter_info.name,
            device.adapter_info.device_type,
        );
        let executor = ner_gpu::RenderGraphExecutor::new(device);
        Self::gpu_pipeline(width, height, executor, profile)
    }

    /// Authoritative rendering profile of this pipeline.
    pub fn profile(&self) -> RenderingProfile {
        self.profile
    }

    /// Explicit, documented RGBA8 boundary for preview presentation.
    ///
    /// The preview presenter is qualified for `Rgba8UnormSrgb` textures only.
    /// A `Rgba16FloatQuality` frame is converted here: its GPU texture goes
    /// through the executor's `convert_fp16_for_preview` pass and its CPU
    /// bytes through the canonical `to_rgba8_srgb_straight` conversion. The
    /// returned frame is [`RenderingProfile::Rgba8Fast`]; an RGBA8 frame is
    /// returned unchanged (cloned). Callers that need the FP16 frame keep the
    /// original.
    pub fn preview_boundary_rgba8(&mut self, frame: &RenderedFrame) -> Result<RenderedFrame> {
        if !frame.profile.is_quality() {
            return Ok(frame.clone());
        }
        let mut converted = RenderedFrame {
            width: frame.width,
            height: frame.height,
            rgba: Vec::new(),
            profile: RenderingProfile::Rgba8Fast,
            texture: None,
            before_texture: None,
            device_generation: frame.device_generation,
        };
        if let Some(texture) = frame.texture.as_ref() {
            let gpu = self.gpu.as_mut().context(
                "preview presentation boundary requires the GPU executor that produced the FP16 texture",
            )?;
            converted.texture = Some(gpu.convert_fp16_for_preview(texture)?);
            converted.device_generation = Some(gpu.device.generation());
        }
        if !frame.rgba.is_empty() {
            let canonical = crate::frame::rendered_frame_to_canonical(frame)?;
            converted.rgba = canonical.to_rgba8_srgb_straight()?.data;
        }
        Ok(converted)
    }

    /// Convert a GPU-only FP16 working frame at the encoder's RGBA8 input
    /// boundary, then read back only the four-byte delivery pixels. The
    /// production RGBA8 path keeps its existing readback and byte output.
    pub fn export_boundary_rgba8(&mut self, frame: &RenderedFrame) -> Result<RenderedFrame> {
        anyhow::ensure!(frame.profile.is_quality(), "export GPU boundary requires an FP16 frame");
        anyhow::ensure!(frame.rgba.is_empty(), "export GPU boundary requires a GPU-only working frame");
        anyhow::ensure!(
            frame.device_generation == self.gpu.as_ref().map(|gpu| gpu.device.generation()),
            "export GPU boundary requires the device that rendered the frame"
        );
        let mut delivered = self.preview_boundary_rgba8(frame)?;
        let texture = delivered.texture.as_ref().context("FP16 export conversion produced no RGBA8 texture")?;
        let gpu = self.gpu.as_ref().context("FP16 export conversion lost its GPU executor")?;
        delivered.rgba = gpu.readback_rgba8_delivery(texture, delivered.width, delivered.height)?;
        delivered.texture = None;
        delivered.device_generation = None;
        Ok(delivered)
    }

    pub fn set_readback_enabled(&mut self, enabled: bool) {
        self.readback_enabled = enabled;
    }

    pub fn is_readback_enabled(&self) -> bool {
        self.readback_enabled
    }

    /// A handle to this pipeline's GPU device, for publishing into a
    /// [`SharedGpuDevice`] after a successful cold initialization. The clone
    /// shares the same underlying device; `None` when this pipeline is CPU.
    pub fn gpu_device(&self) -> Option<ner_gpu::GpuDevice> {
        self.gpu.as_ref().map(|gpu| gpu.device.clone())
    }

    /// Whether wgpu has reported THIS pipeline's device lost. The recovery
    /// boundary in the preview context polls this every frame and retires
    /// the whole pipeline (device, pipelines, held media) when it reads
    /// true — a lost wgpu device can never render again. False when the
    /// pipeline is CPU-only or the device is healthy.
    pub fn gpu_device_lost(&self) -> bool {
        self.gpu.as_ref().is_some_and(|gpu| gpu.is_device_lost())
    }

    /// Process-unique identity of this pipeline's device (None when the
    /// pipeline is CPU-only). Used by the recovery boundary to attribute a
    /// mid-session loss to a specific device generation.
    pub fn gpu_device_generation(&self) -> Option<u64> {
        self.gpu.as_ref().map(|gpu| gpu.device.generation())
    }

    /// Best-effort base-pipeline warm-up: executes one background-only frame
    /// so the GPU composite/output pipelines, shaders, and readback compile
    /// OFF the Play-critical path. Returns the precompile wall time, or
    /// `None` when this pipeline is CPU or the warm frame failed (the device
    /// itself is still warm — only the shader precompile is skipped).
    ///
    /// Effect/transition pipelines still compile on first use: they need real
    /// media graphs, which do not exist yet at project-prepare time. The base
    /// pipelines are what every first frame pays, so they are what moves here.
    pub fn warm_pipelines(&mut self) -> Option<std::time::Duration> {
        if self.gpu.is_none() {
            return None;
        }
        tracing::info!(
            target: "native_preview",
            "[WARM] precompile start — background-only frame (not the preview frame); media nodes are not expected here",
        );
        let t0 = std::time::Instant::now();
        let empty = EvaluatedFrame::default();
        let providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
        match self.render_frame(&empty, &providers) {
            Ok(_) => {
                let elapsed = t0.elapsed();
                tracing::info!(
                    target: "native_preview",
                    elapsed_ms = elapsed.as_millis() as u64,
                    "[WARM] precompile done (device and base pipelines warm; the SolidColor graph logged above is this precompile, not the user-visible frame)",
                );
                Some(elapsed)
            }
            Err(e) => {
                tracing::warn!(
                    target: "native_preview",
                    "[WARM] precompile failed: {e:#}",
                );
                None
            }
        }
    }

    pub fn backend(&self) -> Backend {
        self.backend
    }

    pub fn has_gpu(&self) -> bool {
        self.gpu.is_some()
    }

    /// Backend that produced the most recent frame (see the field docs): the
    /// GPU when the executor actually rendered it, the CPU renderer when there
    /// is no adapter or the executor fell back for that frame.
    pub fn last_backend(&self) -> Backend {
        self.last_backend
    }

    /// Owning clip for a provider `src` from the last rendered frame. Empty
    /// when the `src` belonged to no evaluated clip (defensive: a failure
    /// record still carries `src` + `node_id` + time + reason, which is
    /// actionable).
    ///
    /// BEST-EFFORT ONLY: keyed by `src`, so when two clips share a source this
    /// returns the FIRST clip carrying that src — not necessarily the node that
    /// failed. [`FrameFetchFailure::node_id`] is the decisive identity in that
    /// case; this is kept for the common (single-owner) case and for clip-level
    /// reporting.
    fn clip_for_src(&self, src: &str) -> String {
        self.last_src_clips
            .iter()
            .find_map(|(known_src, clip_id)| (known_src.as_str() == src).then(|| clip_id.clone()))
            .unwrap_or_default()
    }

    /// Drain the last frame's primary-fetch failures from BOTH renderers and
    /// return them as the shared failure type (clears both records).
    ///
    /// This is what unblocks GPU stills: the executor holds last-good media
    /// instead of failing loudly, so without this conversion a GPU frame with
    /// missing media would publish held/stale pixels as valid and no caller
    /// could tell. Converted records carry the same `clip_id`/`src`/time
    /// contract as the CPU renderer's, so the still verdict treats GPU and
    /// CPU frames identically. A fetch both renderers attempted (GPU fails,
    /// CPU fallback retries) is reported once.
    /// Drop every held "last good" media texture.
    ///
    /// The hold replays the previous frame when a live fetch misses. That is
    /// only correct within ONE session and ONE device: after a project change
    /// the held frame is foreign, and after a device change it belongs to a
    /// dead device. The export runtime creates a fresh pipeline per job, so
    /// the hold never crosses a session boundary there; this is the explicit
    /// hook for a pipeline that outlives one.
    pub fn invalidate_held_media(&mut self) {
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.invalidate_held_media();
        }
    }

    pub fn take_fetch_failures(&mut self) -> Vec<FrameFetchFailure> {
        // Drain the executor first and collect eagerly: the conversion below
        // borrows `self` for the clip index while the CPU drain needs `&mut`,
        // so neither drain may stay lazy across the other.
        let raw_gpu = self
            .gpu
            .as_mut()
            .map(|gpu| gpu.take_fetch_failures())
            .unwrap_or_default();
        let gpu_failures: Vec<FrameFetchFailure> = raw_gpu
            .into_iter()
            .map(|failure| {
                let reason = gpu_failure_reason(failure.reason);
                let clip_id = self.clip_for_src(&failure.src);
                FrameFetchFailure {
                    clip_id,
                    node_id: failure.node_id,
                    src: failure.src,
                    local_time_ms: failure.local_time_ms,
                    reason,
                }
            })
            .collect();
        let cpu_failures = self.cpu.take_fetch_failures();
        let mut seen = std::collections::HashSet::new();
        gpu_failures
            .into_iter()
            .chain(cpu_failures)
            .filter(|failure| {
                let reason = match failure.reason {
                    FrameFetchFailureReason::NoProvider => 0u8,
                    FrameFetchFailureReason::DecodeError => 1u8,
                    FrameFetchFailureReason::SizeMismatch => 2u8,
                    FrameFetchFailureReason::Cancelled => 3u8,
                };
                seen.insert((
                    failure.node_id.clone(),
                    failure.src.clone(),
                    failure.local_time_ms.to_bits(),
                    reason,
                ))
            })
            .collect()
    }

    /// Resize the pipeline's output geometry without touching the GPU device.
    ///
    /// The pipeline is identified by (width, height) only at graph-build time
    /// and in the CPU fallback, so a raster-size change (preview quality
    /// governor, monitor size) re-seats those instead of re-initializing wgpu —
    /// which is exactly the "initialize once, reuse" requirement of the
    /// preview: the expensive object is the device, not the size.
    pub fn set_size(&mut self, width: u32, height: u32) {
        if self.width == width && self.height == height {
            return;
        }
        self.width = width;
        self.height = height;
        let mut cpu = TimelineRenderer::new(width, height);
        if let Some(font_store) = self.font_store.clone() {
            cpu = cpu.with_font_store(font_store);
        }
        if let Some(provider) = self.matte_provider.clone() {
            cpu.set_matte_provider(Some(provider));
        }
        if let Some(cancel) = self.cancel.clone() {
            cpu = cpu.with_cancel_flag(cancel);
        }
        self.cpu = cpu;
    }

    /// Current output geometry.
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Attach cooperative cancellation for this pipeline's CPU fallback, its
    /// own stage boundaries, and (through the provider registry the preview
    /// installs the same flag into) the decodes the GPU executor performs.
    pub fn set_cancel_flag(&mut self, cancel: Arc<AtomicBool>) {
        self.cpu.set_cancel_flag(Arc::clone(&cancel));
        self.cancel = Some(cancel);
    }

    /// Enable/disable live non-blocking frame acquisition on both the CPU
    /// fallback and the GPU executor. The live worker sets this true; paused
    /// stills and export leave it false for exact-frame behavior.
    pub fn set_live_nonblocking(&mut self, live: bool) {
        self.cpu.set_live_nonblocking(live);
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.live_nonblocking = live;
        }
    }

    /// Store the render worker's per-tick counter on both renderers for
    /// correlated fetch logging (Task 1).
    pub fn set_live_tick(&mut self, tick: u64) {
        self.cpu.set_live_tick(tick);
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.set_live_tick(tick);
        }
    }

    /// Drain this frame's live-underrun count from both renderers (clears).
    pub fn take_live_underruns(&mut self) -> u64 {
        let cpu = self.cpu.take_live_underruns();
        let gpu = self
            .gpu
            .as_mut()
            .map(|g| g.take_live_underruns())
            .unwrap_or(0);
        cpu + gpu
    }

    fn is_cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(|cancel| cancel.load(Ordering::Acquire))
    }

    /// Swap the font store on a live pipeline (snapshot fonts changed): the
    /// CPU fallback and the executor's text rasterizer both take the new set,
    /// and it is retained so [`RenderPipeline::set_size`] cannot drop it.
    pub fn set_font_store(&mut self, font_store: Arc<crate::FontStore>) {
        self.cpu.set_font_store(font_store.clone());
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.set_font_store(font_store.clone());
        }
        self.font_store = Some(font_store);
    }

    pub fn with_font_store(mut self, font_store: std::sync::Arc<crate::FontStore>) -> Self {
        self.set_font_store(font_store);
        self
    }

    /// Attach the matte provider to BOTH backends. Sharing one provider
    /// instance is what makes CPU and GPU resolve identical matte frames.
    pub fn set_matte_provider(
        &mut self,
        provider: Option<Arc<dyn ner_mask_intel::MatteFrameProvider>>,
    ) {
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.set_matte_provider(provider.clone());
        }
        self.cpu.set_matte_provider(provider.clone());
        self.matte_provider = provider;
    }

    /// Build the exact RenderGraph this pipeline would render for an evaluated
    /// frame, using the pipeline's configured canvas geometry. Diagnostic-only:
    /// never rendered, so the CPU/GPU path and the executor are untouched.
    ///
    /// Returns the typed build error when the frame cannot be built honestly
    /// (a BETWEEN transition without its partner, an unknown kind).
    pub fn graph_for(
        &self,
        evaluated: &EvaluatedFrame,
    ) -> Result<ner_render_graph::types::RenderGraph, ner_render_graph::types::RenderGraphBuildError>
    {
        RenderGraphBuilder::build_with_format(
            evaluated,
            self.width,
            self.height,
            [0.0, 0.0, 0.0, 1.0], // black background
            WorkingFormat::from_profile(self.profile),
        )
    }

    /// Render a single evaluated frame.
    ///
    /// GPU path: builds a RenderGraph → executes via wgpu → reads back RGBA bytes.
    /// CPU fallback: renders via TimelineRenderer (existing software path).
    pub fn render_frame(
        &mut self,
        evaluated: &EvaluatedFrame,
        providers: &HashMap<String, Arc<dyn FrameProvider>>,
    ) -> Result<RenderedFrame> {
        self.render_frame_timed(evaluated, providers)
            .map(|(rendered, _, _)| rendered)
    }

    /// Cancellation-aware [`RenderPipeline::render_frame_timed`] for callers
    /// rendering on behalf of a request that can be superseded mid-frame (the
    /// native preview's scrub / seek / transport generations).
    ///
    /// `Ok(None)` means the request was superseded: the flag was observed set
    /// either before the frame started or after it finished, and whatever was
    /// produced was dropped instead of returned — an older render can never
    /// overwrite a newer frame. The flag is also seated on the CPU fallback and
    /// on the provider registry's decodes, so a deep in-frame wait stops at its
    /// next stage boundary rather than running to completion.
    pub fn render_frame_cancellable(
        &mut self,
        evaluated: &EvaluatedFrame,
        providers: &HashMap<String, Arc<dyn FrameProvider>>,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Option<(RenderedFrame, RasterStageTimings, Backend)>> {
        self.set_cancel_flag(Arc::clone(cancel));
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        let result = self.render_frame_timed(evaluated, providers);
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        result.map(|output| Some(output))
    }

    /// [`RenderPipeline::render_frame`] additionally reporting the raster
    /// sub-stage timings and the backend that ACTUALLY produced this frame.
    ///
    /// The distinction matters for verification: `backend()` is what was
    /// initialized at construction, `last_backend()`/the third return value is
    /// what rendered — an executor that failed for this frame and fell back to
    /// its CPU renderer reports `Cpu`, so a `path=gpu` log line is evidence of
    /// GPU execution rather than of adapter detection.
    pub fn render_frame_timed(
        &mut self,
        evaluated: &EvaluatedFrame,
        providers: &HashMap<String, Arc<dyn FrameProvider>>,
    ) -> Result<(RenderedFrame, RasterStageTimings, Backend)> {
        let frame_idx = evaluated.frame_index;
        let log_timing = frame_idx == 0 || frame_idx % 15 == 0;
        // Filled by the GPU path (the executor reports no sub-stages of its
        // own); overwritten wholesale by the CPU fallback with real numbers.
        let mut gpu_timings = RasterStageTimings::default();
        // Refresh the source→clip index every frame: the executor's failure
        // records arrive keyed by provider `src`, and the evaluated clips are
        // what maps them back to timeline identity for the fail-loudly
        // verdict. Rebuilt per frame so a snapshot/effect change can never
        // attribute a failure to a clip from an older evaluation.
        self.last_src_clips = evaluated
            .clips
            .iter()
            .filter_map(|clip| {
                clip.media
                    .as_ref()
                    .map(|media| (media.src.clone(), clip.clip_id.clone()))
            })
            .collect();

        // SUBSYSTEM PROBE: Renderer ENTER (frame 0 only)
        if frame_idx == 0 {
            tracing::info!("[DIAG] frame=0 RENDERER ENTER");
        }

        let mut result: Option<RenderedFrame> = None;

        // Forensic: canonical + renderer input stages — serialized canonical
        // word projections and the exact EvaluatedTypography handed to the
        // rasterizers, per text/caption clip.
        if let Some(f) = ner_forensic::forensic() {
            if f.should_capture(evaluated.frame_index) {
                for clip in evaluated.clips.iter().filter(|c| c.typography.is_some()) {
                    if let Some(typo) = &clip.typography {
                        if let Some(canonical_words) = &typo.canonical_words {
                            if let Ok(json) = serde_json::to_value(serde_json::json!({
                                "clipId": clip.clip_id,
                                "canonicalWords": canonical_words,
                            })) {
                                f.record_json(
                                    "canonical",
                                    StageKind::Canonical,
                                    evaluated.frame_index,
                                    &clip.clip_id,
                                    json,
                                );
                            }
                        }
                        if let Ok(json) = serde_json::to_value(typo) {
                            f.record_json(
                                "renderer_input",
                                StageKind::RendererInput,
                                evaluated.frame_index,
                                &clip.clip_id,
                                json,
                            );
                        }
                    }
                }
            }
        }

        // A superseded request skips the GPU submission outright: queued wgpu
        // work cannot be recalled, so not queueing more of it is the cheapest
        // cancellation available here. Everything below still runs through the
        // CPU fallback, which re-checks the same flag and returns the
        // cancellation error.
        let cancelled = self.is_cancelled();
        // Several features are rasterised by the CPU compositor only in the
        // legacy RGBA8 profile: a transition with a donor CPU kernel but no
        // WGSL shader (see `cpu_only_transition_in_frame`), Time Interpolation
        // and Frame Blend % (two-frame blends the RGBA8 GPU executor does not
        // express) and the FilmCraft Input LUT (no WGSL LUT stage). The RGBA8
        // profile routes THIS frame there rather than to the executor, which
        // would substitute cross-dissolve or ignore the blend. The FP16
        // quality profile has no CPU fallback: features it cannot render are
        // rejected before any graph is built or executed, while temporal
        // blending is implemented natively in the FP16 executor.
        if self.profile.is_quality() {
            if let Some(reason) = fp16_unsupported_feature_in_frame(evaluated) {
                anyhow::bail!(
                    "rendering profile '{}' does not support {reason} (unsupported component: {reason})",
                    self.profile
                );
            }
            if self.gpu.is_none() {
                anyhow::bail!(
                    "rendering profile '{}' requires the GPU renderer, but this pipeline has no GPU executor",
                    self.profile
                );
            }
        }
        let cpu_only_features =
            !self.profile.is_quality() && cpu_only_feature_in_frame(evaluated).is_some();
        if let Some(gpu) = self
            .gpu
            .as_mut()
            .filter(|_| !cancelled && !cpu_only_features)
        {
            // GPU path
            let t_graph = std::time::Instant::now();
            // Scene background from the evaluator ([u8;4] sRGB bytes); falls
            // back to opaque black for legacy frames without one. The executor
            // seeds its composite accumulator with this color.
            let bg = evaluated.background_color.unwrap_or([0, 0, 0, 255]);
            let graph_background: [f32; 4] = [
                bg[0] as f32 / 255.0,
                bg[1] as f32 / 255.0,
                bg[2] as f32 / 255.0,
                bg[3] as f32 / 255.0,
            ];
            // A frame that cannot be built honestly (a BETWEEN transition
            // without its partner, an unknown transition kind) is an ERROR,
            // not a cross-dissolve and not a panic. The caller holds its
            // last complete frame and reports the problem.
            let mut graph = match RenderGraphBuilder::build_with_format(
                evaluated,
                self.width,
                self.height,
                graph_background,
                WorkingFormat::from_profile(self.profile),
            ) {
                Ok(graph) => graph,
                Err(e) => {
                    if self.profile.is_quality() {
                        anyhow::bail!(
                            "rendering profile '{}' cannot build the render graph: {e}",
                            self.profile
                        );
                    }
                    tracing::error!("[RENDER_PIPELINE] cannot build the render graph: {e}");
                    // Fall through to the CPU renderer, which evaluates the
                    // same frame without a graph. If it cannot either, its
                    // own error propagates.
                    self.last_backend = Backend::Cpu;
                    let t_cpu = std::time::Instant::now();
                    let result = self.cpu.render_frame_timed(evaluated, providers);
                    if log_timing {
                        tracing::info!(
                            "[PIPELINE_TIMING] frame={} backend=CPU render_ms={}",
                            frame_idx,
                            t_cpu.elapsed().as_millis(),
                        );
                    }
                    return result.map(|(rendered, timings)| (rendered, timings, Backend::Cpu));
                }
            };
            if self.profile.is_quality() {
                attach_temporal_blends(&mut graph, evaluated, providers);
            }
            let graph_build_us = t_graph.elapsed().as_micros() as u64;
            // Clip coverage for the black-frame signal, computed exactly like
            // the CPU renderer's: `evaluated` = every clip the evaluator
            // produced, `visible` = the painted ones (audio stays audible and
            // is never counted — an audio-only frame would otherwise
            // false-positive every frame). `rendered_clips` is stamped only if
            // the executor actually runs the graph below.
            gpu_timings.evaluated_clips = evaluated.clips.len() as u32;
            gpu_timings.visible_clips = evaluated
                .clips
                .iter()
                .filter(|c| c.visible && !matches!(c.clip_type, ClipType::Audio))
                .count() as u32;
            {
                let mut media_inputs = 0u32;
                let kinds: Vec<&str> = graph
                    .nodes
                    .iter()
                    .map(|n| match n {
                        ner_render_graph::types::RenderNode::SolidColor { .. } => "SolidColor",
                        ner_render_graph::types::RenderNode::Transform { .. } => "Transform",
                        ner_render_graph::types::RenderNode::Composite { .. } => "Composite",
                        ner_render_graph::types::RenderNode::EffectStack { .. } => "EffectStack",
                        ner_render_graph::types::RenderNode::Output { .. } => "Output",
                        ner_render_graph::types::RenderNode::Text { .. } => "Text",
                        ner_render_graph::types::RenderNode::Media { .. } => {
                            media_inputs += 1;
                            "Media"
                        }
                        _ => "Other",
                    })
                    .collect();
                tracing::info!(
                    "[GRAPH_BUILT] nodes={:?} output={} media_inputs={media_inputs}",
                    kinds,
                    graph.output_node
                );
            }

            // Forensic: RenderNode stage (serialized RenderGraph)
            if let Some(f) = ner_forensic::forensic() {
                if f.should_capture(evaluated.frame_index) {
                    if let Ok(json) = serde_json::to_value(&graph) {
                        f.record_json(
                            "rendernode",
                            StageKind::RenderNode,
                            evaluated.frame_index,
                            "",
                            json,
                        );
                    }
                }
            }

            // Stage 7: RenderGraph Dump (diag)
            if diag_enabled() && should_log_frame(evaluated.frame_index) {
                use ner_render_graph::types::RenderNode;
                let node_map: HashMap<&str, &RenderNode> =
                    graph.nodes.iter().map(|n| (n.node_id(), n)).collect();

                // Topological order for display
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
                        } => vec![&input_a.node_id, &input_b.node_id],
                        RenderNode::Composite { layers, .. } => {
                            layers.iter().map(|l| l.input.node_id.as_str()).collect()
                        }
                        RenderNode::Adjustment { input, .. } => vec![&input.node_id],
                        RenderNode::MaskNode { input, .. } => vec![&input.node_id],
                        RenderNode::Output { input, .. } => vec![&input.node_id],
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
                let mut sorted = Vec::new();
                let mut visited = std::collections::HashSet::new();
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

                let mut msg = format!(
                    "========== RENDER GRAPH ==========\nFrame {}\nNodes ({}) | Execution Order ({}):\n\n",
                    evaluated.frame_index, graph.nodes.len(), sorted.len(),
                );
                for (idx, &node_id) in sorted.iter().enumerate() {
                    if let Some(node) = node_map.get(node_id) {
                        let kind = match node {
                            RenderNode::Media { .. } => "Media",
                            RenderNode::Copy { .. } => "Copy",
                            RenderNode::SolidColor { .. } => "SolidColor",
                            RenderNode::Shape { .. } => "Shape",
                            RenderNode::Transform { .. } => "Transform",
                            RenderNode::Crop { .. } => "Crop",
                            RenderNode::EffectStack { .. } => "EffectStack",
                            RenderNode::Transition { .. } => "Transition",
                            RenderNode::Composite { .. } => "Composite",
                            RenderNode::Adjustment { .. } => "Adjustment",
                            RenderNode::MaskNode { .. } => "MaskNode",
                            RenderNode::GlobalGrading { .. } => "GlobalGrading",
                            RenderNode::Output { .. } => "Output",
                            RenderNode::Text { .. } => "Text",
                        };
                        msg.push_str(&format!("#{} {} [{}]\n", idx, node_id, kind));
                    }
                }
                msg.push_str(&format!("Execution Flow: {}\n", sorted.join(" → ")));
                msg.push_str("==================================");
                tracing::info!("{}", msg);
            }

            // Log diagnostic info for first frame
            if evaluated.frame_index == 0 {
                tracing::info!(
                    "[PIPELINE] GPU render: frame=0 nodes={} layers={}",
                    graph.nodes.len(),
                    graph
                        .nodes
                        .iter()
                        .filter(|n| matches!(
                            n,
                            ner_render_graph::types::RenderNode::Composite { .. }
                        ))
                        .count(),
                );
            }

            let t_render = std::time::Instant::now();
            match gpu.execute_with_textures(&graph, providers, evaluated.frame_index, 0, self.readback_enabled) {
                Ok((maybe_rgba, output_texture, before_texture)) => {
                    let render_us = t_render.elapsed().as_micros() as u64;
                    let render_ms = render_us / 1000;
                    if log_timing {
                        tracing::info!(
                            "[PIPELINE_TIMING] frame={} graph_build_ms={} gpu_execute_ms={} backend=GPU readback={}",
                            frame_idx, graph_build_us / 1000, render_ms, self.readback_enabled,
                        );
                    }
                    let rgba = maybe_rgba.unwrap_or_default();
                    if evaluated.frame_index == 0 {
                        tracing::info!(
                            "[PIPELINE] GPU render OK: frame=0 size={}x{} rgba_bytes={} has_tex=true",
                            self.width,
                            self.height,
                            rgba.len()
                        );
                        tracing::info!("[DIAG] frame=0 RENDERER EXIT backend=GPU");
                    }
                    // The graph executed end to end, so every visible layer
                    // reached the compositor — the executor substitutes
                    // last-good/blank textures itself and logs the failure on
                    // `[MEDIA_DECODE]`. That makes this the GPU equivalent of
                    // the CPU renderer's `rendered_count`.
                    gpu_timings.rendered_clips = gpu_timings.visible_clips;
                    // Per-kind node spans from the executor: without these the
                    // frame summary reports zeroed stages on the GPU path and
                    // a `decode=0.0` line can hide a hundreds-of-ms provider
                    // wait inside a Media node. Graph construction has no node
                    // of its own, so it joins the remainder.
                    let nodes = gpu.last_node_timings();
                    // Opt-in, bounded attribution for the live render investigation.
                    // The normal stage summary omits the executor's wall time.
                    if log_timing {
                        tracing::info!(
                            target: "octavius_render_perf",
                            frame = frame_idx,
                            graph_us = graph_build_us,
                            execute_us = render_us,
                            media_us = nodes.media_us,
                            fetch_us = nodes.media_fetch_us,
                            alloc_us = nodes.media_alloc_us,
                            upload_us = nodes.media_upload_us,
                            effects_us = nodes.effect_us,
                            transition_us = nodes.transition_us,
                            composite_us = nodes.composite_us,
                            grading_us = nodes.grading_us,
                            readback_us = nodes.readback_us,
                            other_us = nodes.other_us,
                            pipeline_builds = nodes.pipeline_builds,
                            readback = self.readback_enabled,
                            "gpu-render-attribution"
                        );
                    }
                    gpu_timings.media_fetch_us = nodes.media_us;
                    gpu_timings.convert_us = nodes.media_convert_us;
                    gpu_timings.submit_us = nodes.submit_us;
                    gpu_timings.alloc_us = nodes.media_alloc_us;
                    gpu_timings.upload_us = nodes.media_upload_us;
                    gpu_timings.fetch_only_us = nodes.media_fetch_us;
                    gpu_timings.effects_us = nodes.effect_us;
                    gpu_timings.transition_us = nodes.transition_us;
                    gpu_timings.composite_us = nodes.composite_us;
                    gpu_timings.grading_us = nodes.grading_us;
                    gpu_timings.readback_us = nodes.readback_us;
                    gpu_timings.graph_build_us = graph_build_us;
                    gpu_timings.other_us = nodes.other_us.saturating_add(graph_build_us);
                    // Into the shared performance ring, when this process has
                    // no other sample producer. The desktop shell claims the
                    // role first (it owns the queue and delivery stages), so
                    // there the shell records and this stays quiet; in the
                    // EXPORT runtime the renderer records the bake with the
                    // SAME schema the preview uses.
                    if self.perf_producer {
                        let total_us = nodes.media_us
                            + nodes.effect_us
                            + nodes.transition_us
                            + nodes.composite_us
                            + nodes.grading_us
                            + nodes.readback_us
                            + nodes.other_us;
                        let sample = ner_protocol::perf::FrameSampleBuilder::new()
                            .identity(evaluated.frame_index, 0, 0, 0, 0)
                            .sizes(self.width, self.height, self.width, self.height)
                            .stage("decode", nodes.media_us)
                            .stage("effect", nodes.effect_us)
                            .stage("transition", nodes.transition_us)
                            .stage("composite", nodes.composite_us)
                            .stage("grade", nodes.grading_us)
                            .stage("readback", nodes.readback_us)
                            .stage("gpu_execute", total_us)
                            .timing(total_us, 0)
                            .counts(gpu_timings.visible_clips, 0, 0, 0, 0)
                            .build();
                        ner_protocol::perf::perf().record(sample);
                    }
                    self.last_backend = Backend::Gpu;
                    result = Some(RenderedFrame {
                        width: self.width,
                        height: self.height,
                        rgba,
                        profile: self.profile,
                        device_generation: gpu.device.generation().into(),
                        texture: Some(output_texture),
                        before_texture,
                    });
                }
                Err(e) => {
                    if self.profile.is_quality() {
                        // No silent downgrade: the FP16 profile never falls
                        // back to RGBA8 or CPU. The error names the unsupported
                        // component / profile.
                        anyhow::bail!(
                            "rendering profile '{}' GPU execution failed: {e:#}",
                            self.profile
                        );
                    }
                    tracing::warn!(
                        "[PIPELINE] GPU render failed for frame {}: {:?} — falling back to CPU",
                        evaluated.frame_index,
                        e
                    );
                    // Fall through to CPU
                }
            }
        }

        // Forensic: GPU readback + CPU reference (cross-backend parity) + final frame
        if let Some(frame) = &result {
            if let Some(f) = ner_forensic::forensic() {
                if f.should_capture(evaluated.frame_index) {
                    if !frame.rgba.is_empty() {
                        f.record_rgba(
                            "gpu_readback",
                            StageKind::GpuReadback,
                            evaluated.frame_index,
                            "",
                            &frame.rgba,
                            frame.width,
                            frame.height,
                            None,
                        );
                    }
                    // CPU reference render of the same evaluated frame
                    if let Ok(cpu_ref) = self.cpu.render_frame(evaluated, providers) {
                        f.record_rgba(
                            "cpu_reference",
                            StageKind::Reference,
                            evaluated.frame_index,
                            "",
                            &cpu_ref.rgba,
                            cpu_ref.width,
                            cpu_ref.height,
                            None,
                        );
                    }
                }
            }
            let rendered = result.take().unwrap();
            if let Some(f) = ner_forensic::forensic() {
                if f.should_capture(evaluated.frame_index) {
                    if !rendered.rgba.is_empty() {
                        f.record_rgba(
                            "final_frame",
                            StageKind::FinalFrame,
                            evaluated.frame_index,
                            "",
                            &rendered.rgba,
                            rendered.width,
                            rendered.height,
                            None,
                        );
                    }
                }
            }
            return Ok((rendered, gpu_timings, Backend::Gpu));
        }

        // The FP16 quality profile has no CPU fallback: reaching here means
        // the GPU path was skipped (cancellation) or produced nothing. Fail
        // explicitly instead of returning RGBA8 CPU pixels under a quality
        // profile.
        if self.profile.is_quality() {
            anyhow::bail!(
                "rendering profile '{}' produced no GPU frame (the GPU path was skipped or cancelled)",
                self.profile
            );
        }

        // CPU fallback: no adapter, a per-frame executor failure, or a request
        // cancelled before submit. Same renderer the preview used before this
        // integration, with its real sub-stage timings.
        self.last_backend = Backend::Cpu;
        let t_cpu = std::time::Instant::now();
        let result = self.cpu.render_frame_timed(evaluated, providers);
        if log_timing {
            tracing::info!(
                "[PIPELINE_TIMING] frame={} backend=CPU render_ms={}",
                frame_idx,
                t_cpu.elapsed().as_millis(),
            );
        }
        if evaluated.frame_index == 0 {
            tracing::info!("[DIAG] frame=0 RENDERER EXIT backend=CPU");
        }
        if let Some(f) = ner_forensic::forensic() {
            if f.should_capture(evaluated.frame_index) {
                if let Ok((frame, _)) = &result {
                    f.record_rgba(
                        "final_frame",
                        StageKind::FinalFrame,
                        evaluated.frame_index,
                        "",
                        &frame.rgba,
                        frame.width,
                        frame.height,
                        None,
                    );
                }
            }
        }
        result.map(|(rendered, timings)| (rendered, timings, Backend::Cpu))
    }
}

/// Drive a future to completion on the current thread.
///
/// `RenderPipeline::with_backend` is async only because wgpu adapter/device
/// acquisition is; the callers that need a pipeline synchronously (the native
/// preview's render worker, a plain `std::thread`) have no runtime to await
/// it on. wgpu's futures are runtime-agnostic — they are woken by wgpu's own
/// dispatch thread, not by a reactor — so a park/unpark waker is sufficient and
/// no executor has to exist on this thread.
///
/// Re-polling on a timeout rather than parking indefinitely means a lost wake
/// costs at most one timeout instead of hanging the caller forever.
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::task::{Wake, Waker};
    use std::thread;
    use std::time::Duration;

    struct ThreadWake {
        thread: thread::Thread,
        woken: AtomicBool,
    }

    impl Wake for ThreadWake {
        fn wake(self: Arc<Self>) {
            self.wake_by_ref();
        }

        fn wake_by_ref(self: &Arc<Self>) {
            self.woken.store(true, Ordering::SeqCst);
            self.thread.unpark();
        }
    }

    let wake = Arc::new(ThreadWake {
        thread: thread::current(),
        woken: AtomicBool::new(false),
    });
    let waker = Waker::from(wake.clone());
    let mut context = std::task::Context::from_waker(&waker);
    let mut future = Box::pin(future);
    loop {
        match future.as_mut().poll(&mut context) {
            std::task::Poll::Ready(value) => return value,
            std::task::Poll::Pending => {
                if !wake.woken.swap(false, Ordering::SeqCst) {
                    thread::park_timeout(Duration::from_millis(50));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    #[test]
    fn gpu_cancellation_stays_distinct_from_real_decode_failure() {
        assert_eq!(
            gpu_failure_reason(GpuFetchFailureReason::Cancelled),
            FrameFetchFailureReason::Cancelled,
        );
        assert_eq!(
            gpu_failure_reason(GpuFetchFailureReason::DecodeFailed),
            FrameFetchFailureReason::DecodeError,
        );
    }

    #[test]
    fn shared_device_starts_cold_and_unclaimed() {
        let shared = SharedGpuDevice::default();
        assert!(!shared.is_warm());
        assert!(shared.get().is_none());
        // No claim outstanding: waiting returns immediately (no 30 s hang),
        // still with nothing published.
        assert!(shared.wait_for_warm().is_none());
    }

    #[test]
    fn concurrent_get_or_init_runs_the_build_exactly_once() {
        // Single-flight contract at the defining crate (no adapter needed:
        // the build reports "no device", which still must run exactly once
        // with every waiter receiving the same result).
        let shared = SharedGpuDevice::default();
        let runs = Arc::new(AtomicU64::new(0));
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let slot = shared.clone();
                let counter = Arc::clone(&runs);
                std::thread::spawn(move || {
                    slot.get_or_init_blocking(|| {
                        counter.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(100));
                        None
                    })
                })
            })
            .collect();
        for handle in handles {
            assert!(handle.join().expect("waiter panicked").is_none());
        }
        assert_eq!(
            runs.load(Ordering::SeqCst),
            1,
            "four concurrent builds must initialize exactly once"
        );
    }

    #[test]
    fn claim_release_allows_exactly_one_owner_then_a_retry() {
        let shared = SharedGpuDevice::default();
        assert!(shared.try_claim_warm());
        assert!(!shared.try_claim_warm());
        shared.finish_warm();
        assert!(shared.try_claim_warm());
        shared.finish_warm();
    }
}
