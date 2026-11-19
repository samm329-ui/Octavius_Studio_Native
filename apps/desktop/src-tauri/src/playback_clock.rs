//! Domain module: playback_clock.rs

use crate::*;

/// Publish the frame the render worker should target next, and return the key.
///
/// WHY THIS IS ITS OWN FUNCTION
/// ----------------------------
/// `spawn_playback_clock` needs a live `tauri::AppHandle` and never returns, so
/// no test can invoke it. While the scheduler hand-off lived inline there, the
/// one statement that decides what the render worker renders was unreachable
/// from a test ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â which is how a `parking_lot::Mutex` double-lock reached `main`
/// with a fully green suite. Extracting it makes the hand-off provable; see
/// `publishing_a_desired_frame_never_parks_on_the_preview_lock`.
///
/// THE LOCK RULE (this function is the reason it is worth writing down twice)
/// ----------------------------------------------------------------------------
/// `AppState::preview` is a `parking_lot::Mutex`, which is NOT reentrant. Rust
/// drops call-argument temporaries at the end of the enclosing STATEMENT, so
///
/// ```ignore
/// at_time(t, fps, state.preview.lock().width, state.preview.lock().height)
/// ```
///
/// holds the first guard while the second `lock()` is attempted, and parks this
/// thread FOREVER. That is not a slow path: the guard is never released, so
/// `AppState::preview` stays locked for the life of the process, which wedges
/// the render worker (`render_worker_main`), `preview_configure` behind
/// `octavius_preview_config`, and every other main-thread command that reads
/// `preview`. The same rule is asserted in `preview_config_defaults_and_updates`
/// and enforced across the production source by
/// `no_statement_acquires_the_preview_lock_twice`.
pub(crate) fn publish_desired_preview_frame(
    state: &AppState,
    effective_playhead_ms: f64,
    fps: octavius_core::time::FrameRate,
) -> preview_pipeline::PreviewFrameKey {
    // One lock per statement. `PreviewConfig` is copied out by value, matching
    // `render_worker_main` and `octavius_perf_snapshot`.
    let cfg = *state.preview.lock();
    let key = preview_pipeline::PreviewFrameKey::at_time_rate(
        effective_playhead_ms,
        fps,
        cfg.width,
        cfg.height,
    );
    state.preview_scheduler.publish(key);
    preview_diag::diag().sched_published(key.frame_index);
    // Queue-delay stamp for the worker's `queue_us` span (see the field
    // doc): the index rides along so a stamp from an older desired frame
    // can never be charged to this one.
    *state.preview_desired_stamp.lock() = Some((key.frame_index, std::time::Instant::now()));
    key
}

/// PR2 preroll loop — drive an armed play request to either start or abandon.
///
/// Loop body, until one of three exits:
///
/// 1. **Stale** — any explicit transition since arming bumped the preview
///    generation; the request identities are no longer current, so the arm is
///    (conditionally) dropped and NO play happens. The transition that bumped
///    the generation owns the transport now.
/// 2. **Ready** — [`preview_pipeline::preroll_frame_ready`] saw a ring frame
///    published under the request's generation, revision, and frame window.
///    Promote: run the full production play path.
/// 3. **Forced start** — [`PREROLL_MAX_WAIT`] elapsed with no matching frame
///    (offline media, a snapshot that never completes, a paused worker that
///    cannot run). Play starts anyway — bounded latency, never a lock.
///
/// Each iteration re-publishes the start frame as the desired preview target,
/// so the render worker produces exactly the frame the decision reads.
pub(crate) fn run_playback_preroll(state: &AppState, req: &PlaybackPreroll) {
    let poll = std::time::Duration::from_millis(8);
    let _corr = preview_diag::Correlation::new(0, 0, req.generation, req.revision, req.time_ms);
    loop {
        if state.preview_generation.load(Ordering::Acquire) != req.generation {
            state.discard_playback_preroll(req);
            trace_counter(state, "clock.preroll-abandoned");
            preview_diag::diag().clock_preroll("abandoned", _corr);
            tracing::debug!(
                target: "native_preview",
                start_ms = req.time_ms,
                armed_generation = req.generation,
                "preroll.abandoned",
            );
            return;
        }
        publish_desired_preview_frame(state, req.time_ms, req.fps);
        if preview_pipeline::preroll_frame_ready(
            &state.preview_delivery,
            req.generation,
            req.revision,
            req.time_ms,
            req.frame_window_ms(),
        ) {
            trace_counter(state, "clock.preroll-ready");
            preview_diag::diag().clock_preroll("ready", _corr);
            state.promote_playback_preroll(req, content_upper_ms(state));
            return;
        }
        if req.started.elapsed() >= PREROLL_MAX_WAIT {
            trace_counter(state, "clock.preroll-forced");
            preview_diag::diag().clock_preroll("forced", _corr);
            state.promote_playback_preroll(req, content_upper_ms(state));
            return;
        }
        std::thread::sleep(poll);
    }
}

/// Native playback clock ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â anchor-based monotonic time.
///
/// Before this rewrite the clock thread:
///   1. `std::thread::sleep(16ms)` then measured the actual elapsed `dt`
///   2. called `pb.tick(dt, upper)` which advanced the playhead by `dt * rate`
///   3. dispatched `SetPlayhead` + `SetPlaying` into the Store via the reducer
///   4. emitted `octavius://playback-tick`
///
/// Steps 1 + 2 made timer jitter visible as the playhead stepping in irregular
/// chunks (the report's "playhead dancing"), and step 3 wrote the Store 60ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â/sec
/// which both woke React subscribers and competed with the render loop for the
/// store lock.
///
/// The new model: `play()` re-anchors at the current playhead, and the clock
/// reads `engine.current_playhead_ms(upper)` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â a continuous function of wall
/// time that does not accumulate per-tick noise. The Store is only written on
/// state transitions (playing flip, pause-at-end) and at a throttled cadence
/// for the timeline ruler.
///
/// `last_emitted_playing` is what `last_emitted_set_playing` was for: the
/// previous `playing` value the clock pushed into the Store. We only dispatch
/// `SetPlaying` on a flip, not on every tick.
///
/// The per-tick scheduler hand-off is [`publish_desired_preview_frame`], which
/// is a separate function so a test can reach it ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â see that function for why.
pub(crate) fn spawn_playback_clock(app: tauri::AppHandle) {
    preview_diag::diag()
        .event("worker", "clock-spawned", preview_diag::Correlation::default(), 0, Some("playback-clock".into()));
    std::thread::spawn(move || {
        preview_diag::run_guarded(move || {
            playback_clock_main(app);
            Ok(())
        });
    });
}

/// Body of the playback clock, split out so the spawn site can wrap it in the
/// diagnostic panic guard without changing what it does.
fn playback_clock_main(app: tauri::AppHandle) {
        // Fixed cadence while playing: 8 ms (~120 Hz internal) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â higher
        // than the previous 16 ms because the per-tick work is now trivial
        // (no reducer pass). The playhead is continuous regardless, but the
        // higher cadence gives the preview scheduler and audio-drift check
        // more samples per second. While paused the loop parks on the
        // preview waker instead (zero wakeups until a transition).
        let tick_interval = std::time::Duration::from_millis(8);
        let mut next_tick = std::time::Instant::now() + tick_interval;
        let mut last_emitted_playing: Option<bool> = None;
        // The 8 ms cadence above stays internal (scheduler publish + audio
        // drift correction). The `playback-tick` IPC event is only the
        // browser's reconciliation channel now that it derives motion from
        // transition anchors on rAF ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ~30 Hz is plenty and keeps 120 evals/s
        // off the WebView thread.
        let mut tick_count: u64 = 0;
        // ~10 Hz store write ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â matches the TS throttle the React timeline
        // ruler already expects. The 8 ms clock samples 12ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Â per write.
        const STORE_WRITE_INTERVAL_MS: u64 = 100;
        let mut last_store_write = std::time::Instant::now()
            .checked_sub(std::time::Duration::from_millis(STORE_WRITE_INTERVAL_MS))
            .unwrap_or_else(std::time::Instant::now);

        loop {
            let state = app.state::<AppState>();

            // A historical VCS preview owns transport. Freeze the live clock
            // entirely: no advance, no store mirror, no tick events. The next
            // tick budget is reset so exit resumes without a burst.
            let preview_active = state.historical_preview.lock().is_some();
            if preview_active {
                next_tick = std::time::Instant::now() + tick_interval;
                std::thread::sleep(tick_interval);
                continue;
            }

            // Idle park: while paused there is nothing to sample, publish,
            // or emit, so block instead of waking every 8 ms. The generation
            // snapshot below guards against lost wakeups: a `notify()` that
            // lands between this check and the wait bumps the generation, so
            // the wait returns immediately.
            //
            // Only `transport_play` / `transport_sync_from_store(playing)`
            // resume the cadence (both notify); the pause-at-end flip below
            // parks on its next iteration without needing a notify.
            if !state.playback.lock().transport.playing {
                // PR2 preroll: an armed play request has work for this thread
                // before the engine anchors. Route it through the bounded
                // preroll loop (publish start frame → wait for a matching
                // delivery-ring frame or the 500 ms fallback → promote or
                // abandon); the loop restarts either way.
                let armed = state.playback_preroll.lock().clone();
                if let Some(req) = armed {
                    run_playback_preroll(state.inner(), &req);
                    // After promotion the engine is playing; after abandonment
                    // nothing is. Re-anchor pacing and force the transition
                    // edge below to re-emit `SetPlaying` + anchor on resume —
                    // the promotion itself dispatches into the store, so the
                    // flip is the clock's view of it, not a second dispatch.
                    next_tick = std::time::Instant::now() + tick_interval;
                    last_emitted_playing = None;
                    continue;
                }
                let generation = state.preview_waker.generation();
                // Re-check under the same generation: a play that landed
                // between the two reads must not be slept through.
                if !state.playback.lock().transport.playing {
                    state.preview_waker.wait_for_change(generation);
                    // Re-anchor pacing and force the transition edge below
                    // to re-emit `SetPlaying` + anchor on resume.
                    next_tick = std::time::Instant::now() + tick_interval;
                    last_emitted_playing = None;
                    continue;
                }
            }

            // Deadline-aware sleep: rest until `next_tick`, no debt.
            let now = std::time::Instant::now();
            if let Some(remaining) = next_tick.checked_duration_since(now) {
                if !remaining.is_zero() {
                    std::thread::sleep(remaining);
                }
            }
            next_tick = std::time::Instant::now() + tick_interval;

            let upper = content_upper_ms(state.inner());
            let fps = crate::commands::content_frame_rate(state.inner());

            // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 1. Sample the engine (anchor-based, continuous) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
            let t0 = std::time::Instant::now();
            let (playing, current_playhead, hit_end) = {
                let pb = state.playback.lock();
                let playing = pb.transport.playing;
                if !playing {
                    (false, pb.transport.playhead_ms, false)
                } else {
                    let cp = pb.current_playhead_ms(upper);
                    let hit_end = cp >= upper;
                    (true, cp, hit_end)
                }
            };

            // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 2. Pause-at-end (anchor model) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
            //
            // The legacy `pb.tick(dt, upper)` paused at the boundary and
            // re-anchored; here we replicate that without mutating per-tick.
            // On the tick that crosses the boundary, the engine is flipped
            // to paused, the anchor is dropped, and the next tick falls into
            // the !playing branch.
            let next_playing = if hit_end { false } else { playing };
            let effective_playhead = if hit_end { upper } else { current_playhead };
            trace_perf(state.inner(), "clock.sample", t0);

            // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 3. Push the frame the renderer should target ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
            //
            // The scheduler is the lock-free "newest-frame-wins" signal the
            // render worker reads. Publishing it here means the render worker
            // always targets the same value the playback-tick reports ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â no
            // separate, laggy read on the render thread.
            //
            // The hand-off lives in `publish_desired_preview_frame` so a test
            // can reach it; do NOT inline it again. Reading `preview` twice in
            // one statement deadlocks the clock and permanently wedges the
            // whole preview surface.
            let key = publish_desired_preview_frame(state.inner(), effective_playhead, fps);
            // Phase 0 frame-identity trace (diagnostic only): the first link
            // in the desired ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ rendered ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ decoded ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ delivered chain. No
            // behavior change ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the 8 ms cadence stays a transport clock,
            // never a render cadence.
            trace_counter(state.inner(), "clock.tick");
            preview_diag::diag().clock_tick((effective_playhead * 1000.0).round() as i64);
            tracing::debug!(
                target: "native_preview",
                playhead_ms = effective_playhead,
                desired_frame = key.frame_index,
                fps = fps.as_f64(),
                "clock.tick",
            );

            // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 4. Store writes ONLY on transitions + throttled cadence ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
            //
            // `SetPlaying` is a no-op while the flag is unchanged; we skip
            // the dispatch on every tick after the first. `SetPlayhead`
            // stays accurate at 10 Hz for the timeline ruler; the
            // compositor / preview reads `current_playhead_ms` directly
            // through the playback-tick event, never the store.
            let playing_flipped = last_emitted_playing != Some(next_playing);
            let now = std::time::Instant::now();
            let store_due =
                now.duration_since(last_store_write).as_millis() as u64 >= STORE_WRITE_INTERVAL_MS;

            if playing_flipped {
                let mut s = state.store.lock();
                s.dispatch(EditorCommand::SetPlaying {
                    playing: next_playing,
                });
            }
            if playing_flipped || store_due {
                let mut s = state.store.lock();
                s.dispatch(EditorCommand::SetPlayhead {
                    timeMs: effective_playhead,
                });
                last_store_write = now;
            }

            // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 4b. Emit the monotonic-time anchor on transitions ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
            //
            // The browser derives the visible playhead from this anchor on
            // every rAF ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â it does NOT depend on how often Rust emits the
            // playback-tick. Sent ONLY on transitions (play / pause /
            // seek / pause-at-end) so the IPC cost is paid once per state
            // change, not 60-120 times per second.
            //
            // We do NOT serialize the anchor's wall-clock origin (Rust's
            // monotonic `Instant` and the browser's `performance.now()` are
            // unrelated). Instead the browser stamps `performance.now()`
            // when the message arrives and uses the delta on every rAF.
            if playing_flipped {
                let anchor_t = state.playback.lock().transport;
                let anchor = PlaybackAnchor {
                    sequence: anchor_t.sequence,
                    anchor_playhead_ms: anchor_t.anchor_playhead_ms,
                    // Field kept for future cross-process wall-clock use;
                    // ignored by the browser today (which uses its own rAF
                    // origin). See comment above.
                    anchor_epoch_ms: 0.0,
                    playback_rate: anchor_t.playback_rate,
                    playing: anchor_t.playing,
                };
                let _ = app.emit("octavius://playback-anchor", anchor);
            }

            // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 5. Apply pause-at-end flip into the engine ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
            //
            // Re-lock the engine and commit the boundary crossing: drop the
            // anchor, set `playing = false`. Done AFTER the store dispatch so
            // the React subscribers see playing=false before the engine
            // observes the new state ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â same order as `transport_tick`.
            //
            // The automatic end transition is also an explicit preview
            // generation boundary (supersede in-flight live renders), parks
            // native audio at the final frame, and emits a dedicated
            // `playback-ended` signal: a coalesced or missed tick must never
            // leave the UI believing playback continues past content end.
            let ended_transition = hit_end && playing;
            if ended_transition {
                state.playback.lock().pause_at_end(upper);
                if let Some(s) = state.audio_session.lock().as_mut() {
                    s.pause();
                }
                state.audio.lock().pause();
                state.bump_preview_generation();
                let ended = state.playback.lock().transport;
                let _ = app.emit(
                    "octavius://playback-ended",
                    PlaybackEnded {
                        sequence: ended.sequence,
                        playhead_ms: upper.max(0.0),
                        playback_rate: ended.playback_rate,
                    },
                );
                tracing::info!(
                    target: "native_preview",
                    playhead_ms = upper.max(0.0),
                    duration_ms = upper.max(0.0),
                    sequence = ended.sequence,
                    "[NATIVE-PREVIEW][TRANSPORT] pause-at-end",
                );
            }
            last_emitted_playing = Some(next_playing);

            // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 6. Audio drift correction (unchanged) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
            //
            // Phase 10: keep the native audio sink locked to the video clock.
            // If the sink's device playhead has drifted from the engine
            // playhead (scrub, loop wrap, device jitter), re-seek it. Steady
            // real-time advance keeps drift below the threshold, so this is
            // a correction rather than a per-tick reset (no audio stutter).
            {
                // 6. Audio-master drift model (Phase 2):
                // Audio device is master. position_frames / 48000 is media time.
                // If |video_time - media_time| > 20 ms -> video seeks/aligns to audio.
                // Audio is never re-seeked for drift (closes W12.1).
                if next_playing {
                    if let Some(session) = state.audio_session.lock().as_ref() {
                        if session.is_active() && session.is_playing() {
                            let media_time = session.playhead_ms();
                            let drift = (effective_playhead - media_time).abs();
                            if drift > 20.0 {
                                let mut pb = state.playback.lock();
                                pb.seek(media_time, upper);
                                pb.play(upper);
                            }
                        }
                    }
                }
            }

            // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 7. Emit the wire-shape transport ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
            //
            // We synthesize a PlaybackTransport with the post-tick playing
            // flag and the continuous playhead (NOT the legacy `playhead_ms`
            // field ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the renderer would have already advanced past it).
            // Emitted on transitions and every 4th tick (~30 Hz): the browser
            // derives per-frame motion from the anchor, so this event only
            // reconciles drift and delivers the final paused position.
            tick_count = tick_count.wrapping_add(1);
            let emit_tick = playing_flipped || ended_transition || tick_count.is_multiple_of(4);
            let transport = state.playback.lock().transport;
            let t = TransportState {
                sequence: transport.sequence,
                playing: next_playing,
                playhead_ms: effective_playhead,
                playback_rate: transport.playback_rate,
                loop_enabled: transport.loop_enabled,
                loop_in_ms: transport.loop_in_ms,
                loop_out_ms: transport.loop_out_ms,
                anchor_playhead_ms: transport.anchor_playhead_ms,
                anchor_instant: transport.anchor_instant,
            };
            if emit_tick {
                let _ = app.emit("octavius://playback-tick", PlaybackTransport::from(t));
            }
        }
}

