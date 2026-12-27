//! Source Monitor playback session (Phase 1).
//!
//! One independent decode session for reviewing a single original media
//! asset: its own clock, generation, pump thread and `FrameStream` (see
//! `commands/source_monitor.rs` for the Tauri surface). Decoding reuses the
//! Program Monitor's `FrameProvider` path (`media_providers::
//! open_provider_with_timeout`, GStreamer video / image provider) — this
//! module adds no new decoder. Frames ride ORPV v2 with
//! `PreviewContextKind::SourceLive` on a dedicated stream, so Source and
//! Program frames can never share a context.
//!
//! The pump thread advances the clock and publishes frames while playing;
//! seek/step accept the clock position on the command path and publish
//! asynchronously; decode and stream delivery have separate status.
//! A monotonically bumped generation (per open) scopes every frame this
//! session emits, so a rapid source switch can never paint the previous
//! asset: stale frames fail the canvas admission gate generation check.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::frame_stream::{FrameStream, StreamSend};
use crate::media_providers::Provider;
use crate::preview_identity::{FramePublishIdentity, PreviewContextKind};

/// Pure source transport clock (unit-tested below without any decoder).
#[derive(Clone, Debug, PartialEq)]
pub struct SourceClock {
    pub position_ms: f64,
    pub rate: f64,
    pub playing: bool,
}

impl SourceClock {
    pub fn new(position_ms: f64) -> Self {
        Self { position_ms, rate: 1.0, playing: false }
    }

    /// Advance by `dt`; clamps into `[0, duration_ms]` and stops at the
    /// ends in the direction of travel. Returns `playing` after the move.
    pub fn advance(&mut self, dt: Duration, duration_ms: f64) -> bool {
        if !self.playing || self.rate == 0.0 {
            return self.playing;
        }
        let delta = dt.as_secs_f64() * 1000.0 * self.rate;
        self.position_ms = (self.position_ms + delta).clamp(0.0, duration_ms.max(0.0));
        if (self.rate > 0.0 && self.position_ms >= duration_ms)
            || (self.rate < 0.0 && self.position_ms <= 0.0)
        {
            self.playing = false;
        }
        self.playing
    }

    pub fn seek(&mut self, position_ms: f64, duration_ms: f64) {
        self.position_ms = position_ms.clamp(0.0, duration_ms.max(0.0));
    }

    pub fn step_frames(&mut self, frames: i64, fps: f64, duration_ms: f64) {
        let step_ms = if fps > 0.0 { frames as f64 * 1000.0 / fps } else { 0.0 };
        self.seek(self.position_ms + step_ms, duration_ms);
    }
}

/// Shared session core: provider + clock + stop flag. The pump thread and
/// the command path both hold an `Arc` to this; closing a session flips
/// `stop` and drops the handle, and the pump exits on its next tick.
pub struct SourceCore {
    pub provider: Provider,
    pub clock: Mutex<SourceClock>,
    pub stop: AtomicBool,
    pub generation: u64,
    pub duration_ms: f64,
    pub fps: f64,
    pub request: Mutex<Option<SourceFrameRequest>>,
    pub next_request: AtomicU64,
}

/// Status of the latest explicit seek/step frame request. `presented` stays
/// unknown: stream delivery alone does not prove that the canvas displayed it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceFrameRequest {
    pub request_id: u64,
    pub position_ms: f64,
    pub decode: &'static str,
    pub delivery: Option<&'static str>,
    pub presented: Option<bool>,
    pub error: Option<String>,
    #[serde(skip)]
    pub stream_context_id: Option<u64>,
    #[serde(skip)]
    pub stream_sequence: Option<u64>,
}

impl SourceFrameRequest {
    fn accepted(request_id: u64, position_ms: f64) -> Self {
        Self {
            request_id,
            position_ms,
            decode: "pending",
            delivery: None,
            presented: None,
            error: None,
            stream_context_id: None,
            stream_sequence: None,
        }
    }
}

impl SourceCore {
    pub fn frame_index(&self, pts_ms: f64) -> u64 {
        if self.fps > 0.0 {
            ((pts_ms * self.fps) / 1000.0).round().max(0.0) as u64
        } else {
            0
        }
    }

    /// Decode the frame at `position_ms` and publish it on `stream`.
    pub fn send_at(&self, stream: &FrameStream, position_ms: f64) -> Result<StreamSend, String> {
        let frame =
            self.provider.get_frame(position_ms).map_err(|e| format!("{e:#}"))?;
        let identity = FramePublishIdentity {
            kind: PreviewContextKind::SourceLive,
            context_id: stream.context_id(),
            generation: self.generation,
            revision: 0,
            frame_index: self.frame_index(frame.pts_ms),
            timestamp_us: (frame.pts_ms * 1000.0).round() as i64,
        };
        Ok(stream.send_rgba(frame.width, frame.height, &frame.data, &identity))
    }

    pub fn accept_request(&self, position_ms: f64) -> u64 {
        let mut guard = self.request.lock().unwrap_or_else(|p| p.into_inner());
        let id = self.next_request.fetch_add(1, Ordering::Relaxed) + 1;
        *guard = Some(SourceFrameRequest::accepted(id, position_ms));
        id
    }

    pub fn request_status(&self) -> Option<SourceFrameRequest> {
        self.request.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn cancel_requests(&self) {
        self.stop.store(true, Ordering::Relaxed);
        let mut request = self.request.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(r) = request.as_mut() {
            if r.decode == "pending" { r.decode = "cancelled"; }
            if r.delivery.is_none() { r.delivery = Some("cancelled"); }
        }
    }

    fn update_request(&self, id: u64, update: impl FnOnce(&mut SourceFrameRequest)) -> bool {
        let mut guard = self.request.lock().unwrap_or_else(|p| p.into_inner());
        if self.stop.load(Ordering::Relaxed) || guard.as_ref().map(|r| r.request_id) != Some(id) {
            return false;
        }
        update(guard.as_mut().expect("matching request exists"));
        true
    }

    /// Decode and publish after the clock command has already been accepted.
    /// Superseded or stopped requests cannot overwrite the current status.
    pub fn send_requested_at(&self, stream: &FrameStream, id: u64, position_ms: f64) {
        if !self.update_request(id, |_| {}) { return; }
        let frame = match self.provider.get_frame(position_ms) {
            Ok(frame) => frame,
            Err(error) => {
                self.update_request(id, |r| { r.decode = "failed"; r.error = Some(format!("{error:#}")); });
                return;
            }
        };
        let mut request = self.request.lock().unwrap_or_else(|p| p.into_inner());
        if self.stop.load(Ordering::Relaxed)
            || request.as_ref().map(|r| r.request_id) != Some(id)
        { return; }
        request.as_mut().expect("matching request exists").decode = "decoded";
        let identity = FramePublishIdentity {
            kind: PreviewContextKind::SourceLive,
            context_id: stream.context_id(),
            generation: self.generation,
            revision: 0,
            frame_index: self.frame_index(frame.pts_ms),
            timestamp_us: (frame.pts_ms * 1000.0).round() as i64,
        };
        let (outcome, seq) =
            stream.send_rgba_sequenced(frame.width, frame.height, &frame.data, &identity);
        if let Some(r) = request.as_mut() {
            r.delivery = Some(match outcome {
                StreamSend::Sent => {
                    r.stream_context_id = Some(identity.context_id);
                    r.stream_sequence = seq;
                    "sent"
                }
                StreamSend::NotAttached => "notAttached",
                StreamSend::Backpressured => "backpressured",
                StreamSend::Dead => "dead",
            });
        }
    }

    /// Correlate a canvas presentation acknowledgement `(context_id, sequence)`
    /// back to the active explicit seek/step request using exact sequence equality.
    /// Stale, newer-unrelated, or mismatched-context acknowledgements are ignored.
    pub fn note_presentation_ack(&self, context_id: u64, sequence: u64) {
        let mut request = self.request.lock().unwrap_or_else(|p| p.into_inner());
        let Some(r) = request.as_mut() else { return };
        if r.stream_context_id == Some(context_id)
            && r.stream_sequence == Some(sequence)
        {
            r.presented = Some(true);
        }
    }
}

/// Spawn the playback pump: while the clock is playing, advance it and
/// publish the frame at the new position; while paused, park cheaply.
pub fn spawn_pump(core: Arc<SourceCore>, stream: Arc<FrameStream>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let mut last = Instant::now();
        while !core.stop.load(Ordering::Relaxed) {
            let dt = last.elapsed();
            last = Instant::now();
            let (position_ms, playing, rate) = {
                let mut clock = core.clock.lock().unwrap_or_else(|p| p.into_inner());
                clock.advance(dt, core.duration_ms);
                (clock.position_ms, clock.playing, clock.rate)
            };
            if !playing {
                std::thread::sleep(Duration::from_millis(12));
                continue;
            }
            if core.send_at(&stream, position_ms).is_ok() {
                let fps = if core.fps > 0.0 { core.fps } else { 25.0 };
                let interval_ms =
                    (1000.0 / (fps * rate.abs().max(0.25))).clamp(4.0, 120.0);
                std::thread::sleep(Duration::from_millis(interval_ms as u64));
            } else {
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    })
}

/// Handle to the one active source session. Dropping the pump handle does
/// not join: `request_stop` flips the flag and the thread exits on its own.
pub struct SourceSessionHandle {
    pub session_id: String,
    pub asset_id: String,
    pub core: Arc<SourceCore>,
    /// Kept so the thread handle outlives installation; never joined
    /// (shutdown is stop-flag driven, the thread exits on its own tick).
    #[allow(dead_code)]
    pub pump: JoinHandle<()>,
}

impl SourceSessionHandle {
    pub fn request_stop(&self) {
        self.core.cancel_requests();
    }
}

/// App-level source monitor state: the single active decode session plus
/// the counters that scope its identity. Retained review state (positions,
/// In/Out, markers) lives in the project, never here.
pub struct SourceMonitorState {
    pub current: Option<SourceSessionHandle>,
    /// Session id of an audio-only source (Phase 1b): no video core
    /// exists, transport commands route to the source audio session.
    pub audio_session_id: Option<String>,
    pub audio_duration_ms: f64,
    pub audio_fps: f64,
    generation: AtomicU64,
    open_request: AtomicU64,
    next_session: AtomicU64,
}

impl Default for SourceMonitorState {
    fn default() -> Self {
        Self::new()
    }
}

impl SourceMonitorState {
    pub fn new() -> Self {
        Self {
            current: None,
            audio_session_id: None,
            audio_duration_ms: 0.0,
            audio_fps: 25.0,
            generation: AtomicU64::new(0),
            open_request: AtomicU64::new(0),
            next_session: AtomicU64::new(0),
        }
    }

    /// Bump the supersession epoch. Called on every open so frames from a
    /// previous asset can never pass admission after a switch.
    pub fn bump_generation(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }

    /// Reserve an open before doing asynchronous media work. Only the latest
    /// request may publish its prepared provider or audio session.
    pub fn begin_open(&self) -> u64 {
        self.open_request.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub fn is_current_open(&self, request: u64) -> bool {
        self.open_request.load(Ordering::Relaxed) == request
    }

    pub fn owns_session(&self, id: &str) -> bool {
        self.current.as_ref().map(|h| h.session_id.as_str()) == Some(id)
            || self.audio_session_id.as_deref() == Some(id)
    }

    pub fn next_session_id(&self) -> String {
        let n = self.next_session.fetch_add(1, Ordering::Relaxed) + 1;
        format!("source-{n}")
    }

    /// Stop and remove the current session, if any. Returns its asset id.
    pub fn take_current(&mut self) -> Option<String> {
        self.audio_session_id = None;
        self.audio_duration_ms = 0.0;
        let handle = self.current.take()?;
        handle.request_stop();
        Some(handle.asset_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::{anyhow, Result};
    use ner_decoder::{FrameProvider, VideoFrame};

    #[test]
    fn latest_open_and_session_identity_control_ownership() {
        let mut state = SourceMonitorState::new();
        let first = state.begin_open();
        let second = state.begin_open();
        assert!(!state.is_current_open(first));
        assert!(state.is_current_open(second));
        state.audio_session_id = Some("source-2".into());
        assert!(state.owns_session("source-2"));
        assert!(!state.owns_session("source-1"));
        state.take_current();
        assert!(!state.owns_session("source-2"));
    }

    struct TestProvider { fail: bool }
    impl FrameProvider for TestProvider {
        fn dimensions(&self) -> (u32, u32) { (2, 2) }
        fn get_frame(&self, time_ms: f64) -> Result<VideoFrame> {
            if self.fail { return Err(anyhow!("decode failed")); }
            Ok(VideoFrame { width: 2, height: 2, data: vec![0; 16], pts_ms: time_ms, synthetic: false })
        }
    }

    fn core(fail: bool) -> SourceCore {
        SourceCore {
            provider: Arc::new(TestProvider { fail }),
            clock: Mutex::new(SourceClock::new(0.0)),
            stop: AtomicBool::new(false),
            generation: 1,
            duration_ms: 1000.0,
            fps: 25.0,
            request: Mutex::new(None),
            next_request: AtomicU64::new(0),
        }
    }

    #[test]
    fn accepted_request_reports_decode_and_detached_delivery_separately() {
        let core = core(false);
        let stream = FrameStream::new();
        let id = core.accept_request(40.0);
        assert_eq!(core.request_status().unwrap().decode, "pending");
        core.send_requested_at(&stream, id, 40.0);
        let status = core.request_status().unwrap();
        assert_eq!(status.decode, "decoded");
        assert_eq!(status.delivery, Some("notAttached"));
        assert_eq!(status.presented, None);
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["decode"], "decoded");
        assert_eq!(json["delivery"], "notAttached");
        assert!(json["presented"].is_null());
        assert_eq!(core.clock.lock().unwrap().position_ms, 0.0);
    }

    #[test]
    fn failed_decode_and_superseded_request_do_not_retroactively_fail_acceptance() {
        let core = core(true);
        let stream = FrameStream::new();
        let old = core.accept_request(40.0);
        let new = core.accept_request(80.0);
        core.send_requested_at(&stream, old, 40.0);
        assert_eq!(core.request_status().unwrap().decode, "pending");
        core.send_requested_at(&stream, new, 80.0);
        let status = core.request_status().unwrap();
        assert_eq!(status.request_id, new);
        assert_eq!(status.decode, "failed");
        assert!(status.error.unwrap().contains("decode failed"));
        assert_eq!(status.delivery, None);
    }

    #[test]
    fn cancelled_request_cannot_publish_or_overwrite_status() {
        let core = core(false);
        let stream = FrameStream::new();
        let id = core.accept_request(40.0);
        core.cancel_requests();
        core.send_requested_at(&stream, id, 40.0);
        let status = core.request_status().unwrap();
        assert_eq!(status.decode, "cancelled");
        assert_eq!(status.delivery, Some("cancelled"));
    }

    #[test]
    fn clock_advances_and_stops_at_end() {
        let mut clock = SourceClock::new(0.0);
        clock.playing = true;
        clock.rate = 1.0;
        assert!(clock.advance(Duration::from_millis(500), 1000.0));
        assert_eq!(clock.position_ms, 500.0);
        assert!(!clock.advance(Duration::from_millis(600), 1000.0));
        assert_eq!(clock.position_ms, 1000.0);
        assert!(!clock.playing);
    }

    #[test]
    fn clock_reverse_clamps_at_zero() {
        let mut clock = SourceClock::new(300.0);
        clock.playing = true;
        clock.rate = -2.0;
        assert!(!clock.advance(Duration::from_millis(200), 1000.0));
        assert_eq!(clock.position_ms, 0.0);
    }

    #[test]
    fn paused_clock_never_moves() {
        let mut clock = SourceClock::new(250.0);
        assert!(!clock.advance(Duration::from_secs(5), 1000.0));
        assert_eq!(clock.position_ms, 250.0);
    }

    #[test]
    fn seek_and_step_clamp_into_range() {
        let mut clock = SourceClock::new(0.0);
        clock.seek(5000.0, 1000.0);
        assert_eq!(clock.position_ms, 1000.0);
        clock.step_frames(-5, 25.0, 1000.0); // -200 ms at 25 fps
        assert_eq!(clock.position_ms, 800.0);
        clock.step_frames(-100, 25.0, 1000.0);
        assert_eq!(clock.position_ms, 0.0);
    }

    #[test]
    fn rapid_consecutive_seeks_drop_stale_decode_without_publishing() {
        struct DelayedFirstProvider {
            on_first: Mutex<Option<Box<dyn FnOnce() + Send>>>,
        }
        impl FrameProvider for DelayedFirstProvider {
            fn dimensions(&self) -> (u32, u32) { (2, 2) }
            fn get_frame(&self, time_ms: f64) -> Result<VideoFrame> {
                if (time_ms - 40.0).abs() < 0.01 {
                    if let Some(cb) = self.on_first.lock().unwrap().take() {
                        cb();
                    }
                }
                Ok(VideoFrame { width: 2, height: 2, data: vec![0; 16], pts_ms: time_ms, synthetic: false })
            }
        }

        let stream = FrameStream::new();
        let (tx, _rx) = std::sync::mpsc::channel::<()>();
        let channel = tauri::ipc::Channel::new(move |_| {
            let _ = tx.send(());
            Ok(())
        });
        let _ctx = stream.attach_channel(channel);

        let core_arc = Arc::new(SourceCore {
            provider: Arc::new(DelayedFirstProvider {
                on_first: Mutex::new(None),
            }),
            clock: Mutex::new(SourceClock::new(0.0)),
            stop: AtomicBool::new(false),
            generation: 1,
            duration_ms: 1000.0,
            fps: 25.0,
            request: Mutex::new(None),
            next_request: AtomicU64::new(0),
        });
        // Simulate a stale request whose decode finishes after a newer seek was accepted.
        let stale = core_arc.accept_request(40.0);
        let latest = core_arc.accept_request(120.0);
        core_arc.send_requested_at(&stream, stale, 40.0);
        assert_eq!(stream.sent(), 0, "stale frame must not publish to stream");
        let st = core_arc.request_status().unwrap();
        assert_eq!(st.request_id, latest);
        assert_eq!(st.decode, "pending");
    }

    #[test]
    fn detached_canvas_and_reattach_keep_clock_valid_and_presented_unknown() {
        let core = core(false);
        let stream = FrameStream::new();
        assert!(!stream.is_attached());

        // Step while detached: clock moves, decode succeeds, delivery reports notAttached.
        {
            let mut clock = core.clock.lock().unwrap();
            clock.seek(100.0, core.duration_ms);
            clock.step_frames(1, core.fps, core.duration_ms);
        }
        let pos = core.clock.lock().unwrap().position_ms;
        assert_eq!(pos, 140.0);
        let req1 = core.accept_request(pos);
        core.send_requested_at(&stream, req1, pos);
        let st1 = core.request_status().unwrap();
        assert_eq!(st1.decode, "decoded");
        assert_eq!(st1.delivery, Some("notAttached"));
        assert_eq!(st1.presented, None);

        // Reattach channel and seek again: delivery is sent, presented starts None
        // until a matching (context_id, sequence) presentation ack arrives.
        let channel = tauri::ipc::Channel::new(|_| Ok(()));
        let ctx2 = stream.attach_channel(channel);
        assert!(stream.is_attached());
        let req2 = core.accept_request(200.0);
        core.send_requested_at(&stream, req2, 200.0);
        let st2 = core.request_status().unwrap();
        assert_eq!(st2.decode, "decoded");
        assert_eq!(st2.delivery, Some("sent"));
        assert_eq!(st2.presented, None);
        let seq = st2.stream_sequence.expect("sent frame has stream sequence");

        // Stale context, earlier sequence, or newer unrelated sequence must NOT mark presented.
        core.note_presentation_ack(ctx2 + 1, seq);
        assert_eq!(core.request_status().unwrap().presented, None);
        if seq > 0 {
            core.note_presentation_ack(ctx2, seq - 1);
            assert_eq!(core.request_status().unwrap().presented, None);
        }
        core.note_presentation_ack(ctx2, seq + 1);
        assert_eq!(core.request_status().unwrap().presented, None);

        // Exact correlated ack marks presented = Some(true).
        core.note_presentation_ack(ctx2, seq);
        assert_eq!(core.request_status().unwrap().presented, Some(true));
    }
}
