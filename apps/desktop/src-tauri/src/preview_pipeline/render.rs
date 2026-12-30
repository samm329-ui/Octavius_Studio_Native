use super::*;
use octavius_core::time::FrameRate;

// ---------------------------------------------------------------------------
// Rendered-frame construction
// ---------------------------------------------------------------------------

/// Convert a renderer frame's CPU pixel payload to the shell's RGBA8 contract.
///
/// Quality-profile frames carry 8 bytes/pixel FP16 working data and an
/// `Rgba16Float` GPU texture. Only the CPU payload crossing into the shell's
/// cache/IPC path is converted here; the texture stays FP16 for the native
/// presenter, which converts explicitly at the swapchain boundary.
pub(crate) fn shell_rgba8_bytes(
    rendered: &mut ner_renderer::RenderedFrame,
) -> anyhow::Result<Vec<u8>> {
    if rendered.rgba.is_empty() || !rendered.profile.is_quality() {
        // Move the payload: the caller is the last owner of the CPU bytes.
        return Ok(std::mem::take(&mut rendered.rgba));
    }
    // `rendered_frame_to_canonical(&frame)` clones the whole payload before
    // describing it. Build the descriptor from the MOVED payload instead:
    // the texture fields stay with `rendered` for the native presenter.
    let payload = std::mem::take(&mut rendered.rgba);
    let canonical = ner_renderer::rendered_frame_into_canonical(ner_renderer::RenderedFrame {
        width: rendered.width,
        height: rendered.height,
        rgba: payload,
        profile: rendered.profile,
        texture: None,
        before_texture: None,
        device_generation: None,
    })?;
    Ok(canonical.to_rgba8_srgb_straight()?.data)
}

/// The fps the scene pass is evaluated and rasterized at.
///
/// A named seam rather than an inline `snapshot.state.fps` so the rule is
/// testable and cannot be quietly replaced by the caller's transport fps.
/// `RenderSnapshot::state` is built by `project_to_state`, which assigns
/// `state.fps = scene_fps(&project)` — the value the pre-hoist code path
/// computed internally. The transport's fps is a *different* function
/// (`select_fps(&project).clamp(1.0, 120.0)`, see `select_fps_for_frame`) and
/// the two disagree for a root fps `<= 0` or `> 120`.
///
/// Pinned by `scene_fps_is_the_projects_scene_fps_not_the_transport_fps`.
pub(crate) fn scene_fps_for(snapshot: &RenderSnapshot) -> f64 {
    snapshot.state.fps
}

/// Render one frame from a `RenderSnapshot`. The expensive `render_monitor`
/// pass; everything else in the pipeline tries to keep this the only work
/// per frame that touches the renderer.
///
/// Always Full raster: this is the stills path (tests, one-off frames), never
/// the live loop.
pub fn render_frame(
    snapshot: &RenderSnapshot,
    time_ms: f64,
    width: u32,
    height: u32,
    fps: f64,
) -> Result<RenderedFrame, anyhow::Error> {
    let cancel = Arc::new(AtomicBool::new(false));
    // Stills path for tests/one-off frames: one-shot context. Production
    // paused stills (`AppState::render_frame_png`) reuse the dedicated
    // `paused_preview_context` instead; only the live worker holds a
    // persistent context besides that.
    let mut render_ctx = PreviewRenderContext::new();
    render_frame_cancellable(
        &mut render_ctx,
        snapshot,
        time_ms,
        width,
        height,
        fps,
        FrameRate::from_f64(fps),
        &cancel,
        PreviewQuality::Full.scale(),
    )?
    .map(|(rendered, _)| rendered)
    .ok_or_else(|| anyhow::anyhow!("preview render unexpectedly observed cancellation"))
}

/// Render one cancellable frame from a `RenderSnapshot`.
///
/// The stage order, pixels, and diagnostics match [`render_frame`]. `Ok(None)`
/// means cancellation was requested while rendering; the caller must drop the
/// partial work and serve the newer request. The returned timing lets the
/// worker attribute a miss to snapshot, decode, effects, compositing, scaling,
/// or presentation instead of reporting only a total.
///
/// `fps` is the TRANSPORT fps (the playback clock's own rate). It is used only
/// to quantize `time_ms` into [`PreviewFrameKey::at_time`], which must agree
/// with the clock's frame numbering for the `FrameCache` lookup to hit. The
/// fps the scene is *evaluated and rasterized* at comes from
/// `snapshot.state.fps` — see the note at the call site below.
///
/// `raster_scale` selects the INTERNAL raster resolution (the transport
/// output size `width`/`height` is unchanged): `1.0` rasterizes at full
/// canvas resolution, `0.5` at half. The worker derives it from display need
/// and the frame-rate governor, so callers pass a plain scale rather than a
/// quality enum — export never reaches this function.
//
// Eight explicit params, unchanged in spirit: the worker-owned render context
// rides along so the engine and sized renderer survive across frames, and
// bundling the rest into a struct would churn scrub, stills and tests for no
// pixel or performance gain.
#[allow(clippy::too_many_arguments)]
pub fn render_frame_cancellable(
    render_ctx: &mut PreviewRenderContext,
    snapshot: &RenderSnapshot,
    time_ms: f64,
    width: u32,
    height: u32,
    fps: f64,
    rate: FrameRate,
    cancel: &Arc<AtomicBool>,
    raster_scale: f64,
) -> Result<Option<(RenderedFrame, PreviewTiming)>, anyhow::Error> {
    // Defensive floor: a zero/negative scale would rasterize 0×0 pixels and
    // fail deep in the scene renderer; below ~0.1 the preview is illegible
    // anyway. The governor already clamps to its own floor above this.
    let raster_scale = raster_scale.clamp(0.1, 1.0);
    // Exact rational identity: the frame index is derived from the sequence
    // timebase, never from a f64 multiplication/floor.
    let key = PreviewFrameKey::at_time_rate(time_ms, rate, width, height);
    // Diagnostic only: wall time of the scene pass below.
    let render_t0 = Instant::now();
    // Phase 0 frame-identity trace (diagnostic only): the timeline time the
    // snapshot renderer is asked for, and the key it maps to.
    tracing::debug!(
        target: "native_preview",
        time_ms = time_ms,
        desired_frame = key.frame_index,
        fps = fps,
        scene_fps = snapshot.state.fps,
        width = width,
        height = height,
        "render_frame.build",
    );
    // SCENE FPS — the equivalence that must not drift.
    //
    // `project_to_state` assigns `state.fps = scene_fps(&project)`
    // (`octavius_playback::scene::project_to_state`), i.e. the root sequence fps
    // when it is `> 0` and `30.0` otherwise. Before the project→state hoist,
    // this call path passed the PROJECT through to
    // `render_preview_cancellable`, which computed `scene_fps(project)`
    // internally, so the scene was always evaluated at the scene fps.
    //
    // Passing the caller's `fps` here instead would be a silent behaviour
    // change, because the two are NOT the same function: the transport supplies
    // `select_fps(&project).clamp(1.0, 120.0)` (see `select_fps_for_frame`),
    // which clamps where `scene_fps` does not. Root fps `0` or negative would
    // become `1.0` instead of `30.0`, and root fps above `120` would become
    // `120`. Both change `frame_index_at(time_ms, fps)` and therefore animation
    // sampling. Reading the scene fps from the snapshot keeps the hoist honest:
    // the pixels are identical to the pre-hoist path by construction.
    let scene_fps = scene_fps_for(snapshot);
    // The revision is the snapshot's own immutable identity: it names exactly
    // this `snapshot.state`, so the interval index is built once per snapshot
    // and every frame of the same snapshot reuses it.
    let Some((mut rendered, stages)) = render_ctx
        .render_preview_cancellable_with_state_and_revision(
            &snapshot.state,
            snapshot.revision,
            scene_fps,
            time_ms,
            width,
            height,
            &snapshot.providers,
            &snapshot.font_store,
            cancel,
            raster_scale,
        )?
    else {
        return Ok(None);
    };
    // Backend transition line: emitted once whenever the render path flips
    // (CPU→GPU on the live worker's first frame, GPU→CPU after a fallback),
    // not once per frame. Together with `path=cpu|gpu` on the summary line
    // below this is the evidence a GPU claim rests on: the adapter probe alone
    // proves nothing about which frame rendered where.
    if render_ctx.backend_changed(stages.backend) {
        tracing::info!(
            target: "native_preview",
            path = stages.backend.as_str(),
            policy = render_ctx.gpu_policy().as_str(),
            gpu_init_attempted = render_ctx.gpu_initialization_attempted(),
            gpu_ready = render_ctx.gpu_pipeline_ready(),
            gpu_init_us = ?render_ctx.gpu_init_elapsed_us(),
            "[NATIVE-PREVIEW] render backend path={} policy={} gpu_init_us={:?} gpu_ready={}",
            stages.backend.as_str(),
            render_ctx.gpu_policy().as_str(),
            render_ctx.gpu_init_elapsed_us(),
            render_ctx.gpu_pipeline_ready(),
        );
    }
    // Diagnostic only: wall time of the scene pass (evaluate + rasterize +
    // the provider fetch inside). Pairs with `render_frame.build` above.
    // P0 split events below attribute the same span to its four stages; their
    // sum must match this total within noise.
    tracing::debug!(
        target: "native_preview",
        time_ms = time_ms,
        desired_frame = key.frame_index,
        internal_w = stages.internal_width,
        internal_h = stages.internal_height,
        project_to_state_us = stages.project_to_state_us,
        eval_us = stages.eval_us,
        raster_us = stages.raster_us,
        raster_media_us = stages.raster.media_fetch_us,
        raster_effects_us = stages.raster.effects_us,
        raster_composite_us = stages.raster.composite_us,
        raster_grading_us = stages.raster.grading_us,
        raster_other_us = stages.raster.other_us,
        c_setup_us = stages.raster.composite_detail.setup_us,
        c_loop_us = stages.raster.composite_detail.loop_us,
        c_visited = stages.raster.composite_detail.visited,
        c_blend = stages.raster.composite_detail.blend_normal
            + stages.raster.composite_detail.blend_additive
            + stages.raster.composite_detail.blend_dissolve,
        scale_us = stages.scale_us,
        "render.scene.stages",
    );
    tracing::debug!(
        target: "native_preview",
        time_ms = time_ms,
        desired_frame = key.frame_index,
        out_w = rendered.width,
        out_h = rendered.height,
        elapsed_us = render_t0.elapsed().as_micros() as u64,
        "render_frame.done",
    );
    let skipped_sources = collect_skipped(snapshot, time_ms);
    let timing = PreviewTiming::for_render(key.frame_index, 0, stages, false)
        .with_frame_total_us(render_t0.elapsed().as_micros() as u64)
        .with_output_size(rendered.width, rendered.height);
    let delivery_rgba = shell_rgba8_bytes(&mut rendered)?;
    Ok(Some((
        RenderedFrame {
            key,
            time_ms,
            width: rendered.width,
            height: rendered.height,
            rgba: delivery_rgba,
            texture: rendered.texture,
            before_texture: rendered.before_texture,
            device_generation: rendered.device_generation,
            encoded_png: None,
            skipped_sources,
        },
        timing,
    )))
}

/// Worker-owned fast-path cache: a compiled plan is valid for exactly one
/// (snapshot revision, raster size). Anything else recompiles — compilation
/// itself never evaluates, it only inspects the snapshot state, so even a
/// recompile is microseconds.
pub struct FastPathCache {
    revision: u64,
    raster_w: u32,
    raster_h: u32,
    plan: Option<octavius_playback::fast_path::FastPathPlan>,
    consecutive_misses: u32,
    /// Adaptive warming policy for this worker-owned cache. The fast path has
    /// exactly one visible clip and no transitions, so its policy inputs are
    /// complete here without touching the generic evaluator.
    warm_policy: octavius_playback::scene::WarmPolicyState,
    /// Identity the policy state belongs to; a move resets the hysteresis.
    warm_identity: Option<octavius_playback::scene::WarmIdentity>,
}

pub(crate) fn queue_fast_path_warm_requests(
    plan: &octavius_playback::fast_path::FastPathPlan,
    target_ms: f64,
    fps: f64,
    duration_ms: f64,
    warm_requests: &octavius_playback::scene::WarmRequestQueue,
) {
    queue_fast_path_warm_requests_identified(
        plan,
        target_ms,
        fps,
        duration_ms,
        warm_requests,
        octavius_playback::scene::WarmRuntime::default(),
        octavius_playback::scene::WarmDecision::legacy(),
    );
}

pub(crate) fn queue_fast_path_warm_requests_identified(
    plan: &octavius_playback::fast_path::FastPathPlan,
    target_ms: f64,
    fps: f64,
    duration_ms: f64,
    warm_requests: &octavius_playback::scene::WarmRequestQueue,
    runtime: octavius_playback::scene::WarmRuntime,
    decision: octavius_playback::scene::WarmDecision,
) {
    let raw = plan.trim_from + (target_ms - plan.display_from);
    let local_ms = if plan.trim_to > plan.trim_from {
        raw.clamp(plan.trim_from, plan.trim_to)
    } else {
        raw.max(plan.trim_from)
    };
    let frame_duration_ms = 1000.0 / fps.max(1.0);
    let timeline_sign = match runtime.direction {
        octavius_playback::scene::PlaybackDirection::Forward => 1.0,
        octavius_playback::scene::PlaybackDirection::Reverse => -1.0,
    };
    // The CLIP-SPECIFIC provider key, not the bare `src`: the key names the
    // decoder CURSOR this clip reads from. Warming the bare `src` would prime
    // the source's PRIMARY cursor — a different cursor when this clip
    // conflicts with another clip of the same file — and leave this clip's own
    // cursor cold.
    let warm_key = if plan.provider_key.is_empty() {
        plan.src.as_str()
    } else {
        plan.provider_key.as_str()
    };
    if !decision.admit {
        // Critical pressure: no warming requests at all, including the
        // current frame. The render itself has already been decided and does
        // not consume this result.
        return;
    }
    let push = |source_ms: f64, priority| {
        if duration_ms > 0.0 && source_ms >= duration_ms {
            return;
        }
        let _ = warm_requests.push_request(octavius_playback::scene::WarmRequest::identified(
            warm_key,
            source_ms,
            priority,
            runtime.identity,
        ));
    };
    push(
        local_ms,
        octavius_playback::scene::WarmPriority::CurrentFrame,
    );
    for step in 1..=decision.frames.min(decision.speculative_budget) {
        let source_ms = (local_ms + timeline_sign * frame_duration_ms * f64::from(step)).max(0.0);
        push(
            source_ms,
            octavius_playback::scene::WarmPriority::RenderAhead,
        );
    }
}

impl FastPathCache {
    /// Empty cache: the plan compiles on the first live tick.
    pub fn new() -> Self {
        Self {
            revision: u64::MAX,
            raster_w: 0,
            raster_h: 0,
            plan: None,
            consecutive_misses: 0,
            warm_policy: octavius_playback::scene::WarmPolicyState::new(),
            warm_identity: None,
        }
    }
}

impl Default for FastPathCache {
    fn default() -> Self {
        Self::new()
    }
}

/// One live tick through the fast path. The caller (playing render worker)
/// maps the outcome: `Presented` publishes exactly like a generic render
/// (ring only — never the exact-frame raster cache, the PTS is
/// tolerance-matched), `HoldLast` publishes nothing (the monitor keeps its
/// last texture), `Fallback` runs the generic path.
pub struct FastPresented {
    pub frame: RenderedFrame,
    pub timing: PreviewTiming,
}

pub enum FastTickOutcome {
    Presented(Box<FastPresented>),
    HoldLast,
    Fallback,
}

/// Map the transport's timeline loop range onto this plan's SOURCE timebase.
///
/// The fast plan is a static mapping with `display_from` as the timeline origin
/// and `trim_from` as the source origin. A range that does not intersect the
/// clip, or has no positive span, yields `None`: retaining nothing is the only
/// correct answer there.
pub(crate) fn map_loop_range_to_source(
    plan: &octavius_playback::fast_path::FastPathPlan,
    range: Option<(f64, f64)>,
) -> Option<(f64, f64)> {
    let (timeline_in, timeline_out) = range?;
    let display_end = if plan.display_to > plan.display_from {
        plan.display_to
    } else {
        f64::INFINITY
    };
    let source_end = if plan.trim_to > plan.trim_from {
        plan.trim_to
    } else {
        f64::INFINITY
    };
    let start = (plan.trim_from + (timeline_in - plan.display_from)).max(plan.trim_from);
    let end = (plan.trim_from + (timeline_out.min(display_end) - plan.display_from)).min(source_end);
    if end > start {
        Some((start, end))
    } else {
        None
    }
}

/// Try one live tick without evaluation or compositing.
///
/// `width`/`height`/`fps` are the transport values the frame key is quantized
/// with (same as the generic path); `raster_w`/`raster_h` select and validate
/// the cached plan. Only the playing worker calls this — scrub, stills and
/// export demand exact frames and stay generic by construction.
#[allow(clippy::too_many_arguments)]
pub fn render_frame_fast(
    cache: &mut FastPathCache,
    snapshot: &RenderSnapshot,
    time_ms: f64,
    width: u32,
    height: u32,
    fps: f64,
    raster_w: u32,
    raster_h: u32,
    cancel: &Arc<AtomicBool>,
    snapshot_us: u64,
    warm_requests: Option<&octavius_playback::scene::WarmRequestQueue>,
    warm_runtime: octavius_playback::scene::WarmRuntime,
    loop_range: Option<(f64, f64)>,
) -> FastTickOutcome {
    use octavius_playback::fast_path::{
        compile_fast_plan, render_fast, FastOutcome, FAST_PATH_MAX_MISSES,
    };

    let tick_t0 = Instant::now();
    if cache.revision != snapshot.revision
        || cache.raster_w != raster_w
        || cache.raster_h != raster_h
    {
        cache.revision = snapshot.revision;
        cache.raster_w = raster_w;
        cache.raster_h = raster_h;
        cache.consecutive_misses = 0;
        cache.plan = compile_fast_plan(&snapshot.state, raster_w, raster_h);
        tracing::debug!(
            target: "native_preview",
            revision = snapshot.revision,
            raster_w = raster_w,
            raster_h = raster_h,
            eligible = cache.plan.is_some(),
            "fast_path.plan",
        );
    }
    let Some(plan) = cache.plan.clone() else {
        return FastTickOutcome::Fallback;
    };
    // This path bypasses EvaluationEngine, which normally discovers visible
    // media and feeds the decode warmer. Keep that same prefetch contract for
    // fast-path scenes, including misses: without it a seek/underflow can
    // leave the non-blocking decoder permanently behind while every tick only
    // returns HoldLast.
    // The CLIP-SPECIFIC provider first — the key names the decoder CURSOR
    // this clip reads from. The bare `src` is the source's PRIMARY cursor and
    // is a fallback only.
    let provider = snapshot
        .providers
        .get(&plan.provider_key)
        .or_else(|| snapshot.providers.get(&plan.src));
    if let Some(provider) = provider {
        if let Some(warm_requests) = warm_requests {
            if cache.warm_identity != Some(warm_runtime.identity) {
                cache.warm_policy.note_discontinuity();
                cache.warm_identity = Some(warm_runtime.identity);
            }
            let decision = cache
                .warm_policy
                .observe(&octavius_playback::scene::WarmPolicyInputs {
                    direction: warm_runtime.direction,
                    playback_rate: warm_runtime.playback_rate,
                    fps,
                    active_clips: 1,
                    upcoming_transitions: 0,
                    prep_latency_ms: warm_runtime.prep_latency_ms,
                    cache_readiness: warm_runtime.cache_readiness,
                    pressure: warm_runtime.pressure,
                    queue_occupancy: warm_requests.pending_len(),
                    queue_capacity: warm_requests.capacity(),
                });
            queue_fast_path_warm_requests_identified(
                &plan,
                time_ms,
                fps,
                provider.duration_ms(),
                warm_requests,
                warm_runtime,
                decision,
            );
        }
        // Loop-boundary retention: tell the provider which SOURCE span the
        // armed loop will request again, so its peek path can keep those
        // frames. A wrap then costs a memory hit instead of a backward seek.
        provider.set_loop_range(map_loop_range_to_source(&plan, loop_range));
    }
    match render_fast(&plan, &snapshot.providers, time_ms, cancel) {
        FastOutcome::Presented {
            width: out_w,
            height: out_h,
            rgba,
        } => {
            cache.consecutive_misses = 0;
            let key = PreviewFrameKey::at_time(time_ms, fps, width, height);
            let stages = octavius_playback::scene::SceneStageTimings {
                internal_width: raster_w,
                internal_height: raster_h,
                ..octavius_playback::scene::SceneStageTimings::default()
            };
            let timing = PreviewTiming::for_render(key.frame_index, 0, stages, false)
                .with_frame_total_us(tick_t0.elapsed().as_micros() as u64)
                .with_output_size(out_w, out_h)
                .with_snapshot_us(snapshot_us);
            tracing::debug!(
                target: "native_preview",
                desired_frame = key.frame_index,
                out_w = out_w,
                out_h = out_h,
                elapsed_us = tick_t0.elapsed().as_micros() as u64,
                "fast_path.presented",
            );
            FastTickOutcome::Presented(Box::new(FastPresented {
                frame: RenderedFrame {
                    key,
                    time_ms,
                    width: out_w,
                    height: out_h,
                    rgba,
                    texture: None,
                    before_texture: None,
                    device_generation: None,
                    encoded_png: None,
                    skipped_sources: collect_skipped(snapshot, time_ms),
                },
                timing,
            }))
        }
        FastOutcome::HoldLast => {
            cache.consecutive_misses += 1;
            if cache.consecutive_misses > FAST_PATH_MAX_MISSES {
                // The source is broken, not slow: stop holding forever and
                // let the generic path do its loud failure accounting.
                cache.plan = None;
                tracing::debug!(
                    target: "native_preview",
                    misses = cache.consecutive_misses,
                    "fast_path.dissolved_on_misses",
                );
                return FastTickOutcome::Fallback;
            }
            tracing::debug!(
                target: "native_preview",
                time_ms = time_ms,
                misses = cache.consecutive_misses,
                "fast_path.hold",
            );
            FastTickOutcome::HoldLast
        }
        FastOutcome::Fallback => FastTickOutcome::Fallback,
        FastOutcome::Dissolve => {
            cache.plan = None;
            tracing::debug!(
                target: "native_preview",
                time_ms = time_ms,
                "fast_path.dissolved",
            );
            FastTickOutcome::Fallback
        }
    }
}

/// The "skipped" list is what the delivery worker emits on the wire. We
/// compute it from the snapshot's required sources minus what providers it
/// actually got — anything missing is by definition a clip the renderer
/// silently dropped.
///
/// This is ALSO what the on-demand scrub path (`render_frame_png` in lib.rs)
/// must report: the failure map alone omits sources that timed out before
/// ever being attempted, and a frame missing such a clip with an empty skip
/// list is the false green this diagnostic exists to prevent. Both delivery
/// paths share this one computation so they can never disagree.
pub(crate) fn collect_skipped(snapshot: &RenderSnapshot, time_ms: f64) -> Vec<String> {
    let present: HashSet<&str> = snapshot.providers.keys().map(String::as_str).collect();
    let missing: Vec<String> = snapshot
        .required_sources
        .iter()
        .filter(|src| !present.contains(src.as_str()))
        .cloned()
        .collect();
    // Clips the native renderer cannot paint are valid project content —
    // they load, undo and save — but their frames are transparent. Name them
    // (`unrenderable:<type>:<clip-id>`) instead of letting the monitor go
    // unexplained-black. Mirrors `ner_evaluation::clip_eval`'s refusal set
    // plus transition clips, which have no preview rendering either.
    let unrenderable: Vec<String> = snapshot
        .project
        .clips
        .values()
        .filter(|clip| {
            time_ms >= clip.display.from
                && time_ms < clip.display.to
                && unrenderable_clip_type(&clip.clip_type).is_some()
        })
        .map(|clip| {
            format!(
                "unrenderable:{}:{}",
                unrenderable_clip_type(&clip.clip_type).unwrap_or("unknown"),
                clip.id
            )
        })
        .collect();
    missing.into_iter().chain(unrenderable).collect()
}

/// The wire name of a clip type with no native preview rendering, or `None`
/// when the renderer paints it. Single interpretation shared by the skip
/// list; the refusal itself lives in `ner_evaluation::clip_eval`.
fn unrenderable_clip_type(clip_type: &ClipType) -> Option<&'static str> {
    match clip_type {
        ClipType::MotionGraphic => Some("motion-graphic"),
        ClipType::Overlay => Some("overlay"),
        ClipType::Transition => Some("transition"),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Tests - the rendering pipeline is the only safe place to unit-test the
// scheduler + preview ring without spinning up Tauri.
// ---------------------------------------------------------------------------

#[cfg(test)]
mod delivery_conversion_tests {
    use super::*;

    /// Exact FP16 values (0.0, 0.25, 0.5, 1.0) so both conversions see the
    /// same bits without needing a float-to-half encoder here.
    fn fp16_fixture(width: u32, height: u32) -> ner_renderer::RenderedFrame {
        const HALVES: [u16; 4] = [0x0000, 0x3400, 0x3800, 0x3C00];
        let mut rgba = Vec::with_capacity((width * height * 8) as usize);
        for y in 0..height {
            for x in 0..width {
                let v = HALVES[((x + y) % 4) as usize];
                for _ in 0..3 {
                    rgba.extend_from_slice(&v.to_le_bytes());
                }
                rgba.extend_from_slice(&0x3C00u16.to_le_bytes()); // alpha 1.0
            }
        }
        ner_renderer::RenderedFrame {
            width,
            height,
            rgba,
            profile: ner_protocol::rendering_profile::RenderingProfile::Rgba16FloatQuality,
            texture: None,
            before_texture: None,
            device_generation: None,
        }
    }

    #[test]
    fn fused_delivery_conversion_matches_the_established_reference() {
        // Even, odd and non-square sizes exercise row stride and the tail row.
        for (w, h) in [(1, 1), (7, 5), (64, 36), (130, 71)] {
            let reference = {
                let frame = fp16_fixture(w, h);
                let canonical = ner_renderer::rendered_frame_to_canonical(&frame).unwrap();
                canonical.to_rgba8_srgb_straight().unwrap().data
            };
            let mut frame = fp16_fixture(w, h);
            let fused = shell_rgba8_bytes(&mut frame).unwrap();
            assert_eq!(fused, reference, "conversion differs at {w}x{h}");
            assert!(frame.rgba.is_empty(), "payload must be moved, not copied");
        }
    }

    #[test]
    #[ignore = "timing measurement; run explicitly"]
    fn measure_fused_delivery_conversion() {
        for (w, h) in [(640u32, 360u32), (1280, 720), (1920, 1080)] {
            let mut old = Vec::new();
            let mut new = Vec::new();
            for _ in 0..5 {
                let frame = fp16_fixture(w, h);
                let t = std::time::Instant::now();
                let canonical = ner_renderer::rendered_frame_to_canonical(&frame).unwrap();
                let out = canonical.to_rgba8_srgb_straight().unwrap().data;
                old.push(t.elapsed().as_secs_f64() * 1000.0);
                std::hint::black_box(out);

                let mut frame = fp16_fixture(w, h);
                let t = std::time::Instant::now();
                let out = shell_rgba8_bytes(&mut frame).unwrap();
                new.push(t.elapsed().as_secs_f64() * 1000.0);
                std::hint::black_box(out);
            }
            old.sort_by(f64::total_cmp);
            new.sort_by(f64::total_cmp);
            eprintln!(
                "fp16 delivery {w}x{h}: before p50={:.2} ms  after p50={:.2} ms  saved={:.2} ms",
                old[old.len() / 2],
                new[new.len() / 2],
                old[old.len() / 2] - new[new.len() / 2]
            );
        }
    }
}

#[cfg(test)]
mod adaptive_warm_tests {
    use super::*;
    use octavius_playback::scene::{
        WarmDecision, WarmIdentity, WarmPriority, WarmRequestQueue, WarmRuntime,
    };

    fn plan() -> octavius_playback::fast_path::FastPathPlan {
        octavius_playback::fast_path::FastPathPlan {
            src: "asset://clip.mp4".to_string(),
            provider_key: ner_evaluation::provider_key_for("asset://clip.mp4", "clip-1"),
            display_from: 1_000.0,
            display_to: 2_000.0,
            trim_from: 5_000.0,
            trim_to: 6_000.0,
            raster_w: 320,
            raster_h: 180,
        }
    }

    #[test]
    fn fast_path_warm_requests_carry_both_identities() {
        let queue = WarmRequestQueue::new();
        let identity = WarmIdentity::new(7, 11);
        queue_fast_path_warm_requests_identified(
            &plan(),
            1_100.0,
            30.0,
            10_000.0,
            &queue,
            WarmRuntime {
                identity,
                ..WarmRuntime::default()
            },
            WarmDecision::legacy(),
        );
        let mut requests = Vec::new();
        queue.drain_requests_into(&mut requests);
        assert!(!requests.is_empty());
        assert!(
            requests.iter().all(|request| request.identity == identity),
            "both production identities ride with every fast-path request"
        );
        assert!(requests
            .iter()
            .any(|request| request.priority == WarmPriority::CurrentFrame));
    }

    #[test]
    fn critical_fast_path_emits_no_warming_requests() {
        let queue = WarmRequestQueue::new();
        queue_fast_path_warm_requests_identified(
            &plan(),
            1_100.0,
            30.0,
            10_000.0,
            &queue,
            WarmRuntime {
                identity: WarmIdentity::new(7, 11),
                pressure: ner_protocol::resource_pressure::ResourcePressureTier::Critical,
                ..WarmRuntime::default()
            },
            WarmDecision {
                lookahead_ms: 0.0,
                frames: 0,
                speculative_budget: 0,
                priority: WarmPriority::CurrentFrame,
                admit: false,
            },
        );
        assert_eq!(queue.pending_len(), 0);
    }
}

