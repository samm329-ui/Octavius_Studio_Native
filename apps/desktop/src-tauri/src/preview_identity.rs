//! ORPV v2 frame identity — the wire contract between the native frame
//! producers and the single frontend canvas.
//!
//! A frame is never presented merely because it arrived. Every message
//! carries the identity of the preview context that produced it, its
//! supersession epoch, the content revision it was rendered from, a
//! monotonic publication sequence, and its exact timeline position.
//!
//! Wire layout (little-endian, 72-byte header, then RGBA8 pixels):
//!
//! ```text
//! 0   4  magic   = "ORPV"          (unchanged from v1)
//! 4   4  version = 2
//! 8   4  width
//! 12  4  height
//! 16  4  flags   (bit 0: GPU-generated readback)
//! 20  4  context_kind (1 Live, 2 PausedStill, 3 CachedPreview, 4 HistoricalVcs)
//! 24  8  context_id   (session identity; 1 = the canonical live context)
//! 32  8  generation   (supersession epoch, scoped to the context)
//! 40  8  revision     (project content revision at render time)
//! 48  8  sequence     (monotonic per attachment, across generations)
//! 56  8  timestamp_us (exact timeline time of the frame)
//! 64  8  frame_index  (frame grid defined by the context's immutable timebase)
//! 72  …  RGBA8 pixels, width × height × 4 bytes
//! ```
//!
//! `frame_index` is opaque to the presenter. Its timebase is defined by the
//! immutable `SequenceTimebase { num, den }` delivered in
//! [`PreviewStreamBinding`] at attach time; the frontend never recomputes
//! wall time from it. No floating-point frame-time math exists in the
//! presentation path.

use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;

/// Frame message magic: "ORPV" little-endian.
pub const FRAME_MAGIC: u32 = u32::from_le_bytes(*b"ORPV");
/// Wire format version. Unknown versions fail closed.
pub const FRAME_VERSION: u32 = 2;
/// Serialized header length, in bytes.
pub const HEADER_LEN: usize = 72;

/// Bit 0 of flags: the frame was produced by the GPU pipeline (still read
/// back to RGBA for the stream — informational only).
pub const FLAG_GPU_READBACK: u32 = 1;

/// Process-wide source of context ids. Frame attachments and historical VCS
/// sessions draw from the SAME sequence, so a historical context can never
/// collide numerically with a live attachment.
static CONTEXT_ID: AtomicU64 = AtomicU64::new(0);

pub fn next_context_id() -> u64 {
    CONTEXT_ID.fetch_add(1, Ordering::Relaxed) + 1
}

/// Which preview context produced a frame. Values are part of the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum PreviewContextKind {
    Live = 1,
    PausedStill = 2,
    CachedPreview = 3,
    HistoricalVcs = 4,
}

impl PreviewContextKind {
    pub fn as_u32(self) -> u32 {
        self as u32
    }

    /// Fail-closed decode: an unknown value is not a frame we may present.
    pub fn from_u32(value: u32) -> Option<Self> {
        match value {
            1 => Some(Self::Live),
            2 => Some(Self::PausedStill),
            3 => Some(Self::CachedPreview),
            4 => Some(Self::HistoricalVcs),
            _ => None,
        }
    }
}

/// Identity a producer attaches to the pixels it hands to the frame stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FramePublishIdentity {
    pub kind: PreviewContextKind,
    pub context_id: u64,
    pub generation: u64,
    pub revision: u64,
    pub frame_index: u64,
    pub timestamp_us: i64,
}

/// The active-context contract returned by `octavius_preview_attach_stream`.
///
/// This is the ONLY authority channel for the canvas: there is no
/// `octavius://preview-frame` event in the active architecture.
#[derive(Clone, Debug, Serialize)]
pub struct PreviewStreamBinding {
    pub version: u32,
    pub context_kind: u32,
    pub context_id: u64,
    pub generation: u64,
    pub revision: u64,
    /// Immutable timebase of `frame_index` for this context revision.
    pub timebase_num: u32,
    pub timebase_den: u32,
}

/// Write the 72-byte v2 header into `out`. Caller appends the RGBA payload.
pub fn write_header(
    out: &mut Vec<u8>,
    width: u32,
    height: u32,
    flags: u32,
    identity: &FramePublishIdentity,
    sequence: u64,
) {
    out.reserve(HEADER_LEN);
    out.extend_from_slice(&FRAME_MAGIC.to_le_bytes());
    out.extend_from_slice(&FRAME_VERSION.to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.extend_from_slice(&flags.to_le_bytes());
    out.extend_from_slice(&identity.kind.as_u32().to_le_bytes());
    out.extend_from_slice(&identity.context_id.to_le_bytes());
    out.extend_from_slice(&identity.generation.to_le_bytes());
    out.extend_from_slice(&identity.revision.to_le_bytes());
    out.extend_from_slice(&sequence.to_le_bytes());
    out.extend_from_slice(&identity.timestamp_us.to_le_bytes());
    out.extend_from_slice(&identity.frame_index.to_le_bytes());
    debug_assert_eq!(out.len(), HEADER_LEN);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity() -> FramePublishIdentity {
        FramePublishIdentity {
            kind: PreviewContextKind::HistoricalVcs,
            context_id: 0xDEAD_BEEF,
            generation: 7,
            revision: 42,
            frame_index: 1234,
            timestamp_us: -123_456,
        }
    }

    #[test]
    fn header_layout_matches_the_v2_contract() {
        let mut out = Vec::new();
        write_header(&mut out, 1920, 1080, FLAG_GPU_READBACK, &identity(), 99);
        assert_eq!(out.len(), HEADER_LEN);
        assert_eq!(&out[0..4], b"ORPV");
        assert_eq!(u32::from_le_bytes(out[4..8].try_into().unwrap()), 2);
        assert_eq!(u32::from_le_bytes(out[8..12].try_into().unwrap()), 1920);
        assert_eq!(u32::from_le_bytes(out[12..16].try_into().unwrap()), 1080);
        assert_eq!(u32::from_le_bytes(out[16..20].try_into().unwrap()), 1);
        assert_eq!(u32::from_le_bytes(out[20..24].try_into().unwrap()), 4);
        assert_eq!(u64::from_le_bytes(out[24..32].try_into().unwrap()), 0xDEAD_BEEF);
        assert_eq!(u64::from_le_bytes(out[32..40].try_into().unwrap()), 7);
        assert_eq!(u64::from_le_bytes(out[40..48].try_into().unwrap()), 42);
        assert_eq!(u64::from_le_bytes(out[48..56].try_into().unwrap()), 99);
        assert_eq!(i64::from_le_bytes(out[56..64].try_into().unwrap()), -123_456);
        assert_eq!(u64::from_le_bytes(out[64..72].try_into().unwrap()), 1234);
    }

    #[test]
    fn unknown_context_kind_fails_closed() {
        assert_eq!(PreviewContextKind::from_u32(0), None);
        assert_eq!(PreviewContextKind::from_u32(5), None);
        assert_eq!(PreviewContextKind::from_u32(u32::MAX), None);
        for kind in [
            PreviewContextKind::Live,
            PreviewContextKind::PausedStill,
            PreviewContextKind::CachedPreview,
            PreviewContextKind::HistoricalVcs,
        ] {
            assert_eq!(PreviewContextKind::from_u32(kind.as_u32()), Some(kind));
        }
    }
}
