//! Tauri command endpoints grouped by domain.

pub mod ai_cmd;
pub mod audio;
pub mod browser_cmd;
pub mod cache;
pub mod dispatch;
pub mod export;
pub mod mask_intel;
pub mod mattes;
pub mod media;
pub mod playback;
pub mod preview;
pub mod preview_stream;
pub mod project;
pub mod recording;
pub mod snap;
pub mod system;
pub mod track_forward;
pub mod transit;
pub mod vcs;

pub(crate) use ai_cmd::*;
pub(crate) use audio::*;
pub(crate) use browser_cmd::*;
pub(crate) use cache::*;
pub(crate) use dispatch::*;
pub(crate) use export::*;
pub(crate) use mask_intel::*;
pub(crate) use mattes::*;
pub(crate) use media::*;
pub(crate) use playback::*;
pub(crate) use preview::*;
pub(crate) use preview_stream::*;
pub(crate) use project::*;
pub(crate) use recording::{
    octavius_recording_audio_devices, octavius_recording_cancel, octavius_recording_capabilities,
    octavius_recording_diagnostics, octavius_recording_discard, octavius_recording_pause,
    octavius_recording_resume, octavius_recording_save_diagnostics, octavius_recording_sources,
    octavius_recording_start, octavius_recording_status, octavius_recording_stop,
};
pub(crate) use snap::*;
pub(crate) use system::*;
pub(crate) use track_forward::*;
pub(crate) use transit::*;
pub(crate) use vcs::*;
