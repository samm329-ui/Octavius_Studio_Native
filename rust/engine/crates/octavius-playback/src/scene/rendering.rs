use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use ner_evaluation::EvaluationEngine;
use ner_renderer::{
    fonts::build_font_store, fonts::used_families_for, FontStore, RasterStageTimings,
    RenderedFrame, TimelineRenderer,
};

use octavius_core::model::Project;

use super::context::{PreviewBackend, PreviewRenderContext};
use super::projection::*;

/// Shared native font cache directory. Matches the plan: real downloaded font
/// bytes, never generated placeholders. Preview and export call the same
/// `ner_renderer::fonts::build_font_store` boundary.
pub fn font_cache_dir() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("OctaviusStudio").join("cache").join("fonts")
}

/// Render the program-monitor frame: evaluate then rasterize through
/// `ner-renderer` with an empty media-provider map (N12 owns providers;
/// provider-less media renders transparent, never fake). Fonts are loaded
/// through the canonical runtime store builder using the shared cache.
pub fn render_monitor(
    project: &Project,
    time_ms: f64,
    width: u32,
    height: u32,
) -> anyhow::Result<RenderedFrame> {
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    render_monitor_with_providers(project, time_ms, width, height, &providers)
}

/// Monitor render with explicit native media providers. Tests and (from N12)
/// the media pipeline supply real frame providers here; provider-less media is
/// skipped by the runtime rather than replaced with synthetic pixels.
pub fn render_monitor_with_providers(
    project: &Project,
    time_ms: f64,
    width: u32,
    height: u32,
    providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>,
) -> anyhow::Result<RenderedFrame> {
    let state = project_to_state(project);
    let full_w = state.width.max(1);
    let full_h = state.height.max(1);
    let used = used_families_for(&state.clips);
    let cache_dir = font_cache_dir();
    let font_store = std::sync::Arc::new(build_font_store(&state.fonts, &used, &cache_dir));
    let fps = scene_fps(project);
    let ctx = monitor_frame_context(full_w, full_h, fps, time_ms, &font_store);
    let frame = EvaluationEngine::new().evaluate(&state, &ctx);
    let rendered = TimelineRenderer::new(full_w, full_h)
        .with_font_store(font_store)
        .render_frame(&frame, providers)?;
    if (width, height) == (full_w, full_h) || width == 0 || height == 0 {
        return Ok(rendered);
    }
    Ok(scale_rgba(&rendered.rgba, full_w, full_h, width, height))
}

/// Per-stage wall times (microseconds) for one
/// [`render_monitor_with_cached_resources_timed`] call. Diagnostic only: lets
/// the preview pipeline attribute scene cost to project-state construction vs
/// evaluation vs rasterization vs scaling without changing any of them.
#[derive(Debug, Clone, Copy, Default)]
pub struct SceneStageTimings {
    /// Which renderer produced the raster: the CPU [`TimelineRenderer`] or the
    /// GPU [`RenderPipeline`]. Reported per frame as `path=cpu|gpu` so a claim
    /// of "the preview runs on the GPU" is checkable frame by frame — an
    /// adapter probe or an init log is not evidence that a given frame ran
    /// there.
    pub backend: PreviewBackend,
    /// Raster width actually allocated by the renderer. This can differ from
    /// the requested output width: the current renderer rasterizes the full
    /// sequence canvas and then downsamples to the preview size.
    pub internal_width: u32,
    /// Raster height actually allocated by the renderer.
    pub internal_height: u32,
    /// `project_to_state` (tracks/clips/effects/keyframes/fonts/background).
    pub project_to_state_us: u64,
    /// `EvaluationEngine::evaluate` (per-clip eval + transitions + z-sort).
    pub eval_us: u64,
    /// `TimelineRenderer::render_frame` (fetch + effects + compositing).
    pub raster_us: u64,
    /// `TimelineRenderer::render_frame` substage split (P2 instrumentation).
    pub raster: RasterStageTimings,
    /// `scale_rgba` monitor downscale (0 when sizes already match).
    pub scale_us: u64,
}

/// Monitor render that reuses a caller-owned font store.
///
/// Same pixels as [`render_monitor_with_providers`]; the only difference is
/// that the expensive `build_font_store` step is skipped. The preview
/// pipeline holds one `Arc<FontStore>` per render snapshot and calls this on
/// every frame, so per-frame font rebuilds (HTTP client construction, disk
/// cache reads, font parsing) do not recur during steady-state playback.
///
/// The caller must rebuild its font store when the project's font list or the
/// set of families referenced by text/caption clips changes; otherwise text
/// renders with stale typefaces.
pub fn render_monitor_with_cached_resources(
    project: &Project,
    time_ms: f64,
    width: u32,
    height: u32,
    providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>,
    font_store: &Arc<FontStore>,
) -> anyhow::Result<RenderedFrame> {
    render_monitor_with_cached_resources_timed(
        project, time_ms, width, height, providers, font_store,
    )
    .map(|(rendered, _)| rendered)
}

/// Monitor render that reuses a caller-owned font store and honors cooperative
/// cancellation.
///
/// The stage order and pixels match
/// [`render_monitor_with_cached_resources_timed`]. Cancellation is checked
/// after project-state construction, after evaluation, between raster stages,
/// and while downsampling. `Ok(None)` means the request was superseded; the
/// caller must drop the partial work and serve the newer request.
pub fn render_preview_cancellable(
    project: &Project,
    time_ms: f64,
    width: u32,
    height: u32,
    providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>,
    font_store: &Arc<FontStore>,
    cancel: &Arc<AtomicBool>,
) -> anyhow::Result<Option<(RenderedFrame, SceneStageTimings)>> {
    let t0 = Instant::now();
    let state = project_to_state(project);
    let project_to_state_us = t0.elapsed().as_micros() as u64;
    let fps = scene_fps(project);
    Ok(render_preview_cancellable_with_state(
        &state, fps, time_ms, width, height, providers, font_store, cancel,
        // Export always renders Full: quality scaling is a preview-only
        // concern and must never leak into exported pixels.
        1.0,
    )?
    .map(|(rendered, mut stages)| {
        // Report the cost on the path that actually pays it, so the
        // `render.scene.project-to-state` counter stays meaningful for the
        // callers that still convert per call (export, the test harnesses).
        stages.project_to_state_us = project_to_state_us;
        (rendered, stages)
    }))
}

/// Raster dimensions for a full-size canvas rendered at `scale`.
///
/// The live preview renders at Half (0.5) while transport is playing and Full
/// (1.0) when parked; export always uses 1.0. Shared here (rather than
/// computed separately in the shell) so the cache key, the renderer canvas
/// and the reported `internal_width/height` can never disagree about what
/// "Half" means.
pub fn raster_size(full_w: u32, full_h: u32, scale: f64) -> (u32, u32) {
    if !scale.is_finite() || scale <= 0.0 || (scale - 1.0).abs() < f64::EPSILON {
        return (full_w.max(1), full_h.max(1));
    }
    let raster_w = ((full_w.max(1) as f64 * scale).round() as u32).max(1);
    let raster_h = ((full_h.max(1) as f64 * scale).round() as u32).max(1);
    (raster_w, raster_h)
}

/// [`render_preview_cancellable`] with the project→state conversion hoisted out.
///
/// WHY THIS EXISTS
/// ---------------
/// `project_to_state` is a pure function of `Project`: it walks every track,
/// clip, effect, keyframe, mask and font and rebuilds the render contract. It
/// does not depend on `time_ms`, the size, or the providers. Calling it once
/// per rendered frame therefore redoes identical work 30-60 times a second for
/// a result that cannot have changed — the preview already holds the
/// `Arc<Project>` it would be derived from, in `RenderSnapshot`.
///
/// The preview path builds the state once per snapshot revision (see
/// `preview_pipeline::build_snapshot`, which already needed it to compute the
/// used font families) and calls this with the cached value. Callers that do
/// not hold a snapshot — export, the timing harnesses — keep using
/// [`render_preview_cancellable`] and still get a truthful
/// `project_to_state_us`.
///
/// `stages.project_to_state_us` is reported as `0` here on purpose: the work
/// moved to snapshot-build time and is accounted there. A non-zero reading on
/// this path would mean the hoist was undone.
///
/// `raster_scale` selects the INTERNAL raster resolution (1.0 = Full, 0.5 =
/// Half). The evaluator always emits project-space geometry; the frame is
/// remapped into raster space here, before the renderer sees it, so the
/// renderer needs no scale plumbing of its own. Export passes 1.0; the live
/// preview passes the run state's quality scale.
//
// Nine explicit params, unchanged: export, harnesses and tests call this
// directly, and bundling them into a struct would churn every caller for no
// pixel or performance gain.
#[allow(clippy::too_many_arguments)]
pub fn render_preview_cancellable_with_state(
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
    // One-shot callers (export, timing harnesses, tests): identical pixels to
    // the reused path via a throwaway context. The live worker owns a
    // persistent `PreviewRenderContext` instead.
    PreviewRenderContext::new().render_preview_cancellable_with_state(
        state,
        fps,
        time_ms,
        width,
        height,
        providers,
        font_store,
        cancel,
        raster_scale,
    )
}

/// Monitor render that reuses a caller-owned font store, additionally
/// reporting per-stage wall times.
///
/// Same pixels as [`render_monitor_with_cached_resources`]; the only
/// difference is the returned [`SceneStageTimings`]. The preview pipeline
/// holds one `Arc<FontStore>` per render snapshot and calls this on every
/// frame, so per-frame font rebuilds (HTTP client construction, disk cache
/// reads, font parsing) do not recur during steady-state playback.
///
/// The caller must rebuild its font store when the project's font list or the
/// set of families referenced by text/caption clips changes; otherwise text
/// renders with stale typefaces.
pub fn render_monitor_with_cached_resources_timed(
    project: &Project,
    time_ms: f64,
    width: u32,
    height: u32,
    providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>,
    font_store: &Arc<FontStore>,
) -> anyhow::Result<(RenderedFrame, SceneStageTimings)> {
    let cancel = Arc::new(AtomicBool::new(false));
    render_preview_cancellable(
        project, time_ms, width, height, providers, font_store, &cancel,
    )?
    .ok_or_else(|| anyhow::anyhow!("preview render unexpectedly observed cancellation"))
}

pub(crate) fn scale_rgba(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> RenderedFrame {
    let mut out = vec![0u8; (dw as usize).saturating_mul(dh as usize).saturating_mul(4)];
    let expected_src_len = (sw as usize).saturating_mul(sh as usize).saturating_mul(4);
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 || src.len() < expected_src_len {
        return RenderedFrame {
            width: dw,
            height: dh,
            rgba: out,
            texture: None,
            before_texture: None,
            device_generation: None,
        };
    }
    for y in 0..dh {
        let sy = ((y as u64 * sh as u64) / dh as u64).min(sh as u64 - 1) as usize;
        for x in 0..dw {
            let sx = ((x as u64 * sw as u64) / dw as u64).min(sw as u64 - 1) as usize;
            let si = (sy * sw as usize + sx) * 4;
            let di = ((y as usize * dw as usize) + x as usize) * 4;
            out[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
    RenderedFrame {
        width: dw,
        height: dh,
        rgba: out,
        texture: None,
        before_texture: None,
        device_generation: None,
    }
}

/// Downsample a rendered frame while honoring cooperative cancellation.
///
/// Rows are processed in bounded chunks and the flag is checked between
/// chunks, so a superseded request can abandon an expensive 4K downsample
/// instead of finishing pixels nobody will display. `Ok(None)` is normal
/// supersession, not a rendering failure.
pub(crate) fn scale_rgba_cancellable(
    src: &[u8],
    sw: u32,
    sh: u32,
    dw: u32,
    dh: u32,
    cancel: &Arc<AtomicBool>,
) -> anyhow::Result<Option<RenderedFrame>> {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return Ok(Some(RenderedFrame {
            width: dw,
            height: dh,
            rgba: vec![0u8; (dw as usize).saturating_mul(dh as usize).saturating_mul(4)],
            texture: None,
            before_texture: None,
            device_generation: None,
        }));
    }
    let expected_src_len = (sw as usize).saturating_mul(sh as usize).saturating_mul(4);
    if src.len() < expected_src_len {
        anyhow::bail!(
            "insufficient CPU buffer length: expected {} bytes for {}x{}, got {}",
            expected_src_len,
            sw,
            sh,
            src.len()
        );
    }
    let Some(rgba) = scale_rgba_to(src, sw, sh, dw, dh, cancel) else {
        return Ok(None);
    };
    Ok(Some(RenderedFrame {
        width: dw,
        height: dh,
        rgba,
        texture: None,
        before_texture: None,
        device_generation: None,
    }))
}

/// Nearest-neighbor scale shared by the generic path above and the live fast
/// path (`fast_path.rs`): the fast path scales a decoded source frame onto
/// the raster canvas instead of compositing, so both must sample identically.
/// Returns `None` on cancellation. Callers must guarantee non-empty dims and
/// a correctly-sized `src`; a zero dimension yields an empty (but valid)
/// buffer rather than a panic.
pub(crate) fn scale_rgba_to(
    src: &[u8],
    sw: u32,
    sh: u32,
    dw: u32,
    dh: u32,
    cancel: &Arc<AtomicBool>,
) -> Option<Vec<u8>> {
    use std::sync::atomic::Ordering;

    const ROWS_PER_CHECK: u32 = 16;
    let mut out = vec![0u8; (dw as usize).saturating_mul(dh as usize).saturating_mul(4)];
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return Some(out);
    }
    let expected_src_len = (sw as usize).saturating_mul(sh as usize).saturating_mul(4);
    if src.len() < expected_src_len {
        return None;
    }
    for y in 0..dh {
        if y % ROWS_PER_CHECK == 0 && cancel.load(Ordering::Acquire) {
            return None;
        }
        let sy = ((y as u64 * sh as u64) / dh as u64).min(sh as u64 - 1) as usize;
        for x in 0..dw {
            let sx = ((x as u64 * sw as u64) / dw as u64).min(sw as u64 - 1) as usize;
            let si = (sy * sw as usize + sx) * 4;
            let di = ((y as usize * dw as usize) + x as usize) * 4;
            out[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
    Some(out)
}
