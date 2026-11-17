//! The reader worker: cached segments → pixels → the SAME preview ring.
//!
//! Channel A of the delivery contract. The cache is a SECOND frame source
//! beside the live path, never a replacement: the live worker keeps
//! publishing into `preview_delivery`, and this worker publishes decoded
//! cached frames into the same ring. Newest-wins decides what presentation
//! shows.
//!
//! # Presentation identity (the load-bearing rule)
//!
//! A published frame is stamped with the CURRENT generation and the
//! CURRENT snapshot revision AT PUBLISH TIME — never the bake generation,
//! never the bake revision. A bake's `SegmentProvenance` belongs to the
//! artifact, not to the frame presented to the user: an undo that restores
//! older pixels at a LATER revision must not be rejected by the ring's
//! staleness gate.
//!
//! # Non-blocking hot path
//!
//! This worker never blocks the transport: it runs on its own thread, the
//! decode is sequential (`SegmentSequentialReader`, its own ffmpeg child),
//! and publishing costs one ring slot. The live worker consults
//! `last_cached_published_frame` to skip a redundant live render.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::Manager;

use octavius_preview_cache::reader::SegmentSequentialReader;

use crate::AppState;
use crate::preview_pipeline::{FrameControl, PreviewFrameKey, RenderedFrame};

use super::service::{rebuild_table, sync_context, PreviewRenderShared};
use super::resolver::{resolve, FrameSource};

/// The reader-worker loop.
pub fn run(shared: Arc<PreviewRenderShared>) {
    // The ONE persistent sequential reader: segments are decoded in order,
    // and a segment switch closes the old reader. Keyed by its artifact
    // segment start so a same-key re-read (undo round trip) reuses the pipe
    // only when the ordinal advances monotonically; a backward ordinal
    // restarts it internally (the reader handles that itself).
    let mut reader: Option<(i64, SegmentSequentialReader)> = None;

    while !shared.stop.load(Ordering::Acquire) {
        // ~5 Hz table/rebuild beat. Decoding happens at whatever pace the
        // transport's desired index moves; nothing here blocks playback.
        shared.gate.wait_for_work(std::time::Duration::from_millis(200));

        if shared.stop.load(Ordering::Acquire) {
            break;
        }
        if !shared.enabled.load(Ordering::Acquire) {
            // OFF: drop the reader immediately so a re-enable re-opens
            // against the CURRENT artifacts only.
            if let Some((_start, mut r)) = reader.take() {
                r.close();
            }
            shared.last_cached_published_frame.store(u64::MAX, Ordering::Release);
            continue;
        }

        {
            let app_state = shared.app.state::<AppState>();
            // Table maintenance: identity-unchanged rebuilds are a few
            // hashes; identity-CHANGED rebuilds recompute every chunk's
            // expected key from the current snapshot (the green-bar
            // authority).
            if shared.render_context().is_none() {
                let _ = sync_context(&shared, &app_state);
            }
            rebuild_table(&shared, &app_state);

            let Some(desired) = app_state.preview_scheduler.desired_index() else {
                continue;
            };

            // Already delivered this exact frame? Skip the whole pass.
            if shared.last_cached_published_frame.load(Ordering::Acquire) == desired {
                continue;
            }

            let table = shared.table.load();
            let store = shared.store.clone();
            // STALENESS GATE: the table carries the snapshot revision it was
            // built from; the SnapshotCache counter may already be ahead (an
            // edit landed between rebuild beats). A lagging table describes
            // PRE-EDIT pixels — publishing them stamped with the CURRENT
            // revision is exactly the staleness the delivery contract
            // forbids. Until the table catches up, live owns the frame.
            if table.snapshot_revision != app_state.preview_snapshot.revision() {
                shared.clear_skip_if(desired);
                continue;
            }
            let hit = match resolve(desired, &table, move |key| store.lookup(key)) {
                FrameSource::Cached(hit) if !hit.artifact_relative_path.is_empty() => Some(hit),
                FrameSource::Cached(_) | FrameSource::Live => None,
            };
            let Some(hit) = hit else {
                // Live territory: the cache cannot serve this frame. If a
                // skip marker for it lingers from a previous beat (an edit
                // moved the keys, the playhead didn't move), clear it so
                // the live worker renders the new content.
                shared.clear_skip_if(desired);
                continue;
            };

            // Pin the segment for the WHOLE decode + publish: eviction must
            // never delete an artifact a reader is decoding. Dropped at the
            // end of this iteration, win or lose.
            let _lease = shared.store.pin(&hit.key).ok();

            // The path is absolute; decode.
            let artifact_path = shared.store.root().join(&hit.artifact_relative_path);
            let want_ordinal = hit.ordinal;

            // Open or switch the sequential reader.
            let open_or_switch = match &mut reader {
                Some((start, r))
                    if *start == hit.key.frames.start_inclusive
                        && r.path() == artifact_path
                        && r.next_ordinal() <= want_ordinal =>
                {
                    None
                }
                _ => {
                    let opened = SegmentSequentialReader::open(
                        std::path::Path::new(shared.ffmpeg.as_str()),
                        &artifact_path,
                        hit.width,
                        hit.height,
                        &octavius_preview_cache::codec::PreviewCodecPolicy::default(),
                    )
                    .ok();
                    match opened {
                        Some(r) => {
                            if let Some((_, mut old)) = reader.take() {
                                old.close();
                            }
                            reader = Some((hit.key.frames.start_inclusive, r));
                            None
                        }
                        None => Some(()), // failed: skip this frame
                    }
                }
            };
            if open_or_switch.is_some() {
                // Decoder failed to spawn: the live worker owns this frame
                // (and any lingering skip marker for it is un-backed).
                shared.clear_skip_if(desired);
                continue;
            }

            // Decode AT the ordinal (may decode forward through the pipe).
            let decoded = match reader.as_mut() {
                Some((_start, r)) => match r.frame_at(want_ordinal) {
                    Ok(frame) => Some(frame),
                    Err(error) => {
                        tracing::debug!(
                            target: "preview_render",
                            frame = desired,
                            error = %error,
                            "cached segment decode failed; serving live"
                        );
                        // A broken pipe poisons the sequential reader:
                        // reopen next beat.
                        if let Some((_, mut r)) = reader.take() {
                            r.close();
                        }
                        None
                    }
                },
                None => None,
            };

            let Some(decoded) = decoded else {
                // Decode failed → the live worker owns this frame.
                shared.clear_skip_if(desired);
                continue;
            };

            // DIMENSION GATE: publish only when the cached pixels match the
            // preview config's current EXPECTED size. Mixed sizes would
            // force the sink to letterbox twice per second; the cache still
            // serves channel B at its own size.
            let (config_w, config_h) = {
                let preview = app_state.preview.lock();
                (preview.width, preview.height)
            };
            let snap_revision = app_state.preview_snapshot.revision();
            let generation = app_state.preview_generation.load(Ordering::Acquire);
            if decoded.width != config_w || decoded.height != config_h {
                // Size mismatch → live serves at the config's size.
                shared.clear_skip_if(desired);
                continue;
            }

            // Publish: CURRENT generation/revision (presentation identity),
            // and the standard `RenderedFrame` the ring validates.
            let fps = shared
                .render_context()
                .map(|c| c.fps)
                .unwrap_or(30.0);
            let time_ms = octavius_preview_cache::time::time_of_frame(
                desired as i64,
                fps,
            );
            let frame = RenderedFrame {
                key: PreviewFrameKey::at_time(time_ms, fps, decoded.width, decoded.height),
                time_ms,
                width: decoded.width,
                height: decoded.height,
                rgba: decoded.rgba,
                texture: None,
                before_texture: None,
                device_generation: None,
                // RAW pixels only. The PNG-fallback contract is for the
                // compatibility path; a cache frame is always raw RGBA.
                encoded_png: None,
                skipped_sources: Vec::new(),
            };
            let control =
                FrameControl::new(desired, (time_ms * 1000.0).round() as i64, generation, snap_revision);
            match app_state.preview_delivery.publish(frame, control) {
                Ok(_descriptor) => {
                    // The ONE skip signal: a cached frame for this exact
                    // index is IN the ring. The live worker consults it.
                    shared.last_cached_published_frame.store(desired, Ordering::Release);
                }
                Err(_rejected) => {
                    // Ring staleness: live already published something
                    // newer — newest-wins, and the live worker is not
                    // skipping (no marker), so nothing is lost.
                }
            }
        }
    }
    if let Some((_, mut r)) = reader.take() {
        r.close();
    }
}
