//! The bake worker: queue → isolated snapshot → render → encode →
//! validate → commit → publish status.
//!
//! # Cancellation contract
//!
//! The worker checks the JOB's own cancel flag AND the service stop flag
//! at every frame boundary. A cancelled chunk deletes its temp file — a
//! half-written segment can never be committed, never be picked up by a
//! later pass, never be mistaken for a validated one.
//!
//! # Commit-only-if-current
//!
//! The chunk's expected key was computed at enqueue time. Just before
//! commit, the projection is recomputed from a FRESH snapshot read; if the
//! key moved (an edit landed mid-bake), the artifact is discarded and the
//! status flips to `stale` — terminal, never green, never blocking.
//!
//! # Profile mismatch
//!
//! A queued chunk carries the profile hash it was keyed under. If the
//! service's profile has moved (tier change), the queued chunk is stale by
//! definition — the pixels the new profile would produce are NOT the
//! pixels the chunk promises.
//!
//! # Interactive priority (cooperative bounded slices)
//!
//! The bake is a background preparation task, never a competing one, but
//! it must still make measurable progress while playback is active — a job
//! that can only run while paused strands indefinitely under continuous
//! playback and never reaches a terminal state. The worker therefore runs
//! in bounded slices: at most `BAKE_SLICE_FRAMES` frames (or
//! `BAKE_SLICE_BUDGET` of wall time) of work, then a bounded yield sleep,
//! repeating. Playback keeps priority because bake work between yields is
//! a few frames at preview tier; the bake keeps progressing because every
//! yield is finite. When paused, slices run back-to-back with no yields.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::Manager;

use octavius_preview_cache::codec::PreviewCodecPolicy;
use octavius_preview_cache::encoder::{probe_segment, PreviewSegmentEncoder};
use octavius_preview_cache::key::{expected_segment_key, PreviewSegmentKey};
use octavius_preview_cache::manifest::{
    PersistedArtifactStatus, PreviewSegmentManifest, PreviewSegmentState, SegmentProvenance,
};
use octavius_preview_cache::queue::{PreviewJob, PreviewJobState};
use octavius_preview_cache::store::now_unix_ms;
use octavius_preview_cache::time::time_of_frame;
use octavius_preview_cache::RENDERER_BUILD_ID;

use octavius_playback::scene::PreviewRenderContext;

use crate::AppState;

use super::isolate::{isolate_chunk, projection_for, IsolatedChunk};
use super::service::{PreviewRenderShared, RenderContext};
use super::status::{cancelled_wire, SegmentStatusDto};

/// The bake-worker loop.
pub fn run(shared: Arc<PreviewRenderShared>) {
    while !shared.stop.load(Ordering::Acquire) {
        // Wake on demand (job enqueued / enable / stop), or every 250 ms.
        // The wait consumes the flag, so a busy render is never doubled.
        shared.gate.wait_for_work(std::time::Duration::from_millis(250));

        if shared.stop.load(Ordering::Acquire) {
            break;
        }

        // INTERACTIVE PRIORITY is enforced INSIDE the bake as bounded
        // slices (see render_and_encode): pickup is always allowed, so an
        // accepted job starts making measurable progress immediately and
        // reaches a terminal state even under continuous playback. The
        // chunk's own frame loop yields in finite sleeps between slices.
        let app_state = shared.app.state::<AppState>();

        let Some((job, chunk)) = shared.queue.take_next() else {
            if shared.queue.pending_chunks() == 0 {
                shared.status.set_active_job(None);
            }
            continue;
        };

        // TEMP DIAGNOSTIC: chunk clock for the bake lifecycle trace.
        let diag_t0 = std::time::Instant::now();
        shared.status.set_active_job(Some(job.id.clone()));
        tracing::info!(
            target: "preview_render",
            job = %job.id,
            start_frame = chunk.frames.start_inclusive,
            end_frame = chunk.frames.end_exclusive,
            "bake chunk picked up",
        );

        if !shared.enabled.load(Ordering::Acquire) || job.is_cancelled() {
            let _ = shared.queue.set_state(&job.id, PreviewJobState::Cancelled);
            continue;
        }

        // The bake uses the CURRENT profile; the reader worker normally
        // maintains it, but do not fail the chunk when this worker is the
        // first to run after an enable.
        if shared.render_context().is_none() {
            let _ = super::service::sync_context(&shared, &app_state);
        }

        let shared_for_panic = shared.clone();
        let chunk_for_panic = chunk.clone();
        let outcome = match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            bake_chunk(&shared, &app_state, &job, &chunk)
        })) {
            Ok(outcome) => outcome,
            Err(panic_err) => {
                let msg = if let Some(s) = panic_err.downcast_ref::<&str>() {
                    s.to_string()
                } else if let Some(s) = panic_err.downcast_ref::<String>() {
                    s.clone()
                } else {
                    "bake worker panic".to_string()
                };
                tracing::error!(target: "preview_render", error = %msg, "bake chunk panicked");
                failure_outcome(&shared_for_panic, &chunk_for_panic, "worker_panic", &msg, chunk_for_panic.frames.len().max(0) as u64)
            }
        };

        let remaining = shared.queue.remaining_chunks(&job.id);
        let job_state = match &outcome {
            BakeOutcome::Committed => {
                if remaining == 0 {
                    PreviewJobState::Ready
                } else {
                    PreviewJobState::Rendering {
                        completed_frames: 0,
                        total_frames: 0,
                    }
                }
            }
            BakeOutcome::Cancelled => PreviewJobState::Cancelled,
            BakeOutcome::Stale => PreviewJobState::Stale,
            BakeOutcome::Failed(failure) => PreviewJobState::Failed {
                code: failure.code.clone(),
                message: failure.message.clone(),
            },
        };
        let _ = shared.queue.set_state(&job.id, job_state);

        // TEMP DIAGNOSTIC: terminal outcome + duration per bake chunk.
        let outcome_name = match &outcome {
            BakeOutcome::Committed => "committed",
            BakeOutcome::Cancelled => "cancelled",
            BakeOutcome::Stale => "stale",
            BakeOutcome::Failed(_) => "failed",
        };
        tracing::info!(
            target: "preview_render",
            subsystem = "bake_diag",
            job = %job.id,
            start_frame = chunk.frames.start_inclusive,
            end_frame = chunk.frames.end_exclusive,
            outcome = outcome_name,
            elapsed_us = diag_t0.elapsed().as_micros() as u64,
            remaining,
            "[DIAG] bake.chunk"
        );

        if shared.queue.pending_chunks() == 0 {
            shared.status.set_active_job(None);
        }
    }
}

/// TRUE while the interactive playback path owns the machine: the
/// transport is playing or a play preroll is armed. The bake defers to
/// interactive playback through bounded slices (below) — it is a
/// background preparation task, never a competing one, but never a
/// permanently starved one either.
fn is_interactive(app_state: &AppState) -> bool {
    app_state.playback.lock().transport.playing
        || app_state.playback_preroll.lock().is_some()
}

/// Maximum frames rendered back-to-back while interactive before yielding.
const BAKE_SLICE_FRAMES: u64 = 2;
/// Maximum wall time of one interactive work slice, whichever bound hits
/// first (a slow frame must not stretch a slice indefinitely).
const BAKE_SLICE_BUDGET: Duration = Duration::from_millis(24);
/// One bounded yield between interactive slices. Finite by construction:
/// the loop re-checks cancellation/stop after every single yield sleep.
const BAKE_INTERACTIVE_YIELD: Duration = Duration::from_millis(120);

/// Pure slice-exhaustion decision (WP scheduling): yield only while
/// interactive, and only once the slice budget (frames or time) is spent.
/// When paused this is always false — rendering runs back-to-back.
fn bake_slice_exhausted(
    interactive: bool,
    frames_in_slice: u64,
    slice_elapsed: Duration,
) -> bool {
    interactive
        && (frames_in_slice >= BAKE_SLICE_FRAMES || slice_elapsed >= BAKE_SLICE_BUDGET)
}

/// The terminal outcomes of one chunk.
pub enum BakeOutcome {
    /// The chunk committed and is green.
    Committed,
    /// The user (or shutdown) cancelled it; no artifact is left.
    Cancelled,
    /// The content key moved before commit; the work is dropped, the
    /// artifact deleted, and the status is stale.
    Stale,
    /// A typed failure with a UI-reportable code.
    Failed(Failure),
}

/// A typed bake failure.
pub struct Failure {
    pub code: String,
    pub message: String,
}

/// Bake ONE chunk, end to end.
fn bake_chunk(
    shared: &Arc<PreviewRenderShared>,
    app_state: &AppState,
    job: &PreviewJob,
    chunk: &octavius_preview_cache::queue::ChunkJob,
) -> BakeOutcome {
    let total: u64 = chunk.frames.len().max(0) as u64;

    // ---------- 1. The profile the chunk was keyed under must be current.
    let Some(context) = shared.render_context() else {
        return failure_outcome(shared, chunk, "no_profile", "the render profile has not been built yet", 0);
    };
    if context.profile.profile_hash() != chunk.key.profile_hash {
        // The tier or codec policy changed since the job was queued.
        tracing::warn!(
            target: "preview_render",
            start_frame = chunk.frames.start_inclusive,
            end_frame = chunk.frames.end_exclusive,
            queued_profile = %chunk.key.profile_hash,
            current_profile = %context.profile.profile_hash(),
            "bake chunk stale: profile moved since enqueue",
        );
        publish(
            shared,
            chunk.frames,
            chunk.key.short_hash(),
            "stale",
            0,
            total,
            None,
        );
        return BakeOutcome::Stale;
    }

    // ---------- 2. Status: rendering (coalesced by the broadcaster).
    publish(
        shared,
        chunk.frames,
        chunk.key.short_hash(),
        "rendering",
        0,
        total,
        None,
    );

    // ---------- 3. Capture the isolated inputs ONCE per chunk.
    let Some(snapshot) = app_state.preview_snapshot.current() else {
        return failure_outcome(shared, chunk, "no_snapshot", "no render snapshot is available", 0);
    };
    let Some(isolated) = isolate_chunk(&snapshot, &job.cancel) else {
        return BakeOutcome::Cancelled;
    };

    // ---------- 4. The expected key from the CAPTURED state.
    let assets_base = app_state.assets_base.lock().clone();
    let projection =
        match projection_for(&isolated.state, chunk.frames, isolated.state.fps, &assets_base) {
            Ok(p) => p,
            Err(error) => {
                return failure_outcome(shared, chunk, "projection_failed", &error, total);
            }
        };
    let key =
        match expected_segment_key(&chunk.sequence_id, &projection, &context.profile, RENDERER_BUILD_ID) {
            Ok(k) => k,
            Err(error) => {
                return failure_outcome(shared, chunk, error.code(), &error.to_string(), total);
            }
        };
    if key.dependency_hash != chunk.key.dependency_hash {
        // The queue's key no longer matches the captured state: an edit
        // landed between enqueue and pickup. STALE, terminal.
        tracing::warn!(
            target: "preview_render",
            start_frame = chunk.frames.start_inclusive,
            end_frame = chunk.frames.end_exclusive,
            "bake chunk stale: dependency hash moved since enqueue",
        );
        publish(
            shared,
            chunk.frames,
            chunk.key.short_hash(),
            "stale",
            total,
            total,
            None,
        );
        return BakeOutcome::Stale;
    }

    // ---------- 5. Fast path: a validated artifact for this key exists.
    if let Some(existing) = shared.store.lookup(&key) {
        if existing.status == PersistedArtifactStatus::Ready {
            let provenance = SegmentProvenance::from_manifest(&existing, chunk.snapshot_revision);
            publish_ready(shared, chunk, &key);
            shared.store.note_access(&key);
            let _ = provenance;
            return BakeOutcome::Committed;
        }
    }

    // Reserve estimated scratch capacity on the background worker before
    // opening the encoder or GPU context. The bake owns its scheduling.
    let estimated_bytes = u64::from(context.profile.width)
        .saturating_mul(u64::from(context.profile.height))
        .saturating_mul(4 * 4)
        .clamp(8 * 1024 * 1024, 96 * 1024 * 1024);
    let admission_start = Instant::now();
    let mut reported_wait = false;
    let _reservation = loop {
        if job.is_cancelled() || shared.stop.load(Ordering::Acquire) {
            return BakeOutcome::Cancelled;
        }
        if let Some(reservation) = ner_protocol::resource_pressure::reserve_background_for(ner_protocol::resource_pressure::WorkKind::PreviewBake, estimated_bytes) {
            break reservation;
        }
        if admission_start.elapsed() >= Duration::from_secs(30) {
            return failure_outcome(shared, chunk, "resource_pressure",
                "Preview preparation could not obtain background capacity. Retry when memory is available.", total);
        }
        if !reported_wait {
            publish(shared, chunk.frames, chunk.key.short_hash(), "queued", 0, total, None);
            reported_wait = true;
        }
        std::thread::sleep(Duration::from_millis(250));
    };

    // ---------- 6. Render + encode.
    let temp = shared.store.temp_path(&job.id, chunk.frames);
    let mut encoder = match PreviewSegmentEncoder::open(
        Path::new(shared.ffmpeg.as_str()),
        &temp,
        context.profile.width,
        context.profile.height,
        context.profile.fps,
        &PreviewCodecPolicy::default(),
    ) {
        Ok(e) => e,
        Err(error) => {
            let _ = std::fs::remove_file(&temp);
            return failure_outcome(shared, chunk, error.code(), &error.to_string(), total);
        }
    };

    // Bake policy: GPU only when the live path already warmed the shared
    // device (the paused-preview constructor's `Shared` policy). A bake
    // must never pay a cold wgpu acquisition.
    let mut ctx =
        PreviewRenderContext::new_paused_preview(app_state.shared_gpu_device.clone());
    // Baked segments are preview deliveries: they inherit the application's
    // active rendering profile and convert to RGBA8 only at the encoder below.
    // A profile change therefore reaches cached preview segments too.
    ctx.set_rendering_profile(app_state.preview.lock().rendering_profile);
    // The bake ends in the encoder: it needs CPU pixels, never a
    // zero-readback GPU texture frame (empty `rgba`). Same rule as the
    // still path (`state/render.rs`): a request that ends in an encoder
    // must enable readback or every warm-GPU bake fails its first frame.
    ctx.set_readback_enabled(true);
    // Baked segments are preview pixels too: they resolve matte masks through
    // the shell's staged provider, so a cached segment can never disagree with
    // what the live path (or export) renders for the same frame.
    ctx.set_matte_provider(app_state.preview_matte_provider());

    let encode = render_and_encode(shared, &context, &isolated, chunk, &key, total, &mut encoder, &mut ctx, app_state);
    match encode {
        Ok(()) => {}
        Err(reason) => {
            // Drop the encoder (ffmpeg child killed) and the temp file.
            encoder.abort();
            let _ = std::fs::remove_file(&temp);
            match &reason {
                LoopBreak::Cancelled => {
                    tracing::warn!(
                        target: "preview_render",
                        start_frame = chunk.frames.start_inclusive,
                        end_frame = chunk.frames.end_exclusive,
                        "bake chunk cancelled during encode",
                    );
                    publish(
                        shared,
                        chunk.frames,
                        key.short_hash(),
                        cancelled_wire(),
                        0,
                        total,
                        None,
                    );
                    return BakeOutcome::Cancelled;
                }
                LoopBreak::Failed { code, message } => {
                    return failure_outcome(shared, chunk, code, message, total);
                }
            }
        }
    }

    // ---------- 7. Finalize the write.
    let temp_final = match encoder.finish() {
        Ok(path) => path,
        Err(error) => {
            let _ = std::fs::remove_file(&temp);
            return failure_outcome(shared, chunk, error.code(), &error.to_string(), total);
        }
    };

    // ---------- 8. Validate BEFORE commit.
    let probe = match probe_segment(Path::new(shared.ffprobe.as_str()), &temp_final) {
        Ok(p) => p,
        Err(error) => {
            let _ = std::fs::remove_file(&temp_final);
            return failure_outcome(shared, chunk, error.code(), &error.to_string(), total);
        }
    };
    if let Err(error) = probe.validate(
        context.profile.width,
        context.profile.height,
        total,
        PreviewCodecPolicy::default().expected_pix_fmt(),
    ) {
        let _ = std::fs::remove_file(&temp_final);
        return failure_outcome(shared, chunk, error.code(), &error.to_string(), total);
    }

    // ---------- 9. COMMIT-ONLY-IF-CURRENT.
    if let Some(fresh) = app_state.preview_snapshot.current() {
        let fresh_key = projection_for(&fresh.state, chunk.frames, fresh.state.fps, &assets_base)
            .ok()
            .and_then(|projection| {
                expected_segment_key(&chunk.sequence_id, &projection, &context.profile, RENDERER_BUILD_ID)
                    .ok()
            });
        if fresh_key
            .map(|k| k.dependency_hash != key.dependency_hash)
            .unwrap_or(true)
        {
            // A projection failure post-bake copies the stale semantics:
            // we cannot prove the chunk is current, so we do NOT commit.
            tracing::warn!(
                target: "preview_render",
                start_frame = chunk.frames.start_inclusive,
                end_frame = chunk.frames.end_exclusive,
                "bake chunk stale: dependency hash moved during bake",
            );
            let _ = std::fs::remove_file(&temp_final);
            publish(shared, chunk.frames, key.short_hash(), "stale", total, total, None);
            return BakeOutcome::Stale;
        }
    }
    if job.is_cancelled() {
        let _ = std::fs::remove_file(&temp_final);
        publish(
            shared,
            chunk.frames,
            key.short_hash(),
            cancelled_wire(),
            total,
            total,
            None,
        );
        return BakeOutcome::Cancelled;
    }

    // ---------- 10. Commit.
    let byte_length = std::fs::metadata(&temp_final).map(|m| m.len()).unwrap_or(0);
    let content_sha256 = match octavius_preview_cache::store::sha256_of_file(&temp_final) {
        Ok(digest) => digest,
        Err(error) => {
            let _ = std::fs::remove_file(&temp_final);
            return failure_outcome(shared, chunk, error.code(), &error.to_string(), total);
        }
    };
    let manifest = PreviewSegmentManifest {
        key: key.clone(),
        artifact_relative_path: String::new(),
        codec_id: PreviewCodecPolicy::default().codec_id().into(),
        width: context.profile.width,
        height: context.profile.height,
        fps: context.profile.fps,
        chunk_start_frame: chunk.frames.start_inclusive,
        chunk_end_frame_exclusive: chunk.frames.end_exclusive,
        expected_frame_count: total,
        encoded_frame_count: total,
        byte_length,
        content_sha256,
        renderer_build_id: RENDERER_BUILD_ID.into(),
        // The bake-time evaluation-INPUT digest: the projection bytes the
        // chunk was keyed against. Diagnostic; real drift protection is
        // the commit-only-if-current gate above.
        evaluated_scene_digest: key.dependency_hash.clone(),
        committed_at_unix_ms: now_unix_ms(),
        status: PersistedArtifactStatus::Ready,
    };
    let published = match shared.store.commit(&temp_final, manifest, key.clone()) {
        Ok(published) => published,
        Err(error) => {
            let _ = std::fs::remove_file(&temp_final);
            return failure_outcome(shared, chunk, error.code(), &error.to_string(), total);
        }
    };

    // ---------- 11. Terminal status: READY (bypasses the throttle).
    let _provenance = SegmentProvenance::from_manifest(&published, chunk.snapshot_revision);
    publish_ready(shared, chunk, &key);
    shared.store.note_access(&key);
    // Invalidate table identity so the reader pass rebuilds and picks up the committed chunk.
    shared.table_identity.lock().0 = u64::MAX;
    shared.gate.wake();
    BakeOutcome::Committed
}

/// The frame-loop break reasons.
///
/// The bake loop reports cancellation as a TERMINAL outcome: the cancelled
/// wire state publishes, the temp file is deleted, and the job state moves
/// on. Errors carry a typed code the UI can anchor to the panel.
enum LoopBreak {
    Cancelled,
    Failed {
        code: String,
        message: String,
    },
}

/// Render every frame and feed the encoder. `Ok(())` = full coverage.
fn render_and_encode(
    shared: &Arc<PreviewRenderShared>,
    context: &Arc<RenderContext>,
    isolated: &IsolatedChunk,
    chunk: &octavius_preview_cache::queue::ChunkJob,
    key: &PreviewSegmentKey,
    total: u64,
    encoder: &mut PreviewSegmentEncoder,
    ctx: &mut PreviewRenderContext,
    app_state: &AppState,
) -> Result<(), LoopBreak> {
    let fps = isolated.state.fps;
    let mut frames_done: u64 = 0;
    // Cooperative slice accounting (see module header): while interactive,
    // render at most one slice of work, then ONE bounded yield sleep and
    // re-check from the loop top. The yield is finite — the loop can never
    // park indefinitely inside a chunk, so an accepted job always reaches
    // a terminal outcome even if playback never pauses. While paused the
    // slice budget never triggers and frames run back-to-back.
    let mut slice_frames: u64 = 0;
    let mut slice_started = Instant::now();
    loop {
        // Per-frame progress publish; the broadcaster coalesces to ~8 Hz.
        publish(
            shared,
            chunk.frames,
            key.short_hash(),
            "rendering",
            frames_done,
            total,
            None,
        );

        if isolated.is_cancelled()
            || shared.stop.load(Ordering::Acquire)
            || !shared.enabled.load(Ordering::Acquire)
        {
            return Err(LoopBreak::Cancelled);
        }

        // INTERACTIVE PRIORITY, mid-chunk: bounded cooperative slices.
        // A chunk can take seconds; while the user is playing (or a
        // preroll is armed) the bake renders one small slice, then yields
        // for one bounded sleep and re-checks cancellation/stop/interactive
        // state from the loop top. Progress publishes every frame, so the
        // bar shows real advancement; the open encoder child simply waits
        // during yields — a stretched wall clock does not change the
        // artifact bytes, and no partial work is discarded.
        if bake_slice_exhausted(is_interactive(app_state), slice_frames, slice_started.elapsed()) {
            std::thread::sleep(BAKE_INTERACTIVE_YIELD);
            slice_frames = 0;
            slice_started = Instant::now();
            continue;
        }

        let frame_index = chunk.frames.start_inclusive + frames_done as i64;
        let time_ms = time_of_frame(frame_index, fps);
        let (rendered_rgba, rendered_w, rendered_h) = match ctx
            .render_preview_cancellable_with_state_and_revision(
                &isolated.state,
                isolated.revision,
                fps,
                time_ms,
                context.profile.width,
                context.profile.height,
                &isolated.providers,
                &isolated.font_store,
                &isolated.cancel,
                1.0,
            ) {
                Ok(Some((rendered, _timings))) => {
                    let delivered = ner_renderer::frame::rendered_frame_to_preview_rgba8(rendered)
                        .map_err(|error| LoopBreak::Failed {
                            code: "delivery_conversion_failed".into(),
                            message: format!("frame {frame_index}: {error}"),
                        })?;
                    (delivered.rgba, delivered.width, delivered.height)
                }
                Ok(None) => return Err(LoopBreak::Cancelled),
                Err(error) => {
                    return Err(LoopBreak::Failed {
                        code: "render_failed".into(),
                        message: format!(
                            "frame {frame_index} of chunk {}: {error}",
                            chunk.frames.start_inclusive
                        ),
                    });
                }
            };
        if rendered_w != context.profile.width || rendered_h != context.profile.height {
            return Err(LoopBreak::Failed {
                code: "dimension_mismatch".into(),
                message: format!(
                    "the renderer produced {rendered_w}x{rendered_h} for a {}x{} profile",
                    context.profile.width, context.profile.height
                ),
            });
        }
        let expected_rgba = (rendered_w as usize)
            .checked_mul(rendered_h as usize)
            .and_then(|pixels| pixels.checked_mul(4));
        if expected_rgba != Some(rendered_rgba.len()) {
            return Err(LoopBreak::Failed {
                code: "frame_size_mismatch".into(),
                message: format!(
                    "frame {frame_index} carries {} RGBA bytes for {rendered_w}x{rendered_h} (zero-readback GPU frame?)",
                    rendered_rgba.len()
                ),
            });
        }
        if let Err(error) = encoder.write_frame(&rendered_rgba) {
            return Err(LoopBreak::Failed {
                code: error.code().to_string(),
                message: error.to_string(),
            });
        }

        frames_done += 1;
        slice_frames += 1;
        if frames_done >= total {
            return Ok(());
        }
    }
}

/// Publish a terminal READY status and hand back the outcome.
fn publish_ready(
    shared: &Arc<PreviewRenderShared>,
    chunk: &octavius_preview_cache::queue::ChunkJob,
    key: &PreviewSegmentKey,
) {
    publish(
        shared,
        chunk.frames,
        key.short_hash(),
        "ready",
        chunk.frames.len().max(0) as u64,
        chunk.frames.len().max(0) as u64,
        None,
    );
}

/// Publish then return a failure outcome.
fn failure_outcome(
    shared: &Arc<PreviewRenderShared>,
    chunk: &octavius_preview_cache::queue::ChunkJob,
    code: &str,
    message: &str,
    total: u64,
) -> BakeOutcome {
    tracing::error!(
        target: "preview_render",
        code = %code,
        message = %message,
        start_frame = chunk.frames.start_inclusive,
        end_frame = chunk.frames.end_exclusive,
        "bake chunk failed",
    );
    publish(
        shared,
        chunk.frames,
        chunk.key.short_hash(),
        "failed",
        0,
        total,
        Some((code.to_string(), message.to_string())),
    );
    BakeOutcome::Failed(Failure {
        code: code.to_string(),
        message: message.to_string(),
    })
}

/// Push one chunk status into the coalescing broadcaster.
fn publish(
    shared: &Arc<PreviewRenderShared>,
    frames: octavius_preview_cache::time::FrameRange,
    key_hash: &str,
    state: &str,
    completed: u64,
    total: u64,
    failure: Option<(String, String)>,
) {
    let dto = SegmentStatusDto {
        start_frame: frames.start_inclusive,
        end_frame_exclusive: frames.end_exclusive,
        state: state.to_string(),
        expected_key_hash: key_hash.to_string(),
        completed_frames: completed,
        total_frames: total,
        failure_code: failure.as_ref().map(|(code, _)| code.clone()),
        failure_message: failure.map(|(_, message)| message),
    };
    shared.status.publish([(frames, dto)]);
}

/// Silence the unused-import warning for the terminal-state enum the
/// worker treats only through the wire strings.
#[allow(dead_code)]
fn _state_reference() {
    let _ = PreviewSegmentState::Ready.is_servable();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WP scheduling: while interactive, a slice yields only once its
    /// frame/time budget is spent; the yield itself is one bounded sleep,
    /// so a job always keeps making progress and terminates.
    #[test]
    fn interactive_slice_exhausts_on_frames_or_time_not_before() {
        // Paused: never yields, however much work was done.
        assert!(!bake_slice_exhausted(false, 1_000, Duration::from_secs(60)));
        // Interactive, fresh slice: keep rendering.
        assert!(!bake_slice_exhausted(true, 0, Duration::ZERO));
        assert!(!bake_slice_exhausted(
            true,
            BAKE_SLICE_FRAMES - 1,
            BAKE_SLICE_BUDGET - Duration::from_millis(1)
        ));
        // Interactive, frame budget spent: yield.
        assert!(bake_slice_exhausted(true, BAKE_SLICE_FRAMES, Duration::ZERO));
        // Interactive, time budget spent with few frames (slow frames): yield.
        assert!(bake_slice_exhausted(true, 1, BAKE_SLICE_BUDGET));
        assert!(bake_slice_exhausted(true, 0, BAKE_SLICE_BUDGET * 2));
    }

    #[test]
    fn slice_bounds_are_finite_and_positive() {
        // The anti-starvation invariant in constants: every bound that
        // gates progress is finite and non-zero, so no accepted job can
        // wait forever behind an unbounded sleep or a zero-frame slice.
        assert!(BAKE_SLICE_FRAMES >= 1);
        assert!(BAKE_SLICE_BUDGET > Duration::ZERO);
        assert!(BAKE_INTERACTIVE_YIELD > Duration::ZERO);
        assert!(BAKE_INTERACTIVE_YIELD < Duration::from_secs(1));
    }
}
