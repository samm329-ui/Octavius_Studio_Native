//! Playback transport — port of `live-playhead.ts` + `media-playhead.ts` +
//! `scene/preview-transport.tsx` + `engine/capability-map.ts` transport rows.
//!
//! Source-derived rules:
//! - STOP = `setPlaying(false) + setPlayhead(0) + seekPlayer(0)`.
//! - scrub/seek pauses (`use-timeline-events.ts` SEEK → `setPlaying(false)`).
//! - end of content pauses (Remotion `<Player loop={false}>` parity).
//! - `SET_PLAYBACK_RATE` clamps to `[0.1, 4]` (engine-core reducer rule).
//! - frame step = `±1000/fps` (`preview-transport.tsx` step back/forward +
//!   `Math.floor((t / 1000) * fps)` frame mapping).
//! - mark-in/out loop wrap (existing `advance` behavior).
//!
//! Monotonic playback anchor (preview-pipeline fix)
//! -----------------------------------------------
//! Before this change the clock advanced the playhead by per-tick `dt`:
//!     playhead_ms += dt
//! which made timer jitter visible as the playhead stepping in irregular
//! chunks. The fix is to treat playback time as an *absolute* function of a
//! monotonic clock:
//!     current_playhead_ms =
//!         anchor_playhead_ms
//!       + (Instant::now() - anchor_instant).as_secs_f64() * 1000.0 * rate
//!
//! The clock thread now wakes up at whatever cadence it likes (16 ms, 120 ms,
//! 4 ms) and the playhead remains continuous. The visible motion on screen
//! depends on the *frontend's* sampling rate, not on the clock's wake cadence.
//!
//! `tick(dt_ms)` keeps its old semantics for the test suite (manual advance +
//! pause-at-end), but while `playing` it also re-anchors so callers can read
//! `current_playhead_ms()` and get a value consistent with the manual advance.
//!
//! The desktop layer mirrors it into the `Store` via `SET_PLAYHEAD` (history-
//! excluded, like the TS ~10Hz store throttle but lossless natively).

/// Clamp matching the `SET_PLAYBACK_RATE` reducer rule.
pub fn clamp_playback_rate(rate: f64) -> f64 {
    if rate.is_nan() {
        return 1.0;
    }
    rate.max(0.1).min(4.0)
}

/// TS play/pause/loop transport state.
///
/// `sequence` is a monotonic transition counter. Every command that changes
/// transport truth bumps it, so an older asynchronous response can never
/// overwrite a newer transition on the UI side.
/// `anchor_playhead_ms` + `anchor_instant` form a (playhead, wall-clock) pair:
/// `current_playhead = anchor + (now - anchor_instant) * rate`. The pair is
/// refreshed by [`PlaybackEngine::play`], [`PlaybackEngine::tick`],
/// [`PlaybackEngine::seek`], [`PlaybackEngine::step_frame`] and
/// [`PlaybackEngine::sync_from_store`], and cleared by
/// [`PlaybackEngine::pause`] and [`PlaybackEngine::stop`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransportState {
    pub sequence: u64,
    pub playing: bool,
    pub playhead_ms: f64,
    pub playback_rate: f64,
    pub loop_enabled: bool,
    pub loop_in_ms: f64,
    pub loop_out_ms: f64,
    /// Playhead position at `anchor_instant`. Together with `anchor_instant`,
    /// this anchors the monotonic playback time used by [`PlaybackEngine::current_playhead_ms`].
    pub anchor_playhead_ms: f64,
    /// Monotonic instant at which `anchor_playhead_ms` was captured. `None`
    /// when paused / stopped / never played — in that case
    /// [`PlaybackEngine::current_playhead_ms`] falls back to `playhead_ms`.
    pub anchor_instant: Option<std::time::Instant>,
}

impl Default for TransportState {
    fn default() -> Self {
        Self {
            sequence: 0,
            playing: false,
            playhead_ms: 0.0,
            playback_rate: 1.0,
            loop_enabled: false,
            loop_in_ms: 0.0,
            loop_out_ms: 0.0,
            anchor_playhead_ms: 0.0,
            anchor_instant: None,
        }
    }
}

/// Native playback engine (frame production via ner-evaluation in N5).
#[derive(Debug, Default)]
pub struct PlaybackEngine {
    pub transport: TransportState,
}

impl PlaybackEngine {
    pub fn new() -> Self {
        Self::default()
    }

    /// Capture the monotonic-time anchor at the current `playhead_ms`.
    ///
    /// Called by every playhead-mutating API so that
    /// [`Self::current_playhead_ms`] returns a value consistent with what the
    /// mutation wrote.
    fn reanchor(&mut self) {
        self.transport.anchor_playhead_ms = self.transport.playhead_ms;
        self.transport.anchor_instant = Some(std::time::Instant::now());
    }

    fn bump_transition(&mut self) {
        self.transport.sequence = self.transport.sequence.wrapping_add(1);
    }

    /// True when a usable mark-in/out range is armed (`out > in`).
    ///
    /// This is the ONE owner of the loop predicate. The anchor sampler, the
    /// legacy manual `tick`, and the desktop clock's end detection all consult
    /// it, so the two position models can never disagree about whether
    /// playback is looping. Previously the anchor model ignored loop entirely
    /// while `tick` honoured it — the defect that made mark-in/out a no-op on
    /// the live desktop clock.
    pub fn is_looping(&self) -> bool {
        self.is_looping_within(f64::MAX)
    }

    /// The loop out-point clamped into the current content: a loop cannot
    /// extend past the end of the timeline, so the content end is the
    /// effective bound. Derived, not written back — the configured out-point
    /// survives a temporary content shrink.
    fn effective_loop_out(&self, upper_ms: f64) -> f64 {
        self.transport.loop_out_ms.min(upper_ms.max(0.0))
    }

    /// True when a usable loop exists after clamping `out` into content.
    ///
    /// This is the runtime predicate every position model uses: an out-point
    /// beyond the content end is shortened to that end (wrap, not freeze), and
    /// an in-point at/past the end has no usable span (park at the end).
    pub fn is_looping_within(&self, upper_ms: f64) -> bool {
        self.transport.loop_enabled && self.effective_loop_out(upper_ms) > self.transport.loop_in_ms
    }

    /// Effective loop span (`out − in`, out clamped into content) — the
    /// distance video position jumps backward at a wrap. The desktop
    /// clock's A/V reconciliation uses it to recognise a wrap (audio
    /// position suddenly a span ahead of wrapped video) and reseek the
    /// audio session to the wrapped position (PRA-08).
    pub fn effective_loop_span_ms(&self, upper_ms: f64) -> f64 {
        (self.effective_loop_out(upper_ms) - self.transport.loop_in_ms).max(0.0)
    }

    /// Fold a raw (unwrapped) position into the armed loop, clamped to content.
    ///
    /// Overshoot is preserved exactly like the legacy `advance`: the first
    /// position past `out` maps to `in + (raw - out)`, so no frame is skipped
    /// or repeated across the boundary. A no-op when no usable loop is armed.
    fn loop_wrap(&self, raw: f64, upper_ms: f64) -> f64 {
        if !self.is_looping_within(upper_ms) {
            return raw;
        }
        let out = self.effective_loop_out(upper_ms);
        if raw < out {
            return raw;
        }
        let span = out - self.transport.loop_in_ms;
        self.transport.loop_in_ms + (raw - out) % span
    }

    /// Advance clock by dt; applies the loop fold and the effective content
    /// bound.
    ///
    /// `upper_ms` is the same bound `tick`, the sampler, and the desktop clock
    /// use: a loop beyond the content end is shortened to it, and a
    /// non-looping advance cannot run past it (the tick then parks at the end).
    pub fn advance(&mut self, dt_ms: f64, upper_ms: f64) {
        if !self.transport.playing {
            return;
        }
        let next = self.transport.playhead_ms + dt_ms * self.transport.playback_rate;
        let upper = upper_ms.max(0.0);
        self.transport.playhead_ms = if self.is_looping_within(upper) {
            self.loop_wrap(next, upper).max(0.0)
        } else {
            next.max(0.0).min(upper)
        };
    }

    /// SET_PLAYING(true). Restart from 0 when parked at/past the end, so
    /// play-after-end replays instead of sitting paused at the boundary.
    pub fn play(&mut self, upper_ms: f64) {
        if self.is_looping_within(upper_ms) {
            if self.transport.playhead_ms < self.transport.loop_in_ms
                || self.transport.playhead_ms >= self.transport.loop_out_ms
            {
                self.transport.playhead_ms = self.transport.loop_in_ms;
            }
        } else if self.transport.playhead_ms >= upper_ms {
            self.transport.playhead_ms = 0.0;
        }
        self.transport.playing = true;
        // Anchor at "this instant, the playhead is where the legacy field
        // says it is". The clock thread reads this to derive the continuous
        // playback position via `current_playhead_ms`.
        self.reanchor();
        self.bump_transition();
    }

    /// SET_PLAYING(false). Freezes the continuous position into `playhead_ms`
    /// before clearing the anchor, so pause cannot fall back to a stale
    /// pre-play position. Every pause is also a new transport transition.
    pub fn pause(&mut self, upper_ms: f64) {
        // Freeze the position the user is actually looking at: while a loop
        // is armed that is the wrapped position, not the runaway raw anchor
        // (which would make the playhead jump to the content end on pause).
        // A redundant pause must not move a position that is already frozen.
        if self.transport.playing {
            let upper = upper_ms.max(0.0);
            self.transport.playhead_ms = self
                .loop_wrap(self.current_raw_playhead_ms(), upper)
                .max(0.0)
                .min(upper);
        }
        self.transport.playing = false;
        self.transport.anchor_playhead_ms = self.transport.playhead_ms;
        self.transport.anchor_instant = None;
        self.bump_transition();
    }

    /// STOP: pause + return to 0 (capability-map transport row).
    pub fn stop(&mut self) {
        self.transport.playing = false;
        self.transport.playhead_ms = 0.0;
        self.transport.anchor_instant = None;
        self.transport.anchor_playhead_ms = 0.0;
        self.bump_transition();
    }

    /// Scrub/seek: clamp into content and pause (TS SEEK pauses playback).
    pub fn seek(&mut self, time_ms: f64, upper_ms: f64) {
        self.transport.playing = false;
        self.transport.playhead_ms = time_ms.max(0.0).min(upper_ms.max(0.0));
        // A paused engine has no anchor — `current_playhead_ms` returns the
        // clamped `playhead_ms` directly. The next `play()` re-anchors.
        self.transport.anchor_playhead_ms = self.transport.playhead_ms;
        self.transport.anchor_instant = None;
        self.bump_transition();
    }

    /// Frame step (`preview-transport.tsx` step back/forward). A step is a
    /// seek, so it pauses like every other user scrub.
    pub fn step_frame(&mut self, direction: i32, fps: f64, upper_ms: f64) {
        let step = 1000.0 / fps.max(1e-6);
        self.seek(
            self.transport.playhead_ms + direction as f64 * step,
            upper_ms,
        );
    }

    /// Pause exactly at the content end. Used by both manual ticks and the
    /// desktop clock thread so automatic end-of-content transitions carry the
    /// same sequence and frozen playhead as command-driven pauses.
    pub fn pause_at_end(&mut self, upper_ms: f64) {
        self.transport.playhead_ms = upper_ms.max(0.0);
        self.transport.playing = false;
        self.transport.anchor_instant = None;
        self.transport.anchor_playhead_ms = self.transport.playhead_ms;
        self.bump_transition();
    }

    /// Set playback rate. The clamped value is the transport truth, and the
    /// change is a sequenced transition so command responses cannot arrive
    /// out of order relative to anchor events.
    pub fn set_rate(&mut self, rate: f64) {
        self.transport.playback_rate = clamp_playback_rate(rate);
        self.bump_transition();
    }

    /// Set mark-in/out loop bounds. Transport-local state, but still a
    /// sequenced transition for the UI ordering contract.
    pub fn set_loop(&mut self, enabled: bool, in_ms: f64, out_ms: f64) {
        self.transport.loop_enabled = enabled;
        self.transport.loop_in_ms = in_ms.max(0.0);
        self.transport.loop_out_ms = out_ms.max(0.0);
        self.bump_transition();
    }

    /// One clock tick: advance, then pause exactly at the content end when
    /// not looping (Remotion `loop={false}` parity). Returns true while
    /// playing after the tick.
    ///
    /// On every tick that keeps `playing = true` the anchor is refreshed, so
    /// the legacy field and `current_playhead_ms` agree. On the tick that
    /// pauses at content end the anchor is dropped (mirrors `pause()`).
    pub fn tick(&mut self, dt_ms: f64, upper_ms: f64) -> bool {
        if !self.transport.playing {
            return false;
        }
        self.advance(dt_ms, upper_ms);
        if !self.is_looping_within(upper_ms) && self.transport.playhead_ms >= upper_ms {
            self.pause_at_end(upper_ms);
            return false;
        }
        self.reanchor();
        true
    }

    /// Mirror the engine store truth (SET_PLAYING / SET_PLAYHEAD /
    /// SET_PLAYBACK_RATE writes from any other surface) into the clock.
    pub fn sync_from_store(&mut self, playhead_ms: f64, playing: bool, rate: f64) {
        self.transport.playhead_ms = playhead_ms.max(0.0);
        self.transport.playing = playing;
        self.transport.playback_rate = clamp_playback_rate(rate);
        if playing {
            // The store is asserting playback — anchor so the next tick
            // reads a continuous position rather than jumping to the legacy
            // value.
            self.reanchor();
        } else {
            self.transport.anchor_instant = None;
            self.transport.anchor_playhead_ms = self.transport.playhead_ms;
        }
        self.bump_transition();
    }

    /// The monotonic-time playback position.
    ///
    /// While `playing` and `anchor_instant.is_some()`, this is the linear
    /// function `anchor + (now - anchor) * rate` — a continuous value that
    /// the clock thread can sample at any cadence without stepping. While
    /// paused/stopped, it falls back to the frozen `playhead_ms`.
    ///
    /// `upper_ms` is applied identically to [`Self::tick`]: while a usable loop
    /// is armed the raw anchor is wrapped at the out point (see
    /// [`Self::loop_wrap`]) and then clamped to `[0, upper_ms]`. The clock
    /// thread can therefore sample a looping transport and never see the
    /// playhead run to the content end.
    pub fn current_playhead_ms(&self, upper_ms: f64) -> f64 {
        let raw = self.current_raw_playhead_ms();
        // The fold only applies while advancing. A paused transport keeps the
        // frozen position (which `pause` already froze in wrapped space), so a
        // seek to a position outside the loop does not silently jump on read.
        let positioned = if self.transport.playing {
            self.loop_wrap(raw, upper_ms)
        } else {
            raw
        };
        positioned.max(0.0).min(upper_ms.max(0.0))
    }

    /// Hold a playing transport at its current position without changing the
    /// playing flag. Used while the audio session has not prepared the target
    /// window: video must not advance ahead of audio and then be "corrected"
    /// several seconds later. Repeated calls pin the same position; dropping
    /// the hold simply lets the anchor advance again.
    pub fn hold_playhead_at(&mut self, time_ms: f64) {
        if !self.transport.playing {
            return;
        }
        let time_ms = time_ms.max(0.0);
        self.transport.playhead_ms = time_ms;
        self.transport.anchor_playhead_ms = time_ms;
        self.transport.anchor_instant = Some(std::time::Instant::now());
    }

    /// Trim the running clock without starting a new transport transition.
    /// Audio callbacks advance in blocks and need a deadband. Limit the
    /// correction to a fraction of the 8 ms video clock sample period.
    pub fn trim_audio_drift(&mut self, drift_ms: f64) {
        if drift_ms.abs() > 15.0 {
            self.transport.anchor_playhead_ms += drift_ms.clamp(-0.5, 0.5);
        }
    }

    fn current_raw_playhead_ms(&self) -> f64 {
        match (self.transport.playing, self.transport.anchor_instant) {
            (true, Some(instant)) => {
                let elapsed_ms = instant.elapsed().as_secs_f64() * 1000.0;
                self.transport.anchor_playhead_ms + elapsed_ms * self.transport.playback_rate
            }
            _ => self.transport.playhead_ms,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_clock_trim_is_bounded_and_keeps_the_running_transition() {
        let mut engine = PlaybackEngine::new();
        engine.seek(4_000.0, 10_000.0);
        engine.play(10_000.0);
        let original = engine.transport;

        engine.trim_audio_drift(12.0);
        assert_eq!(engine.transport.anchor_playhead_ms, 4_000.0);
        engine.trim_audio_drift(-100.0);

        assert_eq!(engine.transport.anchor_playhead_ms, 3_999.5);
        assert_eq!(engine.transport.sequence, original.sequence);
        assert_eq!(engine.transport.anchor_instant, original.anchor_instant);
        assert!(engine.transport.playing);
    }
    #[test]
    fn a_held_transport_stays_playing_at_the_pinned_position() {
        let mut engine = PlaybackEngine::new();
        engine.seek(4_000.0, 10_000.0);
        engine.play(10_000.0);
        let sequence = engine.transport.sequence;

        engine.hold_playhead_at(4_500.0);
        assert!(engine.transport.playing);
        assert_eq!(engine.transport.sequence, sequence);
        assert_eq!(engine.transport.anchor_playhead_ms, 4_500.0);
        assert!((engine.current_playhead_ms(10_000.0) - 4_500.0).abs() < 1.0);

        // Clearing the hold is just ceasing to pin: the .holding flag stays
        // true (the play event was already emitted), and the clock resumes.
        engine.hold_playhead_at(4_600.0);
        assert!((engine.current_playhead_ms(10_000.0) - 4_600.0).abs() < 1.0);
    }

    #[test]
    fn transport_stop_seek_step_and_pause_at_end() {
        let mut e = PlaybackEngine::new();
        assert_eq!(e.transport.sequence, 0);
        // play → tick advances
        e.play(3000.0);
        assert_eq!(e.transport.sequence, 1);
        assert!(e.tick(500.0, 3000.0));
        assert_eq!(e.transport.sequence, 1);
        assert_eq!(e.transport.playhead_ms, 500.0);
        // pause freezes the clock
        e.pause(3000.0);
        assert_eq!(e.transport.sequence, 2);
        assert!(!e.tick(500.0, 3000.0));
        assert!(
            (e.transport.playhead_ms - 500.0).abs() < 5.0,
            "pause must freeze near the ticked position, got {}",
            e.transport.playhead_ms
        );
        // seek clamps + pauses
        e.play(3000.0);
        e.seek(9999.0, 3000.0);
        assert!(!e.transport.playing);
        assert_eq!(e.transport.playhead_ms, 3000.0);
        e.seek(-50.0, 3000.0);
        assert_eq!(e.transport.playhead_ms, 0.0);
        // frame step = ±1000/fps
        e.step_frame(1, 30.0, 3000.0);
        assert!((e.transport.playhead_ms - 1000.0 / 30.0).abs() < 1e-9);
        e.step_frame(-1, 30.0, 3000.0);
        assert_eq!(e.transport.playhead_ms, 0.0);
        // stop = pause + return to 0
        e.play(3000.0);
        e.tick(100.0, 3000.0);
        e.stop();
        assert!(!e.transport.playing);
        assert_eq!(e.transport.playhead_ms, 0.0);
        // reaching the end pauses exactly at the boundary
        e.play(3000.0);
        e.transport.playhead_ms = 2900.0;
        assert!(!e.tick(200.0, 3000.0));
        assert!(!e.transport.playing);
        assert_eq!(e.transport.playhead_ms, 3000.0);
        // play-after-end restarts from 0
        e.play(3000.0);
        assert!(e.transport.playing);
        assert_eq!(e.transport.playhead_ms, 0.0);
        // rate clamp mirrors the SET_PLAYBACK_RATE reducer rule
        e.sync_from_store(100.0, true, 99.0);
        assert_eq!(e.transport.playback_rate, 4.0);
        assert_eq!(e.transport.playhead_ms, 100.0);
    }

    #[test]
    fn pause_commits_wall_clock_position_before_freezing() {
        let mut e = PlaybackEngine::new();
        e.play(10_000.0);
        std::thread::sleep(std::time::Duration::from_millis(20));
        let expected = e.current_playhead_ms(10_000.0);
        e.pause(10_000.0);
        assert!(!e.transport.playing);
        assert!(
            (e.transport.playhead_ms - expected).abs() < 5.0,
            "pause must freeze {expected}, got {}",
            e.transport.playhead_ms
        );
        assert_eq!(e.current_playhead_ms(10_000.0), e.transport.playhead_ms);
    }

    #[test]
    fn transport_transitions_carry_monotonic_sequences() {
        let mut e = PlaybackEngine::new();
        e.play(10_000.0);
        let play_sequence = e.transport.sequence;
        e.tick(100.0, 10_000.0);
        assert_eq!(e.transport.sequence, play_sequence);
        e.set_rate(2.0);
        e.set_loop(true, 0.0, 1000.0);
        e.seek(500.0, 10_000.0);
        e.stop();
        assert!(
            e.transport.sequence >= play_sequence + 4,
            "rate, loop, seek, and stop must each advance the sequence"
        );
        e.set_loop(false, 0.0, 1000.0);
        e.play(10_000.0);
        let before_end = e.transport.sequence;
        e.transport.playhead_ms = 9900.0;
        assert!(!e.tick(200.0, 10_000.0));
        assert_eq!(e.transport.sequence, before_end + 1);
    }

    #[test]
    fn loop_clamps_like_ts_mark_in_out() {
        let mut e = PlaybackEngine::new();
        e.transport.playing = true;
        e.transport.loop_enabled = true;
        e.transport.loop_in_ms = 0.0;
        e.transport.loop_out_ms = 1000.0;
        e.transport.playhead_ms = 900.0;
        e.advance(200.0, 10_000.0);
        assert!(e.transport.playhead_ms < 1000.0);
    }

    #[test]
    fn loop_wrap_preserves_overshoot_like_advance() {
        // 900 + 300 = 1200 → out 1000, in 0, span 1000 → 200 (not 0).
        let mut e = PlaybackEngine::new();
        e.transport.playing = true;
        e.transport.loop_enabled = true;
        e.transport.loop_in_ms = 0.0;
        e.transport.loop_out_ms = 1000.0;
        e.transport.playhead_ms = 900.0;
        e.advance(300.0, 10_000.0);
        assert!(
            (e.transport.playhead_ms - 200.0).abs() < 1e-9,
            "wrap must preserve overshoot, got {}",
            e.transport.playhead_ms
        );

        // Exact out point: landing on `out` maps to `in` (0), not `out`.
        let mut e = PlaybackEngine::new();
        e.transport.playing = true;
        e.transport.loop_enabled = true;
        e.transport.loop_in_ms = 0.0;
        e.transport.loop_out_ms = 1000.0;
        e.transport.playhead_ms = 900.0;
        e.advance(100.0, 10_000.0);
        assert!(
            e.transport.playhead_ms.abs() < 1e-9,
            "landing exactly on out must wrap to in, got {}",
            e.transport.playhead_ms
        );
    }

    #[test]
    fn anchor_sample_wraps_into_the_armed_loop() {
        // The live desktop clock samples `current_playhead_ms`, not `advance`.
        // Before the fix that function clamped to [0, upper] and never wrapped,
        // so a 600→1600 mark ran to the content end and paused.
        let mut e = PlaybackEngine::new();
        e.set_loop(true, 0.0, 1000.0);
        e.transport.playing = true;
        e.transport.anchor_playhead_ms = 1500.0;
        e.transport.anchor_instant = Some(std::time::Instant::now());
        e.transport.playhead_ms = 1500.0;
        let p = e.current_playhead_ms(2000.0);
        assert!(
            (0.0..1000.0).contains(&p),
            "anchor sample must wrap into [in,out), got {p}"
        );
        assert!(
            (p - 500.0).abs() < 50.0,
            "1500 at out=1000 wraps to ~500, got {p}"
        );
    }

    #[test]
    fn anchor_sample_does_not_wrap_without_a_usable_loop() {
        // Disabled loop, and the degenerate out<=in: both must report the raw
        // clamped position (no silent wrap).
        for (enabled, out) in [(false, 1000.0), (true, 0.0)] {
            let mut e = PlaybackEngine::new();
            e.set_loop(enabled, 0.0, out);
            e.transport.playing = true;
            e.transport.anchor_playhead_ms = 1500.0;
            e.transport.anchor_instant = Some(std::time::Instant::now());
            e.transport.playhead_ms = 1500.0;
            let p = e.current_playhead_ms(2000.0);
            assert!(
                (p - 1500.0).abs() < 50.0,
                "no usable loop must not wrap (enabled={enabled}, out={out}), got {p}"
            );
        }
    }

    #[test]
    fn play_snaps_into_armed_loop_when_outside_range() {
        let mut e = PlaybackEngine::new();
        e.set_loop(true, 1000.0, 2000.0);
        e.seek(200.0, 10_000.0);
        e.play(10_000.0);
        assert!(e.transport.playing);
        assert_eq!(e.transport.playhead_ms, 1000.0);

        e.seek(2500.0, 10_000.0);
        e.play(10_000.0);
        assert_eq!(e.transport.playhead_ms, 1000.0);

        // Inside range: preserves current playhead.
        e.seek(1400.0, 10_000.0);
        e.play(10_000.0);
        assert_eq!(e.transport.playhead_ms, 1400.0);
    }

    #[test]
    fn pause_freezes_the_wrapped_loop_position() {
        // Pausing mid-loop must freeze where the user is looking, not the
        // runaway raw anchor (which would jump to the content end on resume).
        let mut e = PlaybackEngine::new();
        e.set_loop(true, 0.0, 1000.0);
        e.transport.playing = true;
        e.transport.anchor_playhead_ms = 1200.0;
        e.transport.anchor_instant = Some(std::time::Instant::now());
        e.transport.playhead_ms = 1200.0;
        e.pause(2000.0);
        assert!(!e.transport.playing);
        assert!(
            e.transport.playhead_ms < 1000.0,
            "pause must freeze the wrapped position, got {}",
            e.transport.playhead_ms
        );
        assert!(
            (e.transport.playhead_ms - 200.0).abs() < 50.0,
            "1200 at out=1000 freezes near 200, got {}",
            e.transport.playhead_ms
        );
    }

    #[test]
    fn is_looping_requires_a_non_empty_range() {
        let mut e = PlaybackEngine::new();
        assert!(!e.is_looping());
        e.set_loop(true, 500.0, 500.0);
        assert!(!e.is_looping(), "in == out is not a usable loop");
        e.set_loop(true, 600.0, 500.0);
        assert!(!e.is_looping(), "out < in is not a usable loop");
        e.set_loop(true, 0.0, 1600.0);
        assert!(e.is_looping());
    }

    #[test]
    fn loop_out_beyond_content_wraps_at_content_end() {
        // A loop whose configured out-point lies past the current content end
        // must wrap at that end while the span stays positive, never freeze.
        let mut e = PlaybackEngine::new();
        e.transport.playing = true;
        e.set_loop(true, 0.0, 1000.0);
        e.transport.playhead_ms = 500.0;
        // Content shrinks to 600: effective out = min(1000, 600) = 600.
        assert!(e.is_looping_within(600.0));
        e.advance(200.0, 600.0);
        assert!(
            e.transport.playhead_ms < 600.0,
            "advance past the effective out must wrap, got {}",
            e.transport.playhead_ms
        );
        assert!(
            (e.transport.playhead_ms - 100.0).abs() < 1e-9,
            "700 at effective out=600 wraps to 100, got {}",
            e.transport.playhead_ms
        );
        // The configured out-point is derived, not destroyed: a later content
        // regrow restores the original span.
        assert_eq!(
            e.transport.loop_out_ms, 1000.0,
            "effective clamping must not rewrite the configured out-point"
        );
    }

    #[test]
    fn loop_in_at_or_past_content_end_parks_at_content_end() {
        // No usable span once the content shrinks below the in-point: the loop
        // is unusable, so playback clamps to the content end instead of
        // freezing at a position the content no longer contains.
        let mut e = PlaybackEngine::new();
        e.transport.playing = true;
        e.set_loop(true, 800.0, 1000.0);
        e.transport.playhead_ms = 500.0;
        assert!(
            !e.is_looping_within(600.0),
            "in-point past the content end has no usable span"
        );
        e.advance(200.0, 600.0);
        assert!(
            (e.transport.playhead_ms - 600.0).abs() < 1e-9,
            "an unusable loop must clamp to the content end, got {}",
            e.transport.playhead_ms
        );
        // The tick that reaches the end parks there rather than spinning.
        assert!(!e.tick(16.0, 600.0), "parked at the content end");
        assert!(!e.transport.playing);
        assert!((e.transport.playhead_ms - 600.0).abs() < 1e-9);
    }

    #[test]
    fn advance_without_a_loop_clamps_to_content_upper() {
        let mut e = PlaybackEngine::new();
        e.transport.playing = true;
        e.transport.playhead_ms = 500.0;
        e.advance(200.0, 600.0);
        assert!(
            (e.transport.playhead_ms - 600.0).abs() < 1e-9,
            "no loop → advance clamps to upper, got {}",
            e.transport.playhead_ms
        );
    }

    #[test]
    fn redundant_pause_does_not_move_a_frozen_position() {
        // A second pause (e.g. the clock parking at the end just after a
        // command pause) must not re-fold an already-frozen position.
        let mut e = PlaybackEngine::new();
        e.set_loop(true, 0.0, 1000.0);
        e.transport.playing = true;
        e.transport.anchor_playhead_ms = 1200.0;
        e.transport.anchor_instant = Some(std::time::Instant::now());
        e.transport.playhead_ms = 1200.0;
        e.pause(2000.0);
        let frozen = e.transport.playhead_ms;
        assert!(
            (frozen - 200.0).abs() < 50.0,
            "the first pause freezes the wrapped position, got {frozen}"
        );
        e.pause(2000.0);
        assert_eq!(
            e.transport.playhead_ms, frozen,
            "a redundant pause must not move a position that is already frozen"
        );
    }

    // ── monotonic anchor ─────────────────────────────────────────────────
    //
    // The preview pipeline derives the visible playhead from the anchor on
    // every render-loop iteration. These tests pin the contract:
    //   1. play() re-anchors at the current playhead;
    //   2. current_playhead_ms() advances continuously with wall time;
    //   3. pause() clears the anchor and freezes the value;
    //   4. seek() clears the anchor and freezes the value at the clamp;
    //   5. tick() during playback re-anchors (manual advance stays coherent).
    //
    // The point is to guarantee that NO OTHER wake cadence is needed: the
    // clock thread can sample `current_playhead_ms` at any rate and read a
    // continuous value, instead of accumulating `dt` per tick.

    #[test]
    fn play_anchors_at_current_playhead() {
        let mut e = PlaybackEngine::new();
        e.transport.playhead_ms = 1234.0;
        e.play(10_000.0);
        assert!(e.transport.playing);
        assert!(e.transport.anchor_instant.is_some());
        assert!((e.transport.anchor_playhead_ms - 1234.0).abs() < 1e-9);
    }

    #[test]
    fn current_playhead_advances_with_wall_time_while_playing() {
        let mut e = PlaybackEngine::new();
        e.play(10_000.0);
        // The anchor is captured at `play()`. Wait a measurable interval
        // (long enough that scheduling jitter cannot fake the result) and
        // assert the function has advanced.
        std::thread::sleep(std::time::Duration::from_millis(20));
        let now = e.current_playhead_ms(10_000.0);
        assert!(
            now >= 15.0,
            "after ~20ms the anchor formula must report ~20ms (rate=1); got {now}"
        );
        // Without the anchor (paused), the value freezes — even though wall
        // time keeps passing.
        e.pause(10_000.0);
        let frozen = e.current_playhead_ms(10_000.0);
        std::thread::sleep(std::time::Duration::from_millis(5));
        let still_frozen = e.current_playhead_ms(10_000.0);
        assert!(
            (frozen - still_frozen).abs() < 1e-9,
            "paused anchor must freeze the value at {frozen}, got {still_frozen}"
        );
    }

    #[test]
    fn current_playhead_scales_with_playback_rate() {
        let mut e = PlaybackEngine::new();
        e.play(10_000.0);
        e.transport.playback_rate = 2.0;
        e.transport.anchor_playhead_ms = 0.0;
        e.transport.anchor_instant = Some(std::time::Instant::now());
        std::thread::sleep(std::time::Duration::from_millis(10));
        let now = e.current_playhead_ms(10_000.0);
        // rate=2 means a 10ms sleep reports ~20ms of playhead advance. The
        // bound is wide on purpose: under workspace test load the OS can
        // deliver a much later wake than the requested sleep duration, and
        // the assertion is about the *direction* (rate-scaled, positive)
        // rather than the precise delta.
        assert!(
            (15.0..=100.0).contains(&now),
            "rate=2 over a 10ms sleep must report at least 15ms (rate-scaled); got {now}"
        );
        // And, also defensively, that the read is bounded by elapsed wall
        // time × rate + a small slack for arithmetic noise. If this fails the
        // anchor formula is leaking `playhead_ms` instead of elapsed*rate.
        assert!(
            now <= 100.0,
            "rate=2 over a 10ms sleep must not report more than 100ms; got {now}"
        );
    }

    #[test]
    fn current_playhead_clamps_to_upper_when_overshooting() {
        let mut e = PlaybackEngine::new();
        e.play(50.0);
        // Anchor far past the upper so the formula exceeds the boundary.
        e.transport.anchor_playhead_ms = 100.0;
        e.transport.anchor_instant = Some(std::time::Instant::now());
        let now = e.current_playhead_ms(50.0);
        assert!(
            (now - 50.0).abs() < 1e-9,
            "the anchor formula must clamp to upper_ms; got {now}"
        );
    }

    #[test]
    fn stop_clears_anchor_and_returns_to_zero() {
        let mut e = PlaybackEngine::new();
        e.transport.playhead_ms = 500.0;
        e.play(10_000.0);
        assert!(e.transport.anchor_instant.is_some());
        e.stop();
        assert!(!e.transport.playing);
        assert_eq!(e.transport.playhead_ms, 0.0);
        assert!(e.transport.anchor_instant.is_none());
        // current_playhead falls back to playhead_ms.
        assert_eq!(e.current_playhead_ms(10_000.0), 0.0);
    }

    #[test]
    fn tick_re_anchors_so_current_playhead_stays_consistent() {
        // The legacy manual tick API must continue to be coherent with the
        // anchor: after a tick of 500ms, current_playhead_ms() reads 500ms
        // immediately (no waiting required).
        let mut e = PlaybackEngine::new();
        e.play(10_000.0);
        assert!(e.tick(500.0, 10_000.0));
        let now = e.current_playhead_ms(10_000.0);
        // The anchor was just set to 500; even if no wall time has passed
        // (or a tiny bit has), the read must be at or just above 500.
        assert!(
            (500.0..=510.0).contains(&now),
            "tick should re-anchor so current_playhead reads ~500ms; got {now}"
        );
    }

    #[test]
    fn seek_then_play_rebases_clock_at_new_position() {
        // Seek-while-playing contract (native `transport_seek_with_origin`
        // composes exactly these two calls): the clock must continue from
        // the NEW position, never the old origin, with playing=true.
        let mut e = PlaybackEngine::new();
        e.play(10_000.0);
        e.tick(500.0, 10_000.0);
        assert!(e.transport.playing);
        // Seek pauses at the landed position (primitive behavior).
        e.seek(2000.0, 10_000.0);
        assert!(!e.transport.playing);
        assert!((e.transport.playhead_ms - 2000.0).abs() < 1e-9);
        // Resume re-anchors at the landed position.
        e.play(10_000.0);
        assert!(e.transport.playing);
        assert!(e.transport.anchor_instant.is_some());
        assert!((e.transport.anchor_playhead_ms - 2000.0).abs() < 1e-9);
        let now = e.current_playhead_ms(10_000.0);
        assert!(
            (2000.0..=2010.0).contains(&now),
            "resumed clock must read ~2000ms at the new origin; got {now}"
        );
        // Paused seek stays paused (the other half of the contract).
        e.pause(10_000.0);
        e.seek(3000.0, 10_000.0);
        assert!(!e.transport.playing);
        assert!((e.current_playhead_ms(10_000.0) - 3000.0).abs() < 1e-9);
    }

    #[test]
    fn sync_from_store_with_playing_true_anchors_immediately() {
        // Hydration after load/undo/redo: the store asserts playback truth,
        // and the engine must anchor at that instant so the next tick does
        // not jump back to a stale position.
        let mut e = PlaybackEngine::new();
        e.sync_from_store(750.0, true, 1.0);
        assert!(e.transport.playing);
        assert!(e.transport.anchor_instant.is_some());
        assert!((e.transport.anchor_playhead_ms - 750.0).abs() < 1e-9);
        let now = e.current_playhead_ms(10_000.0);
        assert!(
            (750.0..=760.0).contains(&now),
            "anchored engine reads the store playhead immediately; got {now}"
        );
    }
}
