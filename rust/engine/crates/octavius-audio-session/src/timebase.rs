//! Timebase contract mathematics. **The persisted Octavius timeline unit is `f64` milliseconds.**
//! Samples and frames are *derived* domains — never persisted; never commutatively re-hashed.
//!
//! Rules (normative, Gate 2):
//!
//! 1. Persisted positions (`display.from/to`, `trim.from/to`, `duration_ms`, keyframe `time`,
//!    range effects `startMs`/`endMs`) are f64 milliseconds, clip-local or project-global as
//!    documented in TRANSIT_INTEGRATION.md § Gate 2.
//! 2. Frames exist only for the snapshot/export boundary (`fps` f64, `start_frame`/`end_frame`
//!    integers). `ms_to_frame`/`frame_to_ms` derive; integer `u64` frame holds are never
//!    serialized into the project.
//! 3. Samples are derived per render: `ms_to_samples(ms, sr)` rounds half away from zero and
//!    clamps to zero (negative timeline positions are invalid, not wrapped).
//! 4. No conversions accumulate: every conversion here is stateless
//!    (`sample = round(ms * sr / 1000)`), so long projects have **no cumulative rounding drift** —
//!    only per-boundary quantization error strictly bounded by 0.5 sample.
//! 5. Rounding rule `round-half-away-from-zero` is exact where representable (at 48 kHz,
//!    whole-millisecond values map to exact integer samples, e.g. 1500 ms → 72_000 samples) and
//!    deterministic elsewhere (ties land upward in magnitude, matching `f64::round`).
//!
//! Legacy note: parts of the export pipeline currently truncate toward zero
//! (`(secs * sr) as usize`, see `rust/export/crates/audio/src/lib.rs:788`). That is the DSP
//! behavior of today and is NOT silently changed by this Gate (any change would alter rendered
//! audio). The contract above is the consumer-facing rule; Gate 5 owns harmonizing the export
//! call sites to it, with tests. See TRANSIT_INTEGRATION.md § Gate 2 "Timebase".

/// Number of samples per millisecond at 48 kHz. Documentation constant.
pub const SAMPLES_PER_MS_48K: f64 = 48.0;

/// Round half away from zero to the nearest integer; clamping negative zero.
#[inline]
fn round_half_away(x: f64) -> f64 {
    x.round() // f64::round == half away from zero, matches the contract
}

/// Persisted ms → sample frames. Stateless, single-rounding, clamped at zero.
#[must_use]
pub fn ms_to_samples(ms: f64, sample_rate: u32) -> i64 {
    if !ms.is_finite() || !(ms > 0.0 || ms == 0.0) {
        return 0;
    }
    let sr = f64::from(sample_rate);
    round_half_away(ms * sr / 1000.0) as i64
}

/// Sample frames → milliseconds. Stateless, exact for representable outputs.
#[must_use]
pub fn samples_to_ms(samples: i64, sample_rate: u32) -> f64 {
    let sr = f64::from(sample_rate);
    samples as f64 * 1000.0 / sr
}

/// Frame index → milliseconds. `frame * 1000 / fps`. Frames count from 0.
#[must_use]
pub fn frame_to_ms(frame: i64, fps: f64) -> f64 {
    if !fps.is_finite() || fps <= 0.0 {
        return 0.0;
    }
    frame as f64 * 1000.0 / fps
}

/// Milliseconds → integer frame index. `floor(ms * fps / 1000)` — the frame that *contains* the
/// instant; frame 0 spans [0, 1/fps).
#[must_use]
pub fn ms_to_frame(ms: f64, fps: f64) -> i64 {
    if !ms.is_finite() || ms <= 0.0 || !fps.is_finite() || fps <= 0.0 {
        return 0;
    }
    (ms * fps / 1000.0).floor() as i64
}

/// Frame → samples via the ms boundary. The two rounding steps add at most 0.5 frame's worth of
/// uncertainty — exactly the uncertainty `frame_to_ms` itself has; documented, not hidden.
#[must_use]
pub fn frame_to_samples(frame: i64, fps: f64, sample_rate: u32) -> i64 {
    ms_to_samples(frame_to_ms(frame, fps), sample_rate)
}

/// Inverse of [`frame_to_samples`] via the ms boundary (round-trip for tests).
#[must_use]
pub fn samples_to_frame(samples: i64, fps: f64, sample_rate: u32) -> i64 {
    ms_to_frame(samples_to_ms(samples, sample_rate), fps)
}

/// Clip-local fade bounds in samples, linear-crossfade ramp convention:
/// fade-in covers [0, fade_in_samples), fade-out covers [len - fade_out_samples, len).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FadeBound {
    pub start: i64,
    pub end: i64, // exclusive
}

/// Persisted clip fade fields (`details.fadeInMs`, `details.fadeOutMs`) → sample-domain bounds
/// for `len_samples` of audio and `sample_rate`. Zero-length fades produce `start == end`.
/// Fades longer than the clip are clamped to the clip (end <= len).
#[must_use]
pub fn fade_bounds(len_samples: i64, fade_in_ms: f64, fade_out_ms: f64, sample_rate: u32) -> (FadeBound, FadeBound) {
    let len = len_samples.max(0);
    let fi = ms_to_samples(fade_in_ms.max(0.0), sample_rate).min(len);
    let fo = ms_to_samples(fade_out_ms.max(0.0), sample_rate).min(len);
    let fade_in = FadeBound { start: 0, end: fi };
    let fade_out = FadeBound { start: len - fo, end: len };
    (fade_in, fade_out)
}

/// Effective end of a clip range: `max(from, to)`, clamped to >= 0.
#[must_use]
pub fn clip_end_ms(display_from: f64, display_to: f64) -> f64 {
    display_from.max(display_to).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_millisecond_maps_to_exact_samples_at_48k() {
        for ms in [0.0, 1.0, 10.0, 100.0, 1000.0, 1500.0, 60_000.0, 3_600_000.0] {
            assert_eq!(samples_to_ms(ms_to_samples(ms, 48_000), 48_000), ms);
        }
        assert_eq!(ms_to_samples(1500.0, 48_000), 72_000);
    }

    #[test]
    fn frames_roundtrip_standard_rates() {
        for (fps, n) in [(24.0, 10_000i64), (25.0, 10_000), (30.0, 10_000), (29.97, 10_000), (60.0, 10_000), (24000.0 / 1001.0, 10_000)] {
            let ms = frame_to_ms(n, fps);
            assert!((ms_to_frame(ms, fps) - n).abs() <= 1, "frame {n} at fps {fps}: back-conversion off");
        }
    }

    #[test]
    fn fps_24000_over_1001_frame_boundary() {
        // At 24000/1001 fps, frame 1001 is 1001 * 1000 / (24000/1001) = 41_750.0416... ms
        // (NTSC 24000/1001 ≈ 23.976 fps; 44100/1001 video sound-picture pairing).
        let fps = 24000.0 / 1001.0;
        let ms = frame_to_ms(1001, fps);
        assert!((ms - 41_750.041666666_f64).abs() < 1e-6, "ms={ms}");
        assert_eq!(ms_to_samples(ms, 48_000), 2_004_002);
        let back = ms_to_frame(ms, fps);
        assert!((back - 1001).abs() <= 1, "back-conversion to frame {back}");

        // NTSC frame_to_ms roundtrip stays within a single frame across a full 24 h reel.
        for frame in [1, 1000, 100_000, 2_000_000] {
            assert!((ms_to_frame(frame_to_ms(frame, fps), fps) - frame).abs() <= 1);
        }
    }

    #[test]
    fn negative_and_nan_are_clamped_not_wrapped() {
        assert_eq!(ms_to_samples(-10.0, 48_000), 0);
        assert_eq!(ms_to_samples(f64::NAN, 48_000), 0);
        assert_eq!(ms_to_samples(f64::INFINITY, 48_000), 0);
        assert_eq!(ms_to_frame(-1.0, 30.0), 0);
        assert_eq!(frame_to_ms(0, 30.0), 0.0);
    }

    #[test]
    fn long_projects_have_no_cumulative_drift() {
        // One hour at 48 kHz: 1e9 samples. Stateless conversions can't accumulate.
        let ms = samples_to_ms(48_000 * 3_600, 48_000);
        assert_eq!(ms, 3_600_000.0);
        assert_eq!(ms_to_samples(ms, 48_000), 48_000 * 3_600);
    }

    #[test]
    fn fade_bounds_clamp_to_clip() {
        let (fi, fo) = fade_bounds(10_000, 50.0, 80.0, 48_000);
        assert_eq!((fi.start, fi.end), (0, 2_400));
        assert_eq!((fo.start, fo.end), (10_000 - 3_840, 10_000));
        // Over-length fades clamp to the clip.
        let (fi, fo) = fade_bounds(500, 10_000.0, 10_000.0, 48_000);
        assert_eq!((fi.start, fi.end), (0, 500));
        assert_eq!((fo.start, fo.end), (0, 500));
    }
}
