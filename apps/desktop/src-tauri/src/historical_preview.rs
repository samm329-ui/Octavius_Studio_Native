//! Isolated historical VCS preview.
//!
//! The VCS supplies a historical project snapshot; this module reconstructs
//! it into a private preview context that renders through the SAME GPU
//! compositor, effects, masks and ORPV v2 FrameStream as live playback.
//! It never hydrates, replaces or validates the live store.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use octavius_core::model::Project;
use octavius_core::selectors::select_frame_rate;
use octavius_playback::scene::PreviewRenderContext;
use parking_lot::Mutex;
use tauri::{command, Manager, State};

use crate::media_providers::MediaProviderCache;
use crate::preview_identity::{
    next_context_id, FramePublishIdentity, PreviewContextKind, PreviewStreamBinding, FRAME_VERSION,
};
use crate::preview_pipeline::{
    build_snapshot, render_frame_cancellable, RenderSnapshot, SNAPSHOT_BUDGET,
};
use crate::{AppState, PreviewConfig};

/// One independent historical session. Owns its project, media providers,
/// render context and epochs. Dropping it ends the session and cancels any
/// in-flight render so a late frame can never be published.
pub struct HistoricalPreviewSession {
    pub context_id: u64,
    pub commit_id: String,
    pub project: Arc<Project>,
    pub snapshot: Arc<RenderSnapshot>,
    pub media: MediaProviderCache,
    pub context: Mutex<PreviewRenderContext>,
    pub cancel: Arc<AtomicBool>,
    pub generation: u64,
    pub revision: u64,
    pub timebase_num: u32,
    pub timebase_den: u32,
    /// Serializes the final "still valid?" check with the actual send, so
    /// `end()` cannot return while a frame is still about to be published.
    pub publish: Mutex<()>,
    /// Live transport is frozen at entry and restored byte-for-byte on exit.
    was_live_playing: bool,
    frozen_live_playhead_ms: f64,
    ended: AtomicBool,
}

impl Drop for HistoricalPreviewSession {
    fn drop(&mut self) {
        self.ended.store(true, Ordering::Release);
        self.cancel.store(true, Ordering::Release);
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct HistoricalPreviewFrameAck { pub context_id: u64, pub generation: u64, pub revision: u64, pub frame_index: u64, pub streamed: bool }

pub(crate) fn begin(state: &AppState, project_value: serde_json::Value, commit_id: String) -> Result<PreviewStreamBinding, String> {
    if !state.frame_stream.is_attached() {
        return Err("historical preview requires an attached frame stream".to_string());
    }
    let project: Project = serde_json::from_value(project_value)
        .map_err(|e| format!("invalid historical project: {e}"))?;
    let project = Arc::new(project);
    let media = MediaProviderCache::new(state.media.assets_dir());
    let snapshot = Arc::new(
        build_snapshot(project.clone(), &media, SNAPSHOT_BUDGET, None)
            .map_err(|e| format!("historical snapshot failed: {e}"))?,
    );
    let rate = select_frame_rate(&project);
    let timebase_num = rate.num.clamp(1, u32::MAX as i64) as u32;
    let timebase_den = rate.den.clamp(1, u32::MAX as i64) as u32;
    let mut context = PreviewRenderContext::new_paused_preview(state.shared_gpu_device.clone());
    context.set_readback_enabled(true);
    context.set_matte_provider(state.preview_matte_provider());
    // Freeze the live transport at the exact wall-clock position of entry.
    // The clock loop is suspended for the whole preview; restoring the anchor
    // on exit prevents a playhead jump equal to the preview duration.
    let (was_live_playing, frozen_live_playhead_ms) = {
        let mut engine = state.playback.lock();
        let was_playing = engine.transport.playing;
        let frozen = if was_playing {
            engine.current_playhead_ms(f64::MAX)
        } else {
            engine.transport.playhead_ms
        };
        if was_playing {
            engine.transport.playing = false;
            engine.transport.playhead_ms = frozen;
            engine.transport.anchor_playhead_ms = frozen;
            engine.transport.anchor_instant = None;
        }
        (was_playing, frozen)
    };
    let context_id = next_context_id();
    let binding = PreviewStreamBinding { version: FRAME_VERSION, context_kind: PreviewContextKind::HistoricalVcs.as_u32(), context_id, generation: 1, revision: 1, timebase_num, timebase_den };
    let session = Arc::new(HistoricalPreviewSession {
        context_id, commit_id, project, snapshot, media,
        context: Mutex::new(context),
        cancel: Arc::new(AtomicBool::new(false)),
        generation: 1, revision: 1, timebase_num, timebase_den,
        publish: Mutex::new(()),
        was_live_playing,
        frozen_live_playhead_ms,
        ended: AtomicBool::new(false),
    });
    // A replaced session must cancel its in-flight render rather than leave
    // an orphaned worker publishing into the new context's stream.
    if let Some(previous) = state.historical_preview.lock().replace(session) {
        let _publish = previous.publish.lock();
        previous.ended.store(true, Ordering::Release);
        previous.cancel.store(true, Ordering::Release);
    }
    Ok(binding)
}

pub(crate) fn render_frame(state: &AppState, time_ms: f64, width: u32, height: u32) -> Result<HistoricalPreviewFrameAck, String> {
    let session = state.historical_preview.lock().clone()
        .ok_or_else(|| "no historical preview session".to_string())?;
    if session.ended.load(Ordering::Acquire) {
        return Err("historical preview session has ended".to_string());
    }
    let (width, height) = if width == 0 || height == 0 {
        let cfg = state.preview.lock();
        (cfg.width, cfg.height)
    } else {
        PreviewConfig::clamp_dimensions(width, height)
    };
    let rate = select_frame_rate(&session.project);
    let frame_index = rate.frame_at_ms(time_ms.max(0.0));
    let timestamp_us = (rate.time_ms_of_frame(frame_index) * 1000.0).round() as i64;
    let cancel = session.cancel.clone();
    let rendered = {
        let mut ctx = session.context.lock();
        // Historical providers are private to this session, so installing the
        // session's own token cannot cancel any other context's decode wait.
        AppState::install_provider_cancel_flag(
            &session.snapshot.providers,
            Some(cancel.clone()),
        );
        // Matte is pinned at begin: a live matte update must not change the
        // pixels of a read-only historical preview mid-session.
        let result = render_frame_cancellable(
            &mut *ctx, &session.snapshot, time_ms, width, height,
            rate.as_f64().clamp(1.0, 120.0), rate, &cancel, 1.0,
        );
        AppState::install_provider_cancel_flag(&session.snapshot.providers, None);
        let failures = ctx.take_fetch_failures();
        let rendered = result
            .map_err(|e| format!("historical render failed: {e}"))?
            .ok_or_else(|| "historical render superseded".to_string())?;
        if let Some(detail) = AppState::hard_fetch_failure_detail(&failures) {
            return Err(format!("historical frame fetch failed: {detail}"));
        }
        rendered
    };
    // Hold the publish lock across the final validity check AND the send.
    // `end()` takes the same lock before setting `ended`, so once it returns
    // no in-flight render can still publish a historical frame.
    let _publish = session.publish.lock();
    if session.ended.load(Ordering::Acquire) || cancel.load(Ordering::Acquire) {
        return Err("historical render superseded".to_string());
    }
    let identity = FramePublishIdentity {
        kind: PreviewContextKind::HistoricalVcs,
        context_id: session.context_id,
        generation: session.generation,
        revision: session.revision,
        frame_index,
        timestamp_us,
    };
    let outcome = state.frame_stream.send_rgba(width, height, &rendered.0.rgba, &identity);
    Ok(HistoricalPreviewFrameAck {
        context_id: session.context_id, generation: session.generation,
        revision: session.revision, frame_index,
        streamed: matches!(outcome, crate::frame_stream::StreamSend::Sent),
    })
}

pub(crate) fn end(state: &AppState) -> Result<(), String> {
    let session = state.historical_preview.lock().take();
    if let Some(session) = session {
        let _publish = session.publish.lock();
        session.ended.store(true, Ordering::Release);
        session.cancel.store(true, Ordering::Release);
        if session.was_live_playing {
            let mut engine = state.playback.lock();
            engine.transport.playing = true;
            engine.transport.playhead_ms = session.frozen_live_playhead_ms;
            engine.transport.anchor_playhead_ms = session.frozen_live_playhead_ms;
            engine.transport.anchor_instant = Some(std::time::Instant::now());
            state.preview_waker.notify();
        }
    }
    Ok(())
}

#[command]
pub(crate) fn octavius_vcs_preview_begin(
    state: State<'_, AppState>,
    project: serde_json::Value,
    commit_id: String,
) -> Result<PreviewStreamBinding, String> {
    begin(&state, project, commit_id)
}

#[command]
pub(crate) async fn octavius_vcs_preview_frame(
    app: tauri::AppHandle,
    time_ms: f64,
    width: u32,
    height: u32,
) -> Result<HistoricalPreviewFrameAck, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        render_frame(&state, time_ms, width, height)
    })
    .await
    .map_err(|e| format!("historical render task failed: {e}"))?
}

#[command]
pub(crate) fn octavius_vcs_preview_end(state: State<'_, AppState>) -> Result<(), String> {
    end(&state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use octavius_core::model::create_empty_project;
    use std::sync::{Arc as StdArc, Mutex as StdMutex};
    use tauri::ipc::{Channel, InvokeResponseBody};

    fn capturing() -> (Channel<InvokeResponseBody>, StdArc<StdMutex<Vec<Vec<u8>>>>) {
        let captured = StdArc::new(StdMutex::new(Vec::<Vec<u8>>::new()));
        let sink = captured.clone();
        let channel = Channel::new(move |body| {
            if let InvokeResponseBody::Raw(bytes) = body {
                sink.lock().unwrap().push(bytes);
            }
            Ok(())
        });
        (channel, captured)
    }

    #[test]
    fn historical_preview_is_isolated_and_stamps_its_own_context() {
        let state = AppState::new();
        let live_id = state.store.lock().project.id.clone();
        let live_rev = state.preview_snapshot.revision();
        let live_gen = state.preview_generation.load(Ordering::Acquire);
        let (channel, captured) = capturing();
        state.frame_stream.attach_channel(channel);
        let project = serde_json::to_value(create_empty_project("historical")).unwrap();

        let binding = begin(&state, project, "commit-04".into()).unwrap();
        assert_eq!(binding.context_kind, PreviewContextKind::HistoricalVcs.as_u32());
        assert_eq!(binding.generation, 1);
        assert_eq!(state.store.lock().project.id, live_id);
        assert_eq!(state.preview_snapshot.revision(), live_rev);
        assert_eq!(state.preview_generation.load(Ordering::Acquire), live_gen);

        let ack = render_frame(&state, 100.0, 320, 180).unwrap();
        assert!(ack.streamed);
        assert_eq!(ack.context_id, binding.context_id);
        let messages = captured.lock().unwrap();
        assert_eq!(messages.len(), 1);
        let header = &messages[0];
        assert_eq!(u32::from_le_bytes(header[0..4].try_into().unwrap()), u32::from_le_bytes(*b"ORPV"));
        assert_eq!(u32::from_le_bytes(header[4..8].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(header[20..24].try_into().unwrap()), 4);
        assert_eq!(u64::from_le_bytes(header[24..32].try_into().unwrap()), binding.context_id);
        assert_eq!(u32::from_le_bytes(header[8..12].try_into().unwrap()), 320);
        assert_eq!(u32::from_le_bytes(header[12..16].try_into().unwrap()), 180);
        drop(messages);

        end(&state).unwrap();
        assert!(state.historical_preview.lock().is_none());
        assert!(render_frame(&state, 100.0, 320, 180).is_err());
    }

    #[test]
    fn end_waits_for_in_flight_publish_and_no_late_frame_escapes() {
        let state = Arc::new(AppState::new());
        let (channel, captured) = capturing();
        state.frame_stream.attach_channel(channel);
        let project = serde_json::to_value(create_empty_project("historical")).unwrap();
        begin(&state, project, "commit".into()).unwrap();
        let worker = {
            let state = state.clone();
            std::thread::spawn(move || render_frame(&state, 100.0, 320, 180))
        };
        // end() takes the publish lock, so it cannot return while the render
        // is between its final validity check and send_rgba.
        end(&state).unwrap();
        let _ = worker.join();
        let count = captured.lock().unwrap().len();
        std::thread::sleep(std::time::Duration::from_millis(25));
        assert_eq!(captured.lock().unwrap().len(), count);
        assert!(render_frame(&state, 100.0, 320, 180).is_err());
    }

    #[test]
    fn end_blocks_until_an_in_flight_publish_finishes() {
        let state = Arc::new(AppState::new());
        let (channel, _captured) = capturing();
        state.frame_stream.attach_channel(channel);
        let project = serde_json::to_value(create_empty_project("historical")).unwrap();
        begin(&state, project, "commit".into()).unwrap();
        let session = state.historical_preview.lock().clone().unwrap();
        // Simulate a render holding the publish lock between its validity
        // check and send_rgba.
        let publish = session.publish.lock();
        let done = Arc::new(AtomicBool::new(false));
        let seen = done.clone();
        let ender_state = state.clone();
        let ender = std::thread::spawn(move || {
            end(&ender_state).unwrap();
            seen.store(true, Ordering::Release);
        });
        std::thread::sleep(std::time::Duration::from_millis(25));
        assert!(!done.load(Ordering::Acquire), "end must wait for publish lock");
        drop(publish);
        ender.join().unwrap();
        assert!(done.load(Ordering::Acquire));
    }

    #[test]
    fn native_transport_is_frozen_during_historical_preview() {
        let state = AppState::new();
        let (channel, _captured) = capturing();
        state.frame_stream.attach_channel(channel);
        let before = crate::commands::playback::live_transport_during_preview(&state);
        assert!(before.is_none());
        let project = serde_json::to_value(create_empty_project("historical")).unwrap();
        begin(&state, project, "commit".into()).unwrap();
        assert!(crate::commands::playback::live_transport_during_preview(&state).is_some());
        end(&state).unwrap();
        assert!(crate::commands::playback::live_transport_during_preview(&state).is_none());
    }

    #[test]
    fn live_transport_resumes_without_a_playhead_jump() {
        let state = AppState::new();
        let (channel, _captured) = capturing();
        state.frame_stream.attach_channel(channel);
        {
            let mut engine = state.playback.lock();
            engine.transport.playing = true;
            engine.transport.playhead_ms = 1000.0;
            engine.transport.anchor_playhead_ms = 1000.0;
            engine.transport.anchor_instant = Some(std::time::Instant::now());
        }
        let project = serde_json::to_value(create_empty_project("historical")).unwrap();
        begin(&state, project, "commit".into()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(30));
        end(&state).unwrap();
        let engine = state.playback.lock();
        assert!(engine.transport.playing);
        // Entry build time (~10-20 ms) may advance the frozen value slightly;
        // the 30 ms preview wait must NOT be added on top of it.
        assert!(engine.transport.playhead_ms >= 1000.0 && engine.transport.playhead_ms < 1040.0, "playhead={}", engine.transport.playhead_ms);
        assert!(engine.transport.anchor_instant.is_some());
    }

    #[test]
    fn repeated_sessions_get_unique_context_ids() {
        let state = AppState::new();
        let (channel, _captured) = capturing();
        state.frame_stream.attach_channel(channel);
        let project = serde_json::to_value(create_empty_project("historical")).unwrap();
        let first = begin(&state, project.clone(), "a".into()).unwrap();
        end(&state).unwrap();
        let second = begin(&state, project, "b".into()).unwrap();
        assert_ne!(first.context_id, second.context_id);
        end(&state).unwrap();
    }
}
