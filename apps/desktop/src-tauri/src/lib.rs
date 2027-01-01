//! octavius-tauri-shell ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â additive bridge only.
//!
//! RULE: the React UI in `../editor-ui` is loaded EXACTLY as-is
//! (devUrl ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ Next dev server). Nothing here changes visuals or behavior.
//! These `octavius_*` commands delegate to the EXISTING engine crates
//! (`../../rust/engine/crates/*` + `native-export-runtime/crates/*`).
//! The web UI does NOT call them yet ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â that wiring happens only after the
//! side-by-side diff report (playback / timeline / transitions).
//!
//! PHASE 1 (2026-09-17): the shell is now a STATEFUL host. It owns one managed
//! [`AppState`] holding the real `octavius-app::Store` (project + undo history
//! + clipboard). Every editing command ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â new / save / load / probe / import /
//! dispatch / undo / redo / read-state ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â operates on that one authoritative
//! native project. This is the single structural prerequisite the audit names
//! for the whole native editing path (dispatch, undo/redo, selectors,
//! persistence, and the future transport/cache/asset-list commands all need
//! this to exist first). It turns the engine from "a library the shell links"
//! into "a library the shell uses" (plan: operationalize the engine).

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use tauri::ipc::Channel;
use tauri::State;

// Rust AI Gateway shell surface (bridge-wiring gate ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§1): every registered
// command must be DEFINED in this file. These eight thin endpoints take
// `State<'_, AppState>` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the one managed state ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â and delegate to the single
// implementation in `ai::gateway`, re-rooting to the vault at `&state.ai`.
use ai::credentials::AiStatus;
use ai::gateway::{ConnectionTest, LlmRequest, LlmResponse};
use ai::streaming::GatewayEvent;

pub mod ai;
pub mod browser;
pub mod error_envelope;
pub mod html_dom;
pub mod mask_tracking;
pub mod media_fetch;
pub mod media_providers;
pub mod proxy;
pub mod media_search;
mod preview_perf;
mod mds;
mod media_slot_metrics;
mod process_lifecycle;
mod resource_telemetry;
mod export_payload;
mod resource_governor;
pub mod preview_pipeline;
pub mod preview_render;
pub mod frame_stream;
pub mod source_monitor;
pub mod preview_surface;
pub mod historical_preview;
pub mod monitor_presentation;
pub mod preview_identity;
mod preview_diag;
mod preview_production_diag;
pub mod gstreamer_runtime;
mod preview_edit_trace;
mod preview_scheduler;
pub mod research;
mod startup_probe;
use media_providers::MediaProviderCache;
use preview_render::commands::{
    octavius_preview_render_cancel, octavius_preview_render_clear,
    octavius_preview_render_generate, octavius_preview_render_set_enabled,
    octavius_preview_render_status,
};
use preview_pipeline::{
    preview_size, FrameControl, FrameScheduler, LastFrameTap, PreviewQuality, PreviewRing,
    PreviewRunState, PreviewSettings, PreviewTiming, PreviewWaker, SequenceGeometry, SnapshotCache,
};

// Engine crates ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â reused as-is, never forked.
use octavius_app::changed_slices;
use octavius_app::dispatch::Store;
use octavius_app::export_manager::{ExportJob, ExportManager};
use octavius_app::media_ops::{
    file_size_bytes,
    import_media_file_with_provenance, kind_for_extension, media_rows, mime_for_extension,
};
use octavius_app::persistence_ops;
use octavius_app::timeline_ops::DropIntent;
use octavius_core::commands::EditorCommand;
use octavius_core::model::{AssetProvenance, ClipType};
use octavius_core::selectors::{select_canvas, select_duration, select_fps};
use octavius_playback::audio_sink::{AudioSink, PreviewAudioSink};
use octavius_playback::frame_cache::{FrameCache, FrameKey, RgbaFrame};
use octavius_playback::{clamp_playback_rate, PlaybackEngine, TransportState};

// Tauri traits for the native playback clock thread (AppHandle::state / emit).
use tauri::Emitter;
use tauri::Manager;

// Scene evaluation (Phase 7) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â reused as-is. `EvaluatedFrame` is not
// serde-serializable, so the bridge projects it into a JSON-safe view.
use base64::Engine as _;
use ner_evaluation::types::EvaluatedFrame;
// The export format wire enums. Named on import so `Container` here means the
// export container and not `research_acquisition::ValidationStage::Container`,
// which is a different thing with the same name.
use ner_protocol::messages::{AudioCodec, Container, Quality, VideoCodec};
use octavius_playback::scene::evaluate_scene;
use octavius_playback::scene::FrameFetchFailure;
use octavius_playback::scene::FrameFetchFailureReason;

// ---------------------------------------------------------------------------
// Managed application state ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the native editing host.
// ---------------------------------------------------------------------------

/// PR2 preroll state: one armed play request.
///
/// Arming a play while the native preview is enabled does NOT anchor the
/// transport; instead it records exactly which frame the play will start on,
/// and the playback clock promotes the request to a real play once the render
/// worker has published that frame into the delivery ring — or after
/// [`PREROLL_MAX_WAIT`], whichever comes first (forced start). The request
/// carries the full render identity so promotion can only happen for pixels
/// that are provably "the frame this play begins with":
///
/// * `generation` — captured AFTER the arm bump; any later explicit
///   transition (seek/pause/another play/project replacement) produces newer
///   generations and abandons the request,
/// * `revision` — the content era the frame was rendered from,
/// * `time_ms` — the start playhead (`play()` rewinds to 0 when parked at the
///   end, so the arm computes the same start the engine will use),
/// * `fps` — the frame grid the start playhead quantizes on.
// Eq is unavailable once f64s ride along; equality is only asserted via

pub mod models;
pub use models::*;

pub mod state;
pub use state::*;

pub mod preview_loop;
pub use preview_loop::*;

pub mod playback_clock;
pub(crate) use playback_clock::*;

pub mod commands;
pub use commands::*;
pub use preview_surface::*;

pub mod app;
pub use app::run;

#[cfg(test)]
mod tests;
