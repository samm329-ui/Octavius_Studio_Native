//! Domain module: playback_clock.rs

use crate::*;

fn realignment_trace(
    video_ms: f64, drift_ms: Option<f64>, rate: f64, rate_matched: bool,
    looping: bool, loop_span_ms: f64,
) -> Option<octavius_playback::audio_session::RealignmentTrace> {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    if !*ENABLED.get_or_init(|| std::env::var_os("OCTAVIUS_AUDIO_DIAGNOSTICS").is_some()) {
        return None;
    }
    let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let reason = if looping && drift_ms.is_some_and(|d| d > loop_span_ms * 0.5) {
        "loop_wrap"
    } else if rate == 1.0 || rate_matched {
        "outside_trim_window"
    } else {
        "outside_unmatched_rate_window"
    };
    eprintln!("{}", serde_json::json!({
        "audio_event": "drift_reseek_decision", "correlation_id": id,
        "unix_ms": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .ok().map(|d| d.as_secs_f64() * 1000.0),
        "action": "Reseek", "reason": reason, "video_ms": video_ms,
        "destination_ms": video_ms, "drift_ms": drift_ms, "rate": rate,
        "rate_matched": rate_matched, "looping": looping, "loop_span_ms": loop_span_ms
    }));
    Some(octavius_playback::audio_session::RealignmentTrace {
        id, reason, video_ms, drift_ms, rate, rate_matched, looping,
    })
}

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
/// 1. **Abandoned** — the armed slot is GONE. Only an explicit transport
///    boundary (pause / stop / seek / a newer arm / promotion) clears the slot,
///    so an empty slot means the play INTENT itself was superseded: nothing
///    starts and the transition owns the transport now. A content edit does
///    NOT clear the slot (see exit 2), which is the fix for a render-relevant
///    dispatch abandoning a live preroll.
/// 2. **Retarget** — the slot is armed, but a render-relevant edit moved the
///    live `generation` / `revision` under it. The play INTENT is unchanged —
///    only the pixels it will start on are newer — so the armed request is
///    re-fenced to the live identity ([`AppState::retarget_playback_preroll`],
///    identity-checked) and the loop continues from the ORIGINAL deadline.
///    Stale-frame protection is intact: readiness still requires the ring
///    frame to match the new identity exactly.
/// 3. **Ready** — [`preview_pipeline::preroll_frame_ready`] saw a ring frame
///    published under the request's (current) generation, revision, and frame
///    window. Promote: run the full production play path.
/// 4. **Forced start** — [`PREROLL_MAX_WAIT`] elapsed with no matching frame
///    (offline media, a snapshot that never completes, a paused worker that
///    cannot run). Play starts anyway — bounded latency, never a lock.
///
/// Each iteration re-reads the slot and re-publishes the start frame as the
/// desired preview target, so the render worker produces exactly the frame the
/// decision reads, and a retarget/re-arm that lands mid-wait is observed
/// instead of slept through. The `req` parameter is the arm-time snapshot used
/// for correlation only; the loop drives whatever is actually armed.
/// PRA-08: one playback-clock tick's A/V reconciliation decision.
///
/// Pure so the policy is deterministically testable without a device,
/// a decoder, or sleeps. Inputs are already clock-domain-converted by
/// the caller: `clock_drift_ms` is (audio consumed position − video
/// clock position), both in timeline milliseconds; `None` means no
/// trustworthy audio sample this tick (device not recent / not playing).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DriftAction {
    /// Small trusted drift at 1×: publish master evidence and trim the
    /// video anchor toward audio (bounded per tick by the engine).
    Trim,
    /// Divergence beyond the bounded window (or a loop wrap the audio
    /// session did not take): reseek audio to the video position.
    Reseek,
    /// No valid audio clock sample while transport plays and the
    /// session is alive but not consuming: restart audio at the video
    /// position (rate-limited by the caller).
    Recover,
    /// Nothing this tick.
    None,
}

/// Drift windows (ms). At 1× the trim band is the historical ±250 ms.
/// At other rates the audio session consumes at 1× by construction (no
/// rate concept in the session), so drift grows linearly at
/// `(rate − 1) × elapsed`; reseeking at ±1000 ms bounds the sawtooth
/// instead of letting it accumulate without limit.
pub(crate) const DRIFT_TRIM_WINDOW_MS: f64 = 250.0;
pub(crate) const DRIFT_RESEEK_WINDOW_MS: f64 = 1000.0;

/// A newly available device clock may still describe audio armed before
/// transport advanced during startup. Realign that first sample instead of
/// trimming the transport toward a stale cursor.
fn startup_drift_requires_reseek(first_sample: bool, rate: f64, looping: bool, drift: Option<f64>) -> bool {
    first_sample && (rate - 1.0).abs() < 1e-9 && !looping
        && drift.is_some_and(|d| d.abs() > 50.0)
}

#[cfg(test)]
mod startup_sync_tests {
    use super::startup_drift_requires_reseek;

    #[test]
    fn only_realigns_stale_first_sample_at_normal_rate() {
        assert!(startup_drift_requires_reseek(true, 1.0, false, Some(-105.2)));
        assert!(startup_drift_requires_reseek(true, 1.0, false, Some(-1140.0)));
        assert!(!startup_drift_requires_reseek(true, 1.0, false, Some(30.0)));
        assert!(!startup_drift_requires_reseek(false, 1.0, false, Some(105.2)));
        assert!(!startup_drift_requires_reseek(true, 2.0, false, Some(105.2)));
        assert!(!startup_drift_requires_reseek(true, 1.0, true, Some(105.2)));
        assert!(!startup_drift_requires_reseek(true, 1.0, false, None));
    }
}

/// Map one raw drift sample to the published observation: the measured
/// value in microseconds plus its validity flag. An absent sample stays
/// invalid instead of masquerading as a measured zero.
pub(crate) fn drift_observation(sample_ms: Option<f64>) -> (i64, bool) {
    match sample_ms {
        Some(ms) => ((ms * 1000.0).round() as i64, true),
        None => (0, false),
    }
}

pub(crate) fn drift_action(
    rate: f64,
    looping: bool,
    loop_span_ms: f64,
    clock_drift_ms: Option<f64>,
    audio_active: bool,
    audio_playing: bool,
    rate_matched: bool,
) -> DriftAction {
    match clock_drift_ms {
        Some(drift) => {
            // Loop wrap: video position wrapped by `loop_span_ms` while
            // audio continued linearly, leaving audio a span ahead.
            if looping && drift > loop_span_ms * 0.5 {
                return DriftAction::Reseek;
            }
            // PRA-08-FU1 Phase B: when the session's worker conversion rate
            // matches the transport rate, drift is bounded by construction
            // (the sawtooth reseek is no longer the mechanism) — the 1×
            // trim band applies at every matched rate, with reseek kept
            // only as a gross-divergence safety.
            if rate == 1.0 || rate_matched {
                if drift.abs() <= DRIFT_TRIM_WINDOW_MS {
                    DriftAction::Trim
                } else {
                    DriftAction::Reseek
                }
            } else if drift.abs() > DRIFT_RESEEK_WINDOW_MS {
                DriftAction::Reseek
            } else {
                DriftAction::None
            }
        }
        None => {
            if audio_active && !audio_playing {
                DriftAction::Recover
            } else {
                DriftAction::None
            }
        }
    }
}

pub(crate) fn run_playback_preroll(state: &AppState, req: &PlaybackPreroll) {
    let poll = std::time::Duration::from_millis(8);
    let _corr = preview_diag::Correlation::new(0, 0, req.generation, req.revision, req.time_ms);
    loop {
        let Some(armed) = state.playback_preroll.lock().clone() else {
            trace_counter(state, "clock.preroll-abandoned");
            preview_diag::diag().clock_preroll("abandoned", _corr);
            tracing::debug!(
                target: "native_preview",
                start_ms = req.time_ms,
                armed_generation = req.generation,
                "preroll.abandoned",
            );
            return;
        };
        let live_generation = state.preview_generation.load(Ordering::Acquire);
        let live_revision = state.preview_snapshot.revision();
        if armed.generation != live_generation || armed.revision != live_revision {
            // The content moved under a pending play. Re-fence the armed
            // request at the live identity and keep waiting on the SAME
            // deadline; `retarget_playback_preroll` no-ops if the slot was
            // cleared/replaced between the read above and now, so the next
            // iteration observes that instead.
            //
            // The deadline check runs here too: if identity churn outpaces the
            // retarget (or a concurrent replacement keeps defeating it), the
            // play still starts at `PREROLL_MAX_WAIT` rather than spinning.
            // Promotion is identity-checked, so a replaced arm is left for the
            // next iteration/clock pass.
            if armed.started.elapsed() >= PREROLL_MAX_WAIT {
                trace_counter(state, "clock.preroll-forced");
                preview_diag::diag().clock_preroll("forced", _corr);
                state.promote_playback_preroll(&armed, content_upper_ms(state));
                return;
            }
            state.retarget_playback_preroll(&armed, live_generation, live_revision);
            std::thread::sleep(poll);
            continue;
        }
        publish_desired_preview_frame(state, armed.time_ms, armed.fps);
        if preview_pipeline::preroll_frame_ready(
            &state.preview_delivery,
            armed.generation,
            armed.revision,
            armed.time_ms,
            armed.frame_window_ms(),
        ) {
            trace_counter(state, "clock.preroll-ready");
            preview_diag::diag().clock_preroll("ready", _corr);
            state.promote_playback_preroll(&armed, content_upper_ms(state));
            return;
        }
        if armed.started.elapsed() >= PREROLL_MAX_WAIT {
            trace_counter(state, "clock.preroll-forced");
            preview_diag::diag().clock_preroll("forced", _corr);
            state.promote_playback_preroll(&armed, content_upper_ms(state));
            return;
        }
        std::thread::sleep(poll);
    }
}

// ---------------------------------------------------------------------------
// Paused-clock gate
// ---------------------------------------------------------------------------

/// Test-only seam that fires at the exact former lost-wakeup boundary: between
/// the waker-generation snapshot and the armed-preroll read. A regression test
/// arms a play (and notifies) from here, so the interleaving is deterministic
/// instead of relying on a sleep. Production never installs the probe.
#[cfg(test)]
thread_local! {
    static PARK_BOUNDARY_PROBE: std::cell::RefCell<Option<Box<dyn FnMut()>>> =
        std::cell::RefCell::new(None);
}

#[cfg(test)]
pub(crate) fn set_park_boundary_probe(probe: Option<Box<dyn FnMut()>>) {
    PARK_BOUNDARY_PROBE.with(|slot| *slot.borrow_mut() = probe);
}

/// Fire and consume the boundary probe. One-shot: the test's arm must land
/// once, exactly at the boundary, not again on later iterations.
#[inline(always)]
fn fire_park_boundary_probe() {
    #[cfg(test)]
    PARK_BOUNDARY_PROBE.with(|slot| {
        let probe = slot.borrow_mut().take();
        if let Some(mut probe) = probe {
            probe();
        }
    });
}

/// One iteration of the paused-clock gate: drive an armed preroll, park on
/// the waker, or report that the transport has resumed.
///
/// Returns `true` when the caller must re-anchor pacing and loop (the gate did
/// work, or it parked and has now been woken); `false` when the transport is
/// already playing, so the caller should fall through to a normal tick.
///
/// WHY THE GENERATION IS SNAPSHOTTED FIRST (the defect this encodes)
/// ----------------------------------------------------------------
/// `transport_play` arms `playback_preroll` and then calls `notify()`. The old
/// order read `playback_preroll` BEFORE snapshotting the waker generation. A
/// play that landed in that window armed the request *after* the read (which
/// saw `None`) and moved the generation *before* the snapshot (which captured
/// the already-bumped value). The clock then read `playing == false` (still in
/// preroll) and waited for a generation change that had already happened — a
/// lost wakeup, so playback never started.
///
/// Snapshotting first makes both orderings safe: an arm after the snapshot is
/// either visible in the armed read below, or it bumped the generation the wait
/// compares against, so the wait returns immediately.
pub(crate) fn run_parked_playback_clock(state: &AppState) -> bool {
    // Generation first. See the ordering rule above.
    let generation = state.preview_waker.generation();
    // Test seam: the regression test arms a play here, in the exact window the
    // old ordering slept through.
    fire_park_boundary_probe();
    // PR2 preroll: an armed play request has work for this thread before the
    // engine anchors. Route it through the bounded preroll loop (publish the
    // start frame → wait for a matching delivery-ring frame or the 500 ms
    // fallback → promote or abandon).
    let armed = state.playback_preroll.lock().clone();
    if let Some(req) = armed {
        run_playback_preroll(state, &req);
        return true;
    }
    // Re-check under the same generation: a play that landed between the
    // snapshot and here must not be slept through.
    if !state.playback.lock().transport.playing {
        state.preview_waker.wait_for_change(generation);
        return true;
    }
    false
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
    let supervisor = app.state::<AppState>().supervisor.clone();
    let registered = supervisor.spawn_thread("playback-clock", move |stop| {
        preview_diag::run_guarded(move || {
            playback_clock_main(app, stop);
            Ok(())
        });
    });
    match registered {
        Ok(_) => preview_diag::diag().event(
            "worker",
            "clock-spawned",
            preview_diag::Correlation::default(),
            0,
            Some("playback-clock".into()),
        ),
        Err(error) => tracing::error!(
            target: "lifecycle",
            "[SUPERVISOR] playback-clock registration failed: {error}"
        ),
    }
}

// TEMP DIAGNOSTIC: shared wall-clock microsecond stamp for log correlation.
fn diag_t_us() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_micros() as u64)
        .unwrap_or(0)
}

/// Body of the playback clock, split out so the spawn site can wrap it in the
/// diagnostic panic guard without changing what it does.
fn playback_clock_main(app: tauri::AppHandle, stop: tokio_util::sync::CancellationToken) {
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
    // PRA-08: rate limit for invalid-clock audio recovery attempts
    // (a stalled session whose plan is still building must not be
    // reseeked every 8 ms tick — recovery is due at most 4×/s).
    let mut last_audio_recovery = std::time::Instant::now()
        .checked_sub(std::time::Duration::from_millis(250))
        .unwrap_or_else(std::time::Instant::now);
    // Rate-limit active drift reseeks (max 2/s) so transient jitter never
    // thrashes the decoder or introduces repeated seek seams.
    let mut last_audio_reseek = std::time::Instant::now()
        .checked_sub(std::time::Duration::from_millis(500))
        .unwrap_or_else(std::time::Instant::now);
    // TEMP DIAGNOSTIC: last observed clock sample, so the first valid
    // sample after a gap is logged once as a timeline edge.
    let mut diag_last_sample: Option<f64> = None;
    let mut last_audio_diagnostic = std::time::Instant::now();

    loop {
        if stop.is_cancelled() {
            break;
        }
        let state = app.state::<AppState>();

        if crate::preview_production_diag::enabled()
            && last_audio_diagnostic.elapsed() >= std::time::Duration::from_secs(1)
        {
            last_audio_diagnostic = std::time::Instant::now();
            if let Some(session) = state.audio_session.lock().as_ref() {
                let stats = session.stream_stats();
                crate::preview_production_diag::event("audio_session_sample", || serde_json::json!({
                    "playing": session.is_playing(), "clock": stats.clock,
                    "generation": stats.plan_generation, "occupancy": stats.occupancy_frames,
                    "capacity": stats.capacity_frames, "generated": stats.generated_frames,
                    "consumed": stats.consumed_source_frames, "underrun_frames": stats.underruns,
                    "last_underrun": stats.last_underrun, "device_status": stats.device_status,
                    "callback_count": stats.callback_count, "callback_mean_ns": stats.callback_mean_ns,
                    "callback_max_ns": stats.callback_max_ns, "worker_p99_ns": stats.worker_block_p99_ns,
                    "device_callback_count": stats.device_callback_count,
                    "device_callback_over_budget": stats.device_callback_over_budget,
                    "device_callback_max_ns": stats.device_callback_max_ns,
                    "first_nonzero_latency_ns": stats.first_nonzero_latency_ns
                }));
            }
        }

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
        // or emit, so block instead of waking every 8 ms. The gate
        // snapshots the waker generation BEFORE reading the run
        // conditions, so an arm/notify that lands at the boundary cannot
        // be slept through (see `run_parked_playback_clock`).
        //
        // Only `transport_play` / `transport_sync_from_store(playing)`
        // resume the cadence (both notify); the pause-at-end flip below
        // parks on its next iteration without needing a notify.
        if !state.playback.lock().transport.playing && run_parked_playback_clock(state.inner()) {
            // After promotion the engine is playing; after abandonment
            // nothing is. Re-anchor pacing and force the transition edge
            // below to re-emit `SetPlaying` + anchor on resume — the
            // promotion itself dispatches into the store, so the flip is
            // the clock's view of it, not a second dispatch.
            next_tick = std::time::Instant::now() + tick_interval;
            last_emitted_playing = None;
            continue;
        }

        // Deadline-aware sleep: rest until `next_tick`, no debt.
        let now = std::time::Instant::now();
        if let Some(remaining) = next_tick.checked_duration_since(now) {
            if !remaining.is_zero() {
                std::thread::sleep(remaining);
            }
        }
        if stop.is_cancelled() {
            break;
        }
        next_tick = std::time::Instant::now() + tick_interval;

        let upper = content_upper_ms(state.inner());
        let fps = crate::commands::content_frame_rate(state.inner());
        // P0 deadline integration: publish a REAL audio-master flag and a
        // REAL A/V drift sample for the presentation decision. PRA-08
        // extended the same block from trim-only-at-1x to a unified
        // reconciliation (see `drift_action`): trim at 1x, bounded
        // reseek beyond the window at any rate / across loop wraps,
        // and rate-limited recovery when no valid audio clock sample
        // exists while transport plays (stalled session). The block
        // runs under try_lock and never parks the clock.
        let mut audio_master_now = false;
        let mut drift_us_now = 0i64;
        let mut drift_valid_now = false;
        if let Some(_transition) = state.transport_gate.try_lock() {
            if let Some(session) = state.audio_session.lock().as_mut() {
                let mut playback = state.playback.lock();
                let video_ms = playback.current_playhead_ms(upper);
                if !playback.transport.playing || video_ms >= upper {
                    diag_last_sample = None;
                }
                if playback.transport.playing && video_ms < upper {
                    // Keep the running video clock continuous while audio is
                    // preparing. The readiness gate parks audio and re-arms it
                    // at the live position once the destination is ready.
                    let expecting_audio = session.is_active() && video_ms < session.duration_ms();
                    let audio_held = expecting_audio && !session.audio_ready_at_ms(video_ms);
                    if session.startup_needs_realign() {
                        // Only the transport chooses the replacement destination.
                        crate::state::transport::reseek_audio_session_to(
                            session, video_ms, None,
                            !playback.is_looping_within(upper) && (playback.transport.playback_rate - 1.0).abs() < 1e-9,
                        );
                    } else {
                        crate::state::transport::follow_audio_session_readiness(session, video_ms);
                    }
                    let rate = playback.transport.playback_rate;
                    let looping = playback.is_looping_within(upper);
                    let loop_span_ms = playback.effective_loop_span_ms(upper);
                    let clock_drift_ms = if audio_held {
                        None
                    } else {
                        session
                            .clock_playhead_ms()
                            .map(|audio_ms| audio_ms - video_ms)
                    };
                    // TEMP DIAGNOSTIC: edge-triggered first valid clock sample
                    // (session installed / clock recovered), with both sides.
                    if clock_drift_ms.is_some() && diag_last_sample.is_none() {
                        let drift = clock_drift_ms.unwrap_or(0.0);
                        tracing::debug!(
                            target: "native_preview",
                            video_ms,
                            audio_ms = video_ms + drift,
                            drift_ms = drift,
                            t_us = diag_t_us(),
                            "[DIAG] audio.clock.first-sample"
                        );
                    }
                    let first_sample = clock_drift_ms.is_some() && diag_last_sample.is_none();
                    let startup_realign = startup_drift_requires_reseek(first_sample, rate, looping, clock_drift_ms);
                    diag_last_sample = clock_drift_ms;
                    // Phase B: matched when the worker conversion rate
                    // equals the transport rate (set via set_rate /
                    // mirror / sync / session play paths).
                    let rate_matched = (session.playback_rate() - rate).abs() < 0.01;
                    // Publish the raw measured drift on every tick
                    // that has a sample, whatever action follows; only
                    // the Trim branch may claim audio mastery below.
                    // Reseek publishes the pre-seek value flagged valid
                    // but not master, so pollers see real magnitudes
                    // instead of a zero that hides divergence.
                    let (sample_us, sample_valid) = drift_observation(clock_drift_ms);
                    drift_us_now = sample_us;
                    drift_valid_now = sample_valid;
                    // Correlate the transport reference with device observations.
                    // This is opt-in and never runs in the device callback.
                    crate::preview_production_diag::event("sync_clock", || {
                        let observation = session.clock_observation();
                        serde_json::json!({
                            "transport_ms": video_ms,
                            "audio_ms": clock_drift_ms.map(|d| video_ms + d),
                            "drift_ms": clock_drift_ms, "valid": sample_valid,
                            "device_observation": observation, "audio_held": audio_held,
                            "rate": rate, "looping": looping,
                            "plan_generation": session.plan_generation(),
                            "startup_realign": startup_realign
                        })
                    });
                    if !audio_held {
                        let action = if startup_realign {
                            DriftAction::Reseek
                        } else { drift_action(
                            rate,
                            looping,
                            loop_span_ms,
                            clock_drift_ms,
                            session.is_active(),
                            session.is_playing(),
                            rate_matched,
                        ) };
                        match action {
                            DriftAction::Trim => {
                                // Small, trusted drift at 1x (incl. inside a
                                // loop, where the wrapped video position is
                                // the reference): the device clock is a
                                // usable master for this tick, so publish
                                // the measured value (microseconds) with it
                                // and trim the video anchor toward audio.
                                let drift_ms = clock_drift_ms.expect("Trim requires a sample");
                                audio_master_now = true;
                                playback.trim_audio_drift(drift_ms);
                            }
                            DriftAction::Reseek => {
                                if last_audio_reseek.elapsed()
                                    >= std::time::Duration::from_millis(500)
                                {
                                    last_audio_reseek = std::time::Instant::now();
                                    tracing::debug!(
                                        target: "native_preview", video_ms, clock_drift_ms, rate, looping,
                                        audio_ms = video_ms + clock_drift_ms.unwrap_or(0.0),
                                        t_us = diag_t_us(),
                                        "audio.clock-realign",
                                    );
                                    trace_counter(state.inner(), "clock.audio-reseek");
                                    // Actually reseek even when the session is already
                                    // playing and ready; pre-seek drift is transient and
                                    // must not be advertised as master evidence.
                                    crate::state::transport::reseek_audio_session_to(
                                        session, video_ms,
                                        realignment_trace(video_ms, clock_drift_ms, rate,
                                            rate_matched, looping, loop_span_ms),
                                        !looping && (rate - 1.0).abs() < 1e-9,
                                    );
                                }
                            }
                            DriftAction::Recover => {
                                if last_audio_recovery.elapsed()
                                    >= std::time::Duration::from_millis(250)
                                {
                                    last_audio_recovery = std::time::Instant::now();
                                    trace_counter(state.inner(), "clock.audio-recovery");
                                    tracing::debug!(
                                        target: "native_preview", video_ms,
                                        "audio.clock-recovery",
                                    );
                                    crate::state::transport::follow_audio_session_readiness(
                                        session, video_ms,
                                    );
                                }
                            }
                            DriftAction::None => {}
                        }
                    }
                }
            }
        }
        // No valid sample this tick (paused, transitioning, no session, or
        // a re-seek) clears master so a stale reading cannot be reused.
        state
            .audio_clock_master
            .store(audio_master_now, Ordering::Relaxed);
        state.av_drift_us.store(drift_us_now, Ordering::Relaxed);
        state
            .av_drift_valid
            .store(drift_valid_now, Ordering::Relaxed);

        // ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ 1. Sample the engine (anchor-based, continuous) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚ÂÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬
        let t0 = std::time::Instant::now();
        let (playing, current_playhead, hit_end) = {
            let pb = state.playback.lock();
            let playing = pb.transport.playing;
            if !playing {
                (false, pb.transport.playhead_ms, false)
            } else {
                // The sampler already folds a looping transport into the
                // mark-in/out range, so `cp` never runs to `upper` while a
                // usable loop is armed. The guard below is the same
                // predicate `tick` uses; without it, a loop whose out-point
                // sits beyond the content end would still pause here.
                let cp = pb.current_playhead_ms(upper);
                let hit_end = !pb.is_looping_within(upper) && cp >= upper;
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
                // Loop fields travel with the anchor so the browser derives
                // the same wrapped position the engine does; without them the
                // rAF playhead would run past the out point while frames and
                // the store wrap.
                loop_enabled: anchor_t.loop_enabled,
                loop_in_ms: anchor_t.loop_in_ms,
                // Effective out-point: the browser fold must shorten a
                // loop beyond the content end exactly like the engine.
                loop_out_ms: anchor_t.loop_out_ms.min(upper.max(0.0)),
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
            // Keep the wire shape consistent with the engine's effective
            // bound so the UI never sees an out-point past content end.
            loop_out_ms: transport.loop_out_ms.min(upper.max(0.0)),
            anchor_playhead_ms: transport.anchor_playhead_ms,
            anchor_instant: transport.anchor_instant,
        };
        if emit_tick {
            let _ = app.emit("octavius://playback-tick", PlaybackTransport::from(t));
        }
    }
}
