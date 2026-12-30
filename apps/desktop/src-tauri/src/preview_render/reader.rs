//! The reader worker: cached segments → pixels → the SAME preview ring.
//!
//! Channel A of the delivery contract. The cache is a SECOND frame source
//! beside the live path, never a replacement: the live worker keeps
//! publishing into `preview_delivery`, and this worker publishes decoded
//! cached frames into the same ring. Newest-wins decides what presentation
//! shows.
//!
//! # Producer/publisher split (lead-ahead)
//!
//! The worker decodes SEQUENTIALLY AHEAD of the playhead into a bounded
//! queue it owns, then publishes each frame to the ring only when the
//! transport desires it. Ahead frames must never enter the ring early:
//! `take_latest` presents the newest published frame and discards older
//! ones, so an early future frame would jump the playhead. The queue cap
//! is by allocated bytes (192 MiB), not frame count.
//!
//! # Presentation identity
//!
//! Every queued frame is stamped with the generation and snapshot revision
//! captured AT DECODE TIME. The publisher releases a frame only when both
//! stamps still equal the current values; any mismatch flushes the whole
//! queue. Pre-edit pixels therefore can never publish under a post-edit
//! revision. (This narrows the earlier publish-time stamping rule: an undo
//! that restores identical pixels at a later revision now re-decodes
//! instead of reusing queued frames — correctness over reuse.)
//!
//! # Segment pre-open
//!
//! When the producer is within `PREOPEN_FRAMES` of its segment end, the
//! next segment's decoder is spawned early so process startup overlaps
//! decoding of the current tail. Two decoder children coexist briefly;
//! both are owned and closed by this thread.
//!
//! # Non-blocking hot path
//!
//! This worker never blocks the transport: it runs on its own thread, the
//! decode is sequential (`SegmentSequentialReader`, its own ffmpeg child),
//! and publishing costs one ring slot. The live worker consults
//! `last_cached_published_frame` to skip a redundant live render.

use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::Manager;

use octavius_preview_cache::key::PreviewSegmentKey;
use octavius_preview_cache::reader::SegmentSequentialReader;
use octavius_preview_cache::store::ReaderLease;

use crate::AppState;
use crate::preview_pipeline::{FrameControl, PreviewFrameKey, RenderedFrame};

use super::service::{rebuild_table, sync_context, PreviewRenderShared};
use super::resolver::{resolve, CachedSegment, FrameSource};

/// Hard cap on ahead-queue memory, by allocated RGBA bytes.
const MAX_QUEUE_BYTES: usize = 192 * 1024 * 1024;
/// Frames before segment end at which the next decoder is pre-opened.
const PREOPEN_FRAMES: u64 = 20;
/// Forward-jump distance beyond the decode point that forces repositioning.
const REPOSITION_JUMP: u64 = 900;
/// Backward distance behind the queue head that forces repositioning.
const REPOSITION_BACK: u64 = 300;

/// One open segment decoder plus its eviction lease and identity.
struct SegmentSlot {
    key: PreviewSegmentKey,
    artifact_rel: String,
    chunk_start: i64,
    chunk_end: u64,
    width: u32,
    height: u32,
    reader: SegmentSequentialReader,
    lease: ReaderLease,
}

impl SegmentSlot {
    fn close(&mut self) {
        self.reader.close();
    }
}

/// One decoded frame awaiting its publish moment.
struct QueuedFrame {
    frame_index: u64,
    generation: u64,
    revision: u64,
    chunk_start: i64,
    ordinal: u64,
    /// Exact artifact this frame was decoded from. Content provenance, NOT a
    /// playback stamp: it is compared against the current expected chunk key.
    key: PreviewSegmentKey,
    artifact_rel: String,
    decode_us: u64,
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

fn close_slot(slot: &mut Option<SegmentSlot>) {
    if let Some(mut s) = slot.take() {
        s.close();
    }
}

/// Pin + open the decoder for one resolved segment.
fn open_slot(shared: &PreviewRenderShared, hit: &CachedSegment) -> Option<SegmentSlot> {
    let lease = shared.store.pin(&hit.key).ok()?;
    let artifact_path = shared.store.root().join(&hit.artifact_relative_path);
    let reader = SegmentSequentialReader::open(
        std::path::Path::new(shared.ffmpeg.as_str()),
        &artifact_path,
        hit.width,
        hit.height,
        &octavius_preview_cache::codec::PreviewCodecPolicy::default(),
    )
    .ok()?;
    Some(SegmentSlot {
        key: hit.key.clone(),
        artifact_rel: hit.artifact_relative_path.clone(),
        chunk_start: hit.key.frames.start_inclusive,
        chunk_end: hit.key.frames.end_exclusive.max(0) as u64,
        width: hit.width,
        height: hit.height,
        reader,
        lease,
    })
}

/// The reader-worker loop.
pub fn run(shared: Arc<PreviewRenderShared>) {
    let mut queue: VecDeque<QueuedFrame> = VecDeque::new();
    let mut queue_bytes: usize = 0;
    // Per-instance OAMR counter for the ahead queue's retained RGBA bytes.
    // Bytes popped for publication are removed here BEFORE moving into the
    // ring's frame via mem::take, so the same allocation is never counted in
    // both ReaderQueue and PreviewRing at once. Zeroed on exit by Drop.
    let queue_accounting = ner_protocol::resource_pressure::SubsystemAccounting::new(
        ner_protocol::resource_pressure::SubsystemMemory::ReaderQueue,
    );
    let mut current: Option<SegmentSlot> = None;
    let mut preopen: Option<SegmentSlot> = None;
    let mut prod_next: u64 = 0;
    let mut retry_after = Instant::now();
    let mut last_maintenance = Instant::now() - Duration::from_millis(200);

    while !shared.stop.load(Ordering::Acquire) {
        if !shared.enabled.load(Ordering::Acquire) {
            // OFF: drop decoders + queue immediately so a re-enable
            // repositions against the CURRENT artifacts only.
            close_slot(&mut current);
            close_slot(&mut preopen);
            queue.clear();
            queue_bytes = 0;
            queue_accounting.set(queue_bytes as u64);
            prod_next = 0;
            shared.last_cached_published_frame.store(u64::MAX, Ordering::Release);
            shared.gate.wait_for_work(Duration::from_millis(200));
            continue;
        }

        let app_state = shared.app.state::<AppState>();

        // ---- Maintenance (≤5 Hz): context + table, stale flush. ----
        if last_maintenance.elapsed() >= Duration::from_millis(200) {
            last_maintenance = Instant::now();
            if shared.render_context().is_none() {
                let _ = sync_context(&shared, &app_state);
            }
            rebuild_table(&shared, &app_state);
            let table = shared.table.load();
            let live_rev = app_state.preview_snapshot.revision();
            tracing::debug!(
                target: "preview_render",
                desired = app_state.preview_scheduler.desired_index().unwrap_or(u64::MAX),
                marker = shared.last_cached_published_frame.load(Ordering::Acquire),
                table_rev = table.snapshot_revision,
                live_rev = live_rev,
                queue_len = queue.len(),
                queue_bytes = queue_bytes,
                "reader beat",
            );
            if table.snapshot_revision != live_rev {
                if current.is_some() || !queue.is_empty() {
                    tracing::debug!(
                        target: "preview_render",
                        table_rev = table.snapshot_revision,
                        live_rev = live_rev,
                        "reader: ahead queue flushed (stale table at maintenance)",
                    );
                }
                close_slot(&mut current);
                close_slot(&mut preopen);
                queue.clear();
                queue_bytes = 0;
                queue_accounting.set(queue_bytes as u64);
            }
        }

        let desired_opt = app_state.preview_scheduler.desired_index();

        // ---- Discontinuity: seek/loop outside the ahead window. ----
        // Backward rule MUST NOT use prod_next as the low-water mark: with
        // an empty queue the producer legitimately sits ahead of the
        // playhead, and treating that as a backward seek flushes + respawns
        // the decoder every iteration (run10 defect: queue never built).
        // Backward reposition triggers only when the playhead rewound past
        // the last published frame, or sits far behind the queue head.
        if let Some(desired) = desired_opt {
            if current.is_some() {
                let marker = shared.last_cached_published_frame.load(Ordering::Acquire);
                let rewound_past_published = marker != u64::MAX && desired < marker;
                let far_behind_head = queue
                    .front()
                    .map(|f| f.frame_index.saturating_sub(desired) > REPOSITION_BACK)
                    .unwrap_or(false);
                if rewound_past_published
                    || far_behind_head
                    || desired > prod_next.saturating_add(REPOSITION_JUMP)
                {
                    tracing::debug!(
                        target: "preview_render",
                        desired = desired,
                        prod_next = prod_next,
                        "reader: ahead queue flushed (desired discontinuity)",
                    );
                    close_slot(&mut current);
                    close_slot(&mut preopen);
                    queue.clear();
                    queue_bytes = 0;
                    queue_accounting.set(queue_bytes as u64);
                }
            }
        }

        // ---- Publisher: release the head frame when it is due. ----
        if let Some(desired) = desired_opt {
            loop {
                let Some(front) = queue.front() else { break };
                let head_frame = front.frame_index;
                if head_frame < desired {
                    // Too late: live already owns this index.
                    let stale = queue.pop_front().expect("front checked");
                    queue_bytes -= stale.rgba.len();
                    queue_accounting.set(queue_bytes as u64);
                    continue;
                }
                if head_frame > desired {
                    break; // future frame: wait for the playhead
                }
                // The plan must be current before its expected key can be
                // trusted. A lagging table is a WAIT, never a flush: the
                // decoded frames stay queued and maintenance rebuilds the
                // table shortly.
                let table = shared.table.load();
                let rev_now = app_state.preview_snapshot.revision();
                if table.snapshot_revision != rev_now {
                    retry_after = Instant::now() + Duration::from_millis(200);
                    break;
                }
                let expected = table.chunk_for(head_frame as i64).map(|s| s.key.clone());
                let (config_w, config_h) = {
                    let preview = app_state.preview.lock();
                    (preview.width, preview.height)
                };
                // Re-read the request and generation immediately before
                // admission: a seek may have landed since the loop read them,
                // and publishing an old frame under the new identity would be
                // exactly the stale-frame success the ring forbids.
                let desired_now = app_state.preview_scheduler.desired_index().unwrap_or(desired);
                let gen_now = app_state.preview_generation.load(Ordering::Acquire);
                let (generation, revision) = match decide_queue_admission(
                    head_frame,
                    desired_now,
                    &front.key,
                    expected.as_ref(),
                    (front.width, front.height),
                    (config_w, config_h),
                    gen_now,
                    rev_now,
                ) {
                    QueueAdmission::Publish { generation, revision } => (generation, revision),
                    QueueAdmission::Wait => {
                        retry_after = Instant::now() + Duration::from_millis(100);
                        break;
                    }
                    QueueAdmission::Flush { reason } => {
                        tracing::debug!(
                            target: "preview_render",
                            frame = head_frame,
                            reason,
                            "reader: ahead queue flushed (artifact provenance mismatch)",
                        );
                        close_slot(&mut current);
                        close_slot(&mut preopen);
                        queue.clear();
                        queue_bytes = 0;
                        queue_accounting.set(queue_bytes as u64);
                        break;
                    }
                };
                // Cached pixels must be bound to the current store lifetime
                // before entering the shared presentation ring.
                let project_epoch = {
                    let store = app_state.store.lock();
                    let owned = app_state.preview_snapshot.current().is_some_and(|snapshot|
                        snapshot.project_epoch == store.epoch() && snapshot.revision == revision);
                    if !owned {
                        retry_after = Instant::now() + Duration::from_millis(100);
                        break;
                    }
                    store.epoch()
                };
                // The cached CPU frame still requires native presentation.
                // Charge it to the same bounded live GPU budget before delivery.
                let Some(permit) = app_state.preview_gpu_budget.lock()
                    .try_acquire(&app_state.shared_gpu_device) else {
                    retry_after = Instant::now() + Duration::from_millis(5);
                    break;
                };
                let mut item = queue.pop_front().expect("front checked");
                // Provenance verified above: attach the CURRENT presentation
                // identity at the delivery boundary.
                item.generation = generation;
                item.revision = revision;
                let published_bytes = item.rgba.len();
                queue_bytes -= item.rgba.len();
                queue_accounting.set(queue_bytes as u64);
                let fps = shared
                    .render_context()
                    .map(|c| c.fps)
                    .unwrap_or(30.0);
                let rate = octavius_core::time::FrameRate::from_f64(fps);
                let time_ms = rate.time_ms_of_frame(head_frame);
                let frame = RenderedFrame {
                    key: PreviewFrameKey::at_time_rate(time_ms, rate, item.width, item.height),
                    time_ms,
                    width: item.width,
                    height: item.height,
                    rgba: std::mem::take(&mut item.rgba),
                    texture: None,
                    before_texture: None,
                    device_generation: None,
                    encoded_png: None,
                    skipped_sources: Vec::new(),
                };
                let control = FrameControl::new(
                    head_frame,
                    (time_ms * 1000.0).round() as i64,
                    item.generation,
                    item.revision,
                ).with_project_epoch(project_epoch);
                match app_state
                        .preview_delivery
                        .publish_with_permit(frame, control, desired_now, Some(permit)) {
                    Ok(_descriptor) => {
                        crate::mds::on_reader_publish(
                            head_frame,
                            item.generation,
                            item.revision,
                            item.decode_us,
                            published_bytes,
                        );
                        shared
                            .last_cached_published_frame
                            .store(head_frame, Ordering::Release);
                        tracing::debug!(
                            target: "preview_render",
                            frame = head_frame,
                            chunk_start = item.chunk_start,
                            ordinal = item.ordinal,
                            dep = %item.key.dependency_hash.get(..12).unwrap_or(&item.key.dependency_hash),
                            artifact = %item.artifact_rel,
                            rev = item.revision,
                            gen = item.generation,
                            decode_us = item.decode_us,
                            queue_len = queue.len(),
                            queue_bytes = queue_bytes,
                            "reader: published cached frame to ring",
                        );
                    }
                    Err(rejected) => {
                        tracing::debug!(
                            target: "preview_render",
                            frame = head_frame,
                            error = ?rejected,
                            "reader: ring publish rejected cached frame",
                        );
                    }
                }
                break; // one publish per iteration; next head is future
            }
        }

        // ---- Producer: position if needed, then decode one frame. ----
        let mut produced = false;
        if let Some(desired) = desired_opt {
            if Instant::now() >= retry_after {
                // Segment boundary: swap in the pre-opened decoder, or
                // close and reposition below.
                if let Some(slot) = current.as_ref() {
                    if prod_next >= slot.chunk_end {
                        if let Some(next) = preopen.take() {
                            let chunk_start = next.chunk_start;
                            close_slot(&mut current);
                            current = Some(next);
                            tracing::debug!(
                                target: "preview_render",
                                chunk_start = chunk_start,
                                frame = prod_next,
                                "reader: segment switch (pre-opened decoder)",
                            );
                        } else {
                            close_slot(&mut current);
                        }
                    }
                }

                if current.is_none() {
                    // Positioning: resolve the desired frame's segment.
                    let table = shared.table.load();
                    let live_rev = app_state.preview_snapshot.revision();
                    if table.snapshot_revision != live_rev {
                        tracing::debug!(
                            target: "preview_render",
                            frame = desired,
                            table_rev = table.snapshot_revision,
                            live_rev = live_rev,
                            "reader refused: stale table revision",
                        );
                        retry_after = Instant::now() + Duration::from_millis(200);
                    } else if let Some(hit) = match resolve(desired, &table, |key| {
                        shared.store.lookup(key)
                    }) {
                        FrameSource::Cached(hit) if !hit.artifact_relative_path.is_empty() => {
                            Some(hit)
                        }
                        _ => None,
                    } {
                        let (config_w, config_h) = {
                            let preview = app_state.preview.lock();
                            (preview.width, preview.height)
                        };
                        if hit.width != config_w || hit.height != config_h {
                            tracing::debug!(
                                target: "preview_render",
                                frame = desired,
                                decoded_w = hit.width,
                                decoded_h = hit.height,
                                config_w = config_w,
                                config_h = config_h,
                                "reader refused: dimension mismatch",
                            );
                            retry_after = Instant::now() + Duration::from_millis(200);
                        } else if hit.key.frames.start_inclusive < 0 {
                            retry_after = Instant::now() + Duration::from_millis(200);
                        } else if let Some(slot) = open_slot(&shared, &hit) {
                            tracing::debug!(
                                target: "preview_render",
                                frame = desired,
                                chunk_start = hit.key.frames.start_inclusive,
                                "reader: producer positioned",
                            );
                            current = Some(slot);
                            prod_next = desired;
                        } else {
                            shared.clear_skip_if(desired);
                            retry_after = Instant::now() + Duration::from_millis(200);
                        }
                    } else {
                        tracing::debug!(
                            target: "preview_render",
                            frame = desired,
                            "reader: no cached segment (live owns frame)",
                        );
                        shared.clear_skip_if(desired);
                        retry_after = Instant::now() + Duration::from_millis(200);
                    }
                }

                if let Some(slot) = current.as_mut() {
                    let frame_bytes = slot.width as usize * slot.height as usize * 4;
                    if queue_bytes + frame_bytes <= MAX_QUEUE_BYTES {
                        // Pre-open the next segment inside the runway.
                        let remaining = slot.chunk_end.saturating_sub(prod_next);
                        if preopen.is_none() && remaining <= PREOPEN_FRAMES && remaining > 0 {
                            let boundary = slot.chunk_end;
                            let table = shared.table.load();
                            if let FrameSource::Cached(next_hit) = resolve(boundary, &table, |key| {
                                shared.store.lookup(key)
                            }) {
                                if next_hit.key.frames.start_inclusive >= 0
                                    && next_hit.key != slot.key
                                {
                                    if let Some(next_slot) = open_slot(&shared, &next_hit) {
                                        tracing::debug!(
                                            target: "preview_render",
                                            chunk_start = next_hit.key.frames.start_inclusive,
                                            "reader: next segment pre-opened",
                                        );
                                        preopen = Some(next_slot);
                                    }
                                }
                            }
                        }
                        if let Some(slot) = current.as_mut() {
                            let ordinal = prod_next - slot.chunk_start.max(0) as u64;
                            let decode_t0 = Instant::now();
                            match slot.reader.frame_at(ordinal) {
                                Ok(decoded) => {
                                    let decode_us =
                                        decode_t0.elapsed().as_micros() as u64;
                                    let generation = app_state
                                        .preview_generation
                                        .load(Ordering::Acquire);
                                    let revision = app_state.preview_snapshot.revision();
                                    queue_bytes += decoded.rgba.len();
                                    queue_accounting.set(queue_bytes as u64);
                                    let decoded_bytes = decoded.rgba.len();
                                    let queue_len_now = queue.len() + 1;
                                    queue.push_back(QueuedFrame {
                                        frame_index: prod_next,
                                        generation,
                                        revision,
                                        chunk_start: slot.chunk_start,
                                        ordinal,
                                        key: slot.key.clone(),
                                        artifact_rel: slot.artifact_rel.clone(),
                                        decode_us,
                                        width: decoded.width,
                                        height: decoded.height,
                                        rgba: decoded.rgba,
                                    });
                                    crate::mds::on_reader_decode(
                                        prod_next,
                                        generation,
                                        revision,
                                        decode_us,
                                        decoded_bytes,
                                        queue_len_now,
                                    );
                                    prod_next += 1;
                                    produced = true;
                                }
                                Err(error) => {
                                    crate::mds::on_reader_decode_error(
                                        prod_next,
                                        &error.to_string(),
                                    );
                                    tracing::debug!(
                                        target: "preview_render",
                                        frame = prod_next,
                                        error = %error,
                                        "cached segment decode failed; serving live",
                                    );
                                    close_slot(&mut current);
                                    close_slot(&mut preopen);
                                    queue.clear();
                                    queue_bytes = 0;
                                    queue_accounting.set(queue_bytes as u64);
                                    retry_after =
                                        Instant::now() + Duration::from_millis(200);
                                }
                            }
                        }
                    }
                }
            }
        }

        if produced {
            continue;
        }
        if current.is_none() {
            // Parked (live territory / retry backoff): wake on gate or beat.
            shared.gate.wait_for_work(Duration::from_millis(200));
        } else {
            // Head frame is future or queue is at cap: poll publisher due-ness.
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    close_slot(&mut current);
    close_slot(&mut preopen);
}

/// What the publisher should do with the head of the ahead queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QueueAdmission {
    /// Content provenance is verified: publish with the CURRENT presentation
    /// identity (re-stamped, never the decode-time one).
    Publish { generation: u64, revision: u64 },
    /// The request or plan is not settled yet; keep the frame queued.
    Wait,
    /// The queued pixels no longer match the current artifact plan.
    Flush { reason: &'static str },
}

/// Decide whether a decoded frame may be published.
///
/// The decode-time `(generation, revision)` stamp is deliberately NOT an
/// input: a transport transition changes presentation identity but not the
/// pixels. Content validity is proven by the artifact key; presentation
/// identity is attached only after that proof.
#[allow(clippy::too_many_arguments)]
pub(crate) fn decide_queue_admission(
    frame_index: u64,
    desired: u64,
    queued_key: &PreviewSegmentKey,
    expected_key: Option<&PreviewSegmentKey>,
    queued_dims: (u32, u32),
    config_dims: (u32, u32),
    current_generation: u64,
    current_revision: u64,
) -> QueueAdmission {
    if frame_index != desired {
        return QueueAdmission::Wait;
    }
    let Some(expected) = expected_key else {
        return QueueAdmission::Flush { reason: "no expected artifact key for frame" };
    };
    if queued_key != expected {
        return QueueAdmission::Flush { reason: "artifact key is no longer current" };
    }
    if queued_dims != config_dims {
        return QueueAdmission::Flush { reason: "artifact dimensions do not match preview geometry" };
    }
    QueueAdmission::Publish { generation: current_generation, revision: current_revision }
}

#[cfg(test)]
mod admission_tests {
    use super::*;
    use octavius_preview_cache::time::FrameRange;

    fn key(dependency: &str, profile: &str) -> PreviewSegmentKey {
        PreviewSegmentKey {
            schema_version: 3,
            sequence_id: "seq".into(),
            frames: FrameRange::new(0, 60),
            dependency_hash: dependency.to_string(),
            profile_hash: profile.to_string(),
        }
    }

    #[test]
    fn generation_change_alone_reuses_the_frame_with_current_identity() {
        // Pause/resume moved the playback generation; the artifact is the same.
        let k = key("dep-a", "prof-a");
        assert_eq!(
            decide_queue_admission(10, 10, &k, Some(&k), (640, 360), (640, 360), 8, 5),
            QueueAdmission::Publish { generation: 8, revision: 5 }
        );
    }

    #[test]
    fn changed_dependency_is_flushed() {
        let queued = key("dep-a", "prof-a");
        let expected = key("dep-b", "prof-a");
        assert!(matches!(
            decide_queue_admission(10, 10, &queued, Some(&expected), (640, 360), (640, 360), 8, 5),
            QueueAdmission::Flush { .. }
        ));
    }

    #[test]
    fn changed_profile_is_flushed() {
        let queued = key("dep-a", "prof-a");
        let expected = key("dep-a", "prof-b");
        assert!(matches!(
            decide_queue_admission(10, 10, &queued, Some(&expected), (640, 360), (640, 360), 8, 5),
            QueueAdmission::Flush { .. }
        ));
    }

    #[test]
    fn missing_expected_key_is_flushed_never_reused() {
        let queued = key("dep-a", "prof-a");
        assert!(matches!(
            decide_queue_admission(10, 10, &queued, None, (640, 360), (640, 360), 8, 5),
            QueueAdmission::Flush { .. }
        ));
    }

    #[test]
    fn dimension_mismatch_is_flushed() {
        let k = key("dep-a", "prof-a");
        assert!(matches!(
            decide_queue_admission(10, 10, &k, Some(&k), (1280, 720), (640, 360), 8, 5),
            QueueAdmission::Flush { .. }
        ));
    }

    #[test]
    fn another_frame_index_waits() {
        let k = key("dep-a", "prof-a");
        assert_eq!(
            decide_queue_admission(10, 15, &k, Some(&k), (640, 360), (640, 360), 8, 5),
            QueueAdmission::Wait
        );
    }
}
