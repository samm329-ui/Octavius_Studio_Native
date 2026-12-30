//! `octavius-captions` — offline caption engine for the Octavius timeline.
//!
//! Input: timeline audio as 16 kHz mono PCM WAV.
//! Output: typed segments with per-word timings and `is_power` flags.
//! No SRT/VTT, no export, no network at inference (D-11/D-12/D-03).

pub mod alignment;
pub mod audio;
#[cfg(feature = "content-cache")]
pub mod cache;
pub mod caption_layer;
pub mod config;
pub mod error;
pub mod inference;
pub mod language;
pub mod llm;
pub mod models;
pub mod observability;
pub mod pipeline;
pub mod power;
pub mod quality;
pub mod quality_validate;
pub mod scoring;
pub mod speakers;
pub mod text;
pub mod types;
pub mod util;
pub mod word;

pub use config::{PipelineConfig, PowerWordRules};
pub use error::{CaptionError, ErrorCode};
pub use inference::{EngineBundle, TextRefiner, TimedTranscript, Transcriber, WordAligner};
pub use pipeline::run_pipeline;
pub use speakers::{SpeakerAttribution, SpeakerMethod, SpeakerTurn};
pub use types::{
    AdaptiveThresholds, AlignmentMethod, AudioMetrics, CaptionOptions, Chunk, Intensity, Language, LlmMode,
    PipelineMetrics, PipelineResult, ProgressEvent, ProgressPhase, Profile, ScoringMode,
    Segment, TimedText, Word,
};
