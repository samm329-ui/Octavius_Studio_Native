//! Canonical audio-session ownership layer (Gate 2).
//!
//! Octavius owns the project. The audio session is a **zero-copy view** over it — never a
//! persisted or duplicated representation. This crate provides:
//!
//! - **Timebase math** ([`timebase`]) — the normative frame/sample/ms conversions around the
//!   persisted f64-millisecond timeline.
//! - **Stable fingerprints** ([`fingerprint`]) — proving the audio session survives JSON
//!   round-trips intact and video state is untouched.
//! - **Session views** ([`session`]) — zero-copy audio tracks/clips/effects references.
//! - **Resolution reports** ([`resolve`]) — loud, structured reports for unsupported
//!   processors and missing media. No panics, no substitutions, no silent skips.
//!
//! It performs no DSP, no playback, no audio-thread work, and no serialization beyond JSON
//! decoding for tests. See `docs/audio-session-architecture/*.md` for the binding contracts.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod fingerprint;
pub mod resolve;
pub mod session;
pub mod timebase;

pub use fingerprint::{audio_fingerprint, video_fingerprint};
pub use resolve::{ChainResolution, ChainState, MediaIssue, MediaIssueKind, missing_media, referenced_keyframes, resolve_effect_chains};
pub use session::{AudioSessionView, SessionStats};
