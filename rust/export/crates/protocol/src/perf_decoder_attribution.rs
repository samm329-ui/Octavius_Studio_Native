//! Additive restart-attribution vocabulary for decode samples (v13 Phase 1).
//!
//! Split out of `perf_decoder` so that module stays under the 320-line limit.
//! Nothing here changes decoder scheduling: these types only name causes that
//! the decoder already observed at the decision point.

use serde::{Deserialize, Serialize};

/// Precision of the optional raw decoder PTS carried on a decode sample.
///
/// `VideoFrame.pts_ms` is either a rounded source time (one-shot path) or a
/// synthetic constant-step PTS (streaming reader). Neither is a raw decoder
/// PTS, so no sample may claim raw precision until the decoder protocol
/// carries integer PTS + timebase. See v13 Phase 1 "Raw PTS availability".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PtsPrecision {
    #[default]
    RoundedMsOrSynthetic,
    /// Reserved for a future decoder protocol change; never set today.
    Raw,
}

/// A genuine raw decoder PTS with its rational timebase (v13 Phase 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecoderPts {
    pub ticks: i64,
    pub time_base_num: i32,
    pub time_base_den: i32,
}

/// Identity of the source position a frame request wants (v13 Phase 1).
///
/// Project-timeline time and source-media time are distinct domains: a clip
/// at project 10 s referencing source 40 s must never conflate the two.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StillSourceRef {
    pub project_timeline_us: i64,
    pub source_media_us: i64,
    pub decoder_pts: Option<DecoderPts>,
    /// Opaque source frame index; -1 when unknown (never derived from fps).
    pub frame_index: i64,
}

impl StillSourceRef {
    /// Source-time-only reference used by the decoder, which knows the seek
    /// position but not the project timeline or a genuine source frame id.
    pub fn from_source_ms(source_ms: f64) -> Self {
        Self {
            project_timeline_us: 0,
            source_media_us: (source_ms * 1000.0) as i64,
            decoder_pts: None,
            frame_index: -1,
        }
    }
}

impl Default for StillSourceRef {
    fn default() -> Self {
        Self {
            project_timeline_us: 0,
            source_media_us: 0,
            decoder_pts: None,
            frame_index: -1,
        }
    }
}

/// Why a decoder stream was respawned (v13 Phase 1).
///
/// Cancellation and supersession are NOT respawn causes; they are recorded in
/// `frames_superseded` / `cancelled_requests` (plan §4a). Initial creation is
/// a separate `DecoderOpenKind::Initial`, never a failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RespawnCause {
    RequestedSeek {
        from: StillSourceRef,
        to: StillSourceRef,
        generation: u64,
    },
    BufferStarved {
        silent_us: i64,
        underruns: u32,
        coverage_us: i64,
    },
    StaleWindow {
        coverage_us: i64,
        to: StillSourceRef,
        discarded_frames: u32,
    },
    DeadProcess {
        exit_code: Option<i32>,
    },
}

/// Whether a stream open is the provider's first window or a replacement.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum DecoderOpenKind {
    Initial,
    Respawn(RespawnCause),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_ref_rejects_invented_precision_and_frames() {
        let r = StillSourceRef::from_source_ms(40_000.0);
        assert_eq!(r.source_media_us, 40_000_000);
        assert_eq!(r.project_timeline_us, 0, "decoder must not invent project time");
        assert_eq!(r.decoder_pts, None, "no raw PTS is available today");
        assert_eq!(r.frame_index, -1, "no source frame id from fps");
        assert_eq!(StillSourceRef::default().frame_index, -1);
    }
}
