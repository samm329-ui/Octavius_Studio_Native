//! Time utilities — exact media time, rational framerates, and frame/ms math.
//!
//! Includes `Tick` (254,016,000,000 ticks/sec) from FilmCraft for sub-frame
//! precision without floating-point drift, plus TS-exact millisecond wrappers
//! (`engine/clip-time.ts` + `engine/time-scale.ts`).

use serde::{Deserialize, Serialize};

/// Exact ticks per second (divides 24, 25, 30, 48, 50, 60 fps and 44.1k/48k audio).
pub const TICKS_PER_SECOND: i64 = 254_016_000_000;
/// Exact ticks per millisecond.
pub const TICKS_PER_MS: i64 = 254_016_000;
/// Ticks per (expressed otherwise): exact nanoseconds per second.
pub const NANOS_PER_SECOND: u64 = 1_000_000_000;

fn gcd_i64(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a.unsigned_abs() as i64
}

/// A point or duration in time, in exact integer sequence ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Tick(pub i64);

impl Tick {
    pub const ZERO: Tick = Tick(0);
    pub const MAX: Tick = Tick(i64::MAX / 4);
    pub const MIN: Tick = Tick(i64::MIN / 4);

    #[inline]
    pub fn from_millis_f64(ms: f64) -> Self {
        Tick((ms * TICKS_PER_MS as f64).round() as i64)
    }

    #[inline]
    pub fn to_millis_f64(self) -> f64 {
        self.0 as f64 / TICKS_PER_MS as f64
    }

    #[inline]
    pub fn from_seconds_f64(s: f64) -> Self {
        Tick((s * TICKS_PER_SECOND as f64).round() as i64)
    }

    #[inline]
    pub fn seconds(self) -> f64 {
        self.0 as f64 / TICKS_PER_SECOND as f64
    }

    #[inline]
    pub fn abs(self) -> Self {
        Tick(self.0.abs())
    }

    #[inline]
    pub fn min(self, o: Tick) -> Self {
        Tick(self.0.min(o.0))
    }

    #[inline]
    pub fn max(self, o: Tick) -> Self {
        Tick(self.0.max(o.0))
    }

    #[inline]
    pub fn clamp(self, lo: Tick, hi: Tick) -> Self {
        Tick(self.0.max(lo.0).min(hi.0))
    }
}

impl std::ops::Add for Tick {
    type Output = Tick;
    #[inline]
    fn add(self, o: Tick) -> Tick {
        Tick(self.0 + o.0)
    }
}

impl std::ops::Sub for Tick {
    type Output = Tick;
    #[inline]
    fn sub(self, o: Tick) -> Tick {
        Tick(self.0 - o.0)
    }
}

impl std::ops::Neg for Tick {
    type Output = Tick;
    #[inline]
    fn neg(self) -> Tick {
        Tick(-self.0)
    }
}

impl std::ops::AddAssign for Tick {
    #[inline]
    fn add_assign(&mut self, o: Tick) {
        self.0 += o.0;
    }
}

impl std::ops::SubAssign for Tick {
    #[inline]
    fn sub_assign(&mut self, o: Tick) {
        self.0 -= o.0;
    }
}

/// A frame rate as an exact rational (`num / den` frames per second).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FrameRate {
    pub num: i64,
    pub den: i64,
}

impl Default for FrameRate {
    fn default() -> Self {
        Self::FPS_23_976
    }
}

impl FrameRate {
    pub const FPS_23_976: FrameRate = FrameRate { num: 24000, den: 1001 };
    pub const FPS_24: FrameRate = FrameRate { num: 24, den: 1 };
    pub const FPS_25: FrameRate = FrameRate { num: 25, den: 1 };
    pub const FPS_25_5: FrameRate = FrameRate { num: 51, den: 2 };
    pub const FPS_29_97: FrameRate = FrameRate { num: 30000, den: 1001 };
    pub const FPS_30: FrameRate = FrameRate { num: 30, den: 1 };
    pub const FPS_48: FrameRate = FrameRate { num: 48, den: 1 };
    pub const FPS_50: FrameRate = FrameRate { num: 50, den: 1 };
    pub const FPS_59_94: FrameRate = FrameRate { num: 60000, den: 1001 };
    pub const FPS_60: FrameRate = FrameRate { num: 60, den: 1 };
    pub const FPS_120: FrameRate = FrameRate { num: 120, den: 1 };

    pub fn from_f64(fps: f64) -> Self {
        if !fps.is_finite() || fps <= 0.0 {
            return Self::FPS_24;
        }
        const PRESETS: [FrameRate; 11] = [
            FrameRate::FPS_23_976, FrameRate::FPS_24, FrameRate::FPS_25,
            FrameRate::FPS_25_5, FrameRate::FPS_29_97, FrameRate::FPS_30,
            FrameRate::FPS_48, FrameRate::FPS_50, FrameRate::FPS_59_94,
            FrameRate::FPS_60, FrameRate::FPS_120,
        ];
        for r in PRESETS {
            if (r.as_f64() - fps).abs() < 0.0005 {
                return r;
            }
        }
        // Everything else: a decimal-millihertz rational, gcd-normalized —
        // exact arithmetic, never the 24/1 default in disguise.
        let scaled = (fps * 1000.0).round() as i64;
        Self::canonical(scaled, 1000).unwrap_or(Self::FPS_24)
    }

    /// Reduce a rational to lowest terms (num > 0, den > 0). Errors on a
    /// non-positive component.
    pub fn canonical(num: i64, den: i64) -> Result<Self, crate::model::TimebaseError> {
        if num <= 0 {
            return Err(crate::model::TimebaseError::ZeroNumerator);
        }
        if den <= 0 {
            return Err(crate::model::TimebaseError::ZeroDenominator);
        }
        let g = gcd_i64(num, den);
        Ok(FrameRate { num: num / g, den: den / g })
    }

    #[inline]
    pub fn as_f64(self) -> f64 {
        if self.den == 0 { return 24.0; }
        self.num as f64 / self.den as f64
    }

    /// Exact frame duration in nanoseconds (i128 math, no float rounding).
    /// For 24000/1001 this is 41_708_333 ns — the 23.976 frame period.
    pub fn frame_duration_ns(self) -> u64 {
        let (num, den) = if self.num > 0 && self.den > 0 {
            (self.num as i128, self.den as i128)
        } else {
            (24, 1)
        };
        let nanos = NANOS_PER_SECOND as i128 * den / num;
        nanos.min(u64::MAX as i128) as u64
    }

    /// Playhead time (ms, f64 — the ms wire format) at the START of frame `f`.
    ///
    /// Exact rational tick math internally: never a chain of accumulated
    /// float multiplications, so minute-long timelines at 23.976 do not
    /// drift across frame boundaries.
    pub fn time_ms_of_frame(self, f: u64) -> f64 {
        self.tick_of(f as i64).to_millis_f64()
    }

    /// The frame index for playhead time `ms`: exact tick math, `floor`
    /// semantics on the tick domain. Matches `frame_at(Tick::from_millis_f64(ms))`.
    pub fn frame_at_ms(self, ms: f64) -> u64 {
        if !ms.is_finite() {
            return 0;
        }
        self.frame_at(Tick::from_millis_f64(ms.max(0.0))).max(0) as u64
    }

    #[inline]
    pub fn frame_duration(self) -> Tick {
        let (num, den) = if self.num > 0 && self.den > 0 { (self.num, self.den) } else { (24, 1) };
        Tick(((TICKS_PER_SECOND as i128 * den as i128) / num as i128) as i64)
    }

    #[inline]
    pub fn frame_at(self, t: Tick) -> i64 {
        let (num, den) = if self.num > 0 && self.den > 0 { (self.num, self.den) } else { (24, 1) };
        (t.0 as i128 * num as i128).div_euclid(TICKS_PER_SECOND as i128 * den as i128) as i64
    }

    /// Frame boundary tick for frame `f`, rounded toward +∞.
    ///
    /// The true boundary `f * den * tps / num` is usually not an integer
    /// tick (e.g. 24000/1001 frames land mid-tick). Pairing a ceil'd tick
    /// with the floor'd `frame_at` makes the mapping exact: frame `f` owns
    /// the interval `[tick_of(f), tick_of(f+1))`, and
    /// `frame_at(tick_of(f)) == f` at every rate — the ms ↔ frame round
    /// trip cannot land on the previous frame.
    #[inline]
    pub fn tick_of(self, f: i64) -> Tick {
        let (num, den) = if self.num > 0 && self.den > 0 { (self.num, self.den) } else { (24, 1) };
        let n = f as i128 * TICKS_PER_SECOND as i128 * den as i128;
        let num_128 = num as i128;
        if num_128 == 0 {
            return Tick(0);
        }
        let q = n.div_euclid(num_128);
        let r = n.rem_euclid(num_128); // 0 <= r < |num|
        let rounded = if r == 0 { q } else { q + 1 };
        Tick(rounded as i64)
    }

    /// Checked timebase calculation using i128 arithmetic preventing overflow (§4 C3).
    pub fn checked_tick_of(self, f: i64) -> Result<Tick, crate::model::TimebaseError> {
        if self.num <= 0 {
            return Err(crate::model::TimebaseError::ZeroNumerator);
        }
        if self.den <= 0 {
            return Err(crate::model::TimebaseError::ZeroDenominator);
        }
        let f_128 = f as i128;
        let tps_128 = TICKS_PER_SECOND as i128;
        let den_128 = self.den as i128;
        let num_128 = self.num as i128;

        let n = f_128
            .checked_mul(tps_128)
            .and_then(|v| v.checked_mul(den_128))
            .ok_or(crate::model::TimebaseError::TemporalOverflow)?;

        let q = n.div_euclid(num_128);
        let r = n.rem_euclid(num_128);
        let res = if r == 0 { q } else { q + 1 };
        let tick_i64 = i64::try_from(res).map_err(|_| crate::model::TimebaseError::TemporalOverflow)?;
        Ok(Tick(tick_i64))
    }

    /// Checked frame calculation using i128 arithmetic preventing overflow (§4 C3).
    pub fn checked_frame_at(self, t: Tick) -> Result<i64, crate::model::TimebaseError> {
        if self.num <= 0 {
            return Err(crate::model::TimebaseError::ZeroNumerator);
        }
        if self.den <= 0 {
            return Err(crate::model::TimebaseError::ZeroDenominator);
        }
        let t_128 = t.0 as i128;
        let num_128 = self.num as i128;
        let tps_128 = TICKS_PER_SECOND as i128;
        let den_128 = self.den as i128;

        let n = t_128
            .checked_mul(num_128)
            .ok_or(crate::model::TimebaseError::TemporalOverflow)?;

        let denom = tps_128
            .checked_mul(den_128)
            .ok_or(crate::model::TimebaseError::TemporalOverflow)?;

        let res = n.div_euclid(denom);
        let frame_i64 = i64::try_from(res).map_err(|_| crate::model::TimebaseError::TemporalOverflow)?;
        Ok(frame_i64)
    }

    #[inline]
    pub fn snap(self, t: Tick) -> Tick {
        self.tick_of(self.frame_at(t))
    }

    #[inline]
    pub fn snap_nearest(self, t: Tick) -> Tick {
        let a = self.snap(t);
        let b = self.tick_of(self.frame_at(t) + 1);
        if (t - a) <= (b - t) { a } else { b }
    }
}

/// JS `Math.round` semantics: half-up, ties toward +Infinity.
pub fn js_round(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    (x + 0.5).floor()
}

/// Frames → milliseconds at given fps. Mirrors TS frame math.
pub fn frames_to_ms(frames: f64, fps: f64) -> f64 {
    if fps <= 0.0 {
        return 0.0;
    }
    frames / fps * 1000.0
}

/// Milliseconds → frames at given fps.
pub fn ms_to_frames(ms: f64, fps: f64) -> f64 {
    js_round(ms / 1000.0 * fps)
}

/// Raw (un-rounded) milliseconds → frames.
pub fn ms_to_frames_raw(ms: f64, fps: f64) -> f64 {
    ms / 1000.0 * fps
}

/// `engine/clip-time.ts::getClipLocalTimeMs` (lines 39-44).
pub fn clip_local_time_ms(timeline_ms: f64, clip_start_ms: f64) -> f64 {
    (timeline_ms - clip_start_ms).max(0.0)
}

/// Inverse of [`clip_local_time_ms`]: clip-local ms → timeline ms.
pub fn timeline_time_ms(clip_local_ms: f64, clip_start_ms: f64) -> f64 {
    clip_local_ms + clip_start_ms
}

/// Clamp time into `[0, duration]`.
pub fn clamp_time(ms: f64, duration_ms: f64) -> f64 {
    ms.clamp(0.0, duration_ms.max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frames_ms_round_trip_at_30fps() {
        assert!((frames_to_ms(30.0, 30.0) - 1000.0).abs() < 1e-9);
        assert!((ms_to_frames(1000.0, 30.0) - 30.0).abs() < 1e-9);
    }

    #[test]
    fn js_round_matches_math_round_including_negatives() {
        // Half-up, ties toward +Infinity — unlike f64::round.
        assert_eq!(js_round(0.5), 1.0);
        assert_eq!(js_round(1.5), 2.0);
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(-0.5), 0.0); // f64::round gives -1.0
        assert_eq!(js_round(-1.5), -1.0); // f64::round gives -2.0
        assert_eq!(js_round(-2.5), -2.0); // f64::round gives -3.0
    }

    #[test]
    fn ms_to_frames_quantises_like_ts() {
        // 33.333ms at 30fps = 0.99999 frames -> rounds to 1.
        assert_eq!(ms_to_frames(33.333, 30.0), 1.0);
        // 16.666ms at 30fps = 0.49998 -> rounds to 0.
        assert_eq!(ms_to_frames(16.666, 30.0), 0.0);
        // 25ms at 30fps = 0.75 -> rounds to 1.
        assert_eq!(ms_to_frames(25.0, 30.0), 1.0);
    }

    #[test]
    fn clip_local_time_matches_get_clip_local_time_ms() {
        // Playhead inside the clip.
        assert_eq!(clip_local_time_ms(2500.0, 1000.0), 1500.0);
        // Playhead before the clip start clamps to 0 (TS Math.max(0, ...)).
        assert_eq!(clip_local_time_ms(400.0, 1000.0), 0.0);
        // Clip at origin is the identity.
        assert_eq!(clip_local_time_ms(1500.0, 0.0), 1500.0);
        // Round-trip through the inverse.
        assert_eq!(
            timeline_time_ms(clip_local_time_ms(2500.0, 1000.0), 1000.0),
            2500.0
        );
    }

    #[test]
    fn tick_and_framerate_exact_math() {
        let t = Tick::from_millis_f64(1000.0);
        assert_eq!(t.0, TICKS_PER_SECOND);
        assert_eq!(t.to_millis_f64(), 1000.0);

        let fps24 = FrameRate::FPS_24;
        assert_eq!(fps24.frame_duration().0, 10_584_000_000);
        assert_eq!(fps24.frame_at(Tick(0)), 0);
        assert_eq!(fps24.frame_at(Tick(10_584_000_000)), 1);

        let fps30 = FrameRate::FPS_30;
        assert_eq!(fps30.frame_duration().0, 8_467_200_000);

        let t_snapped = fps24.snap(Tick(15_000_000_000));
        assert_eq!(t_snapped.0, 10_584_000_000);
    }

    /// The required frame-rate matrix (spec §11). Every preset, exact.
    const RATE_MATRIX: &[(FrameRate, f64)] = &[
        (FrameRate::FPS_23_976, 23.976),
        (FrameRate::FPS_24, 24.0),
        (FrameRate::FPS_25, 25.0),
        (FrameRate::FPS_25_5, 25.5),
        (FrameRate::FPS_29_97, 29.97),
        (FrameRate::FPS_30, 30.0),
        (FrameRate::FPS_50, 50.0),
        (FrameRate::FPS_59_94, 59.94),
        (FrameRate::FPS_60, 60.0),
        (FrameRate::FPS_120, 120.0),
    ];

    #[test]
    fn all_rates_derive_from_f64_rationally() {
        for &(rate, f) in RATE_MATRIX {
            let derived = FrameRate::from_f64(f);
            assert_eq!(rate, derived, "rate {f} must round-trip rationally");
            assert!(
                (rate.as_f64() - f).abs() < 0.0005,
                "rate {f} must stay within tolerance"
            );
        }
        // Non-preset decimal: normalized by gcd (25.6 -> 128/5).
        assert_eq!(FrameRate::canonical(128, 5).unwrap(), FrameRate { num: 128, den: 5 });
        let weird = FrameRate::from_f64(25.6);
        assert_eq!(128, weird.num);
        assert_eq!(5, weird.den);
    }

    #[test]
    fn all_rates_frame_duration_matches_theory() {
        for &(rate, _display) in RATE_MATRIX {
            // The display column is the colloquial f64; the duration must come
            // from the exact rational (24000/1001 ≠ 23.976-as-f64).
            let ns = rate.frame_duration_ns() as f64;
            let expect = 1e9 / rate.as_f64();
            assert!(
                (ns - expect).abs() < 1.0,
                "frame duration for {:?}: {ns}ns vs {expect}ns",
                rate
            );
        }
        // Exact 24000/1001 = 41.708333… ms per frame.
        assert_eq!(41_708_333, FrameRate::FPS_23_976.frame_duration_ns());
        assert_eq!(33_333_333, FrameRate::FPS_30.frame_duration_ns());
        assert_eq!(8_333_333, FrameRate::FPS_120.frame_duration_ns());
    }

    #[test]
    fn all_rates_round_trip_frames_and_time() {
        for &(rate, f) in RATE_MATRIX {
            for frame in [0u64, 1, 2, 59, 239, 7199, 86399] {
                let ms = rate.time_ms_of_frame(frame);
                let back = rate.frame_at_ms(ms);
                assert_eq!(frame, back, "round trip failed for {f} fps frame {frame}");
            }
        }
    }

    #[test]
    fn mixed_rate_sequences_keep_exact_timebase() {
        // A 24 fps sequence: frame boundaries are exact 41.666… ms apart,
        // never accumulating f64 multiplication drift.
        let rate = FrameRate::FPS_24;
        let last = rate.tick_of(10_000);
        // 10000 frames at 24 fps = 416_666.6667 ms of exact ticks.
        assert_eq!(105_840_000_000_000, last.0);
        let ms = rate.time_ms_of_frame(10000);
        assert!((ms - 416_666.6667).abs() < 1e-3, "{ms}");
    }

    #[test]
    fn seek_frame_boundaries_are_stable() {
        // Seeking to exactly the boundary between two source frames must be
        // deterministic: frame_at(tick) is the same on every run.
        let rate = FrameRate::FPS_29_97;
        for f in 0..240u64 {
            let t = rate.tick_of(f as i64);
            assert_eq!(f as i64, rate.frame_at(t));
        }
        // One tick BEFORE the boundary belongs to the previous frame.
        let t = rate.tick_of(100);
        assert_eq!(99, rate.frame_at(Tick(t.0 - 1)));
    }

    #[test]
    fn long_duration_timeline_does_not_drift() {
        // Two hours at 23.976 fps: the rational timebase cannot accumulate
        // the error an f64 chain would show by now.
        let rate = FrameRate::FPS_23_976;
        let frames: u64 = (2 * 3600 * 24000 / 1001) as u64 + 5;
        let t = rate.tick_of(frames as i64);
        let back = rate.frame_at(t);
        assert_eq!(frames as i64, back);
        // And the ms conversion is consistent to sub-microsecond.
        let ms = t.to_millis_f64();
        assert!((ms - (frames as f64 * 1001.0 / 24.0)).abs() / ms < 1e-9);
    }
}
