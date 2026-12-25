//! # octavius-mds
//!
//! Core of the Octavius Master Diagnostic Session (MDS): a unified typed
//! event/trace model, activity-state manager (idle interaction vs idle
//! runtime), bounded non-blocking event queue, background collector with
//! adaptive sampling, crash-safe session artifacts, visual-state evidence,
//! subsystem/media capability registries and automated post-session analysis.
//!
//! This crate has no dependency on the Tauri shell or media crates so it can
//! be unit-tested quickly. The shell provides a [`session::ResourceProbe`]
//! implementation that reuses existing telemetry (`resource_telemetry`,
//! `ner_protocol::resource_pressure`, `preview_perf`) without duplicating it.

pub mod activity;
pub mod analysis;
pub mod buffer;
pub mod clock;
pub mod integrations;
pub mod registry;
pub mod schema;
pub mod session;
pub mod visual;

pub use activity::{
    global_activity, ActivityManager, ActivitySnapshot, InteractionKind, InteractionState,
    MeasurementProfile, MeasurementState, RuntimeState, RuntimeWorkKind, WorkLease,
};
pub use analysis::{analyze_session_dir, Finding, FindingClass};
pub use buffer::{BufferStats, EventQueue};
pub use schema::{
    ErrorClass, EventKind, MdsEvent, Outcome, Subsystem, ARTIFACT_SCHEMA_VERSION,
    EVENT_SCHEMA_VERSION,
};
pub use session::{
    CacheSnapshot, ChildProcessSample, NoopProbe, ResourceProbe, ResourceProbeSample, SessionConfig,
    SessionEnvironment, SessionManifest, SessionOutcome, SessionRecorder,
};
pub use visual::{
    analyze_rgba_region, compare_expected, detect_background_mismatch, evaluate_visual_record,
    ExpectedVisualProps, FramePixelEvidence, Geometry, RegionRect, RenderEvidence, TextLayoutEvidence,
    VisualDifference, VisualMismatch, VisualStateRecord, VisualStyle,
};
