use crate::*;
use super::perf::*;
use octavius_playback::scene::{warm_priority_admitted, WarmIdentity, WarmPriority, WarmRequest};

/// Estimate the transient decode work for optional render-ahead priming.
/// Current-frame and transition recovery keep their existing admission policy.
/// Retained decoder buffers remain accounted for by their decoder owners.
fn background_warm_estimate(priority: WarmPriority) -> Option<u64> {
    (priority == WarmPriority::RenderAhead).then_some(64 * 1024 * 1024)
}

/// Identity verdict for one warm request, shared by the pre-lookup and
/// pre-preparation checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WarmIdentityStatus {
    Current,
    PlaybackSuperseded,
    SnapshotSuperseded,
}

/// Compare a request's carried identity with the LIVE production values.
///
/// The snapshot half is the revision of the snapshot actually in hand, never
/// `PreviewWaker.generation` and never a hardcoded value. A provider key that
/// still exists in a newer snapshot cannot rescue a request derived from an
/// older one: the revision is checked first and independently.
fn warm_identity_status(
    request: &WarmRequest,
    playback_generation: u64,
    snapshot_revision: Option<u64>,
) -> WarmIdentityStatus {
    if request.identity.playback_generation != playback_generation {
        return WarmIdentityStatus::PlaybackSuperseded;
    }
    match snapshot_revision {
        Some(revision) if request.identity.snapshot_revision == revision => {
            WarmIdentityStatus::Current
        }
        _ => WarmIdentityStatus::SnapshotSuperseded,
    }
}

/// One request's complete admission verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WarmDisposition {
    Prepare,
    PlaybackSuperseded,
    SnapshotSuperseded,
    PressureSuppressed,
    MissingProvider,
}

/// Combine identity, pressure and provider presence in the order the worker
/// applies them: identity first, then pressure, then the provider map.
fn warm_disposition(
    request: &WarmRequest,
    playback_generation: u64,
    snapshot_revision: Option<u64>,
    provider_present: bool,
    pressure: ner_protocol::resource_pressure::ResourcePressureTier,
) -> WarmDisposition {
    match warm_identity_status(request, playback_generation, snapshot_revision) {
        WarmIdentityStatus::PlaybackSuperseded => WarmDisposition::PlaybackSuperseded,
        WarmIdentityStatus::SnapshotSuperseded => WarmDisposition::SnapshotSuperseded,
        WarmIdentityStatus::Current => {
            if !warm_priority_admitted(request.priority, pressure) {
                WarmDisposition::PressureSuppressed
            } else if !provider_present {
                WarmDisposition::MissingProvider
            } else {
                WarmDisposition::Prepare
            }
        }
    }
}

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
    let supervisor = app.state::<AppState>().supervisor.clone();
    let registered = supervisor.spawn_thread("preview-decode-warmer", move |stop| {
            // Diagnostic guard: records an unwinding panic, then re-raises.
            preview_diag::run_guarded(move || {
            let mut requests: Vec<WarmRequest> = Vec::new();
            let mut last_identity: Option<WarmIdentity> = None;
            let mut last_stats = std::time::Instant::now();
            loop {
                if stop.is_cancelled() {
                    break;
                }
                let state = app.state::<AppState>();
                // Invalidate queued work whenever either production identity
                // moves. The snapshot half is the revision actually published
                // (stale-while-revalidate may be serving an older one); the
                // playback half is the transport/seek generation, never the
                // waker's wake counter.
                let playback_generation =
                    state.preview_generation.load(Ordering::Acquire);
                let snapshot_revision = state
                    .preview_snapshot
                    .current()
                    .map(|snapshot| snapshot.revision);
                let identity = WarmIdentity::new(
                    playback_generation,
                    snapshot_revision.unwrap_or(0),
                );
                if last_identity != Some(identity) {
                    state.warm_requests.invalidate_before(identity);
                    last_identity = Some(identity);
                }
                requests.clear();
                state.warm_requests.drain_requests_into(&mut requests);
                for request in requests.iter() {
                    let current_playback =
                        state.preview_generation.load(Ordering::Acquire);
                    let current_snapshot = state.preview_snapshot.current();
                    let current_revision = current_snapshot
                        .as_ref()
                        .map(|snapshot| snapshot.revision);
                    // First identity gate: before any provider resolution.
                    match warm_identity_status(request, current_playback, current_revision) {
                        WarmIdentityStatus::Current => {}
                        WarmIdentityStatus::PlaybackSuperseded => {
                            state.warm_requests.note_rejected_playback();
                            continue;
                        }
                        WarmIdentityStatus::SnapshotSuperseded => {
                            state.warm_requests.note_rejected_snapshot();
                            continue;
                        }
                    }
                    let Some(snapshot) = current_snapshot else {
                        state.warm_requests.note_rejected_snapshot();
                        continue;
                    };
                    // The request names the CLIP-SPECIFIC provider key, so the
                    // warm-up lands on the decoder CURSOR that clip reads from.
                    // A key present in a NEWER snapshot does not rescue an
                    // older request: the revision gate above already refused it.
                    let provider = snapshot.providers.get(&request.provider_key);
                    let pressure =
                        ner_protocol::resource_pressure::current_pressure_tier();
                    match warm_disposition(
                        request,
                        current_playback,
                        Some(snapshot.revision),
                        provider.is_some(),
                        pressure,
                    ) {
                        WarmDisposition::Prepare => {}
                        WarmDisposition::MissingProvider => {
                            state.warm_requests.note_missing_provider();
                            continue;
                        }
                        WarmDisposition::PressureSuppressed => {
                            state.warm_requests.note_pressure_suppressed();
                            continue;
                        }
                        WarmDisposition::PlaybackSuperseded => {
                            state.warm_requests.note_rejected_playback();
                            continue;
                        }
                        WarmDisposition::SnapshotSuperseded => {
                            state.warm_requests.note_rejected_snapshot();
                            continue;
                        }
                    }
                    let Some(provider) = provider else {
                        state.warm_requests.note_missing_provider();
                        continue;
                    };
                    // Second identity gate: immediately before preparation.
                    // The first gate may be arbitrarily old by now, and the
                    // pressure may have changed since the request was queued.
                    let playback_before =
                        state.preview_generation.load(Ordering::Acquire);
                    let revision_before = state
                        .preview_snapshot
                        .current()
                        .map(|snapshot| snapshot.revision);
                    let pressure_before =
                        ner_protocol::resource_pressure::current_pressure_tier();
                    match warm_disposition(
                        request,
                        playback_before,
                        revision_before,
                        true,
                        pressure_before,
                    ) {
                        WarmDisposition::Prepare => {}
                        WarmDisposition::PressureSuppressed => {
                            state.warm_requests.note_pressure_suppressed();
                            continue;
                        }
                        WarmDisposition::PlaybackSuperseded => {
                            state.warm_requests.note_rejected_playback();
                            continue;
                        }
                        WarmDisposition::SnapshotSuperseded => {
                            state.warm_requests.note_rejected_snapshot();
                            continue;
                        }
                        WarmDisposition::MissingProvider => {
                            state.warm_requests.note_missing_provider();
                            continue;
                        }
                    }
                    // Optional ahead work competes with other background jobs.
                    // Keep this reservation on the warmer thread only. The
                    // live render path never waits for admission or reclamation.
                    let _reservation = match background_warm_estimate(request.priority) {
                        Some(bytes) => match ner_protocol::resource_pressure::reserve_background_for(ner_protocol::resource_pressure::WorkKind::PreviewWarm, bytes) {
                            Some(reservation) => Some(reservation),
                            None => {
                                state.warm_requests.note_pressure_suppressed();
                                continue;
                            }
                        },
                        None => None,
                    };
                    // Non-consuming prime (see above): safe to run
                    // concurrently with the live tick on the same provider.
                    // The return type is `()`, so provider-internal failure is
                    // not observable here and is not claimed.
                    state.warm_requests.note_prepare_attempt();
                    // Queue wait is measured at the START of preparation, not
                    // after it: including the prime itself would report the
                    // decode cost twice.
                    let queue_wait = request.enqueued_at.map(|at| at.elapsed());
                    let prepare_t0 = std::time::Instant::now();
                    provider.prime_for_consumer(&request.provider_key, request.source_ms);
                    let elapsed = prepare_t0.elapsed();
                    // Third gate: the call is not cancellable through the
                    // current FrameProvider contract. We can only detect that
                    // its output belongs to a superseded era and refuse to
                    // treat it as current.
                    let playback_after =
                        state.preview_generation.load(Ordering::Acquire);
                    let revision_after = state
                        .preview_snapshot
                        .current()
                        .map(|snapshot| snapshot.revision);
                    let stale_after = !matches!(
                        warm_identity_status(request, playback_after, revision_after),
                        WarmIdentityStatus::Current
                    );
                    state
                        .warm_requests
                        .note_prepare(elapsed, queue_wait, stale_after);
                    if stale_after {
                        tracing::debug!(
                            target: "native_preview",
                            priority = ?request.priority,
                            playback_before = playback_before,
                            playback_after = playback_after,
                            snapshot_before = ?revision_before,
                            snapshot_after = ?revision_after,
                            elapsed_ms = elapsed.as_millis() as u64,
                            "warming.stale-after-prepare (cannot cancel in-flight provider call)",
                        );
                    }
                }
                if last_stats.elapsed() >= std::time::Duration::from_secs(5) {
                    last_stats = std::time::Instant::now();
                    let stats = state.warm_requests.stats();
                    tracing::debug!(
                        target: "native_preview",
                        queue = state.warm_requests.pending_len(),
                        admitted = stats.admitted,
                        deduped = stats.deduped,
                        rejected_full = stats.rejected_full,
                        rejected_stale_enqueue = stats.rejected_stale_enqueue,
                        evicted = stats.evicted,
                        invalidated = stats.invalidated,
                        high_water = stats.queue_high_water,
                        priority_current = stats.priority_current,
                        priority_transition = stats.priority_transition,
                        priority_ahead = stats.priority_render_ahead,
                        prepare_attempts = stats.prepare_attempts,
                        prepare_returned = stats.prepare_returned,
                        prepare_stale_after = stats.prepare_stale_after,
                        prepare_ewma_us = stats.prepare_us_ewma,
                        prepare_max_us = stats.prepare_us_max,
                        queue_wait_ewma_us = stats.queue_wait_us_ewma,
                        queue_wait_max_us = stats.queue_wait_us_max,
                        pressure_suppressed = stats.pressure_suppressed,
                        rejected_playback = stats.rejected_playback,
                        rejected_snapshot = stats.rejected_snapshot,
                        missing_provider = stats.missing_provider,
                        "warming.stats",
                    );
                }
                // Park until the render worker pushes more. The 25 ms poll
                // (not 200 ms) bounds post-seek recovery: after a seek the
                // live tick misses until this thread respawns the stream, so
                // every 100 ms of park is ~3 held frames. The drain itself is
                // a lock + empty-vec check — negligible at 40 Hz.
                // T6: wait on the waker's OWN counter. Passing
                // `preview_generation` (a different counter) made the wait
                // return immediately or park past an edge whenever the two
                // diverged.
                state.preview_waker.wait_for_change_timeout(
                    state.preview_waker.generation(),
                    std::time::Duration::from_millis(25),
                );
            }
            #[allow(unreachable_code)]
            Ok(())
            });
    });
    match registered {
        Ok(_) => preview_diag::diag().event(
            "worker",
            "warmer-spawned",
            preview_diag::Correlation::default(),
            0,
            Some("preview-decode-warmer".into()),
        ),
        Err(error) => tracing::error!(
            target: "lifecycle",
            "[SUPERVISOR] preview-decode-warmer registration failed: {error}"
        ),
    }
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
    let supervisor = app.state::<AppState>().supervisor.clone();
    let registered = supervisor.spawn_thread("preview-snapshot-rebuilder", move |stop| {
        // Diagnostic guard: records an unwinding panic, then re-raises.
        preview_diag::run_guarded(move || {
            snapshot_rebuilder_main(app, stop);
            Ok(())
        })
    });
    match registered {
        Ok(_) => preview_diag::diag().event(
            "worker",
            "rebuilder-spawned",
            preview_diag::Correlation::default(),
            0,
            Some("preview-snapshot-rebuilder".into()),
        ),
        Err(error) => tracing::error!(
            target: "lifecycle",
            "[SUPERVISOR] preview-snapshot-rebuilder registration failed: {error}"
        ),
    }
}

pub(crate) fn snapshot_rebuilder_main(
    app: tauri::AppHandle,
    stop: tokio_util::sync::CancellationToken,
) {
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
        if stop.is_cancelled() {
            break;
        }
        let state = app.state::<AppState>();
        // Generation first: a notify landing between `rebuild_due` and the
        // wait would otherwise be lost (the check saw the old revision, the
        // wait would only ever see the new generation).
        let generation = state.preview_waker.generation();
        let foreign_snapshot = {
            let store = state.store.lock();
            state.preview_snapshot.current().is_none_or(|s| s.project_epoch != store.epoch())
        };
        if foreign_snapshot || state.preview_snapshot.rebuild_due() {
            std::thread::sleep(SETTLE);
            if stop.is_cancelled() {
                break;
            }
            // Sync rebuild is correct here: this thread's only job. Failure
            // keeps the previous snapshot (stale-while-revalidate inside
            // `ensure_snapshot`) and the next pass retries via the interval.
            let _ = ensure_snapshot(&state);
            // With no published snapshot, `foreign_snapshot` stays true.
            // Park after a failed build instead of rebuilding every SETTLE
            // interval. A new project/edit wakes the worker immediately.
            let epoch = state.store.lock().epoch();
            if let Some(delay) = state.preview_snapshot.build_retry_delay(
                epoch, state.preview_snapshot.revision(),
            ) {
                state.preview_waker.wait_for_change_timeout(generation, delay);
            }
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
    ensure_snapshot_with_budget(state, preview_pipeline::SNAPSHOT_BUDGET)
}

fn publish_snapshot_for_project(state: &AppState, snapshot: preview_pipeline::RenderSnapshot) -> bool {
    let store = state.store.lock();
    if snapshot.project_epoch != store.epoch() {
        drop(store);
        return false;
    }
    let replacement = state.preview_snapshot.replace_monotonic(snapshot);
    drop(store);
    let published = replacement.is_ok();
    // Release retired or rejected resources only after releasing the Store lock.
    drop(replacement);
    published
}

/// Budget-scoped form (WP4.2): the caller is a still render with an absolute
/// deadline; the rebuild must fit inside the remaining slice instead of
/// spending a fresh full snapshot budget on top of decode waits.
pub(crate) fn ensure_snapshot_with_budget(
    state: &AppState,
    budget: std::time::Duration,
) -> Option<Arc<preview_pipeline::RenderSnapshot>> {
    // The Store epoch changes on every replacement, including reopening the
    // same persisted project. Keep the epoch check and cache read atomic with
    // respect to replacement.
    let current_for_project = || {
        let store = state.store.lock();
        state.preview_snapshot.current().filter(|s| s.project_epoch == store.epoch())
    };
    let expected_revision = state.preview_snapshot.revision();
    let edit_generation = state
        .preview_generation
        .load(std::sync::atomic::Ordering::Acquire);
    if let Some(current) = current_for_project() {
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
    let project_epoch = state.store.lock().epoch();
    if state.preview_snapshot.build_retry_delay(project_epoch, expected_revision).is_some() {
        trace_counter(state, "render.snapshot.failure-backoff");
        return current_for_project();
    }
    // PHASE 1 (startup readiness): exactly one full build at a time. The
    // rebuilder thread and a render request (attach / revision / scrub) can
    // observe the same stale revision at startup; the 2026-11-17 capture has
    // three concurrent ~1.8–2.0 s media-probe + font rebuilds for one media
    // set. The loser serves the last valid snapshot (the established
    // stale-while-revalidate contract) and the winner publishes once.
    if !state.preview_snapshot.try_begin_build() {
        trace_counter(state, "render.snapshot.build-in-progress");
        if let Some(current) = current_for_project() {
            return Some(current);
        }
        // A cached snapshot from an outgoing project is as unusable as an
        // empty cache. Join the current build in both cases. Returning
        // immediately for the foreign snapshot races the first paused render
        // against publication, leaving no frame until another request.
        // Never serve the outgoing project's pixels.
        const JOIN_SLICE: std::time::Duration = std::time::Duration::from_millis(10);
        // A still render can have a much shorter deadline than the background
        // builder. Never spend the fixed cold-start wait beyond its budget.
        let join_budget = budget.min(std::time::Duration::from_secs(3));
        let joined_t0 = std::time::Instant::now();
        loop {
            if let Some(current) = current_for_project() {
                return Some(current);
            }
            let remaining = join_budget.saturating_sub(joined_t0.elapsed());
            if remaining.is_zero() {
                return None;
            }
            std::thread::sleep(JOIN_SLICE.min(remaining));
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
    let lock_wait_start = std::time::Instant::now();
    // F-03: stamp from the revision read immediately BEFORE the clone. The
    // clone (under the store lock) therefore always contains at least every
    // edit that revision accounts for — stamp ≤ content — so the result is
    // publishable via publish_monotonic even if edits land during the build,
    // instead of being discarded wholesale (publication starvation under
    // continuous editing).
    let (project_arc, project_epoch, clone_revision, lock_wait_us, clone_us, lock_hold_us) = {
        // Replacement also updates asset roots and invalidates the revision
        // while holding this lifecycle gate.
        let _lifecycle = state.project_lifecycle.lock();
        let s = state.store.lock();
        let locked_at = std::time::Instant::now();
        let lock_wait_us = locked_at.duration_since(lock_wait_start).as_micros() as u64;
        let clone_start = std::time::Instant::now();
        let project = Arc::new(s.project.clone());
        let clone_us = clone_start.elapsed().as_micros() as u64;
        let epoch = s.epoch();
        let revision = state.preview_snapshot.revision();
        let hold_us = locked_at.elapsed().as_micros() as u64;
        (project, epoch, revision, lock_wait_us, clone_us, hold_us)
    };
    // Record after releasing both locks so telemetry cannot extend the critical section.
    state.perf.record("snapshot.lock-wait", lock_wait_us);
    state.perf.record("render-loop.project-clone", clone_us);
    state.perf.record("snapshot.lock-hold", lock_hold_us);
    trace_counter(state, "snapshot.build-attempt");
    let _project_memory = state.preview_snapshot.project_memory.track(&project_arc);
    // The last valid snapshot stays servable while the rebuild runs, and its
    // font store lets the rebuild skip network work it cannot afford.
    let fallback = current_for_project();
    let fallback_fonts = fallback.as_ref().map(|snap| Arc::clone(&snap.font_store));
    let t0 = std::time::Instant::now();
    // Stage B: rebuild edge of the same edit chain (expected revision is the
    // cache era this rebuild is trying to publish).
    crate::preview_edit_trace::trace_rebuild_start(
        crate::preview_diag::diag(),
        expected_revision,
        edit_generation,
    );
    // Snapshot the registry once (cheap clone) and release its lock before
    // the build; the provider open below does filesystem and decoder work.
    let registry_snapshot = state.with_asset_registry(|reg| reg.clone());
    match preview_pipeline::build_snapshot_with_registry(
        project_arc,
        &state.media,
        budget,
        fallback_fonts,
        Some(&registry_snapshot),
    ) {
        Ok(mut snap) => {
            state.preview_snapshot.clear_build_failure();
            trace_perf(state, "render.snapshot.build", t0);
            snap.revision = clone_revision;
            snap.project_epoch = project_epoch;
            // A delayed build may finish after a replacement. Publishing while
            // holding the store lock fences that replacement at this boundary.
            let published = publish_snapshot_for_project(state, snap);
            crate::preview_production_diag::event("snapshot_publication", || serde_json::json!({
                "project_epoch": project_epoch, "revision": clone_revision,
                "published": published, "build_us": t0.elapsed().as_micros() as u64
            }));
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
            current_for_project()
        }
        Err(e) => {
            // Short-budget callers must not suppress the full-budget worker.
            if budget >= preview_pipeline::SNAPSHOT_BUDGET {
                state.preview_snapshot.record_build_failure(project_epoch, clone_revision);
            }
            crate::preview_production_diag::event("snapshot_build_failed", || serde_json::json!({
                "project_epoch": project_epoch, "revision": clone_revision,
                "error": e.to_string(), "build_us": t0.elapsed().as_micros() as u64
            }));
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
            current_for_project()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ner_protocol::resource_pressure::ResourcePressureTier;

    #[test]
    fn cold_snapshot_join_respects_zero_budget() {
        let state = AppState::new();
        assert!(state.preview_snapshot.try_begin_build());
        let started = std::time::Instant::now();
        assert!(ensure_snapshot_with_budget(&state, std::time::Duration::ZERO).is_none());
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        state.preview_snapshot.end_build();
    }

    fn owned_test_snapshot(state: &AppState) -> preview_pipeline::RenderSnapshot {
        let store = state.store.lock();
        let project = Arc::new(store.project.clone());
        preview_pipeline::RenderSnapshot {
            project_epoch: store.epoch(),
            revision: state.preview_snapshot.revision(),
            complete: true,
            state: Arc::new(octavius_playback::scene::project_to_state(&project)),
            project,
            required_sources: vec![],
            providers: Arc::new(Default::default()),
            font_store: Arc::new(ner_renderer::FontStore::new()),
            font_key: vec![],
        }
    }

    fn reopen_same_project(state: &AppState) {
        {
            let mut store = state.store.lock();
            let project = store.project.clone();
            store.replace_project(project);
        }
        state.preview_snapshot.invalidate();
    }

    #[test]
    fn replacement_rejects_cached_and_delayed_snapshot_even_for_same_file() {
        let state = AppState::new();
        let old = owned_test_snapshot(&state);
        let delayed = owned_test_snapshot(&state);
        assert!(publish_snapshot_for_project(&state, old));
        reopen_same_project(&state);
        assert!(state.preview_snapshot.try_begin_build());
        assert!(ensure_snapshot_with_budget(&state, std::time::Duration::ZERO).is_none());
        assert!(!publish_snapshot_for_project(&state, delayed));
        state.preview_snapshot.end_build();
        let fresh = owned_test_snapshot(&state);
        let epoch = fresh.project_epoch;
        assert!(publish_snapshot_for_project(&state, fresh));
        assert_eq!(ensure_snapshot_with_budget(&state, std::time::Duration::ZERO)
            .unwrap().project_epoch, epoch);
    }

    #[test]
    fn first_render_joins_new_project_build_without_serving_outgoing_pixels() {
        let state = AppState::new();
        assert!(publish_snapshot_for_project(&state, owned_test_snapshot(&state)));
        reopen_same_project(&state);
        let fresh = owned_test_snapshot(&state);
        let epoch = fresh.project_epoch;
        assert!(state.preview_snapshot.try_begin_build());
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(50));
                assert!(publish_snapshot_for_project(&state, fresh));
                state.preview_snapshot.end_build();
            });
            let result = ensure_snapshot_with_budget(&state, std::time::Duration::from_secs(1))
                .expect("the new project's in-flight snapshot should be joined");
            assert_eq!(result.project_epoch, epoch);
        });
    }

    #[test]
    fn overlapping_build_cannot_publish_after_repeated_replacements() {
        let state = AppState::new();
        let first = owned_test_snapshot(&state);
        reopen_same_project(&state);
        let second = owned_test_snapshot(&state);
        reopen_same_project(&state);
        assert!(publish_snapshot_for_project(&state, owned_test_snapshot(&state)));
        assert!(!publish_snapshot_for_project(&state, first));
        assert!(!publish_snapshot_for_project(&state, second));
        assert_eq!(state.preview_snapshot.current().unwrap().project_epoch, state.store.lock().epoch());
    }

    #[test]
    fn same_lifetime_edits_keep_stale_snapshot_while_building() {
        let state = AppState::new();
        assert!(publish_snapshot_for_project(&state, owned_test_snapshot(&state)));
        state.preview_snapshot.invalidate();
        assert!(state.preview_snapshot.try_begin_build());
        let stale = ensure_snapshot_with_budget(&state, std::time::Duration::ZERO).unwrap();
        assert_eq!(stale.project_epoch, state.store.lock().epoch());
        assert!(stale.revision < state.preview_snapshot.revision());
        state.preview_snapshot.end_build();
    }

    #[test]
    fn only_optional_render_ahead_uses_background_reservations() {
        assert_eq!(background_warm_estimate(WarmPriority::CurrentFrame), None);
        assert_eq!(background_warm_estimate(WarmPriority::Transition), None);
        assert_eq!(
            background_warm_estimate(WarmPriority::RenderAhead),
            Some(64 * 1024 * 1024)
        );
    }

    fn request(priority: WarmPriority, identity: WarmIdentity) -> WarmRequest {
        WarmRequest::identified("provider-key", 100.0, priority, identity)
    }

    #[test]
    fn seek_generation_rejects_old_request_even_when_provider_key_exists() {
        let request = request(WarmPriority::RenderAhead, WarmIdentity::new(3, 7));
        assert_eq!(
            warm_identity_status(&request, 4, Some(7)),
            WarmIdentityStatus::PlaybackSuperseded
        );
    }

    #[test]
    fn snapshot_revision_rejects_old_request_even_with_same_provider_key() {
        let request = request(WarmPriority::RenderAhead, WarmIdentity::new(3, 7));
        assert_eq!(
            warm_identity_status(&request, 3, Some(8)),
            WarmIdentityStatus::SnapshotSuperseded,
            "the provider key may still exist; the originating snapshot is what is checked"
        );
    }

    #[test]
    fn rapid_seeks_never_validate_an_intermediate_generation() {
        let request = request(WarmPriority::CurrentFrame, WarmIdentity::new(3, 7));
        assert_eq!(
            warm_identity_status(&request, 5, Some(7)),
            WarmIdentityStatus::PlaybackSuperseded
        );
        assert_eq!(
            warm_identity_status(&request, 4, Some(7)),
            WarmIdentityStatus::PlaybackSuperseded
        );
        assert_eq!(
            warm_identity_status(&request, 3, Some(7)),
            WarmIdentityStatus::Current
        );
    }

    #[test]
    fn generation_change_during_preparation_is_detected_after() {
        let request = request(WarmPriority::Transition, WarmIdentity::new(3, 7));
        assert_eq!(
            warm_identity_status(&request, 3, Some(7)),
            WarmIdentityStatus::Current
        );
        assert_eq!(
            warm_identity_status(&request, 3, Some(8)),
            WarmIdentityStatus::SnapshotSuperseded,
            "post-preparation check must not treat the primed output as current"
        );
        assert_eq!(
            warm_identity_status(&request, 4, Some(7)),
            WarmIdentityStatus::PlaybackSuperseded
        );
    }

    #[test]
    fn missing_snapshot_is_a_snapshot_rejection() {
        let request = request(WarmPriority::CurrentFrame, WarmIdentity::new(3, 7));
        assert_eq!(
            warm_identity_status(&request, 3, None),
            WarmIdentityStatus::SnapshotSuperseded
        );
    }

    #[test]
    fn removed_provider_is_not_prepared() {
        let request = request(WarmPriority::CurrentFrame, WarmIdentity::new(3, 7));
        assert_eq!(
            warm_disposition(&request, 3, Some(7), false, ResourcePressureTier::Normal),
            WarmDisposition::MissingProvider
        );
    }

    #[test]
    fn identity_gate_precedes_provider_presence() {
        let request = request(WarmPriority::CurrentFrame, WarmIdentity::new(3, 7));
        assert_eq!(
            warm_disposition(&request, 3, Some(8), true, ResourcePressureTier::Normal),
            WarmDisposition::SnapshotSuperseded,
            "a provider key in the newer snapshot must not rescue the old request"
        );
    }

    #[test]
    fn critical_pressure_suppresses_even_current_frame_disposition() {
        let request = request(WarmPriority::CurrentFrame, WarmIdentity::new(3, 7));
        assert_eq!(
            warm_disposition(&request, 3, Some(7), true, ResourcePressureTier::Critical),
            WarmDisposition::PressureSuppressed
        );
    }

    #[test]
    fn pressure_tiers_bound_worker_admission() {
        assert!(warm_priority_admitted(
            WarmPriority::RenderAhead,
            ResourcePressureTier::Normal
        ));
        assert!(!warm_priority_admitted(
            WarmPriority::RenderAhead,
            ResourcePressureTier::Elevated
        ));
        assert!(warm_priority_admitted(
            WarmPriority::Transition,
            ResourcePressureTier::Elevated
        ));
        for priority in [
            WarmPriority::CurrentFrame,
            WarmPriority::Transition,
            WarmPriority::RenderAhead,
        ] {
            assert!(
                !warm_priority_admitted(priority, ResourcePressureTier::Critical),
                "Critical must admit nothing, got {priority:?}"
            );
        }
    }
}

