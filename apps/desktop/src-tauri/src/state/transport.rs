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

impl AppState {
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
    pub(crate) fn transport_play(&self) -> TransportState {
        let upper = content_upper_ms(self);
        if upper <= 0.0 {
            tracing::warn!(
                target: "native_preview",
                upper_ms = upper,
                native_clip_count = self.store.lock().project.clips.len(),
                "[NATIVE-PREVIEW][TRANSPORT] play-rejected-empty-timeline",
            );
            return self.playback.lock().transport;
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
                    return current;
                }
            }
        }
        // PR2 preroll: when the native preview is enabled, play starts from a
        // RENDERED frame instead of racing the pipeline. The arm below does
        // everything play previously did EXCEPT anchor the engine, dispatch
        // `SetPlaying`, and start the audio device: those happen when the
        // playback clock promotes the armed request (frame published into the
        // delivery ring under the armed identity) or when the 500 ms
        // forced-start fallback fires. With preview disabled the old
        // synchronous behavior is kept verbatim — the transport contract the
        // IPC tests pin only changes where preroll is meaningfully engaged.
        if !self.preview.lock().enabled {
            return self.transport_play_prepared(upper);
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
        self.playback.lock().transport
    }

    /// The POST-preroll (or preview-disabled) play: anchor the engine, mirror
    /// both transport facts into the store, and start the audio device. This
    /// is the historical body of `transport_play`, promoted behind preroll so
    /// both call sites produce identical transport/audio/store truth.
    pub(crate) fn transport_play_prepared(&self, upper: f64) -> TransportState {
        let t = {
            let mut pb = self.playback.lock();
            pb.play(upper);
            pb.transport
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
                session.seek_ms(t.playhead_ms);
                session.play();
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
        let t = {
            let mut pb = self.playback.lock();
            pb.pause();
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
            session.pause();
        }
        self.audio.lock().pause();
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
                session.pause();
                session.seek_ms(0.0);
            }
            let mut a = self.audio.lock();
            a.pause();
            a.seek(0.0);
        }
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
            if let Some(session) = self.audio_session.lock().as_mut() {
                session.seek_ms(t.playhead_ms);
                if was_playing {
                    session.play();
                } else if session.is_playing() {
                    session.pause();
                }
            }
            let mut a = self.audio.lock();
            // Resync audio to the landed position and preserve the
            // pre-seek playing state.
            a.seek(t.playhead_ms);
            if was_playing {
                a.play();
            } else if a.is_playing() {
                a.pause();
            }
        }
        // A seek is a transition for parked workers (fresh anchor/keys).
        // Bumped AFTER the resume so pre-seek in-flight renders carry the
        // old generation and are dropped at publish (stale-generation drop).
        self.bump_preview_generation();
        // Tripwire: a seek that was supposed to resume must say so if audio
        // did not arm; a paused seek must say so if the sink stayed armed.
        let audio_is_playing = self.audio.lock().is_playing();
        if was_playing && !audio_is_playing {
            tracing::warn!(
                target: "native_preview",
                playhead_ms = t.playhead_ms,
                seq = t.sequence,
                "[NATIVE-PREVIEW][TRANSPORT] seek-while-playing did NOT resume the audio sink",
            );
        }
        if !was_playing && audio_is_playing {
            tracing::warn!(
                target: "native_preview",
                playhead_ms = t.playhead_ms,
                seq = t.sequence,
                "[NATIVE-PREVIEW][TRANSPORT] paused seek left the audio sink armed",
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
        t
    }

    /// Configure mark-in/out loop. Transport-local ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â there is no Store command
    /// for loop, so it is intentionally not mirrored into the project.
    pub(crate) fn transport_set_loop(&self, enabled: bool, in_ms: f64, out_ms: f64) -> TransportState {
        let mut pb = self.playback.lock();
        pb.set_loop(enabled, in_ms, out_ms);
        pb.transport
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

    pub(crate) fn preview_configure(&self, enabled: bool, width: u32, height: u32) -> PreviewConfig {
        let (w, h) = if width == 0 || height == 0 {
            let geometry = {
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
        let cfg = PreviewConfig {
            enabled,
            width: w,
            height: h,
        };
        *self.preview.lock() = cfg;
        // Enabling/disabling changes the render worker's run condition:
        // wake it so the transition applies without polling delay.
        self.bump_preview_generation();
        // Enabling preview is explicit user intent to render: make sure the
        // GPU is warming (no-op when already warm or CPU-forced) so the
        // first Play does not pay cold acquisition on its critical path.
        if enabled {
            self.kick_gpu_warm();
        }
        cfg
    }
}

