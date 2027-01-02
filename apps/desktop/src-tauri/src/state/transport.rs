//! Domain module: transport.rs

use crate::*;
use crate::playback_clock::*;

// ---------------------------------------------------------------------------
// Transport command bodies.
//
// These live on `AppState` rather than inline in the `#[tauri::command]` fns so
// that the *real* path is unit-testable. A `#[tauri::command]` fn takes
// `State<'_, AppState>`, which cannot be constructed without a running Tauri
// app ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â so an inline body can only be tested by **restating** it, and a
// restated test keeps passing while the command drifts underneath it. That is
// the same trap `cached_frame_rgba` was extracted to avoid (see GATE 1.5).
//
// Each method does three things, in this order:
//   1. drives the engine (the per-frame clock),
//   2. mirrors the authoritative result into the Store (I.1: the Store stays the
//      single source of truth; the engine is a clock, never a second project
//      writer),
//   3. drives the native audio sink where the transport implies it.
// The two locks (`playback`, `store`) are never held at the same time.
// ---------------------------------------------------------------------------

/// PRA-06-FU1: the one play-refusal condition, shared by the engine body
/// (`transport_play`, which refuses loudly and returns the paused
/// snapshot) and the IPC command (which must surface the refusal as an
/// error so the TS driver can tell "refused" apart from "preroll armed" —
/// both otherwise return an identical paused snapshot and the driver's
/// `nativePlayPending` latch stayed set on an empty timeline).
pub(crate) fn play_refusal_reason(upper_ms: f64) -> Option<&'static str> {
    if upper_ms <= 0.0 {
        Some("play-refused-empty-timeline")
    } else {
        None
    }
}

/// Arm audio only when every clip overlapping the target already has PCM.
/// Otherwise park the session at the target and let the preparation thread
/// make it ready. The transport may keep moving; the clock retries this gate
/// at its current position, so a missing window is never played as silence.
pub(crate) fn arm_audio_session_if_ready(
    session: &mut octavius_playback::audio_session::AudioSession,
    time_ms: f64,
) -> bool {
    if session.audio_ready_at_ms(time_ms) {
        session.play_at(time_ms);
        session.is_playing()
    } else {
        if session.is_playing() {
            session.pause();
        }
        // Repeated requests for the same held destination must not publish
        // another positioned plan and flush the ring again. Compare in the
        // session's frame domain so sub-frame rounding cannot defeat the guard.
        let rate = octavius_playback::audio_session::SESSION_RATE as f64;
        let target = (time_ms.max(0.0) * rate / 1000.0).round() as u64;
        let cursor = (session.playhead_ms() * rate / 1000.0).round() as u64;
        if !session.is_buffering() || cursor != target {
            crate::preview_production_diag::event("audio_transport_transition", || serde_json::json!({
                "action": "seek_for_unready_target", "target_ms": time_ms,
                "cursor_frame": cursor, "target_frame": target
            }));
            session.seek_ms(time_ms);
        }
        session.set_buffering(true);
        false
    }
}

/// Realign an active audio session to `time_ms` when drift exceeds the trim
/// window or the transport wraps a loop. Unlike `follow_audio_session_readiness`,
/// this actually reseeks even when `session.is_playing() && ready`.
pub(crate) fn reseek_audio_session_to(
    session: &mut octavius_playback::audio_session::AudioSession,
    time_ms: f64,
    trace: Option<octavius_playback::audio_session::RealignmentTrace>,
    preserve_clock_preparation: bool,
) -> bool {
    crate::preview_production_diag::event("audio_transport_transition", || serde_json::json!({
        "action": "clock_or_loop_realign", "target_ms": time_ms,
        "playing": session.is_playing(), "buffering": session.is_buffering(),
        "preserve_preparation": preserve_clock_preparation,
        "reason": trace.map(|t| t.reason)
    }));
    let seek = |session: &mut octavius_playback::audio_session::AudioSession| {
        if preserve_clock_preparation {
            session.seek_ms_clock_realign(time_ms, trace);
        } else {
            session.seek_ms_with_realign_trace(time_ms, trace);
        }
    };
    let observed_at = std::time::Instant::now();
    if session.audio_ready_at_ms(time_ms) {
        // Park before publishing the replacement so no callback can admit it
        // against a later, unrelated clock anchor.
        if session.is_playing() {
            session.pause();
        }
        seek(session);
        session.play_at_observed(time_ms, observed_at);
        session.is_playing()
    } else {
        if session.is_playing() {
            session.pause();
        }
        seek(session);
        session.set_buffering(true);
        false
    }
}

/// Per-tick buffer gate. While the transport plays, an unready target parks
/// the audio session; once the target window lands, re-arm at the live
/// position. This is the only place that resumes a session held for missing
/// PCM, so a seek cannot leave it silently running.
pub(crate) fn follow_audio_session_readiness(
    session: &mut octavius_playback::audio_session::AudioSession,
    time_ms: f64,
) -> bool {
    let ready = session.audio_ready_at_ms(time_ms);
    if session.is_playing() && !ready {
        crate::preview_production_diag::event("audio_transport_transition", || serde_json::json!({
            "action": "hold_unready_target", "target_ms": time_ms
        }));
        tracing::debug!(target: "native_preview", time_ms, audio_ms = session.playhead_ms(),
            "audio.destination-held");
        session.pause();
        session.set_buffering(true);
    }
    if session.is_buffering() && !ready {
        // The video clock may advance after the hold timeout. Keep the worker
        // preparing the live destination, without seeking on every tick.
        session.request_preparation_at_ms(time_ms);
    } else if !session.is_playing() && session.is_buffering() && ready {
        crate::preview_production_diag::event("audio_transport_transition", || serde_json::json!({
            "action": "resume_ready_target", "target_ms": time_ms
        }));
        // Only a session explicitly parked by this gate is resumed. A user
        // pause or an underrun auto-pause must stay parked.
        tracing::debug!(target: "native_preview", time_ms, audio_ms = session.playhead_ms(),
            "audio.destination-ready");
        session.play_at(time_ms);
    }
    session.is_playing()
}

impl AppState {
    /// Stamp a new audio transition token. Called under `transport_gate` by
    /// every transport state change so async audio completions can tell that
    /// a newer transition landed while they were in flight.
    pub(crate) fn bump_audio_transition_seq(&self) -> u64 {
        self.audio_transition_seq
            .fetch_add(1, Ordering::AcqRel)
            .wrapping_add(1)
    }

    /// Audio truth for the transport invariant. The native `AudioSession` is
    /// authoritative once installed; the legacy sink is `NullSink` in this
    /// build (no `legacy-audio-sink` feature) and can never arm in production,
    /// so it is consulted only when no session exists.
    fn audio_armed_state(&self) -> (bool, bool) {
        if let Some(session) = self.audio_session.lock().as_ref() {
            (session.is_active(), session.is_playing())
        } else {
            let a = self.audio.lock();
            (a.is_active(), a.is_playing())
        }
    }

    /// Play. Restarts from 0 when parked at/past the end (TS play-after-end).
    ///
    /// With no content (`upper <= 0`, i.e. the native store holds no timeline
    /// yet) there is nothing to play: claiming `playing = true` would park
    /// the clock at the boundary 8 ms later while the UI runs away on a dead
    /// anchor. Refuse loudly instead so the divergence is diagnosable.
    ///
    /// The refusal is now also REPORTED to the UI (see
    /// `octavius_preview_diagnostics`) rather than only reaching a log the user
    /// never sees, because the symptom is a monitor stuck on "waiting" with no
    /// frames and no sound ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â indistinguishable from a hang.
    /// Legacy snapshot-returning play for internal/test callers. The IPC
    /// command uses [`Self::transport_play_checked`] so a refusal is an
    /// explicit outcome instead of an ambiguous paused snapshot.
    pub(crate) fn transport_play(&self) -> TransportState {
        match self.transport_play_checked() {
            Ok(t) => t,
            Err(_) => self.playback.lock().transport,
        }
    }

    /// PRA-06-FU1.1: the authoritative play operation. Refusal (empty
    /// timeline) is returned as `Err` from INSIDE the gated operation —
    /// the same lock hold that would arm/promote — so there is no
    /// check-then-act window between a command-boundary pre-check and
    /// the play itself (FU1's pre-check could be raced by a concurrent
    /// media removal and fall back to the ambiguous paused snapshot).
    pub(crate) fn transport_play_checked(&self) -> Result<TransportState, &'static str> {
        let _transition = self.transport_gate.lock();
        self.bump_audio_transition_seq();
        let upper = content_upper_ms(self);
        if let Some(reason) = play_refusal_reason(upper) {
            tracing::warn!(
                target: "native_preview",
                upper_ms = upper,
                native_clip_count = self.store.lock().project.clips.len(),
                "[NATIVE-PREVIEW][TRANSPORT] play-rejected-empty-timeline",
            );
            return Err(reason);
        }
        // `play` can be dispatched more than once by a toggle/UI race. While
        // already playing, the stored `playhead_ms` is the transport anchor,
        // not the current clock position. Re-arming preroll from it rewinds the
        // playhead and bumps the preview generation, cancelling live frames.
        // Treat a redundant Play as an idempotent read of the running clock.
        {
            let playback = self.playback.lock();
            if playback.transport.playing {
                let current_ms = playback.current_playhead_ms(upper);
                if current_ms < upper {
                    let mut current = playback.transport;
                    current.playhead_ms = current_ms;
                    return Ok(current);
                }
            }
        }
        if self.playback_preroll.lock().is_some() {
            return Ok(self.playback.lock().transport);
        }
        self.cancel_still_render();
        // PR2 preroll: when the native preview is enabled, play starts from a
        // RENDERED frame instead of racing the pipeline. The arm below does
        // everything play previously did EXCEPT anchor the engine, dispatch
        // `SetPlaying`, and start the audio device: those happen when the
        // playback clock promotes the armed request (frame published into the
        // delivery ring under the armed identity) or when the 500 ms
        // forced-start fallback fires. With preview disabled the old
        // synchronous behavior is kept verbatim — the transport contract the
        // IPC tests pin only changes where preroll is meaningfully engaged.
        // Stage 1B remediation: a FRESH snapshot (current revision, complete
        // media set) means the render worker can serve the start frame
        // immediately, so preroll frame-readiness adds only latency. Take
        // the synchronous prepared path in that case; preroll arms only
        // when the snapshot is missing, stale, or incomplete.
        if !self.preview.lock().enabled || self.preview_snapshot.is_fresh() {
            return Ok(self.transport_play_prepared(upper));
        }
        // The engine sits where the user parked; `play()` would restart from
        // 0 when parked at/past the end (TS parity), so the preroll must arm
        // for the frame playback will ACTUALLY start on.
        let playhead = self.playback.lock().transport.playhead_ms;
        let start_ms = if playhead >= upper { 0.0 } else { playhead };
        // Fence in-flight renders for the start state. Capture order: bump
        // FIRST, then read generation/revision, because the promotion asserts
        // identity against exactly these two values.
        self.bump_preview_generation();
        let generation = self.preview_generation.load(Ordering::Acquire);
        let revision = self.preview_snapshot.revision();
        let fps = crate::commands::content_frame_rate(self);
        {
            let cfg = *self.preview.lock();
            publish_desired_preview_frame(self, start_ms, fps);
            // Free-standing debug because `self` is already `&AppState`.
            tracing::debug!(
                target: "native_preview",
                start_ms = start_ms,
                frame = preview_pipeline::PreviewFrameKey::at_time_rate(start_ms, fps, cfg.width, cfg.height)
                    .frame_index,
                width = cfg.width,
                height = cfg.height,
                "play.preroll-arm",
            );
        }
        // Arm.
        {
            let mut a = self.audio.lock();
            a.seek(start_ms);
            // NOTE: no `play()` here — the audio device starts with the
            // transport at promotion, so A/V anchors together.
        }
        {
            let mut s = self.store.lock();
            // The store's playhead moves to the START position the play will
            // anchor at (0 when parked at the end); the engine's legacy field
            // stays at the parked boundary until promotion. On any pause
            // during preroll the engine freezes at the boundary, and the
            // pause's own store dispatch replaces this value again.
            s.dispatch(EditorCommand::SetPlayhead {
                timeMs: start_ms,
            });
        }
        *self.playback_preroll.lock() = Some(PlaybackPreroll {
            generation,
            revision,
            time_ms: start_ms,
            fps,
            started: std::time::Instant::now(),
        });
        // Wake the parked clock + worker: the clock promotes; the worker
        // renders because an armed request counts as its run condition.
        self.preview_waker.notify();
        tracing::info!(
            target: "native_preview",
            "[NATIVE-PREVIEW][TRANSPORT] play armed preroll start={:.2}ms seq={} gen={} rev={}",
            start_ms,
            self.playback.lock().transport.sequence,
            generation,
            revision,
        );
        Ok(self.playback.lock().transport)
    }

    /// The POST-preroll (or preview-disabled) play: anchor the engine, mirror
    /// both transport facts into the store, and start the audio device. This
    /// is the historical body of `transport_play`, promoted behind preroll so
    /// both call sites produce identical transport/audio/store truth.
    pub(crate) fn transport_play_prepared(&self, upper: f64) -> TransportState {
        // Only the authoritative session can emit audible PCM in this build;
        // the legacy NullSink is inert. A stale async completion cannot be
        // allowed to park the session after this arm.
        self.bump_audio_transition_seq();
        let (t, transport_started_at) = {
            let mut pb = self.playback.lock();
            let started = std::time::Instant::now();
            pb.play(upper);
            (pb.transport, started)
        };
        {
            let mut s = self.store.lock();
            s.dispatch(EditorCommand::SetPlaying { playing: true });
            s.dispatch(EditorCommand::SetPlayhead {
                timeMs: t.playhead_ms,
            });
        }
        // Phase 2 / Phase 10: start native audio from the new playhead.
        {
            if let Some(session) = self.audio_session.lock().as_mut() {
                session.trace_transport_start(t.playhead_ms, transport_started_at);
                if session.audio_ready_at_ms(t.playhead_ms) {
                    session.play_at_observed(t.playhead_ms, transport_started_at);
                } else {
                    crate::state::transport::arm_audio_session_if_ready(session, t.playhead_ms);
                }
            }
            // Phase 1b exclusivity: Program play pauses any Source
            // Monitor audition so exactly one session is audible.
            if let Some(src) = self.source_audio_session.lock().as_mut() {
                src.pause();
            }
            let mut a = self.audio.lock();
            a.seek(t.playhead_ms);
            a.play();
        }
        // Wake parked preview workers: the clock resumes its 8 ms cadence
        // and the render worker resumes its sequence-FPS deadline loop.
        // Bumps the render generation so an in-flight paused one-shot render
        // is superseded instead of racing the new live frames.
        self.bump_preview_generation();
        let (audio_active, audio_playing, audio_playhead) = {
            if let Some(session) = self.audio_session.lock().as_ref() {
                (session.is_active(), session.is_playing(), session.playhead_ms())
            } else {
                let a = self.audio.lock();
                (a.is_active(), a.is_playing(), a.current_playhead_ms())
            }
        };
        // Invariant: an active session must never stay parked while the
        // transport reports playing. `play_at` parks on the silent tail by
        // design, so re-arm only inside the session's audible range.
        if t.playing && audio_active && !audio_playing {
            let mut repaired = false;
            let mut buffering = false;
            if let Some(session) = self.audio_session.lock().as_mut() {
                if t.playhead_ms < session.duration_ms() {
                    buffering = !session.audio_ready_at_ms(t.playhead_ms);
                    repaired =
                        crate::state::transport::arm_audio_session_if_ready(session, t.playhead_ms);
                }
            }
            if repaired {
                tracing::warn!(
                    target: "native_preview",
                    playhead_ms = t.playhead_ms,
                    seq = t.sequence,
                    buffering,
                    "[NATIVE-PREVIEW][TRANSPORT] play left an active audio session parked",
                );
            } else if buffering {
                tracing::debug!(
                    target: "native_preview",
                    playhead_ms = t.playhead_ms,
                    seq = t.sequence,
                    "[NATIVE-PREVIEW][TRANSPORT] audio buffering target window",
                );
            }
        }
        tracing::info!(
            target: "native_preview",
            "[NATIVE-PREVIEW][TRANSPORT] play playhead={:.2}ms seq={} gen={} audio_active={} audio_playing={} audio_playhead={:.1}ms",
            t.playhead_ms,
            t.sequence,
            self.preview_generation.load(Ordering::Acquire),
            audio_active,
            audio_playing,
            audio_playhead,
        );
        t
    }

    /// Pause (transport truth).
    pub(crate) fn transport_pause(&self) -> TransportState {
        let _transition = self.transport_gate.lock();
        self.bump_audio_transition_seq();
        // Fold against the same effective content/loop bound every other
        // position path uses, so pausing a looping transport freezes where
        // the user is looking rather than at a stale content end.
        let upper = content_upper_ms(self);
        let t = {
            let mut pb = self.playback.lock();
            pb.pause(upper);
            pb.transport
        };
        {
            let mut s = self.store.lock();
            s.dispatch(EditorCommand::SetPlaying { playing: false });
            s.dispatch(EditorCommand::SetPlayhead {
                timeMs: t.playhead_ms,
            });
        }
        // Phase 2 / Phase 10: pause native audio alongside the transport.
        if let Some(session) = self.audio_session.lock().as_mut() {
            session.stop_live_handoff_prediction();
            session.pause();
        }
        self.audio.lock().pause();
        // PRA-06: pause supersedes any pending play intent explicitly
        // (non-transport bumps now only retarget — see core.rs).
        // Phase 1 (Issue #1) instrumentation: record when a pause actually
        // cancels an armed preroll, with the arm's age, so swallowed-intent
        // reports can be attributed (transition-only line).
        if let Some(armed) = self.playback_preroll.lock().as_ref() {
            tracing::info!(
                target: "native_preview",
                age_ms = armed.started.elapsed().as_millis() as u64,
                "[NATIVE-PREVIEW][TRANSPORT] pause cancelled armed preroll"
            );
        }
        self.clear_armed_preroll();
        // Park the preview workers until the next transition.
        self.bump_preview_generation();
        // Pause commits clock + audio together: assert the sink parked so a
        // "sound continues while paused" report names the layer that lied.
        let audio_still_playing = self.audio.lock().is_playing();
        if audio_still_playing {
            tracing::warn!(
                target: "native_preview",
                playhead_ms = t.playhead_ms,
                seq = t.sequence,
                "[NATIVE-PREVIEW][TRANSPORT] pause did NOT park the audio sink (still armed)",
            );
        }
        tracing::info!(
            target: "native_preview",
            "[NATIVE-PREVIEW][TRANSPORT] pause playhead={:.2}ms seq={} gen={} audio_parked={}",
            t.playhead_ms,
            t.sequence,
            self.preview_generation.load(Ordering::Acquire),
            !audio_still_playing,
        );
        t
    }

    /// Stop: pause + return playhead to 0.
    pub(crate) fn transport_stop(&self) -> TransportState {
        let _transition = self.transport_gate.lock();
        self.bump_audio_transition_seq();
        let t = {
            let mut pb = self.playback.lock();
            pb.stop();
            pb.transport
        };
        {
            let mut s = self.store.lock();
            s.dispatch(EditorCommand::SetPlaying { playing: false });
            s.dispatch(EditorCommand::SetPlayhead { timeMs: 0.0 });
        }
        // Phase 2 / Phase 10: rewind native audio to the top with the transport.
        {
            if let Some(session) = self.audio_session.lock().as_mut() {
                session.stop_live_handoff_prediction();
                session.pause();
                session.seek_ms(0.0);
            }
            let mut a = self.audio.lock();
            a.pause();
            a.seek(0.0);
        }
        // PRA-06: stop supersedes any pending play intent explicitly.
        self.clear_armed_preroll();
        // Park the preview workers until the next transition.
        self.bump_preview_generation();
        t
    }

    /// Seek to an absolute time (ms). Clamps into content and pauses (TS SEEK).
    ///
    /// A seek is an ATOMIC transport operation across both engines: the video
    /// clock pauses as part of `pb.seek`, so when the seek interrupts active
    /// playback the audio sink is parked in the SAME op before its cursor
    /// moves. A cursor-only audio seek here used to leave the cpal sink armed
    /// at the new position while the timeline froze — sound continuing over a
    /// paused preview with the UI indicator stale. Seek-while-paused moves
    /// both cursors and arms nothing.
    pub(crate) fn transport_seek(&self, time_ms: f64) -> TransportState {
        self.transport_seek_with_origin(time_ms, None)
    }

    /// Seek with a recorded origin (`rulerClick`, `rulerDrag`, `playheadDrag`,
    /// `seekBarDrag`, ...). The origin is diagnostic only — landing, pause
    /// semantics, and audio coupling are identical for every origin — so a
    /// "click stopped playback" report can prove which gesture the pause
    /// belongs to instead of every seek looking identical in the logs.
    pub(crate) fn transport_seek_with_origin(&self, time_ms: f64, origin: Option<&str>) -> TransportState {
        let _transition = self.transport_gate.lock();
        let seq = self.bump_audio_transition_seq();
        let upper = content_upper_ms(self);
        // Capture BEFORE `pb.seek` clears the flag: this is the only read of
        // the pre-seek playing state, so video and audio agree on it.
        // Contract (seek-while-playing fix): a seek during playback rebases
        // the clock at the NEW position and resumes automatically. A paused
        // seek stays paused. No expensive still render is awaited before the
        // clock restarts; the generation bump below discards pre-seek frames.
        let was_playing = self.playback.lock().transport.playing;
        let t = {
            let mut pb = self.playback.lock();
            pb.seek(time_ms, upper);
            if was_playing {
                // Re-anchor at the landed position: `play` sets playing=true
                // with anchor=landed playhead so the clock continues from the
                // new position, never the old origin.
                pb.play(upper);
            }
            pb.transport
        };
        {
            let mut s = self.store.lock();
            s.dispatch(EditorCommand::SetPlayhead {
                timeMs: t.playhead_ms,
            });
            if was_playing {
                // Mirror the resumed truth so Play/Pause + `isPlaying`
                // followers agree immediately instead of waiting for a tick.
                s.dispatch(EditorCommand::SetPlaying { playing: true });
            }
        }
        {
            // The session is authoritative. When the destination window is
            // ready this is one atomic cursor + arm transition. When it is
            // still pending, park at the target instead: the clock's readiness
            // gate resumes at the live transport position once PCM lands.
            if let Some(session) = self.audio_session.lock().as_mut() {
                session.accept_transport_seek(t.sequence, t.playhead_ms, t.playing, t.playback_rate);
                if t.playing {
                    crate::state::transport::arm_audio_session_if_ready(session, t.playhead_ms);
                } else {
                    if session.is_playing() {
                        session.pause();
                    }
                    session.seek_ms(t.playhead_ms);
                }
            }
            // Legacy sink coupling is retained for the `legacy-audio-sink`
            // build. In the production NullSink build it is inert, so it is no
            // longer used as the transport's audio truth.
            let mut a = self.audio.lock();
            a.seek(t.playhead_ms);
            if t.playing {
                a.play();
            } else if a.is_playing() {
                a.pause();
            }
        }
        // A seek is a transition for parked workers (fresh anchor/keys).
        // Bumped AFTER the resume so pre-seek in-flight renders carry the
        // old generation and are dropped at publish (stale-generation drop).
        // PRA-06: the seek itself supersedes any pending play intent;
        // the bump alone now only retargets, so clear explicitly first.
        self.clear_armed_preroll();
        self.bump_preview_generation();
        // Tripwire on the AUTHORITATIVE session. The legacy sink is a NullSink
        // in this build (no `legacy-audio-sink` feature) and can never arm, so
        // reading it here emitted "did NOT resume the audio sink" on every
        // seek even when the session resumed correctly.
        let (audio_active, audio_is_playing) = self.audio_armed_state();
        if t.playing && audio_active && !audio_is_playing {
            // The initial arm already parked and positioned the session.
            // The clock retries at the live position once PCM is ready;
            // calling the arm helper here would seek and flush a second time.
            let mut buffering = false;
            if let Some(session) = self.audio_session.lock().as_mut() {
                if t.playhead_ms < session.duration_ms() {
                    buffering = !session.audio_ready_at_ms(t.playhead_ms);
                }
            }
            if buffering {
                tracing::debug!(target: "native_preview", playhead_ms = t.playhead_ms,
                    seq = t.sequence, audio_seq = seq,
                    "[NATIVE-PREVIEW][TRANSPORT] seek audio remains parked pending readiness");
            } else {
                tracing::warn!(target: "native_preview", playhead_ms = t.playhead_ms,
                    seq = t.sequence, audio_seq = seq,
                    "[NATIVE-PREVIEW][TRANSPORT] ready audio session did not arm after seek");
            }
        }
        if !t.playing && audio_is_playing {
            tracing::warn!(
                target: "native_preview",
                playhead_ms = t.playhead_ms,
                seq = t.sequence,
                "[NATIVE-PREVIEW][TRANSPORT] paused seek left the audio session armed",
            );
        }
        tracing::info!(
            target: "native_preview",
            "[NATIVE-PREVIEW][TRANSPORT] seek origin={} requested={time_ms}ms landed={}ms playing={} was_playing={} audio_parked={} gen={}",
            origin.unwrap_or("unknown"),
            t.playhead_ms,
            t.playing,
            was_playing,
            !audio_is_playing,
            self.preview_generation.load(Ordering::Acquire),
        );
        t
    }

    /// Frame step: ±1 frame (±1000/fps). A seek, so it pauses.
    ///
    /// Same atomicity contract as [`AppState::transport_seek`]: a step that
    /// interrupts playback parks the audio sink in the same op (previously
    /// the sink was not even re-cursorred here, so stepping while playing
    /// left stale audio running behind the frozen frame).
    pub(crate) fn transport_step_frame(&self, direction: i32) -> TransportState {
        let _transition = self.transport_gate.lock();
        self.bump_audio_transition_seq();
        let upper = content_upper_ms(self);
        let fps = crate::commands::content_frame_rate(self);
        let was_playing = self.playback.lock().transport.playing;
        let t = {
            let mut pb = self.playback.lock();
            pb.step_frame(direction, fps.as_f64(), upper);
            pb.transport
        };
        {
            let mut s = self.store.lock();
            s.dispatch(EditorCommand::SetPlayhead {
                timeMs: t.playhead_ms,
            });
            if was_playing {
                s.dispatch(EditorCommand::SetPlaying { playing: false });
            }
        }
        {
            if let Some(session) = self.audio_session.lock().as_mut() {
                if was_playing {
                    session.pause();
                }
                session.seek_ms(t.playhead_ms);
            }
            let mut a = self.audio.lock();
            if was_playing {
                a.pause();
            }
            a.seek(t.playhead_ms);
        }
        // A step is a transition for parked workers (fresh anchor/keys).
        // PRA-06: stepping supersedes any pending play intent explicitly.
        self.clear_armed_preroll();
        self.bump_preview_generation();
        tracing::info!(
            target: "native_preview",
            "[NATIVE-PREVIEW][TRANSPORT] step dir={direction} landed={}ms gen={}",
            t.playhead_ms,
            self.preview_generation.load(Ordering::Acquire),
        );
        t
    }

    /// Set playback rate, clamped once.
    ///
    /// The **clamped** value goes to both the engine and the Store, because they
    /// used to disagree. The engine received `clamp_playback_rate(rate)` (which
    /// maps NaN to `1.0` via an explicit guard) while the Store received the raw
    /// `rate` and the reducer's `rate.max(0.1).min(4.0)` mapped NaN to `0.1` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â
    /// Rust's `f64::max`/`min` return the *other* operand when one is NaN. One
    /// action therefore produced two different rates, and the UI reads
    /// `playback_rate` from the Store while the clock uses the engine's.
    /// Clamping once here makes them agree by construction rather than by
    /// coincidence. (The reducer is shared contract and is left untouched; the
    /// command simply stops feeding it NaN.)
    pub(crate) fn transport_set_rate(&self, rate: f64) -> TransportState {
        let clamped = clamp_playback_rate(rate);
        let t = {
            let mut pb = self.playback.lock();
            pb.set_rate(clamped);
            pb.transport
        };
        {
            let mut s = self.store.lock();
            s.dispatch(EditorCommand::SetPlaybackRate { rate: clamped });
        }
        // PRA-08-FU1 Phase B: the audio worker converts at the transport
        // rate (worker-side, before the ring) — push the clamped value.
        {
            let mut guard = self.audio_session.lock();
            if let Some(session) = guard.as_mut() {
                session.set_playback_rate(clamped);
            }
        }
        t
    }

    /// Configure mark-in/out loop. Transport-local ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â there is no Store command
    /// for loop, so it is intentionally not mirrored into the project.
    pub(crate) fn transport_set_loop(&self, enabled: bool, in_ms: f64, out_ms: f64) -> TransportState {
        // Read the content bound before taking the playback lock (lock order:
        // store → playback, never the reverse). The engine keeps the
        // configured out-point; the wire snapshot exposes the effective one so
        // the browser fold cannot disagree about where the loop ends.
        let upper = content_upper_ms(self);
        let mut pb = self.playback.lock();
        pb.set_loop(enabled, in_ms, out_ms);
        let mut t = pb.transport;
        t.loop_out_ms = t.loop_out_ms.min(upper.max(0.0));
        t
    }

    /// One manual clock tick (the UI-driven alternative to the clock thread).
    /// Returns the engine's post-tick `playing` flag alongside the transport.
    pub(crate) fn transport_tick(&self, dt_ms: f64) -> (bool, TransportState) {
        let upper = content_upper_ms(self);
        let (playing, t) = {
            let mut pb = self.playback.lock();
            let playing = pb.tick(dt_ms, upper);
            (playing, pb.transport)
        };
        {
            let mut s = self.store.lock();
            s.dispatch(EditorCommand::SetPlayhead {
                timeMs: t.playhead_ms,
            });
            s.dispatch(EditorCommand::SetPlaying { playing });
        }
        (playing, t)
    }

    /// Push an externally-asserted store truth into the native clock so the two
    /// cannot diverge. Rate is clamped once, for the same reason as
    /// [`AppState::transport_set_rate`].
    pub(crate) fn transport_sync_from_store(
        &self,
        playhead_ms: f64,
        playing: bool,
        rate: f64,
    ) -> TransportState {
        let _transition = self.transport_gate.lock();
        let clamped = clamp_playback_rate(rate);
        let t = {
            let mut pb = self.playback.lock();
            pb.sync_from_store(playhead_ms, playing, clamped);
            pb.transport
        };
        {
            let mut s = self.store.lock();
            s.dispatch(EditorCommand::SetPlayhead {
                timeMs: playhead_ms,
            });
            s.dispatch(EditorCommand::SetPlaying { playing });
            s.dispatch(EditorCommand::SetPlaybackRate { rate: clamped });
        }
        // External truth may flip playing (undo/redo/load): wake parked
        // workers so the new state takes effect without polling delay.
        // Bumps the render generation so stale in-flight renders cannot
        // overwrite the newly asserted state.
        // PRA-08-FU1 Phase B: external truth may carry a new rate.
        {
            let mut guard = self.audio_session.lock();
            if let Some(session) = guard.as_mut() {
                session.set_playback_rate(clamped);
            }
        }
        // PRA-06: an asserted truth supersedes any pending play intent —
        // promotion must never resurrect playback the store just denied
        // (or double-play over an asserted playing=true).
        self.clear_armed_preroll();
        self.bump_preview_generation();
        t
    }

    /// Mirror transport-relevant store truth into the playback engine WITHOUT
    /// touching the store (the caller just wrote it). Used by
    /// `octavius_dispatch` for `SetPlayhead` / `SetPlaying` /
    /// `SetPlaybackRate` mirrors so the engine can never keep stale truth
    /// while the content store has moved on.
    ///
    /// Bumps the render generation and wakes parked workers only when the
    /// mirror actually changes transport truth. Scrub drags dispatch mirrors
    /// per pointer move; an unconditional bump would cancel every in-flight
    /// render even when the values are identical.
    pub(crate) fn transport_mirror_engine(&self, playhead_ms: f64, playing: bool, rate: f64) {
        let _transition = self.transport_gate.lock();
        let changed = {
            let mut pb = self.playback.lock();
            let before = pb.transport;
            pb.sync_from_store(playhead_ms, playing, rate);
            let after = pb.transport;
            before.playing != after.playing
                || before.playhead_ms != after.playhead_ms
                || before.playback_rate != after.playback_rate
        };
        if changed {
            // PRA-08-FU1 Phase B: mirrored rate changes reach the worker.
            let rate_now = self.playback.lock().transport.playback_rate;
            {
                let mut guard = self.audio_session.lock();
                if let Some(session) = guard.as_mut() {
                    session.set_playback_rate(rate_now);
                }
            }
            // PRA-06: a mirrored truth change supersedes any pending play
            // intent (the bump alone now only retargets).
            self.clear_armed_preroll();
            self.bump_preview_generation();
        }
    }

    /// Configure the render-preview loop (Phase 9 / GATE 1.4).
    ///
    /// `width`/`height` of `0` mean "follow the sequence canvas at the
    /// preview budget" ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the **same convention**
    /// [`AppState::render_frame_png`] uses, so the two surfaces cannot
    /// disagree about what `0` means. Any other size is clamped into
    /// `[MIN_DIMENSION, MAX_DIMENSION]` here, at the boundary, never deeper: the
    /// render loop allocates `w*h*4` bytes per frame *plus* a PNG, so an
    /// unbounded size is a memory hazard in a hot loop, not a cosmetic issue.
    /// Hardware-adaptive preview resolution budget.
    ///
    /// Discovers host GPU and memory capabilities to select the optimal
    /// resolution budget:
    /// - Explicit override via `OCTAVIUS_PREVIEW_LONGEST_EDGE` or `OCTAVIUS_PREVIEW_BUDGET`.
    /// - Discrete GPU (GTX 1650/1660, RTX 20/30/40 series, Radeon RX with dedicated VRAM)
    ///   with >= 12 GB RAM: 1920px longest edge (1080p full HD crisp native preview).
    /// - Discrete GPU with 8 GB RAM, or Integrated Radeon/Intel graphics with >= 8 GB RAM:
    ///   1280px longest edge (720p HD crisp preview), maintaining 60 fps without memory pressure.
    /// - Low-end / minimal spec fallback: 640px (`PREVIEW_LONGEST_EDGE`).
    pub fn adaptive_preview_longest_edge(&self) -> u32 {
        if let Ok(val) = std::env::var("OCTAVIUS_PREVIEW_LONGEST_EDGE")
            .or_else(|_| std::env::var("OCTAVIUS_PREVIEW_BUDGET"))
        {
            if let Ok(parsed) = val.trim().parse::<u32>() {
                return parsed.clamp(PreviewConfig::MIN_DIMENSION, PreviewConfig::MAX_DIMENSION);
            }
        }

        let gpu_perf = preview_perf::gpu_usage();
        let sys_mem = preview_perf::system_memory();

        let is_discrete = gpu_perf.dedicated_vram_bytes >= 2 * 1024 * 1024 * 1024; // >= 2 GB dedicated VRAM

        let ram_bytes = sys_mem.total_physical_bytes;

        if is_discrete && ram_bytes >= 12 * 1024 * 1024 * 1024 {
            // High tier (e.g. AMD Ryzen + NVIDIA RTX 3050 / GTX 1650 / GTX 1660 + 16 GB RAM):
            // 1080p crisp native preview
            1920
        } else if is_discrete || ram_bytes >= 8 * 1024 * 1024 * 1024 {
            // Mid tier (e.g. 8 GB RAM setups or integrated Radeon Graphics):
            // 720p HD crisp preview
            1280
        } else {
            // Baseline default
            PREVIEW_LONGEST_EDGE
        }
    }

    /// Legacy/default entry point. Internal callers and older frontends keep
    /// the historical RGBA8 fast path; the typed command uses the explicit
    /// [`Self::preview_configure_with_profile`] spelling.
    pub(crate) fn preview_configure(&self, enabled: bool, width: u32, height: u32) -> PreviewConfig {
        self.preview_configure_with_profile(
            enabled,
            width,
            height,
            ner_protocol::rendering_profile::RenderingProfile::Rgba8Fast,
        )
    }

    /// Configure the render-preview loop with an authoritative rendering
    /// profile. The profile is mirrored into the paused one-shot context and
    /// the precision-aware frame cache in the same state transition, so a
    /// later still cannot silently reuse RGBA8 pixels for an FP16 session (or
    /// the reverse).
    pub(crate) fn preview_configure_with_profile(
        &self,
        enabled: bool,
        width: u32,
        height: u32,
        rendering_profile: ner_protocol::rendering_profile::RenderingProfile,
    ) -> PreviewConfig {
        let (w, h) = if width == 0 || height == 0 {            let geometry = {
                let s = self.store.lock();
                let (canvas_width, canvas_height) = select_canvas(&s.project);
                SequenceGeometry::new(
                    s.project.root_sequence_id.clone(),
                    canvas_width,
                    canvas_height,
                    select_fps(&s.project),
                )
            };
            let max_edge = self.adaptive_preview_longest_edge();
            let settings = PreviewSettings::new(PreviewQuality::Full, max_edge);
            let (w, h) = preview_size(&geometry, &settings);
            tracing::debug!(
                target: "native_preview",
                sequence_id = geometry.sequence_id(),
                fps = geometry.fps(),
                width = w,
                height = h,
                "preview.configure",
            );
            (w, h)
        } else {
            PreviewConfig::clamp_dimensions(width, height)
        };
        // TEST-ONLY transport override. The transport size is normally
        // display-driven (monitor CSS box × zoom × dpr, then the quality cap),
        // which makes it impossible to exercise a 1080p transport from a
        // harness on a small window. This lever replaces the REQUESTED size
        // only — aspect preserved, the same clamp applied — so every
        // downstream stage (decode edge, raster, readback) sees a genuine
        // 1920-wide request rather than a faked measurement.
        let (w, h) = match forced_transport_size(w, h) {
            Some((fw, fh)) => {
                static REPORTED: std::sync::atomic::AtomicU32 =
                    std::sync::atomic::AtomicU32::new(0);
                let key = fw << 16 | fh;
                if REPORTED.swap(key, std::sync::atomic::Ordering::Relaxed) != key {
                    tracing::warn!(
                        target: "native_preview",
                        requested_w = w,
                        requested_h = h,
                        forced_w = fw,
                        forced_h = fh,
                        "OCTAVIUS_PREVIEW_TRANSPORT_EDGE is overriding the transport size (test lever)"
                    );
                }
                (fw, fh)
            }
            None => (w, h),
        };
        let cfg = PreviewConfig {
            enabled,
            width: w,
            height: h,
            rendering_profile,
        };
        let _publish_gate = self.publish_gate.lock();
        *self.preview.lock() = cfg;
        // Retire pipelines and payloads that belong to the previous working
        // format. `set_rendering_profile` is a no-op when unchanged, and
        // `set_profile` clears the cache only on a real profile change.
        self.paused_preview_context
            .lock()
            .set_rendering_profile(rendering_profile);
        self.frame_cache.lock().set_profile(rendering_profile);
        // Enabling/disabling changes the render worker's run condition:
        // wake it so the transition applies without polling delay. A profile
        // change also retires the live worker's GPU pipelines; its next tick
        // observes the new `PreviewConfig` and rebuilds them.
        self.bump_preview_generation_locked();
        drop(_publish_gate);
        // Enabling preview is explicit user intent to render: make sure the
        // GPU is warming (no-op when already warm or CPU-forced) so the
        // first Play does not pay cold acquisition on its critical path.
        if enabled {
            self.kick_gpu_warm();
        }
        cfg
    }
}


/// The test-only transport override, if this launch is entitled to it.
///
/// Three conditions, all required, mirroring `OCTAVIUS_PREVIEW_CONVERT` and
/// `OCTAVIUS_FORCE_PRESSURE_TIER`:
///
/// 1. `cfg!(debug_assertions)` — a release build cannot honour it at all;
/// 2. `OCTAVIUS_ALLOW_TEST_LEVERS=1` — a second key, so a stray environment
///    variable inherited from a shell cannot silently change what is measured;
/// 3. `OCTAVIUS_PREVIEW_TRANSPORT_EDGE` — either `<edge>` (longest edge, aspect
///    preserved from the natural request) or `<w>x<h>` (exact).
///
/// The exact form exists because the display-driven request is rounded from a
/// CSS box and is rarely a clean ratio: a 486x272 box scaled to a 1920 edge
/// yields 1920x1075, which is a legitimate size but not the 1920x1080 the
/// acceptance criterion names. Asking for `1920x1080` removes that ambiguity
/// instead of letting rounding decide what was "verified".
///
/// Unset is the normal case and returns `None`, leaving the display-driven
/// size untouched.
fn forced_transport_size(w: u32, h: u32) -> Option<(u32, u32)> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let allowed = std::env::var("OCTAVIUS_ALLOW_TEST_LEVERS")
        .map(|value| value.trim() == "1")
        .unwrap_or(false);
    if !allowed {
        return None;
    }
    let raw = std::env::var("OCTAVIUS_PREVIEW_TRANSPORT_EDGE").ok()?;
    let raw = raw.trim().to_ascii_lowercase();
    if raw.is_empty() {
        return None;
    }

    if let Some((lhs, rhs)) = raw.split_once('x') {
        let fw: u32 = lhs.trim().parse().ok()?;
        let fh: u32 = rhs.trim().parse().ok()?;
        if fw == 0 || fh == 0 {
            return None;
        }
        return Some(PreviewConfig::clamp_dimensions(fw, fh));
    }

    let edge: u32 = raw.parse().ok()?;
    if edge < PreviewConfig::MIN_DIMENSION {
        return None;
    }
    Some(scale_to_edge(w, h, edge.min(PreviewConfig::MAX_DIMENSION)))
}

/// Scale `(w, h)` so its longest edge is `edge`, preserving aspect ratio.
///
/// The transport size must keep the canvas aspect: Rust clamps each axis
/// independently, so an unscaled override would distort the frame. Both
/// results are clamped through the same boundary the normal path uses.
fn scale_to_edge(w: u32, h: u32, edge: u32) -> (u32, u32) {
    let long = w.max(h).max(1);
    if long == edge {
        return PreviewConfig::clamp_dimensions(w, h);
    }
    let k = f64::from(edge) / f64::from(long);
    let fw = ((f64::from(w) * k).round() as u32).max(PreviewConfig::MIN_DIMENSION);
    let fh = ((f64::from(h) * k).round() as u32).max(PreviewConfig::MIN_DIMENSION);
    PreviewConfig::clamp_dimensions(fw, fh)
}

#[cfg(test)]
mod transport_edge_tests {
    //! Deterministic coverage for the test-only transport override's geometry.
    //!
    //! `scale_to_edge` is a pure function of its arguments, so the guarantee it
    //! has to keep — aspect preserved, longest edge exactly the requested one —
    //! is provable without a window, a GPU, or a decoder.

    use super::*;

    #[test]
    fn scaling_preserves_aspect_and_lands_on_the_requested_edge() {
        assert_eq!(scale_to_edge(960, 540, 1920), (1920, 1080));
        // A portrait canvas keeps its shape rather than being forced landscape.
        assert_eq!(scale_to_edge(360, 640, 1920), (1080, 1920));
        // 1:1 stays 1:1.
        assert_eq!(scale_to_edge(400, 400, 1280), (1280, 1280));
    }

    #[test]
    fn a_display_box_that_is_not_sixteen_by_nine_keeps_its_own_aspect() {
        // 486x272 is the measured monitor box on this host: 1.787, not 1.778.
        // Scaling it to a 1920 edge therefore yields 1920x1075, NOT 1920x1080.
        // This is the reason the exact `<w>x<h>` form of the lever exists —
        // edge scaling cannot invent a ratio the source does not have.
        let (w, h) = scale_to_edge(486, 272, 1920);
        assert_eq!(w, 1920);
        assert!(
            (h as i32 - 1075).abs() <= 1,
            "expected ~1075 (aspect preserved), got {h}"
        );
    }

    #[test]
    fn a_request_already_at_the_edge_is_returned_unchanged() {
        assert_eq!(scale_to_edge(1920, 1080, 1920), (1920, 1080));
        assert_eq!(scale_to_edge(960, 540, 1920), (1920, 1080));
    }

    #[test]
    fn a_degenerate_request_still_lands_inside_the_renderable_range() {
        // A zero axis must not produce a zero dimension: the transport is
        // clamped to the same floor the command boundary applies.
        let (w, h) = scale_to_edge(0, 0, 1920);
        assert!(w >= PreviewConfig::MIN_DIMENSION);
        assert!(h >= PreviewConfig::MIN_DIMENSION);
    }

    #[test]
    fn the_override_never_escapes_the_renderable_range() {
        // Downward too: an edge below the floor is clamped, not honoured.
        let (w, h) = scale_to_edge(1920, 1080, 4);
        assert!(w >= PreviewConfig::MIN_DIMENSION);
        assert!(h >= PreviewConfig::MIN_DIMENSION);
    }
}
