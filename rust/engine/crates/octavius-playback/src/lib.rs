//! octavius-playback — native playback path (N5).
//!
//! TS sources:
//! - `player/live-playhead.ts`, `player/media-playhead.ts`
//! - `render/preview-cache/*` invalidation rules
//! - `audio/preview-mixer.ts` scheduling (WebAudio replaced by native sink;
//!   DSP math reused from `ner-audio`)
//!
//! Frame evaluation itself stays in `ner-evaluation`; this crate owns transport
//! + frame cache + audio sink binding.

pub mod audio_chain;
pub mod audio_export;
pub mod audio_session;
// Preparation identity is specified independently before runtime integration.
#[allow(dead_code)]
mod preparation_identity;
mod source_versions;
mod audio_trace;
pub mod audio_sink;
pub mod param_mailbox;
pub mod pcm_ring;
mod device_clock;
mod device_resampler;
#[cfg(test)]
mod color_chain;
pub mod effect_chain;
pub mod engine;
pub mod export_chain;
pub mod fast_path;
pub mod frame_cache;
#[cfg(test)]
mod keyframe_chain;
pub mod scene;
#[cfg(test)]
mod text_chain;
pub mod transition_chain;

pub use engine::{clamp_playback_rate, PlaybackEngine, TransportState};
