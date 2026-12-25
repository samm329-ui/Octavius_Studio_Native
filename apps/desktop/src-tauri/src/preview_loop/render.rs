use crate::*;
use std::sync::atomic::Ordering;
use super::types::*;
use super::governor::*;
use super::perf::*;
use super::warmer_and_rebuilder::*;

/// R3: speculative prime rendering is disabled until it can be proven not to
/// consume frames live playback needs or cache incomplete results. It remains
/// implemented so it can be re-enabled behind measurement, per the plan.
const SPECULATIVE_PRIME_ENABLED: bool = false;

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
    let supervisor = app.state::<AppState>().supervisor.clone();
    let registered = supervisor.spawn_thread("preview-render-worker", move |stop| {
        // Diagnostic boundary ONLY. `run_guarded` records an unwinding
        // panic as evidence and then re-raises it, so this never converts
        // a failure into a success or swallows a panic — it only makes a
        // worker that silently vanished observable. No behavior change.
        preview_diag::run_guarded(move || {
            render_worker_main(app, stop);
            Ok(())
        });
    });
    match registered {
        Ok(_) => preview_diag::diag().worker_spawned("preview-render-worker"),
        Err(error) => tracing::error!(
            target: "lifecycle",
            "[SUPERVISOR] preview-render-worker registration failed: {error}"
        ),
    }
}

/// Report the interval from the first tick that observed a backward playhead
/// jump (the loop fold) to the first frame actually published afterwards.
///
/// This is the only honest end-to-end number for "did the wrap cost a
/// starvation interval": decode readiness, scaling, and ring publication all
/// have to complete before a frame is visible, and a hold delays it further.
fn note_wrap_to_first_frame(
    wrap_started: &mut Option<std::time::Instant>,
    time_ms: f64,
    frame_index: u64,
) {
    if let Some(t0) = wrap_started.take() {
        let elapsed_ms = t0.elapsed().as_millis() as u64;
        tracing::info!(
            target: "native_preview",
            wrap_to_first_frame_ms = elapsed_ms,
            frame = frame_index,
            time_ms = time_ms,
            "[NATIVE-PREVIEW][RENDER] loop wrap -> first frame",
        );
    }
}

/// Park on the shared preview waker until notified, but never past shutdown.
///
/// The generation is snapshotted by the caller BEFORE it checks its run
/// condition, preserving `PreviewWaker`'s no-lost-wakeup contract. The token
/// alone cannot wake a condition variable, so the shutdown sequence calls
/// `PreviewWaker::notify()` after cancelling it.
fn wait_for_preview_change_or_stop(
    waker: &preview_pipeline::PreviewWaker,
    stop: &tokio_util::sync::CancellationToken,
    last_generation: u64,
) -> bool {
    if stop.is_cancelled() {
        return false;
    }
    waker.wait_for_change(last_generation);
    !stop.is_cancelled()
}

pub(crate) fn render_worker_main(app: tauri::AppHandle, stop: tokio_util::sync::CancellationToken) {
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
    // Native presentation skips the GPU→CPU readback entirely. Re-evaluated
    // every tick so a late attach or a fail-closed detach takes effect without
    // restarting this worker; flag off keeps the byte-for-byte ORPV path.
    render_ctx.set_readback_enabled(!crate::preview_surface::active_for(app.state::<AppState>().inner()));
    // Native playback fast path (Fix 1): one compiled plan per (snapshot
    // revision, raster size) for simple single-video scenes. Anything the
    // plan refuses falls through to the generic path below with zero
    // behavior change.
    let mut fast_cache = preview_pipeline::FastPathCache::new();
    // Snapshot reuse slot: the worker reads the snapshot several times per
    // iteration (geometry, skip list, serve). Keyed by (generation, revision)
    // so a seek/transport move or a content edit is always a miss, and a hit
    // serves the exact same immutable `Arc` the cache holds — no re-lock and
    // no re-clone per read.
    let mut snapshot_reuse = preview_pipeline::SnapshotReuse::new();
    // Last warming identity (playback generation + served snapshot revision)
    // this worker invalidated the decode queue for. A move is a seek,
    // transport supersession or snapshot publication; queued work from the
    // old era must not survive it.
    let mut last_warm_identity: Option<octavius_playback::scene::WarmIdentity> = None;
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
    // PRA-09 Gate 1: generation-confined decode stamps are invalidated
    // whenever the tick generation changes (seek/edit supersession), so
    // a stamp produced under an earlier generation can never be consumed
    // by a later generation's eval.
    let mut last_decode_stamp_generation: u64 = u64::MAX;
    // Loop-boundary timing (diagnostic): armed when the scheduler's desired
    // frame jumps backwards (the engine folded the playhead at a wrap), and
    // consumed by the next published frame. This is the interval the
    // loop-boundary retention exists to remove; without it a wrap shows up
    // only as an `liveUnderrun` increment 50–180 ms later.
    let mut last_desired_index: Option<u64> = None;
    let mut wrap_started: Option<std::time::Instant> = None;
    // Correlated live tick (Task 1): per-render-tick id fanned out to the
    // render context and every provider before any fetch.
    let mut live_tick: u64 = 0;
    // One-per-second supply record for the 4K freeze investigation.
    // Behaviour-neutral: the same `stream_diagnostics()` call already ran every
    // tick at this site; only the reporting is new, and it is throttled so it
    // never logs per frame.
    let mut last_supply_at = std::time::Instant::now();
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
        // No new render work is admitted after shutdown begins. An
        // already-running render is allowed to finish; the shutdown sequence
        // also flips the live cancellation flag to abort it at a stage
        // boundary where the renderer supports that.
        if stop.is_cancelled() {
            break;
        }
        let now = std::time::Instant::now();
        if let Some(remaining) = next_tick.checked_duration_since(now) {
            if !remaining.is_zero() {
                std::thread::sleep(remaining);
            }
        }
        if stop.is_cancelled() {
            break;
        }
        let state = app.state::<AppState>();
        let want_readback = !crate::preview_surface::active_for(&*state);
        if render_ctx.is_readback_enabled() != want_readback {
            render_ctx.set_readback_enabled(want_readback);
        }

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
        // Wave 2C-4: the application-owned profile is authoritative for this
        // long-lived context too. `set_rendering_profile` retires the GPU
        // pipeline when the profile changes, so graph format, bind groups and
        // held media textures can never carry RGBA8/FP16 state across the
        // switch. The cache is aligned here as well for the live worker's own
        // probes; `set_profile` is a no-op unless the profile really changed.
        if render_ctx.rendering_profile() != cfg.rendering_profile {
            render_ctx.set_rendering_profile(cfg.rendering_profile);
            state.frame_cache.lock().set_profile(cfg.rendering_profile);
        }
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
            let woke = wait_for_preview_change_or_stop(&state.preview_waker, &stop, generation);
            preview_diag::diag().worker_wait_exit(_wait_t0.elapsed().as_micros() as u64);
            if !woke {
                break;
            }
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
        if last_decode_stamp_generation != u64::MAX
            && last_decode_stamp_generation != tick_generation
        {
            ner_protocol::perf::invalidate_decode_stamps();
        }
        last_decode_stamp_generation = tick_generation;
        let tick_revision = state.preview_snapshot.revision();
        // One snapshot read per era: every read below (geometry, skip list,
        // serve) shares this handle instead of re-locking the cache and
        // re-cloning the Arc. A miss re-reads the authoritative cache exactly
        // as before; a generation or revision move is ALWAYS a miss, so a
        // snapshot can never be served under an identity it was not
        // validated against. A hit serves the same `Arc`, so pixels are
        // identical by construction.
        let snapshot_epoch = preview_pipeline::SnapshotEpoch {
            generation: tick_generation,
            revision: tick_revision,
        };
        let snapshot_view = match snapshot_reuse.get(snapshot_epoch) {
            Some(snapshot) => {
                trace_counter(state.inner(), "render-loop.snapshot-reuse-hit");
                Some(snapshot)
            }
            None => {
                trace_counter(state.inner(), "render-loop.snapshot-reuse-miss");
                let current = state.preview_snapshot.current();
                if let Some(snapshot) = current.as_ref() {
                    snapshot_reuse.store(snapshot_epoch, Arc::clone(snapshot));
                }
                current
            }
        };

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
        // A backward jump of more than one frame is the engine's loop fold.
        // (A seek also looks like this; the timing is still the right number
        // for "first frame after the discontinuity".)
        if let Some(previous) = last_desired_index {
            if desired.frame_index.saturating_add(1) < previous {
                wrap_started = Some(std::time::Instant::now());
            }
        }
        last_desired_index = Some(desired.frame_index);
        // CACHE SKIP (channel A optimization): when the reader worker
        // already published THIS exact frame from a validated cached
        // segment, a live render would be redundant work on the same
        // thread budget — skip it. The marker only survives a successful
        // ring publish (see `reader.rs`), so the skip can never blank the
        // monitor: no marker → live renders, exactly as before. Disabling
        // the pipeline clears the marker immediately.
        if state.preview_render.cached_frame_published(desired.frame_index) {
            tracing::debug!(
                target: "native_preview",
                frame = desired.frame_index,
                "render-loop: channel-A cache-skip fired (reader frame reused)",
            );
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
        // Diagnostic (channel-A trace): the reader published SOME frame but
        // not the desired one — the skip can never fire while the marker
        // lags the playhead. Logged only when a marker exists.
        {
            let marker = state.preview_render.last_cached_published();
            if marker != u64::MAX {
                tracing::debug!(
                    target: "native_preview",
                    desired = desired.frame_index,
                    marker = marker,
                    "render-loop: cache-skip miss (reader marker lags desired)",
                );
            }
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
        let (rate, canvas_w, canvas_h, duration_ms) = if let Some(snap) = snapshot_view.as_ref() {
            let r = octavius_core::selectors::select_frame_rate(&snap.project);
            let (cw, ch) = select_canvas(&snap.project);
            (r, cw, ch, select_duration(&snap.project))
        } else {
            let s = state.store.lock();
            let r = octavius_core::selectors::select_frame_rate(&s.project);
            let (cw, ch) = select_canvas(&s.project);
            (r, cw, ch, select_duration(&s.project))
        };
        let fps = rate.as_f64().clamp(1.0, 120.0);
        // Canvas geometry + timeline duration in ONE store hold (fps above is
        // a second hold ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â keep it to these two statements).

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
        // Use the same cap for generic rendering and the simple-video path.
        const LIVE_MAX_DECODE_EDGE: u32 = 1920;
        let decode_edge = raster_w.max(raster_h).clamp(16, LIVE_MAX_DECODE_EDGE);
        // SIZE TRACE — one line per distinct geometry, never per frame.
        //
        // Four numbers have been conflated in every report of this defect:
        // what the UI asked for (cfg), what the decoder was told to produce
        // (decode_edge), what the compositor actually rasterised, and what
        // GStreamer finally negotiated. This line publishes the first three;
        // the decoder publishes the fourth once per window. Packed into one
        // atomic so the comparison costs a single relaxed load on the hot path.
        {
            const BITS: u32 = 12;
            let key = (u64::from(cfg.width) & 0xFFF)
                | ((u64::from(cfg.height) & 0xFFF) << BITS)
                | ((u64::from(decode_edge) & 0xFFF) << (BITS * 2))
                | ((u64::from(raster_w) & 0xFFF) << (BITS * 3))
                | ((u64::from(raster_h) & 0xFFF) << (BITS * 4));
            static LAST_SIZE_KEY: std::sync::atomic::AtomicU64 =
                std::sync::atomic::AtomicU64::new(u64::MAX);
            if LAST_SIZE_KEY.swap(key, Ordering::Relaxed) != key {
                tracing::info!(
                    target: "native_preview",
                    transport_w = cfg.width,
                    transport_h = cfg.height,
                    decode_edge,
                    raster_w,
                    raster_h,
                    raster_scale = raster_scale,
                    canvas_w,
                    canvas_h,
                    "[NATIVE-PREVIEW][SIZE]"
                );
            }
        }
        // Carry BOTH axes: an edge-only config cannot distinguish a 16:9 box
        // from a 4:3 one, and edge fitting stretches non-16:9 sources. The
        // decoder fits the source into this box without changing its aspect.
        let decode_config = ner_decoder::PreviewDecodeConfig::with_output_box_limited(
            raster_w,
            raster_h,
            LIVE_MAX_DECODE_EDGE,
        );
        state.media.set_decode_config(decode_config);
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
        // PRA-06: while a play preroll is armed the lead is zero so the
        // worker renders the exact start frame the ready-check waits for
        // (see `lead_frames_for`). Brief leaf-lock read; released before
        // any other lock is taken on this tick.
        let preroll_armed = state.playback_preroll.lock().is_some();
        let lead_frames = preview_pipeline::lead_frames_for(
            lead_us,
            rate,
            lead_collapsed,
            MAX_LEAD_FRAMES,
            preroll_armed,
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
        // Wave 2C-2: the cache key carries the authoritative rendering
        // profile. A quality-profile lookup asks for FP16 working data; an
        // RGBA8 boundary artifact cannot satisfy it. Selecting the profile
        // here also clears the cache once when the profile actually changes.
        let rendering_profile = render_ctx.rendering_profile();
        let cache_key =
            target.to_cache_key_for_profile(fps, raster_w, raster_h, rendering_profile);
        // Single `contains` probe whose result is reused below (diagnostic
        // trace only ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the lookup itself is unchanged).
        let cache_hit = {
            let mut cache = state.frame_cache.lock();
            cache.set_profile(rendering_profile);
            cache.contains(cache_key)
        };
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
                state.render_scheduler.record_obsolete_discard();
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
            // PRA-09 Gate 1: tag cache-served frames at their source.
            // No decode stamp is fabricated for cache hits.
            ner_protocol::perf::note_frame_source(
                target.frame_index,
                tick_generation,
                ner_protocol::perf::FrameSource::CacheHit,
            );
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
                    skipped_sources: snapshot_view
                        .as_ref()
                        .map(|s| preview_pipeline::collect_skipped(s, time_ms))
                        .unwrap_or_else(|| state.media.unresolved_sources()),
                };
                let control = FrameControl::new(
                    transport.sequence,
                    (time_ms.max(0.0) * 1000.0).round() as i64,
                    tick_generation,
                    tick_revision,
                );
                match state
                    .preview_delivery
                    .publish_with_desired(rendered, control, desired.frame_index) {
                    Ok(descriptor) => {
                        trace_counter(state.inner(), "render-loop.published");
                        preview_diag::diag().render_outcome("cache-hit", 0, diag_corr);
                        note_wrap_to_first_frame(
                            &mut wrap_started,
                            time_ms,
                            descriptor.frame_index(),
                        );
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
        let snapshot_arc = match snapshot_view {
            Some(s) => {
                let cache_revision = state.preview_snapshot.revision();
                if preview_pipeline::snapshot_is_stale(&s, cache_revision) {
                    // A rebuild may have published since the tick-start read.
                    // Reuse must never EXTEND a stale serve: prefer the fresh
                    // snapshot, and only report the stale serve when the cache
                    // itself has nothing better (same counter growth as the
                    // pre-reuse loop).
                    match state.preview_snapshot.current() {
                        Some(fresh) if !preview_pipeline::snapshot_is_stale(&fresh, cache_revision) => {
                            snapshot_reuse.store(snapshot_epoch, Arc::clone(&fresh));
                            fresh
                        }
                        _ => {
                            trace_counter(state.inner(), "render-loop.snapshot-stale-serve");
                            s
                        }
                    }
                } else {
                    s
                }
            }
            None => match ensure_snapshot(&state) {
                Some(s) => {
                    snapshot_reuse.store(snapshot_epoch, Arc::clone(&s));
                    s
                }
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
        // R2: the revision that belongs to the snapshot we are about to render.
        // The tick-start `tick_revision` may already be newer when
        // stale-while-revalidate served this snapshot; caching or labelling
        // these pixels under that newer revision would make pre-edit pixels
        // look current.
        let snapshot_revision = snapshot_arc.revision;
        // Warming identity for THIS iteration: the playback/seek generation and
        // the revision of the snapshot actually being served (which may be a
        // stale-while-revalidate snapshot, not the cache's newest revision).
        // Both are existing production values; neither is a new authority.
        let pressure = ner_protocol::resource_pressure::current_pressure_tier();
        let warm_identity =
            octavius_playback::scene::WarmIdentity::new(tick_generation, snapshot_revision);
        if last_warm_identity != Some(warm_identity) {
            state.warm_requests.invalidate_before(warm_identity);
            last_warm_identity = Some(warm_identity);
        }
        let warm_runtime = octavius_playback::scene::WarmRuntime {
            identity: warm_identity,
            // Production transport rates are clamped positive; the sign check
            // keeps this correct if a reverse transport ever exists.
            direction: if transport.playback_rate < 0.0 {
                octavius_playback::scene::PlaybackDirection::Reverse
            } else {
                octavius_playback::scene::PlaybackDirection::Forward
            },
            playback_rate: transport.playback_rate,
            pressure,
            prep_latency_ms: state.warm_requests.prep_latency_ms(),
            // No provider-wide warm-hit API exists; unknown is reported as
            // zero rather than fabricated. The policy's readiness factor is
            // therefore 1.0 (fully conservative) today.
            cache_readiness: 0.0,
        };
        render_ctx.set_warm_runtime(warm_runtime);

        // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 4. Render the target frame ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
        // Correlated live tick cont'd (Task 1): fan the tick (assigned at
        // the top of this iteration) out to every provider for decoder-side
        // logs. Covers the fast path too, which bypasses the render context.
        let supply_due = last_supply_at.elapsed() >= std::time::Duration::from_secs(1);
        for (provider_key, provider) in snapshot_arc.providers.iter() {
            provider.note_live_tick(live_tick);
            // Observational: the provider publishes its own window/backpressure
            // snapshot here, so a held-underrun reports WHY no frame arrived.
            // The returned value is now reported once per second as [SUPPLY]
            // instead of being discarded.
            let stream_diag = provider.stream_diagnostics();
            if supply_due {
                if let Some(d) = stream_diag.as_ref() {
                    let app = state.inner();
                    tracing::info!(
                        target: "native_preview",
                        provider = provider_key.as_str(),
                        live_tick = live_tick,
                        playing = transport.playing,
                        playhead_ms = time_ms,
                        pushed = d.frames_pushed,
                        consumed = d.frames_consumed,
                        buf = d.buffer_depth,
                        cap = d.buffer_capacity,
                        hwm = d.buffer_high_watermark,
                        stale = d.dropped_stale,
                        prod_pts = ?d.last_produced_pts_ms,
                        cons_pts = ?d.last_consumed_pts_ms,
                        prod_age_ms = ?d.ms_since_last_produce,
                        cons_age_ms = ?d.ms_since_last_consume,
                        hits = d.try_hits,
                        misses = d.try_misses,
                        miss = %d.last_miss_reason,
                        win_err = %d.window_error,
                        windows = d.live_windows,
                        dead_windows = d.dead_windows,
                        restarts = d.restarts,
                        deferrals = d.capacity_deferrals,
                        recycled = d.recycled_windows,
                        published = app.perf.counter("render-loop.published"),
                        presented = app.perf.counter("render-loop.native-presented"),
                        streamed = app.perf.counter("render-loop.stream-sent"),
                        underruns = app.perf.counter("render-loop.live-underrun"),
                        render_req = app.perf.counter("render-loop.render-request"),
                        overrun = app.perf.counter("render-loop.overrun"),
                        ring_pub = app.preview_delivery.published_count(),
                        ring_ready = app.preview_delivery.ready_len() as u64,
                        ring_drop = app.preview_delivery.dropped_count(),
                        "[NATIVE-PREVIEW][SUPPLY]",
                    );
                }
            }
        }
        if supply_due {
            last_supply_at = std::time::Instant::now();
        }
        preview_diag::diag().set_gstreamer_stream(ner_decoder::gstreamer_last_diagnostics());
        AppState::apply_decode_config(&snapshot_arc.providers, decode_config);
        // Fast path first: simple single-video scenes skip evaluation +
        // compositing AND never block on decode (peek-or-hold). A hold
        // publishes nothing ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the monitor keeps its last texture, which is
        // the hold-last-frame rule, not a miss. Anything else falls through
        // to the generic render with pixels identical to before.
        let _fast_t0 = std::time::Instant::now();
        let mut from_fast_path = false;
        // The transport's loop range, in TIMELINE ms. The fast render maps it
        // to the clip's source timebase before telling the provider what to
        // retain. `loop_out_ms` is clamped to the content end exactly like the
        // engine's effective out, so a configured out-point beyond the content
        // cannot ask retention for frames that never play.
        let loop_out = transport.loop_out_ms.min(duration_ms.max(0.0));
        let loop_range = if transport.loop_enabled && loop_out > transport.loop_in_ms {
            Some((transport.loop_in_ms.max(0.0), loop_out))
        } else {
            None
        };
        // MEASUREMENT ONLY: join decode/eval/readback stamps by frame index.
        ner_protocol::perf::note_frame_eval_start(target.frame_index, tick_generation);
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
            warm_runtime,
            loop_range,
        );
        let fast_presented = match fast_outcome {
            preview_pipeline::FastTickOutcome::Presented(presented) => {
                trace_perf(state.inner(), "render-loop.render", _fast_t0);
                ner_protocol::perf::note_frame_readback_complete(target.frame_index, tick_generation);
                state.still_executor.set_live_underrun(false);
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
        // The generic renderer is about to run: the fast plan either refused
        // this scene (it cannot composite) or this frame needs the evaluator.
        // Its live fetch peeks each provider with the clip's SOURCE time, so
        // arm loop-boundary retention here in source terms. Without this a
        // wrap pays the decoder's backward seek (the measured per-wrap
        // underrun) even though the frames are about to be requested again.
        if fast_presented.is_none() {
            octavius_playback::fast_path::arm_loop_retention(
                &snapshot_arc.state,
                &snapshot_arc.providers,
                loop_range,
            );
        }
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
                // Cancellation is owned by THIS operation's token and passed
                // to the cancellable renderer. It is deliberately NOT injected
                // into the snapshot's shared providers: those Arcs are also
                // used by still renders, and one owner's flag must never abort
                // another owner's decode wait.
                preview_diag::diag().active_stage("render-call", diag_corr);
                // MEASUREMENT ONLY: join decode/eval/readback stamps by frame index.
                ner_protocol::perf::note_frame_eval_start(target.frame_index, tick_generation);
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
                ner_protocol::perf::note_frame_readback_complete(target.frame_index, tick_generation);

                match outcome {
                    Ok(Some((rendered, timing))) => {
                        // PRA-09 Gate 1: fetch-path decode completed by
                        // return time; stamp keyed by (frame, generation).
                        ner_protocol::perf::note_frame_decode(
                            target.frame_index,
                            tick_generation,
                            ner_protocol::perf::FrameSource::Fetch,
                        );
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
                            state.monitor_state.on_buffering(desired.frame_index);
                            live_underrun_total += underruns;
                            live_underrun_streak += 1;
                            lead_collapsed = true;
                            // Phase 4: give live playback priority over still
                            // acquisition while frames are being starved.
                            state.still_executor.set_live_underrun(true);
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
            state.monitor_state.on_buffering(desired.frame_index);
            live_underrun_total += live_underruns;
            live_underrun_streak += 1;
            state.still_executor.set_live_underrun(true);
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
        let (evaluated, visible, rendered_clips) = timing.clip_coverage();
        if visible > 0 && rendered_clips == 0 && !rendered.skipped_sources.is_empty() {
            state.perf.increment("render-loop.empty-composite-held");
            preview_diag::diag().render_outcome("empty-composite-held", 0, diag_corr);
            continue;
        }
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
            state.render_scheduler.record_obsolete_discard();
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
        // A zero-readback GPU frame carries pixels only in its texture; its
        // `rgba` is empty by contract. Inserting that into the RGBA cache would
        // make later cache hits fail the ring's pixel-stride contract.
        if !from_fast_path && !rendered.rgba.is_empty() {
            // ONE hold covers the era check and the insert; see
            // `AppState::live_cache_insert`. It must not be re-entered with
            // `AppState::cache_insert_is_current`, which acquires the same
            // non-reentrant mutex and parks the render worker forever.
            // Allocation failure must SKIP the cache insert, never abort
            // the process (same defect class as the tap copy: a panicking
            // clone here killed playback under memory exhaustion). The
            // insert is an optimization; the publish below still runs.
            let mut rgba_copy = Vec::new();
            match rgba_copy.try_reserve_exact(rendered.rgba.len()) {
                Ok(()) => {
                    rgba_copy.extend_from_slice(&rendered.rgba);
                    match state.live_cache_insert(
                        cache_key,
                        RgbaFrame::new(rendered.width, rendered.height, rgba_copy),
                        fps,
                        tick_generation,
                        snapshot_revision,
                    ) {
                        LiveCacheInsert::Inserted => {}
                        LiveCacheInsert::Incompatible {
                            expected_profile,
                            expected_format,
                            actual_profile,
                            actual_format,
                        } => {
                            // The shell's CPU payload is an RGBA8 boundary
                            // artifact. It is never stored under an FP16 key;
                            // the quality path keeps its texture and re-renders
                            // rather than serving a promoted cache hit.
                            trace_counter(state.inner(), "render-loop.cache-insert-incompatible");
                            tracing::debug!(
                                target: "native_preview",
                                frame_index = cache_key.frame_index,
                                expected_profile = expected_profile.as_str(),
                                expected_format = expected_format.as_str(),
                                actual_profile = actual_profile.as_str(),
                                actual_format = actual_format.as_str(),
                                "render.cache-insert-incompatible",
                            );
                        }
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
                Err(err) => {
                    ner_protocol::resource_pressure::record_allocation_pressure(
                        ner_protocol::resource_pressure::AllocationPressure {
                            tag: "preview_cache_insert",
                            requested_bytes: rendered.rgba.len(),
                        },
                    );
                    tracing::error!(
                        target: "native_preview",
                        subsystem = "preview_cache_insert",
                        requested_bytes = rendered.rgba.len(),
                        width = rendered.width,
                        height = rendered.height,
                        error = %err,
                        "memory allocation failed; dropping cache insert"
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
            // R2: label the frame with the revision it was actually rendered
            // from. Delivery drops a stale-revision frame instead of showing
            // pre-edit pixels as current.
            snapshot_revision,
        );
        // Delivered dims for the overrun line below (`rendered` moves into
        // the ring publish). The still path reports raster vs delivered for
        // the same reason: a small monitor can hide a canvas-sized raster.
        let (pub_w, pub_h) = (rendered.width, rendered.height);
        let pub_is_gpu = rendered.texture.is_some();
        preview_diag::diag().render_outcome("completed", frame_total_us, diag_corr);
        match state
                    .preview_delivery
                    .publish_with_desired(rendered, control, desired.frame_index) {
            Ok(descriptor) => {
                // Frames are flowing again: release the still-acquisition
                // priority gate so paused/gesture stills can proceed.
                state.still_executor.set_live_underrun(false);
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
                note_wrap_to_first_frame(
                    &mut wrap_started,
                    time_ms,
                    descriptor.frame_index(),
                );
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
        if SPECULATIVE_PRIME_ENABLED && !lead_collapsed {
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
                .to_cache_key_for_profile(fps, raster_w, raster_h, rendering_profile);
                let ahead_cached = cache.contains(ahead_key);
                let warm_cached = warm_index
                    .map(|index| {
                        let key = preview_pipeline::PreviewFrameKey {
                            frame_index: index,
                            width: cfg.width,
                            height: cfg.height,
                        }
                        .to_cache_key_for_profile(fps, raster_w, raster_h, rendering_profile);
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
                .to_cache_key_for_profile(fps, raster_w, raster_h, rendering_profile);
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
                            snapshot_revision,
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
                            LiveCacheInsert::Incompatible {
                                expected_profile,
                                expected_format,
                                actual_profile,
                                actual_format,
                            } => {
                                trace_counter(state.inner(), "render-loop.prime-incompatible");
                                tracing::debug!(
                                    target: "native_preview",
                                    primed_frame = prime_index,
                                    expected_profile = expected_profile.as_str(),
                                    expected_format = expected_format.as_str(),
                                    actual_profile = actual_profile.as_str(),
                                    actual_format = actual_format.as_str(),
                                    "render.prime-incompatible",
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

#[cfg(test)]
mod lifecycle_tests {
    use super::*;

    #[test]
    fn preview_waker_blocked_worker_wakes_and_exits_on_shutdown() {
        let waker = std::sync::Arc::new(preview_pipeline::PreviewWaker::new());
        let stop = tokio_util::sync::CancellationToken::new();
        // Snapshot BEFORE the worker starts: this is the production
        // no-lost-wakeup contract (generation first, then run condition).
        let generation = waker.generation();
        let worker_waker = waker.clone();
        let worker_stop = stop.clone();
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let woke = wait_for_preview_change_or_stop(&worker_waker, &worker_stop, generation);
            done_tx.send(woke).unwrap();
        });
        stop.cancel();
        waker.notify();
        let woke = done_rx
            .recv_timeout(std::time::Duration::from_secs(1))
            .expect("PreviewWaker-blocked worker must wake and exit");
        assert!(!woke, "the wake was caused by shutdown");
    }
}

