//! Pair FFmpeg's passthrough rawvideo frames with filter presentation timestamps.
use std::io::{BufRead, BufReader, Read};
use std::sync::mpsc::SyncSender;

#[derive(Default)]
struct ShowInfoClock {
    time_base: Option<(i64, i64)>,
    next_index: u64,
}

impl ShowInfoClock {
    fn parse(&mut self, line: &str) -> Option<f64> {
        if !line.contains("Parsed_showinfo_") {
            return None;
        }
        if let Some(value) = line.split("config in time_base: ").nth(1) {
            let ratio = value.split([',', ' ']).next()?;
            let (num, den) = ratio.split_once('/')?;
            let (num, den) = (num.parse::<i64>().ok()?, den.parse::<i64>().ok()?);
            if num > 0 && den > 0 {
                self.time_base = Some((num, den));
            }
            return None;
        }
        let fields: Vec<_> = line.split_whitespace().collect();
        let field = |name: &str| {
            fields.iter().position(|s| *s == name)
                .and_then(|i| fields.get(i + 1)).copied()
        };
        let index = field("n:")?.parse::<u64>().ok()?;
        let pts = field("pts:")?.parse::<i64>().ok()?;
        let (num, den) = self.time_base?;
        if index != self.next_index {
            return None;
        }
        self.next_index += 1;
        Some(pts as f64 * num as f64 * 1000.0 / den as f64)
    }
}

/// Drain stderr continuously. A bounded channel prevents timestamp metadata
/// from growing independently of the rawvideo reader's backpressure.
pub(super) fn drain_timestamps(stderr: impl Read, sender: SyncSender<f64>) {
    let mut clock = ShowInfoClock::default();
    for line in BufReader::new(stderr).lines().map_while(Result::ok) {
        if let Some(pts) = clock.parse(&line) {
            if sender.send(pts).is_err() {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_integer_pts_and_rational_time_base() {
        let mut clock = ShowInfoClock::default();
        assert_eq!(clock.parse("[Parsed_showinfo_0 @ x] config in time_base: 1/90000, frame_rate: 25/1"), None);
        assert_eq!(clock.parse("[Parsed_showinfo_0 @ x] n: 0 pts: 5400 pts_time:0.06"), Some(60.0));
        assert_eq!(clock.parse("[Parsed_showinfo_0 @ x] n: 1 pts: 7200 pts_time:0.08"), Some(80.0));
        assert_eq!(clock.parse("[Parsed_showinfo_0 @ x] n: 3 pts: 9000"), None);
    }
}
