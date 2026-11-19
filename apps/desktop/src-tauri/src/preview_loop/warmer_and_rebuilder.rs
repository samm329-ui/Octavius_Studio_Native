use crate::*;
use std::sync::atomic::Ordering;
use super::perf::*;

/// Background decode warmer.
///
/// The live render path never waits on FFmpeg (see
/// `PreviewRenderContext::set_live_nonblocking`), so the frames it will need
/// NEXT — and the dead-tail frames the outgoing side of a transition spends
/// its multi-rung recovery ladder on — must be decoded by somebody else. This
/// thread is that somebody: it drains the [`WarmRequestQueue`] the render
/// worker publishes into and primes them here, where a 600 ms ladder costs
/// nothing.
///
/// Priming is strictly NON-CONSUMING (`FrameProvider::prime_for`): the old
/// code called the blocking `get_frame` here, which (a) held the provider's
/// state lock across multi-second wait episodes that the live peek needed —
/// the 1,122.5 ms "non-blocking" overrun — and (b) drop-lated the shared
/// stream buffer ahead of the live tick, discarding the exact frames the
/// tick was about to display. The warmer starved the path it warmed.
///
/// Deliberately NOT a render-loop inline call and NOT a timeout increase: the
/// work happens off the time-critical path entirely.
pub(crate) fn spawn_decode_warmer(app: tauri::AppHandle) {
    preview_diag::diag().event("worker", "warmer-spawned", preview_diag::Correlation::default(), 0, Some("preview-decode-warmer".into()));
    std::thread::Builder::new()
        .name("preview-decode-warmer".into())
        .spawn(move || {
            // Diagnostic guard: records an unwinding panic, then re-raises.
            preview_diag::run_guarded(move || {
            let mut requests: Vec<(String, f64)> = Vec::new();
            loop {
                let state = app.state::<AppState>();
                requests.clear();
                state.warm_requests.drain_into(&mut requests);
                if !requests.is_empty() {
                    // Providers come from the CURRENT snapshot: warming a
                    // source the project no longer references is pure waste.
                    let providers = state
                        .preview_snapshot
                        .current()
                        .map(|snapshot| Arc::clone(&snapshot.providers));
                    for (provider_key, time_ms) in requests.iter() {
                        let Some(providers) = providers.as_ref() else {
                            break;
                        };
                        // The request names the CLIP-SPECIFIC provider key, so
                        // the warm-up lands on the decoder CURSOR that clip
                        // actually reads from — not on the source's primary
                        // cursor, which is a different cursor when the clip
                        // conflicts with another clip of the same file.
                        let Some(provider) = providers.get(provider_key.as_str()) else {
                            continue;
                        };
                        // Non-consuming prime (see above): safe to run
                        // concurrently with the live tick on the same
                        // provider. A failure is not an error: the render
                        // loop will simply hold its last frame and try again.
                        //
                        // The consumer-aware prime matters: the provider may
                        // hold source windows for more than one clip of the
                        // same file, and this request belongs to ONE of them.
                        // Priming "the provider" (rather than "this clip's
                        // window") could move the cursor another clip is
                        // reading — or, worse, leave the pool full and defer
                        // the request forever.
                        provider.prime_for_consumer(provider_key.as_str(), *time_ms);
                    }
                }
                // Park until the render worker pushes more. The 25 ms poll
                // (not 200 ms) bounds post-seek recovery: after a seek the
                // live tick misses until this thread respawns the stream, so
                // every 100 ms of park is ~3 held frames. The drain itself is
                // a lock + empty-vec check — negligible at 40 Hz.
                state.preview_waker.wait_for_change_timeout(
                    state.preview_generation.load(Ordering::Acquire),
                    std::time::Duration::from_millis(25),
                );
            }
            #[allow(unreachable_code)]
            Ok(())
            });
        })
        .expect("decode warmer thread spawn must succeed");
}

/// Snapshot rebuilder ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â owns `ensure_snapshot` off the render hot path.
///
/// The render worker used to rebuild inline whenever the project revision
/// moved: a synchronous `ensure_snapshot` on the render thread can block for
/// `SNAPSHOT_BUDGET` (a full scene rebuild) while the transport keeps
/// playing ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the visible freeze on every edit. This thread takes the
/// rebuild instead; the worker serves the last good snapshot immediately
/// (stale-while-revalidate) and this thread publishes the fresh one when it
/// is ready.
pub(crate) fn spawn_snapshot_rebuilder(app: tauri::AppHandle) {
    preview_diag::diag().event("worker", "rebuilder-spawned", preview_diag::Correlation::default(), 0, Some("preview-snapshot-rebuilder".into()));
    std::thread::Builder::new()
        .name("preview-snapshot-rebuilder".into())
        .spawn(move || {
            // Diagnostic guard: records an unwinding panic, then re-raises.
            preview_diag::run_guarded(move || {
                snapshot_rebuilder_main(app);
                Ok(())
            })
        })
        .expect("snapshot rebuilder thread spawn must succeed");
}

pub(crate) fn snapshot_rebuilder_main(app: tauri::AppHandle) {
    // Coalesce edit bursts: a drag bumps the revision on every step, and one
    // build covering the settled end state beats one build per keystroke.
    // An edit that lands during the settle sleep is picked up by the next
    // loop pass (its notify already moved the generation).
    const SETTLE: std::time::Duration = std::time::Duration::from_millis(40);
    // `rebuild_due` also gates the incomplete-snapshot retry on
    // `SNAPSHOT_RETRY_INTERVAL`, which never notifies; the wait must be
    // able to time out. The buffer keeps the wake from landing just before
    // the interval elapses (the next pass re-checks and re-parks if not).
    let retry_wait = preview_pipeline::SNAPSHOT_RETRY_INTERVAL + std::time::Duration::from_secs(1);
    loop {
        let state = app.state::<AppState>();
        // Generation first: a notify landing between `rebuild_due` and the
        // wait would otherwise be lost (the check saw the old revision, the
        // wait would only ever see the new generation).
        let generation = state.preview_waker.generation();
        if state.preview_snapshot.rebuild_due() {
            std::thread::sleep(SETTLE);
            // Sync rebuild is correct here: this thread's only job. Failure
            // keeps the previous snapshot (stale-while-revalidate inside
            // `ensure_snapshot`) and the next pass retries via the interval.
            let _ = ensure_snapshot(&state);
            continue;
        }
        state
            .preview_waker
            .wait_for_change_timeout(generation, retry_wait);
    }
}

/// Floor for the governed internal raster scale. Below this the preview
/// stops being a preview: an illegible blur costs the same smoothness as a
/// dropped frame while hiding what it is trying to show.

/// RAII release for the snapshot-build claim: frees it on every exit path
/// (supersede, error, success), so a failed build never parks future ones.
struct SnapshotBuildGuard<'a>(&'a preview_pipeline::SnapshotCache);
impl Drop for SnapshotBuildGuard<'_> {
    fn drop(&mut self) { self.0.end_build(); }
}

/// Stale-while-revalidate: the rebuild runs under
/// [`preview_pipeline::SNAPSHOT_BUDGET`] with the last valid snapshot as
/// font fallback. A timed-out rebuild keeps serving the previous snapshot
/// (bumping `render.snapshot.build.timeout` and logging once) instead of
/// blacking the preview ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â a bad source degrades one rebuild, never the
/// pipeline. Nothing is published on failure.
pub(crate) fn ensure_snapshot(state: &AppState) -> Option<Arc<preview_pipeline::RenderSnapshot>> {
    let expected_revision = state.preview_snapshot.revision();
    let edit_generation = state
        .preview_generation
        .load(std::sync::atomic::Ordering::Acquire);
    if let Some(current) = state.preview_snapshot.current() {
        if current.revision == expected_revision && current.complete {
            trace_counter(state, "render.snapshot.hit");
            return Some(current);
        }
        if current.revision == expected_revision
            && !current.complete
            && !state.preview_snapshot.rebuild_due()
        {
            trace_counter(state, "render.snapshot.retry-wait");
            return Some(current);
        }
    }
    // PHASE 1 (startup readiness): exactly one full build at a time. The
    // rebuilder thread and a render request (attach / revision / scrub) can
    // observe the same stale revision at startup; the 2026-11-17 capture has
    // three concurrent ~1.8–2.0 s media-probe + font rebuilds for one media
    // set. The loser serves the last valid snapshot (the established
    // stale-while-revalidate contract) and the winner publishes once.
    if !state.preview_snapshot.try_begin_build() {
        trace_counter(state, "render.snapshot.build-in-progress");
        if let Some(current) = state.preview_snapshot.current() {
            return Some(current);
        }
        // Nothing has ever been published yet (coldest start): briefly join
        // the in-flight build rather than failing the first render. Bounded
        // and polled so a wedged builder can never hang this caller.
        const JOIN_SLICE: std::time::Duration = std::time::Duration::from_millis(10);
        const JOIN_BUDGET: std::time::Duration = std::time::Duration::from_secs(3);
        let joined_t0 = std::time::Instant::now();
        loop {
            if let Some(current) = state.preview_snapshot.current() {
                return Some(current);
            }
            if joined_t0.elapsed() >= JOIN_BUDGET {
                return None;
            }
            std::thread::sleep(JOIN_SLICE);
        }
    }
    // Released on every exit path, including supersede and build error.
    let _build_guard = SnapshotBuildGuard(&state.preview_snapshot);

    trace_counter(state, "render.snapshot.miss");
    state.preview_snapshot.mark_rebuild_attempt();
    // Build a fresh snapshot. The store lock is held only long enough to
    // clone the `Project` into the snapshot ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the expensive part
    // (provider open, font download) happens on this thread WITHOUT the
    // store lock.
    let _clone_t0 = std::time::Instant::now();
    let project_arc = {
        let s = state.store.lock();
        Arc::new(s.project.clone())
    };
    // Diagnostic only: the clone is the one part of a snapshot build that
    // holds the store lock, so it is the phase that can stall the UI thread.
    // Measured after the clone it times, and before the lock is released for
    // the rest of the build.
    trace_perf(state, "render-loop.project-clone", _clone_t0);
    // The last valid snapshot stays servable while the rebuild runs, and its
    // font store lets the rebuild skip network work it cannot afford.
    let fallback = state.preview_snapshot.current();
    let fallback_fonts = fallback.as_ref().map(|snap| Arc::clone(&snap.font_store));
    let t0 = std::time::Instant::now();
    // Stage B: rebuild edge of the same edit chain (expected revision is the
    // cache era this rebuild is trying to publish).
    crate::preview_edit_trace::trace_rebuild_start(
        crate::preview_diag::diag(),
        expected_revision,
        edit_generation,
    );
    match preview_pipeline::build_snapshot(
        project_arc,
        &state.media,
        preview_pipeline::SNAPSHOT_BUDGET,
        fallback_fonts,
    ) {
        Ok(snap) => {
            trace_perf(state, "render.snapshot.build", t0);
            let published = state
                .preview_snapshot
                .publish_if_current(snap, expected_revision);
            if published {
                trace_counter(state, "render.snapshot.published");
            } else {
                trace_counter(state, "render.snapshot.discarded-stale-build");
            }
            // Stage B: rebuild end + publication/discard outcome.
            crate::preview_edit_trace::trace_rebuild_end(
                crate::preview_diag::diag(),
                expected_revision,
                edit_generation,
                t0.elapsed().as_micros() as u64,
                published,
            );
            state.preview_snapshot.current()
        }
        Err(e) => {
            // Logged once with its typed chain; the dedicated counter keeps
            // timeouts distinguishable from the legacy snapshot-error leg.
            tracing::warn!(
                target: "native_preview",
                error = %e,
                elapsed_ms = t0.elapsed().as_millis() as u64,
                "snapshot.build.failed",
            );
            trace_counter(state, "render.snapshot.build.timeout");
            crate::preview_edit_trace::trace_rebuild_end(
                crate::preview_diag::diag(),
                expected_revision,
                edit_generation,
                t0.elapsed().as_micros() as u64,
                false,
            );
            // Never publish a failure: keep serving the previous snapshot
            // (stale), or `None` when no build has ever succeeded.
            fallback
        }
    }
}

