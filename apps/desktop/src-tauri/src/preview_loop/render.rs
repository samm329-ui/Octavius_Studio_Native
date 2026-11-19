use crate::*;
use std::sync::atomic::Ordering;
use super::types::*;
use super::governor::*;
use super::perf::*;
use super::warmer_and_rebuilder::*;

/// Render worker ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â owns the actual cancellable preview render call.
///
/// Responsibilities:
///   1. Sample the LATEST `FrameScheduler` index and render exactly that
///      (newest-completed-wins), leading the target by the measured
///      pipeline latency while playing (A/V sync).
///   2. Serve the snapshot built by the snapshot-rebuilder thread ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â
///      stale-while-revalidate; an inline rebuild here would freeze the
///      preview for the build's duration.
///   3. Cache-hit path serves from the rasterized `FrameCache` (guarded by a
///      cheap `is_current` check that cannot starve delivery).
///   4. Cache-miss path renders with the current generationÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢s cancellation
///      flag, inserts into the cache, and publishes EVERY completed render to
///      the preview ring ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â publishes are monotonic because each iteration
///      targets the latest (leaded) index.
///   5. Per-stage timings feed `PerfCounters` so a miss can be attributed to
///      snapshot, decode, effects, compositing, scaling, or presentation,
///      and the frame-rate governor adjusts the raster scale from them.
pub(crate) fn spawn_render_worker(app: tauri::AppHandle) {
    preview_diag::diag().worker_spawned("preview-render-worker");
    std::thread::Builder::new()
        .name("preview-render-worker".into())
        .spawn(move || {
            // Diagnostic boundary ONLY. `run_guarded` records an unwinding
            // panic as evidence and then re-raises it, so this never converts
            // a failure into a success or swallows a panic � it only makes a
            // worker that silently vanished observable. No behavior change.
            preview_diag::run_guarded(move || {
                render_worker_main(app);
                Ok(())
            });
        })
        .expect("render worker thread spawn must succeed");
}

pub(crate) fn render_worker_main(app: tauri::AppHandle) {
    let mut next_tick = std::time::Instant::now();
    // Frame-rate governor: a raster-scale multiplier stepped down after
    // sustained over-budget render iterations and back up after sustained
    // headroom, so a scene that cannot hold the frame budget degrades to a
    // lower INTERNAL resolution (softer, same rate) instead of dropping
    // frames. Playing only ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the park branch resets it so every play starts
    // at full scale.
    let mut governor_m: f64 = 1.0;
    let mut governor_over: u32 = 0;
    let mut governor_under: u32 = 0;
    // Render wall-time EMA (ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Âµs): the render half of the latency lead.
    let mut render_ema_us: f64 = 0.0;
    // Persistent generic render resources (Fix 3): the engine and the sized
    // renderer live for the worker's lifetime instead of being rebuilt per
    // frame. Recreated only when the raster size changes; font store and
    // cancel flag re-seat every render.
    //
    // GPU integration: this is the one context that opts in — the long-lived
    // worker renders 30–60 frames/s, so it amortizes the one-time wgpu
    // init (`gpu_init_elapsed_us`). One-shot/still contexts use the shared
    // warm device when one exists and otherwise stay on the CPU path via
    // `PreviewRenderContext::new_paused_preview`. Backend selection is
    // `OCTAVIUS_PREVIEW_BACKEND` (`cpu` forces the CPU path; unset/auto tries
    // the GPU once and falls back). The backend that actually rendered each
    // frame is reported as `path=cpu|gpu` on the summary line.
    let mut render_ctx =
        octavius_playback::scene::PreviewRenderContext::new_live_preview_shared(
            app.state::<AppState>().shared_gpu_device.clone(),
        );
    // Live playback must never block the render loop on FFmpeg seek/decode or
    // end-of-stream recovery: the context peeks every provider fetch and
    // records an underrun instead of waiting. The paused one-shot still path
    // keeps its own context in blocking mode (see `paused_preview_context`).
    render_ctx.set_live_nonblocking(true);
    // Decode warming: the frames this loop will ask for NEXT (and the dead
    // tails behind transitions) are decoded by the warmer thread, off this
    // loop entirely.
    render_ctx.set_warm_sink(app.state::<AppState>().warm_requests.clone());
    // The live worker must carry CPU pixels: the frame stream (WebGPU canvas)
    // consumes RGBA8 directly, so zero-readback GPU-only frames would have
    // nothing to deliver. Cost is one readback per Half-quality frame.
    render_ctx.set_readback_enabled(true);
    // Native playback fast path (Fix 1): one compiled plan per (snapshot
    // revision, raster size) for simple single-video scenes. Anything the
    // plan refuses falls through to the generic path below with zero
    // behavior change.
    let mut fast_cache = preview_pipeline::FastPathCache::new();
    // Consecutive-issue accounting (diagnostic only): one failed render is
    // benign, but a STREAK with zero publications is the frozen-monitor
    // signature — and every one of these paths used to be silent at info
    // level. The first and every 60th issue warn; any publication resets.
    let mut consecutive_issues: u64 = 0;
    // Consecutive fast-hold iterations (peek-or-hold served nothing): brief
    // holds are the normal decode-gap rule, but a streak means the decoder
    // is stalled while the clock advances and the monitor sits on its last
    // frame. Info-logged from ~1 s of holding, then every ~5 s.
    let mut hold_streak: u64 = 0;
    // Live underrun accounting (non-blocking acquire misses). Cumulative
    // count + current streak, reported on the hold line above and in the
    // native perf snapshot so "frames dropped" is a measured number rather
    // than an inference from the stutter.
    let mut live_underrun_total: u64 = 0;
    let mut live_underrun_streak: u64 = 0;
    // Lead collapse: true = the A/V latency lead is zeroed because the
    // decoder could not serve the leaded target (see the lead block below).
    // Cleared by any successful publication so the lead re-arms as soon as
    // the stream is running ahead again.
    let mut lead_collapsed = false;
    // Correlated live tick (Task 1): per-render-tick id fanned out to the
    // render context and every provider before any fetch.
    let mut live_tick: u64 = 0;
    let mut tick_line_state = TickLineState::new();
    // Run-gate visibility (frozen-live-preview guard). The gate is the FIRST
    // stage of the live chain: if it is closed while the transport is playing,
    // no tick, render, or presentation can happen — the picture freezes while
    // the audio clock keeps advancing. That failure used to be silent (the
    // worker simply parked), so it is now a state-transition log with the two
    // inputs that decide it. `last_gate_open` is `None` until the first
    // evaluation, so app startup does not log a spurious park.
    let mut last_gate_open: Option<bool> = None;
    let mut warned_parked_while_playing = false;
    // Snapshot revision already variant-warmed (Task 3): `u64::MAX` forces
    // the first park to warm even when the opening revision is 0.
    let mut last_warmed_revision: u64 = u64::MAX;
    loop {
        let now = std::time::Instant::now();
        if let Some(remaining) = next_tick.checked_duration_since(now) {
            if !remaining.is_zero() {
                std::thread::sleep(remaining);
            }
        }
        let state = app.state::<AppState>();

        // Idle park: only render while preview is enabled AND (the transport
        // is playing OR a play preroll is armed). An armed preroll asks this
        // worker to produce the frame a play is about to start on while the
        // transport is still paused — without this extension the preroll wait
        // could never observe a frame the worker never rendered. Scrub/seek
        // goes through `octavius_render_frame` on demand. While idle the
        // worker blocks on the waker instead of waking every 33 ms to
        // re-check the same condition — the generation snapshot guards
        // against lost wakeups (see the clock's parked branch).
        //
        // The worker is NOT woken by `FrameScheduler::publish`: the 8 ms
        // clock cadence must not become an 8 ms render cadence. While
        // playing (or prerolling) it keeps its own sequence-FPS deadline
        // below.
        let generation = state.preview_waker.generation();
        let cfg = *state.preview.lock();
        let transport = state.playback.lock().transport;
        let preroll_render = state.playback_preroll.lock().is_some();
        if PreviewRunState::from_parts(cfg.enabled, transport.playing || preroll_render)
            != PreviewRunState::Playing
        {
            // A pause ends the governor's sample window: the next play must
            // start at full scale rather than inheriting a stepped-down one
            // (and stale EMA values from minutes-ago playback must not lead
            // the first frames of the new run).
            governor_m = 1.0;
            governor_over = 0;
            governor_under = 0;
            render_ema_us = 0.0;
            // Paused-variant warm (Task 3): while parked, dry-run the
            // representative frames of a CHANGED snapshot through this same
            // long-lived context, so the GPU pipeline variants the next Play
            // needs compile here — off the play path — instead of on the
            // first live frames. Bounded (a few discarded renders), skipped
            // while playing, and aborted the moment transport resumes.
            // Results are discarded (never published, never cached); only
            // the compiled pipelines survive, which is the entire point.
            if cfg.enabled {
                let revision = state.preview_snapshot.revision();
                if revision != last_warmed_revision {
                    // Shader/pipeline warming must never perform blocking media
                    // renders on the editing path. The base GPU warm (above) already
                    // precompiles the shared device/pipelines; effect/transition
                    // variants compile on first use without decoding source media.
                    last_warmed_revision = revision;
                }
            }
            // Run-gate diagnostic: the FIRST stage of the live chain. ONE line
            // per closed interval (never per wake), because a play command
            // bumps the waker — so a playing transport found here means the
            // gate itself is refusing the live path.
            if transport.playing && !cfg.enabled && !warned_parked_while_playing {
                warned_parked_while_playing = true;
                tracing::warn!(
                    target: "native_preview",
                    cfg_enabled = cfg.enabled,
                    transport_playing = transport.playing,
                    preroll_render = preroll_render,
                    width = cfg.width,
                    height = cfg.height,
                    "[NATIVE-PREVIEW][TICK] worker PARKED while transport is PLAYING but preview is DISABLED (cfg.enabled=false) — the live path cannot render. This is the moving-audio/frozen-picture signature. A config write replayed a stale enabled=false; the UI must send its requested state, not a superseded confirmed one."
                );
            }
            if last_gate_open == Some(true) {
                tracing::info!(
                    target: "native_preview",
                    cfg_enabled = cfg.enabled,
                    transport_playing = transport.playing,
                    preroll_render = preroll_render,
                    "[NATIVE-PREVIEW][TICK] worker parked (run gate closed)"
                );
            }
            last_gate_open = Some(false);
            // Diagnostic: park is a state TRANSITION, recorded once per park,
            // never per loop iteration. `diag.worker_ms_since_progress` going
            // unbounded while this counter is flat is the exact signature of
            // "the worker is parked and nothing woke it".
            preview_diag::diag().worker_wait_enter(generation);
            preview_diag::diag().active_stage("worker-wait", preview_diag::Correlation::default());
            let _wait_t0 = std::time::Instant::now();
            state.preview_waker.wait_for_change(generation);
            preview_diag::diag().worker_wait_exit(_wait_t0.elapsed().as_micros() as u64);
            // Re-anchor pacing so a wake doesn't create tick debt.
            next_tick = std::time::Instant::now();
            continue;
        }
        preview_diag::diag().worker_loop();
        if last_gate_open != Some(true) {
            last_gate_open = Some(true);
            warned_parked_while_playing = false;
            tracing::info!(
                target: "native_preview",
                cfg_enabled = cfg.enabled,
                transport_playing = transport.playing,
                preroll_render = preroll_render,
                desired = ?state.preview_scheduler.desired_index(),
                "[NATIVE-PREVIEW][TICK] worker RUNNING (live path open)"
            );
        }
        preview_diag::diag().active_stage("worker-loop", preview_diag::Correlation::default());
        let loop_t0 = std::time::Instant::now();
        // Correlated live tick (Task 1): one id per worker tick, assigned
        // before any sampling so every line of this tick names it.
        live_tick = live_tick.wrapping_add(1);
        render_ctx.set_live_tick(live_tick);
        // Preview ↔ export matte parity: the live context resolves matte-backed
        // masks through the shell's staged provider (the same
        // `DirectoryMatteProvider` export builds). Re-seated per tick — one Arc
        // clone — so a set that publishes mid-play is used by the very next
        // frame instead of a stale `None` that fails the mask.
        render_ctx.set_matte_provider(state.preview_matte_provider());
        // The render generation + snapshot revision this iteration belongs
        // to. A transition or edit that lands mid-render must supersede the
        // result (checked after the render below).
        let tick_generation = state.preview_generation.load(Ordering::Acquire);
        let tick_revision = state.preview_snapshot.revision();

        // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 1. Resolve the desired frame key (cheap, atomic) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
        let desired = match state.preview_scheduler.desired_index() {
            Some(idx) => preview_pipeline::PreviewFrameKey {
                frame_index: idx,
                width: cfg.width,
                height: cfg.height,
            },
            None => {
                // Boundary 1: the worker is running but the scheduler holds no
                // desired frame. Counted so "clock ran, worker ran, no request"
                // is distinguishable from "worker never ran" — and reported on
                // the correlated tick line so a running-but-starving loop is
                // never silent again.
                preview_diag::diag().worker_desired_empty();
                report_tick_line(
                    &mut tick_line_state,
                    transport.sequence,
                    0,
                    transport.playhead_ms,
                    transport.playing,
                    loop_t0,
                    0,
                    "no-desired",
                );
                next_tick = loop_t0 + std::time::Duration::from_millis(33);
                continue;
            }
        };
        // Boundary 4: worker woke and consumed the scheduler request.
        preview_diag::diag().worker_desired(desired.frame_index);
        // CACHE SKIP (channel A optimization): when the reader worker
        // already published THIS exact frame from a validated cached
        // segment, a live render would be redundant work on the same
        // thread budget — skip it. The marker only survives a successful
        // ring publish (see `reader.rs`), so the skip can never blank the
        // monitor: no marker → live renders, exactly as before. Disabling
        // the pipeline clears the marker immediately.
        if state.preview_render.cached_frame_published(desired.frame_index) {
            report_tick_line(
                &mut tick_line_state,
                transport.sequence,
                0,
                transport.playhead_ms,
                transport.playing,
                loop_t0,
                0,
                "cache-hit",
            );
            next_tick = loop_t0 + std::time::Duration::from_millis(33);
            continue;
        }
        // The TRANSPORT frame index, handed to the render context so every
        // provider-side log line (a peek miss, a tail resolution, a prime)
        // names the same frame this render does. Without it the decoder's
        // lines carry a worker tick counter while the shell's carry the
        // transport's frame index, and the two logs cannot be joined — which
        // is exactly what made "the frame was never produced" and "the frame
        // was produced but never presented" indistinguishable.
        render_ctx.set_frame_index(desired.frame_index);
        // Queue-delay span (diagnostic only): desired-publish on the clock
        // thread → worker pickup here. A large queue with a small frame
        // total is scheduler contention (or a previous frame still holding
        // this thread), not render cost. The stamp carries its frame index
        // so a stamp from an older desired frame is never charged here —
        // unmatched stamps read 0 rather than a lie.
        let queue_us = match *state.preview_desired_stamp.lock() {
            Some((idx, at)) if idx == desired.frame_index => at.elapsed().as_micros() as u64,
            _ => 0,
        };
        // The EXACT rational rate is the transport's frame grid; the f64
        // projection exists only for the cache-key / legacy compatibility
        // paths that clamp f64. Never quantize a frame with the f64.
        let rate = {
            let s = state.store.lock();
            octavius_core::selectors::select_frame_rate(&s.project)
        };
        let fps = rate.as_f64().clamp(1.0, 120.0);
        // Canvas geometry + timeline duration in ONE store hold (fps above is
        // a second hold ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â keep it to these two statements).
        let (canvas_w, canvas_h, duration_ms) = {
            let s = state.store.lock();
            let (cw, ch) = select_canvas(&s.project);
            (cw, ch, select_duration(&s.project))
        };
        // Quality policy (motion ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ Half, stills ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ Full) lives in exactly one
        // place: `PreviewQuality::for_transport`. This branch only runs while
        // the transport is Playing (park gate above), so it is Half by
        // construction, but it is still derived rather than hardcoded.
        let quality = PreviewQuality::for_transport(transport.playing);
        // Internal raster scale for THIS iteration. Two inputs on top of the
        // quality policy:
        //   - display need: when the monitor is larger than the canvas
        //     (zoomed-in display), rasterize at least up to the delivered
        //     size ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â capped at the canvas, because pixels beyond it are
        //     upscale anyway. This is what makes a displayed 1920-wide frame
        //     from a 1920 canvas sharp instead of a 640ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢1920 upscale;
        //   - the governor: multiplies the whole base so under load the
        //     preview trades sharpness for rate rather than dropping frames
        //     (a floor keeps it legible). Raster dims and the cache key come
        //     from the SAME value the renderer receives (via `raster_size`
        //     in both places, so the two can never disagree).
        let need = (f64::from(cfg.width.max(1)) / f64::from(canvas_w.max(1)))
            .max(f64::from(cfg.height.max(1)) / f64::from(canvas_h.max(1)))
            .min(1.0);
        // Display-driven floor like the still path: a small monitor must not
        // force ~360×640 of raster work (`Half` = 0.5 × need=0.31 ⇒ 0.5
        // always wins today). Below Half scale, use `need` clamped to the drag
        // minimum so the preview stays legible but no larger than the canvas.
        let base_live_scale = if need < PreviewQuality::Half.scale() {
            need.clamp(DRAG_MIN_RASTER_SCALE, PreviewQuality::Half.scale())
        } else {
            quality.scale().max(need)
        };
        let raster_scale = (base_live_scale * governor_m).clamp(DRAG_MIN_RASTER_SCALE, 1.0);
        let (raster_w, raster_h) =
            octavius_playback::scene::raster_size(canvas_w, canvas_h, raster_scale);
        // Publish the scale actually used: the PNG fallback sink derives its
        // raster cache key from this, so it must agree with the insert key
        // below even while the governor is moving.
        state
            .preview_raster_scale_milli
            .store((raster_scale * 1000.0).round() as u32, Ordering::Release);
        // Publish the DECODE ceiling for this tick: the streaming decoder
        // Decode edge is a typed, immutable property of each decoder opened by
        // the media provider cache. The live raster still informs the render
        // graph; it is no longer expressed by mutating a process-global
        // environment variable that still renders could overwrite.
        let budget = preview_pipeline::frame_deadline_rate(rate);
        let cancel = state.live_cancel_flag();
        next_tick = loop_t0 + budget;
        // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ Latency lead (A/V sync) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
        // Pixels paint AFTER they render, post and marshal, so a frame
        // rendered "now" lands slightly after its media time — the monitor
        // trails the audio by the measured pipeline delay. Lead the render
        // target by that delay (render EMA + sink EMA + scheduling slack),
        // quantized DOWN to whole frames so the target stays a frame
        // identity, capped at [`MAX_LEAD_FRAMES`], and dropped near the
        // timeline tail so nothing ever renders past the duration.
        //
        // LIVE-DECODE COLLAPSE: the lead asks for frames the decoder has not
        // produced yet. Under non-blocking acquire that is a guaranteed
        // underrun, and — because every iteration would then ask for a
        // position the stream never reaches — a permanent hold (frozen
        // picture), not a stutter. So the lead collapses to zero for the
        // frame after any underrun and only re-arms once a leaded target is
        // actually served. The monitor trails audio by a frame or two in
        // that mode, which is strictly better than a frozen frame.
        let sink_us = state.preview_sink_us_ema.load(Ordering::Relaxed);
        let lead_us = render_ema_us + sink_us as f64 + PRESENT_SLACK_US;
        // Pure scheduling decision (Stage B): `lead_frames_for` owns the
        // whole-frame quantization, the starvation collapse, and the cap;
        // `leaded_target_index` owns the tail rule. Both are unit-tested in
        // `preview_pipeline` so the worker's math is provable without a
        // render loop.
        let lead_frames = preview_pipeline::lead_frames_for(
            lead_us,
            rate,
            lead_collapsed,
            MAX_LEAD_FRAMES,
        );
        let target_index = preview_pipeline::leaded_target_index(
            desired.frame_index,
            lead_frames,
            rate,
            duration_ms,
        );
        // The TARGET (not `desired`) is the frame identity every artifact
        // below derives from: cache key, ring key, wire timestamp. `desired`
        // stays the unshifted scheduler sample so `is_current` staleness and
        // supersession keep their original meaning.
        let target = preview_pipeline::PreviewFrameKey {
            frame_index: target_index,
            width: cfg.width,
            height: cfg.height,
        };
        let time_ms = compute_time_for_frame_rate(target.frame_index, rate);
        // Stage C: stamp the requested playback FPS so every decode sample
        // recorded this tick carries the request's frame rate.
        ner_protocol::perf::perf().set_requested_fps(fps);
        // Correlated identity for this iteration, stamped BEFORE any cache,
        // fast-path, or generic branch so every outcome below carries the same
        // (frame, sequence, generation, revision) quadruple.
        let diag_corr = preview_diag::Correlation::new(
            target.frame_index,
            transport.sequence,
            tick_generation,
            tick_revision,
            time_ms,
        );
        preview_diag::diag().active_stage("frame-consumed", diag_corr);
        // Phase 0 frame-identity trace (diagnostic only): what the worker
        // sampled from the scheduler on this tick.
        trace_counter(state.inner(), "render-loop.desired-sample");
        tracing::debug!(
            target: "native_preview",
            live_tick = live_tick,
            desired_frame = desired.frame_index,
            width = desired.width,
            height = desired.height,
            fps = fps,
            "scheduler.sample",
        );

        // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 2. Cache hit fast path ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
        // Pull the rasterized frame from the legacy cache. We keep this
        // cache because scrub/loop replay otherwise re-renders every frame;
        // the new snapshot is the immutable renderer input, but the raster
        // cache is a separate concern (pixels per FrameKey). The key carries
        // the raster size: a Half live frame and a Full still at the same
        // output size are different pixels and must never collide. It is
        // derived from the LEADED target so a hit serves exactly the pixels
        // the lead path would have rendered.
        let cache_key = target.to_cache_key(fps, raster_w, raster_h);
        // Single `contains` probe whose result is reused below (diagnostic
        // trace only ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the lookup itself is unchanged).
        let cache_hit = state.frame_cache.lock().contains(cache_key);
        tracing::debug!(
            target: "native_preview",
            desired_frame = desired.frame_index,
            cache_hit = cache_hit,
            "render.cache.probe",
        );
        trace_counter(
            state.inner(),
            if cache_hit {
                "render-loop.cache-hit"
            } else {
                "render-loop.cache-miss"
            },
        );
        if cache_hit {
            if !state.preview_scheduler.is_current(desired) {
                trace_counter(state.inner(), "render-loop.dropped-stale");
                report_tick_line(
                    &mut tick_line_state,
                    transport.sequence,
                    desired.frame_index,
                    time_ms,
                    transport.playing,
                    loop_t0,
                    0,
                    "dropped-stale",
                );
                tracing::debug!(
                    target: "native_preview",
                    desired_frame = desired.frame_index,
                    stage = "cache-hit",
                    "render.dropped-stale",
                );
                continue;
            }
            let _serve_t0 = std::time::Instant::now();
            if let Some(cached) = cached_frame_rgba(&state.frame_cache, cache_key) {
                // `time_ms` is the outer LEADED target time: a hit publishes
                // the same identity the render path would have produced.
                let rendered = preview_pipeline::RenderedFrame {
                    key: target,
                    time_ms,
                    width: cached.width,
                    height: cached.height,
                    // Cache hits serve RGBA so the live sink never needs a
                    // PNG. The PNG fallback encodes (once per key) downstream.
                    rgba: cached.rgba,
                    texture: None,
                    before_texture: None,
                    device_generation: None,
                    encoded_png: None,
                    // Same shared computation as every other delivery path.
                    // A lock-free read of the current snapshot only — never a
                    // rebuild on this hot path; without one, the failure map.
                    skipped_sources: state
                        .preview_snapshot
                        .current()
                        .map(|s| preview_pipeline::collect_skipped(&s, time_ms))
                        .unwrap_or_else(|| state.media.unresolved_sources()),
                };
                let control = FrameControl::new(
                    transport.sequence,
                    (time_ms.max(0.0) * 1000.0).round() as i64,
                    tick_generation,
                    tick_revision,
                );
                match state.preview_delivery.publish(rendered, control) {
                    Ok(descriptor) => {
                        trace_counter(state.inner(), "render-loop.published");
                        preview_diag::diag().render_outcome("cache-hit", 0, diag_corr);
                        report_tick_line(
                            &mut tick_line_state,
                            transport.sequence,
                            descriptor.frame_index(),
                            time_ms,
                            transport.playing,
                            loop_t0,
                            0,
                            "published-cache",
                        );
                        preview_diag::diag().ring_outcome(
                            "published",
                            preview_diag::Correlation::new(
                                descriptor.frame_index(),
                                transport.sequence,
                                tick_generation,
                                tick_revision,
                                time_ms,
                            ),
                            state.preview_delivery.ready_len() as u64,
                        );
                        consecutive_issues = 0;
                        hold_streak = 0;
                        // A cache hit serves the exact target that was asked
                        // for, so it is evidence the decoder is keeping up and
                        // the latency lead can re-arm.
                        if lead_collapsed {
                            lead_collapsed = false;
                            trace_counter(state.inner(), "render-loop.lead-rearmed");
                        }
                        state.perf.note_publish();
                        tracing::debug!(
                            target: "native_preview",
                            frame = descriptor.frame_index(),
                            timestamp_us = descriptor.timestamp_us(),
                            slot = descriptor.slot(),
                            sequence = descriptor.sequence(),
                            ring_sequence = descriptor.ring_sequence(),
                            generation = descriptor.generation(),
                            revision = descriptor.revision(),
                            "[NATIVE-PREVIEW][PRODUCER] cache-hit published",
                        );
                    }
                    Err(preview_pipeline::PreviewRingError::StaleGeneration {
                        generation,
                        current,
                    }) => {
                        // Superseded between the currency check and publish
                        // (a seek landed mid-render): the ring dropped it so
                        // it cannot overwrite the newer frame. Expected during
                        // seeks — its own counter, never the render-error one.
                        trace_counter(state.inner(), "render-loop.stale-published-dropped");
                        report_tick_line(
                            &mut tick_line_state,
                            transport.sequence,
                            desired.frame_index,
                            time_ms,
                            transport.playing,
                            loop_t0,
                            0,
                            "stale-publish-dropped",
                        );
                        tracing::debug!(
                            target: "native_preview",
                            generation = generation,
                            current = current,
                            "[NATIVE-PREVIEW][PRODUCER] cache-hit dropped (stale generation)",
                        );
                    }
                    Err(_) => {
                        trace_counter(state.inner(), "render-loop.render-error");
                        report_tick_line(
                            &mut tick_line_state,
                            transport.sequence,
                            desired.frame_index,
                            time_ms,
                            transport.playing,
                            loop_t0,
                            0,
                            "render-error",
                        );
                    }
                }
            } else {
                // The key vanished between the `contains` probe and the lookup
                // (a concurrent eviction/supersede). It is not a miss that the
                // generic path will immediately retry, so say so instead of
                // ending the tick silently.
                trace_counter(state.inner(), "render-loop.cache-vanished");
                report_tick_line(
                    &mut tick_line_state,
                    transport.sequence,
                    desired.frame_index,
                    time_ms,
                    transport.playing,
                    loop_t0,
                    0,
                    "cache-vanished",
                );
            }
            trace_perf(state.inner(), "render-loop.cache-serve", _serve_t0);
            continue;
        }

        // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 3. Serve the snapshot (stale-while-revalidate) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
        // The rebuild itself runs on the snapshot-rebuilder thread: serving
        // the last good snapshot here keeps the render loop responsive
        // through an edit (an inline rebuild could block for
        // `SNAPSHOT_BUDGET`). The cold-start case ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â no snapshot has ever
        // succeeded ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â still builds inline so the very first frame does not
        // race the rebuilder's settle sleep.
        let snapshot_t0 = std::time::Instant::now();
        let snapshot_arc = match state.preview_snapshot.current() {
            Some(s) => {
                if s.revision != state.preview_snapshot.revision() || !s.complete {
                    trace_counter(state.inner(), "render-loop.snapshot-stale-serve");
                }
                s
            }
            None => match ensure_snapshot(&state) {
                Some(s) => s,
                None => {
                    trace_counter(state.inner(), "render-loop.snapshot-error");
                    preview_diag::diag().render_outcome("snapshot-missing", 0, diag_corr);
                    report_tick_line(
                        &mut tick_line_state,
                        transport.sequence,
                        desired.frame_index,
                        time_ms,
                        transport.playing,
                        loop_t0,
                        0,
                        "snapshot-missing",
                    );
                    consecutive_issues += 1;
                    if warn_on_issue_streak(consecutive_issues) {
                        tracing::warn!(
                            target: "native_preview",
                            issues = consecutive_issues,
                            "[NATIVE-PREVIEW][RENDER] no snapshot available (monitor keeps last frame)",
                        );
                    }
                    continue;
                }
            },
        };
        let snapshot_us = snapshot_t0.elapsed().as_micros() as u64;

        // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 4. Render the target frame ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
        // Correlated live tick cont'd (Task 1): fan the tick (assigned at
        // the top of this iteration) out to every provider for decoder-side
        // logs. Covers the fast path too, which bypasses the render context.
        for provider in snapshot_arc.providers.values() {
            provider.note_live_tick(live_tick);
        }
        // Fast path first: simple single-video scenes skip evaluation +
        // compositing AND never block on decode (peek-or-hold). A hold
        // publishes nothing ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the monitor keeps its last texture, which is
        // the hold-last-frame rule, not a miss. Anything else falls through
        // to the generic render with pixels identical to before.
        let _fast_t0 = std::time::Instant::now();
        let mut from_fast_path = false;
        let fast_outcome = preview_pipeline::render_frame_fast(
            &mut fast_cache,
            &snapshot_arc,
            time_ms,
            desired.width,
            desired.height,
            fps,
            raster_w,
            raster_h,
            &cancel,
            snapshot_us,
            Some(&state.warm_requests),
        );
        let fast_presented = match fast_outcome {
            preview_pipeline::FastTickOutcome::Presented(presented) => {
                trace_perf(state.inner(), "render-loop.render", _fast_t0);
                from_fast_path = true;
                Some((presented.frame, presented.timing))
            }
            preview_pipeline::FastTickOutcome::HoldLast => {
                trace_counter(state.inner(), "render-loop.fast-hold");
                preview_diag::diag().render_outcome(
                    "fast-hold",
                    0,
                    preview_diag::Correlation::new(
                        desired.frame_index,
                        transport.sequence,
                        tick_generation,
                        tick_revision,
                        time_ms,
                    ),
                );
                hold_streak += 1;
                report_tick_line(
                    &mut tick_line_state,
                    transport.sequence,
                    desired.frame_index,
                    time_ms,
                    transport.playing,
                    loop_t0,
                    0,
                    "held-fast",
                );
                if info_on_hold_streak(hold_streak) {
                    tracing::info!(
                        target: "native_preview",
                        hold_iters = hold_streak,
                        time_ms = time_ms,
                        frame = desired.frame_index,
                        "[NATIVE-PREVIEW][RENDER] live decode holding (monitor keeps last frame)",
                    );
                }
                continue;
            }
            preview_pipeline::FastTickOutcome::Fallback => None,
        };
        // Any iteration that reaches the generic path breaks a hold streak:
        // the stall signature is consecutive holds with nothing else.
        hold_streak = 0;
        let _render_t0 = std::time::Instant::now();
        // Phase 0 frame-identity trace (diagnostic only): the timeline time
        // the renderer is asked for on this tick (LEADED ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â see the latency
        // lead above; `target_frame` is what lands in the cache key).
        trace_counter(state.inner(), "render-loop.render-request");
        preview_diag::diag().render_request(diag_corr);
        tracing::debug!(
            target: "native_preview",
            live_tick = live_tick,
            transport_sequence = transport.sequence,
            desired_frame = desired.frame_index,
            target_frame = target.frame_index,
            generation = tick_generation,
            revision = tick_revision,
            timestamp_us = (time_ms.max(0.0) * 1000.0).round() as i64,
            time_ms = time_ms,
            fps = fps,
            width = desired.width,
            height = desired.height,
            raster_scale = raster_scale,
            "render.request",
        );
        let (rendered, timing) = match fast_presented {
            Some(done) => done,
            None => {
                // Typed per-operation decode configuration: the live raster
                // edge is carried as a value, never written to process-global
                // environment state that still renders could overwrite.
                let decode_edge = (raster_w.max(raster_h)).max(16);
                let decode_config = ner_decoder::PreviewDecodeConfig::with_edge(decode_edge);
                // Future providers opened by the snapshot rebuilder inherit this
                // edge, so a newly spawned ffmpeg stream decodes at the
                // governed raster instead of the 1920 default.
                state.media.set_decode_config(decode_config);
                AppState::apply_decode_config(&snapshot_arc.providers, decode_config);
                // Cancellation is owned by THIS operation's token and passed
                // to the cancellable renderer. It is deliberately NOT injected
                // into the snapshot's shared providers: those Arcs are also
                // used by still renders, and one owner's flag must never abort
                // another owner's decode wait.
                preview_diag::diag().active_stage("render-call", diag_corr);
                let outcome = preview_pipeline::render_frame_cancellable(
                    &mut render_ctx,
                    &snapshot_arc,
                    time_ms,
                    desired.width,
                    desired.height,
                    fps,
                    rate,
                    &cancel,
                    raster_scale,
                );
                preview_diag::diag().active_stage("render-returned", diag_corr);
                trace_perf(state.inner(), "render-loop.render", _render_t0);

                match outcome {
                    Ok(Some((rendered, timing))) => {
                        (rendered, timing.with_snapshot_us(snapshot_us))
                    }
                    Ok(None) => {
                        trace_counter(state.inner(), "render-loop.dropped-superseded");
                        report_tick_line(
                            &mut tick_line_state,
                            transport.sequence,
                            desired.frame_index,
                            time_ms,
                            transport.playing,
                            loop_t0,
                            0,
                            "superseded",
                        );
                        tracing::debug!(
                            target: "native_preview",
                            desired_frame = desired.frame_index,
                            stage = "render",
                            "render.cancelled-superseded",
                        );
                        continue;
                    }
                    Err(e) => {
                        trace_counter(state.inner(), "render-loop.render-error");
                        // Drain partial failure records: without this they
                        // would be attributed to the NEXT frame's guard below.
                        let fetch_failures = render_ctx.take_fetch_failures();
                        // A render that failed because the live decoder had
                        // not produced the frame YET is an UNDERRUN, not a
                        // renderer fault. The gate order below is the same
                        // one the successful-render path uses: a genuine hard
                        // fetch failure first, then the underrun.
                        let underruns = render_ctx.take_live_underruns();
                        if let Some(detail) =
                            AppState::hard_fetch_failure_detail(&fetch_failures)
                        {
                            preview_diag::diag()
                                .render_outcome("hard-fetch-failure", 0, diag_corr);
                            preview_diag::diag()
                                .set_last_error(format!("hard fetch failure: {detail}"));
                            report_tick_line(
                                &mut tick_line_state,
                                transport.sequence,
                                desired.frame_index,
                                time_ms,
                                transport.playing,
                                loop_t0,
                                0,
                                "hard-fetch-failure",
                            );
                            consecutive_issues += 1;
                            if warn_on_issue_streak(consecutive_issues) {
                                tracing::warn!(
                                    target: "native_preview",
                                    desired_frame = desired.frame_index,
                                    time_ms = time_ms,
                                    issues = consecutive_issues,
                                    "[NATIVE-PREVIEW][RENDER] live fetch FAILED: {detail} (keeping last frame)",
                                );
                            }
                            continue;
                        }
                        if underruns > 0 {
                            live_underrun_total += underruns;
                            live_underrun_streak += 1;
                            lead_collapsed = true;
                            state
                                .perf
                                .increment_by("render.live.underruns", underruns);
                            trace_counter(state.inner(), "render-loop.live-underrun");
                            preview_diag::diag().render_underruns(underruns);
                            preview_diag::diag().render_outcome("live-underrun", 0, diag_corr);
                            report_tick_line(
                                &mut tick_line_state,
                                transport.sequence,
                                desired.frame_index,
                                time_ms,
                                transport.playing,
                                loop_t0,
                                0,
                                "held-underrun",
                            );
                            hold_streak += 1;
                            if info_on_hold_streak(hold_streak) {
                                tracing::info!(
                                    target: "native_preview",
                                    hold_iters = hold_streak,
                                    underruns_this_frame = underruns,
                                    underruns_total = live_underrun_total,
                                    underrun_streak = live_underrun_streak,
                                    time_ms = time_ms,
                                    frame = desired.frame_index,
                                    "[NATIVE-PREVIEW][RENDER] live frame unavailable (holding last frame; clock continues)",
                                );
                            }
                            continue;
                        }
                        consecutive_issues += 1;
                        report_tick_line(
                            &mut tick_line_state,
                            transport.sequence,
                            desired.frame_index,
                            time_ms,
                            transport.playing,
                            loop_t0,
                            0,
                            "render-error",
                        );
                        if warn_on_issue_streak(consecutive_issues) {
                            tracing::warn!(
                                target: "native_preview",
                                desired_frame = desired.frame_index,
                                time_ms = time_ms,
                                issues = consecutive_issues,
                                "[NATIVE-PREVIEW][RENDER] live render FAILED: {e:#} (monitor keeps last frame)",
                            );
                        }
                        continue;
                    }
                }
            }
        };
        // Attach the queue-delay span measured at pickup above, so the
        // overrun line and the percentile counters can separate "the
        // renderer was slow" from "the frame waited behind another request".
        // (Fast-path presentations carry it too — the wait happened before
        // either render path ran.)
        let timing = timing.with_queue_us(queue_us);
        // Live-path fetch-failure guard: the on-demand still path fails loudly
        // on provider-present fetch failures (unwritten/black pixels for real
        // media); the worker MUST apply the same policy, or a stalled decode
        // publishes black over a good frame while the clock advances — the
        // black-preview signature. Missing providers (offline media) stay
        // tolerant via the skip list, exactly like stills.
        preview_diag::diag().active_stage("render-result-check", diag_corr);
        let fetch_failures = render_ctx.take_fetch_failures();
        if let Some(detail) = AppState::hard_fetch_failure_detail(&fetch_failures) {
            preview_diag::diag().render_outcome("hard-fetch-failure", 0, diag_corr);
            preview_diag::diag().set_last_error(format!("hard fetch failure: {detail}"));
            report_tick_line(
                &mut tick_line_state,
                transport.sequence,
                desired.frame_index,
                time_ms,
                transport.playing,
                loop_t0,
                0,
                "hard-fetch-failure",
            );
            consecutive_issues += 1;
            if warn_on_issue_streak(consecutive_issues) {
                tracing::warn!(
                    target: "native_preview",
                    desired_frame = desired.frame_index,
                    time_ms = time_ms,
                    issues = consecutive_issues,
                    "[NATIVE-PREVIEW][RENDER] live fetch FAILED: {detail} (keeping last frame)",
                );
            }
            continue;
        }
        // Live underrun guard: the non-blocking acquire could not serve a
        // required frame (stream still filling, or a proven dead tail).
        // Publishing would composite a HOLE over the good frame, so the
        // worker holds its last published frame instead — the playback
        // clock keeps moving, which is the whole point of the non-blocking
        // path. A streak of these is a hold, not a render failure.
        let live_underruns = render_ctx.take_live_underruns();
        if live_underruns > 0 {
            live_underrun_total += live_underruns;
            live_underrun_streak += 1;
            // Collapse the lead for the next iteration so the worker asks
            // for the position the decoder actually has, instead of
            // re-requesting a target it can never serve.
            lead_collapsed = true;
            state
                .perf
                .increment_by("render.live.underruns", live_underruns);
            trace_counter(state.inner(), "render-loop.live-underrun");
            preview_diag::diag().render_underruns(live_underruns);
            preview_diag::diag().render_outcome("live-underrun", 0, diag_corr);
            hold_streak += 1;
            // The frame was NOT produced. Say so in the same correlated line
            // the published path uses, so the two are directly comparable.
            report_tick_line(
                &mut tick_line_state,
                transport.sequence,
                desired.frame_index,
                time_ms,
                transport.playing,
                loop_t0,
                0,
                "held-underrun",
            );
            if info_on_hold_streak(hold_streak) {
                tracing::info!(
                    target: "native_preview",
                    hold_iters = hold_streak,
                    underruns_this_frame = live_underruns,
                    underruns_total = live_underrun_total,
                    underrun_streak = live_underrun_streak,
                    time_ms = time_ms,
                    frame = desired.frame_index,
                    "[NATIVE-PREVIEW][RENDER] live frame unavailable (holding last frame; clock continues)",
                );
            }
            continue;
        }
        live_underrun_streak = 0;
        // Black-frame signal (same condition the still path warns on): the
        // evaluator marked clips visible but none reached a compositing
        // branch. Warn only — publish policy is unchanged.
        let (evaluated, visible, rendered_clips) = timing.clip_coverage();
        if visible > 0 && rendered_clips == 0 {
            consecutive_issues += 1;
            if warn_on_issue_streak(consecutive_issues) {
                tracing::warn!(
                    target: "native_preview",
                    desired_frame = desired.frame_index,
                    time_ms = time_ms,
                    evaluated = evaluated,
                    visible = visible,
                    issues = consecutive_issues,
                    "[NATIVE-PREVIEW][RENDER] live BLACK-FRAME evaluated-visible but rendered=0 (published anyway; correlate fetch/[EVAL_DATA] lines)",
                );
            }
        }
        state.perf.record_timing(&timing);
        // Render half of the latency lead: smoothed so one slow frame (a
        // cold decode) lifts the lead for a few frames instead of one.
        // Seed on the first sample so an EMA of 0 never masquerades as
        // "instant".
        let frame_total_us = timing.frame_total_us();
        render_ema_us = if render_ema_us == 0.0 {
            frame_total_us as f64
        } else {
            render_ema_us * 0.875 + frame_total_us as f64 * 0.125
        };
        tracing::debug!(
            target: "native_preview",
            frame_index = timing.frame_index(),
            dropped = timing.dropped(),
            "render.timing",
        );

        // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 4b. Drop renders superseded by an explicit transition or edit ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
        // A render that outlived a play / pause / seek / edit targeted an
        // older state and must not overwrite newer pixels. This drops ONLY
        // on explicit generation/revision changes ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â never because the
        // playhead merely advanced ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â so a slow renderer still delivers every
        // completed frame instead of starving into a vacuum.
        if !state.render_output_is_current(tick_generation, tick_revision) {
            trace_counter(state.inner(), "render-loop.dropped-superseded");
            preview_diag::diag().render_outcome("superseded", 0, diag_corr);
            report_tick_line(
                &mut tick_line_state,
                transport.sequence,
                desired.frame_index,
                time_ms,
                transport.playing,
                loop_t0,
                0,
                "superseded",
            );
            tracing::debug!(
                target: "native_preview",
                desired_frame = desired.frame_index,
                "render.dropped-superseded",
            );
            continue;
        }

        // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 5. Deliver the newest COMPLETED frame ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
        // A render that outlived its frame window (an ffmpeg spawn alone costs
        // more than 33 ms) must still be delivered: the worker always targets
        // the latest desired index, so each completed render is newer than the
        // previous publication and delivery moves monotonically forward (at
        // render rate, not 30 fps ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â smoothness is a later optimization).
        // Dropping a stale render into a vacuum starved delivery entirely
        // (measured H1: 22 renders, 21 drops, zero publications while the clock
        // advanced ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â audio over a frozen frame). Renders superseded by an
        // explicit transition or edit were already discarded in 4b above;
        // everything reaching here is published, and the ringÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢s newest-wins
        // policy only drops a frame a newer one replaces ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â never into a
        // vacuum.
        //
        // The cheap cache-hit path above keeps its `is_current` guard: that
        // lookup is sub-millisecond, so the guard cannot starve delivery.

        // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 6. Insert rasterized frame into the legacy cache ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
        // Fast frames skip the insert: a peeked PTS is tolerance-matched, so
        // serving it later under an exact frame key would poison scrub/loop
        // replay with an approximate frame. The ring (newest-wins live
        // delivery) is the only place fast pixels land.
        let _insert_t0 = std::time::Instant::now();
        if !from_fast_path {
            // ONE hold covers the era check and the insert; see
            // `AppState::live_cache_insert`. It must not be re-entered with
            // `AppState::cache_insert_is_current`, which acquires the same
            // non-reentrant mutex and parks the render worker forever.
            match state.live_cache_insert(
                cache_key,
                RgbaFrame::new(rendered.width, rendered.height, rendered.rgba.clone()),
                fps,
                tick_generation,
                tick_revision,
            ) {
                LiveCacheInsert::Inserted => {}
                LiveCacheInsert::Superseded { cache_revision } => {
                    // A content edit (or an explicit transition) committed
                    // between the supersede check above and this insert.
                    // `note_preview_content_edit` moves the cache revision under
                    // this same mutex and clears the era; inserting this
                    // pre-edit frame now would serve stale pixels after the
                    // edit ("my effect change did not show up" signature). Drop
                    // the INSERT only — the publish below is already gated by
                    // the ring's stale-generation check.
                    trace_counter(state.inner(), "render-loop.cache-insert-superseded");
                    tracing::debug!(
                        target: "native_preview",
                        frame_index = cache_key.frame_index,
                        tick_revision,
                        cache_revision = cache_revision,
                        "render.cache-insert-superseded",
                    );
                }
            }
        }
        trace_perf(state.inner(), "render-loop.cache-insert", _insert_t0);

        // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 7. Publish to the preview ring ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
        // Publishing completes in O(1); the delivery worker runs on its own
        // thread. (Publication is traced inside `PreviewRing::publish`, so no
        // duplicate log here.) Every completed render is published: targets are
        // sampled fresh each iteration, so publications are monotonic and the
        // ringÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢s newest-wins policy handles supersession.
        preview_diag::diag().active_stage("ring-publish", diag_corr);
        let control = FrameControl::new(
            transport.sequence,
            (time_ms.max(0.0) * 1000.0).round() as i64,
            tick_generation,
            tick_revision,
        );
        // Delivered dims for the overrun line below (`rendered` moves into
        // the ring publish). The still path reports raster vs delivered for
        // the same reason: a small monitor can hide a canvas-sized raster.
        let (pub_w, pub_h) = (rendered.width, rendered.height);
        let pub_is_gpu = rendered.texture.is_some();
        preview_diag::diag().render_outcome("completed", frame_total_us, diag_corr);
        match state.preview_delivery.publish(rendered, control) {
            Ok(descriptor) => {
                preview_diag::diag().ring_outcome(
                    "published",
                    preview_diag::Correlation::new(
                        descriptor.frame_index(),
                        transport.sequence,
                        tick_generation,
                        tick_revision,
                        time_ms,
                    ),
                    state.preview_delivery.ready_len() as u64,
                );
                preview_diag::diag().active_stage(
                    "ring-published",
                    preview_diag::Correlation::new(
                        descriptor.frame_index(),
                        transport.sequence,
                        tick_generation,
                        tick_revision,
                        time_ms,
                    ),
                );
                trace_counter(state.inner(), "render-loop.published");
                if pub_is_gpu {
                    state.perf.increment("render-loop.gpu-frame-published");
                }
                consecutive_issues = 0;
                hold_streak = 0;
                // ONE correlated line per second: the frame was PRODUCED and
                // PUBLISHED. The decoder's lines carry the same frame index,
                // so "produced" and "presented" can be read as one story.
                report_tick_line(
                    &mut tick_line_state,
                    transport.sequence,
                    desired.frame_index,
                    time_ms,
                    transport.playing,
                    loop_t0,
                    frame_total_us,
                    "published",
                );
                // A real publication proves the decoder served the target we
                // asked for: re-arm the A/V latency lead for the next frame.
                if lead_collapsed {
                    lead_collapsed = false;
                    trace_counter(state.inner(), "render-loop.lead-rearmed");
                }
                // Rolling rate window: the ONLY native-side measure of achieved
                // frame rate. `sharedArrivalsPerSec` on the JS side counts what
                // the WebView received; this counts what the renderer produced,
                // so the two together localise a shortfall to one side.
                state.perf.note_publish();
                // Into the shared performance ring: this frame's stage
                // breakdown, with the delivery size attached. The ring is
                // opt-in, so when it is off this is ONE relaxed atomic read
                // and a return — the render thread is never blocked by a
                // reader.
                preview_perf::record_sample(
                    &diag_corr,
                    &timing.with_output_size(pub_w, pub_h),
                    "png",
                    0,
                    true,
                    false,
                    budget.as_micros() as u64,
                );
                tracing::debug!(
                    target: "native_preview",
                    frame = descriptor.frame_index(),
                    timestamp_us = descriptor.timestamp_us(),
                    slot = descriptor.slot(),
                    sequence = descriptor.sequence(),
                    ring_sequence = descriptor.ring_sequence(),
                    generation = descriptor.generation(),
                    revision = descriptor.revision(),
                    "[NATIVE-PREVIEW][PRODUCER] render published",
                );
            }
            Err(preview_pipeline::PreviewRingError::StaleGeneration {
                generation,
                current,
            }) => {
                // Same supersede-at-publish case as the cache-serve path: a
                // seek bumped the generation mid-render. Dropped by the ring,
                // counted separately from genuine render errors.
                trace_counter(state.inner(), "render-loop.stale-published-dropped");
                report_tick_line(
                    &mut tick_line_state,
                    transport.sequence,
                    desired.frame_index,
                    time_ms,
                    transport.playing,
                    loop_t0,
                    0,
                    "stale-publish-dropped",
                );
                preview_diag::diag().ring_outcome(
                    "stale-generation",
                    diag_corr,
                    state.preview_delivery.ready_len() as u64,
                );
                preview_diag::diag().event(
                    "ring",
                    "stale-generation-detail",
                    diag_corr,
                    current as i64,
                    Some(format!("frame_gen={generation} ring_gen={current}")),
                );
                tracing::debug!(
                    target: "native_preview",
                    generation = generation,
                    current = current,
                    "[NATIVE-PREVIEW][PRODUCER] render dropped (stale generation)",
                );
                // The frame was rendered but never published: it is a
                // SUPERSEDED frame, not a delivered one, and the report must
                // say so rather than counting it as presented.
                preview_perf::record_sample(
                    &diag_corr,
                    &timing.with_output_size(pub_w, pub_h),
                    "png",
                    0,
                    false,
                    true,
                    budget.as_micros() as u64,
                );
                continue;
            }
            Err(_) => {
                trace_counter(state.inner(), "render-loop.render-error");
                report_tick_line(
                    &mut tick_line_state,
                    transport.sequence,
                    desired.frame_index,
                    time_ms,
                    transport.playing,
                    loop_t0,
                    0,
                    "render-error",
                );
                preview_diag::diag().ring_outcome(
                    "invalid",
                    diag_corr,
                    state.preview_delivery.ready_len() as u64,
                );
                preview_diag::diag().render_outcome("error", 0, diag_corr);
                continue;
            }
        }
        {
            let budget_us = budget.as_micros() as u64;
            // THE COST THE GOVERNOR IS ALLOWED TO ACT ON: the part of this
            // frame that a SMALLER RASTER would actually make cheaper
            // (per-pixel work).
            //
            // Fixed overhead — graph construction, per-node dispatch, the
            // source-rate decode — is EXCLUDED on purpose: shrinking the
            // preview cannot recover it, so a frame that overruns purely on
            // fixed overhead must NOT step the resolution down. The same
            // model drives the recovery direction, so the policy is
            // consistent in both directions.
            let sensitive_us = timing.resolution_sensitive_us();
            let sensitive_over_budget = sensitive_us > budget_us.saturating_mul(8) / 10;
            let sensitive_under_budget = sensitive_us < budget_us.saturating_mul(5) / 10;
            if preview_pipeline::deadline_exceeded_rate(loop_t0, rate) {
                trace_counter(state.inner(), "render-loop.overrun");
                tracing::debug!(
                    target: "native_preview",
                    budget_ms = budget.as_millis() as u64,
                    elapsed_ms = loop_t0.elapsed().as_millis() as u64,
                    raster_scale = raster_scale,
                    governor_m = governor_m,
                    sensitive_ms = sensitive_us as f64 / 1000.0,
                    "render.overrun",
                );
                // ONE info line per second, not one per over-budget frame.
                // `sensitive=` is the governor's basis — the cost a smaller
                // raster would have reduced — so a reader can see WHY the
                // governor did or did not act, instead of having to infer it
                // from the stage breakdown.
                //
                // `queue_wait_def` names what `queue=` MEASURES, because a
                // line that says only "queue=27ms" invites the reader to add
                // it to `total` (or to blame the renderer for it). It is the
                // enqueue wait: desired-publish on the clock thread → this
                // worker's pickup, so it is reported NEXT TO the render time
                // and deliberately OUTSIDE it.
                let now_ms = preview_diag::now_ms();
                let last_line_ms = LAST_OVERRUN_LINE_MS.load(Ordering::Relaxed);
                if now_ms.saturating_sub(last_line_ms) >= 1000 {
                    LAST_OVERRUN_LINE_MS.store(now_ms, Ordering::Relaxed);
                    let loop_extra_us =
                        (loop_t0.elapsed().as_micros() as u64).saturating_sub(timing.frame_total_us());
                    tracing::info!(
                        target: "native_preview",
                        live_tick = live_tick,
                        "[NATIVE-PREVIEW][RENDER] live overrun frame=#{} budget={}ms gov={} sensitive={}ms {} queue_wait_def=desired_publish_to_worker_pickup_excluded_from_total",
                        timing.frame_index(),
                        budget.as_millis(),
                        governor_m,
                        sensitive_us as f64 / 1000.0,
                        timing
                            .with_output_size(pub_w, pub_h)
                            .stage_summary(loop_extra_us, "loop"),
                    );
                }
            }
            // ── Governor streaks: driven by the RESOLUTION-SENSITIVE cost ──
            //
            // Over:  the pixel work is the bottleneck.
            // Under: the pixel work has room, so the resolution can go back.
            // Neither: inconclusive — hold, and reset both streaks so the
            // hysteresis cannot accumulate across unrelated conditions.
            if sensitive_over_budget {
                governor_over = governor_over.saturating_add(1);
                governor_under = 0;
            } else if sensitive_under_budget {
                // Sustained headroom in the cost the governor can actually
                // change: step back up. The long streak (45 renders is about
                // 1.5 s at 30 fps) is the hysteresis that stops the governor
                // oscillating.
                governor_under = governor_under.saturating_add(1);
                governor_over = 0;
            } else {
                governor_over = 0;
                governor_under = 0;
            }
            // One decision, one cost model, both directions. Quality counters
            // make the trade visible in `octavius_perf_snapshot`.
            match governor_decision(
                sensitive_us,
                budget_us,
                governor_over,
                governor_under,
                governor_m < 1.0,
            ) {
                GovernorDecision::StepDown => {
                    governor_over = 0;
                    if let Some(next) = governor_step_down(governor_m) {
                        governor_m = next;
                        trace_counter(state.inner(), "render-loop.quality-down");
                    }
                }
                GovernorDecision::StepUp => {
                    governor_under = 0;
                    governor_m = governor_step_up(governor_m);
                    trace_counter(state.inner(), "render-loop.quality-up");
                }
                GovernorDecision::Hold => {}
            }
        }
        // ------------------------------------------------------------------
        // PR2 Stage C: bounded priority work for the REST of this iteration.
        //
        // The current frame is already published above, so anything done here
        // is strictly spare work. The decision is pure and lives in
        // `preview_scheduler`; this block only executes it, and only ever
        // CACHE-INSERTS the primed frame � it never publishes, never touches
        // the clock's desired frame, and is dropped wholesale if the era
        // moved (`cache_insert_is_current`). A primed frame becomes visible
        // only when a later iteration legitimately requests that exact frame.
        // ------------------------------------------------------------------
        if !lead_collapsed {
            let budget_us = budget.as_micros() as u64;
            let elapsed_us = loop_t0.elapsed().as_micros() as u64;
            let ahead_index = target.frame_index.saturating_add(1);
            let warm_index = next_transition_frame_index(&snapshot_arc.project, time_ms, fps);
            // Both cache probes share ONE `frame_cache` hold (this is the
            // function that `no_statement_acquires_the_preview_lock_twice`
            // guards against repeating elsewhere).
            let (ahead_cached, warm_cached) = {
                let cache = state.frame_cache.lock();
                let ahead_key = preview_pipeline::PreviewFrameKey {
                    frame_index: ahead_index,
                    width: cfg.width,
                    height: cfg.height,
                }
                .to_cache_key(fps, raster_w, raster_h);
                let ahead_cached = cache.contains(ahead_key);
                let warm_cached = warm_index
                    .map(|index| {
                        let key = preview_pipeline::PreviewFrameKey {
                            frame_index: index,
                            width: cfg.width,
                            height: cfg.height,
                        }
                        .to_cache_key(fps, raster_w, raster_h);
                        cache.contains(key)
                    })
                    .unwrap_or(true);
                (ahead_cached, warm_cached)
            };
            let plan = preview_scheduler::plan_preview_work(&preview_scheduler::WorkRequest {
                target_index: target.frame_index,
                fps,
                duration_ms,
                elapsed_us,
                budget_us,
                ahead_cached,
                warm_frame_index: warm_index,
                warm_cached,
                // A starved pipeline prefetches nothing: the primed frame is
                // by definition one the decoder has not produced yet.
                starved: live_underrun_streak > 0 || hold_streak > 0,
            });
            if let Some(prime_index) = plan.primed_frame() {
                let prime_t0 = std::time::Instant::now();
                // Exact rational time for the primed frame. The legacy f64
                // helper could land on the neighbouring frame at 29.97/23.976
                // and cache those pixels under the authoritative index.
                let prime_time_ms = compute_time_for_frame_rate(prime_index, rate);
                let prime_key = preview_pipeline::PreviewFrameKey {
                    frame_index: prime_index,
                    width: cfg.width,
                    height: cfg.height,
                }
                .to_cache_key(fps, raster_w, raster_h);
                trace_counter(state.inner(), "render-loop.prime-attempt");
                // Own token only — see the live path above; shared providers
                // must never inherit this operation's cancellation.
                let primed = preview_pipeline::render_frame_cancellable(
                    &mut render_ctx,
                    &snapshot_arc,
                    prime_time_ms,
                    desired.width,
                    desired.height,
                    fps,
                    rate,
                    &cancel,
                    raster_scale,
                );
                // Drain the prime's own failure/underrun records so they can
                // never be charged to the NEXT live frame's guards (this is the
                // same rule the live path follows after its render). The prime
                // itself is best-effort: it does not raise `consecutive_issues`
                // and does not collapse the lead, because a speculative frame
                // that misses says nothing about the live frame.
                let _ = render_ctx.take_fetch_failures();
                let _ = render_ctx.take_live_underruns();
                match primed {
                    Ok(Some((frame, _prime_timing))) => {
                        // The currentness test and the insert must be ONE
                        // atomic step. `cache_insert_is_current` takes the
                        // cache lock, releases it, and the insert takes it
                        // again — an edit landing in that window would slip a
                        // pre-edit frame into the post-edit era, which is
                        // exactly the defect `live_cache_insert` exists to
                        // prevent. Use the atomic helper.
                        match state.live_cache_insert(
                            prime_key,
                            RgbaFrame::new(frame.width, frame.height, frame.rgba),
                            fps,
                            tick_generation,
                            tick_revision,
                        ) {
                            LiveCacheInsert::Inserted => {
                                trace_counter(state.inner(), "render-loop.primed");
                                tracing::debug!(
                                    target: "native_preview",
                                    primed_frame = prime_index,
                                    target_frame = target.frame_index,
                                    kind = ?plan,
                                    prime_ms = prime_t0.elapsed().as_micros() as u64,
                                    "render.primed",
                                );
                            }
                            LiveCacheInsert::Superseded { .. } => {
                                trace_counter(state.inner(), "render-loop.prime-superseded");
                            }
                        }
                    }
                    Ok(None) => {
                        trace_counter(state.inner(), "render-loop.prime-cancelled");
                    }
                    Err(_) => {
                        trace_counter(state.inner(), "render-loop.prime-failed");
                    }
                }
            }
        }
        // Wall time of the whole loop iteration, including everything the stage
        // timers do NOT cover: the scheduler sample, the frame-cache probe, the
        // cache insert, and the ring publish.
        //
        // `render-loop.render` measures the render call alone, so the pair
        // separates "the renderer is slow" from "the loop is slow somewhere
        // else" (lock contention on the store, cache insert, publish
        // backpressure). Without the wall figure a slow iteration is
        // unattributable, because the stages sum to less than the iteration.
        state.perf.record(
            "render.loop.iteration",
            loop_t0.elapsed().as_micros() as u64,
        );
    }
}

/// Build / refresh the snapshot if the project's render-relevant slices
/// changed since the last build. Returns `Some(Arc<RenderSnapshot>)` when
/// the snapshot is ready; `None` only when no snapshot has ever succeeded.
///

/// Find the first transition/clip boundary frame index strictly after
/// `from_time_ms`. Uses the same representative times the decode warmer uses.
/// Returns `None` if no boundary exists before the timeline end.
pub(crate) fn next_transition_frame_index(project: &octavius_core::model::Project, from_time_ms: f64, fps: f64) -> Option<u64> {
    let reps = octavius_playback::scene::representative_warm_times(project, fps);
    reps.iter()
        .find(|&&t| t > from_time_ms + 1e-6)
        .map(|&t| (t * fps / 1000.0).round() as u64)
}

