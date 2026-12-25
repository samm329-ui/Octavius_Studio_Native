//! Monotonic + wall-clock time sources and a stable cross-layer clock anchor.
//!
//! Precision contract:
//! - `mono_ns` is nanoseconds from a single process-wide `OnceLock<Instant>`.
//!   All MDS ordering/duration arithmetic uses this clock (monotonic, never
//!   adjusted by NTP/clock changes).
//! - `wall_ms` is Unix epoch milliseconds for human-readable correlation.
//! - `clock_anchor` pairs the MDS monotonic clock with wall time at session
//!   start. The shell also records `ner_protocol::resource_pressure::clock_anchor()`
//!   in the manifest so WebView `performance.now()` samples can be correlated
//!   with Rust monotonic time; cross-process precision is bounded by the IPC
//!   round-trip used to take the anchor (typically single-digit ms).

use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

static MONO_ORIGIN: OnceLock<Instant> = OnceLock::new();

/// Process-wide monotonic clock in nanoseconds.
pub fn mono_ns() -> u64 {
    MONO_ORIGIN.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

/// Process-wide monotonic clock in milliseconds.
pub fn mono_ms() -> u64 {
    mono_ns() / 1_000_000
}

/// Unix epoch milliseconds (wall clock).
pub fn wall_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Anchor pairing MDS monotonic time with wall-clock time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ClockAnchor {
    pub mds_monotonic_ms: u64,
    pub wall_clock_ms: u64,
}

/// Take a fresh clock anchor.
pub fn clock_anchor() -> ClockAnchor {
    ClockAnchor {
        mds_monotonic_ms: mono_ms(),
        wall_clock_ms: wall_ms(),
    }
}

/// Format Unix epoch milliseconds as `YYYY-MM-DDTHH:MM:SS.mmmZ` (UTC).
///
/// Implemented locally to keep the MDS core dependency-free.
pub fn format_utc_ms(ms: u64) -> String {
    let secs = (ms / 1000) as i64;
    let millis = ms % 1000;
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = secs_of_day / 3600;
    let minute = (secs_of_day % 3600) / 60;
    let second = secs_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

/// Howard Hinnant's civil-from-days algorithm (days since 1970-01-01).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mono_clock_is_monotonic_and_anchor_matches() {
        let a = mono_ns();
        let b = mono_ns();
        assert!(b >= a);
        let anchor = clock_anchor();
        assert!(anchor.wall_clock_ms > 1_600_000_000_000);
    }

    #[test]
    fn format_utc_ms_known_epoch() {
        assert_eq!(format_utc_ms(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(format_utc_ms(1_700_000_000_000), "2023-11-14T22:13:20.000Z");
        assert_eq!(format_utc_ms(1_700_000_000_123), "2023-11-14T22:13:20.123Z");
    }
}
