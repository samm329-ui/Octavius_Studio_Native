//! Mask Intelligence Engine — foundation layer.
//!
//! This crate owns the *logical* mask contract shared by every backend:
//!
//! - [`MaskAsset`] — a first-class, shareable mask asset (identity, source,
//!   tracking settings, corrections, revision).
//! - [`MaskSource`] — where a mask comes from (geometry, segmentation,
//!   paint, tracking, an imported matte sequence, or a composite).
//! - [`MatteFrame`] — a timestamped, soft-alpha per-frame matte (R8/R16F).
//! - [`MatteFrameProvider`] — timestamp-aware lookup used by the renderer to
//!   resolve any asset to a matte for a given source time.
//! - [`MaskRegistry`] — reference-based sharing (`mask -> effects`), so two
//!   effects consume one asset instead of duplicating segmentation work.
//! - [`MatteCache`] / [`MatteStore`] — revision-keyed in-memory cache and a
//!   persistent on-disk frame store with selective invalidation.
//! - [`CombineMode`] — After-Effects-compatible mask combination semantics.
//!
//! The crate deliberately has no renderer, decoder or inference dependency:
//! it can be consumed by the CPU evaluator, the GPU executor, the Tauri shell
//! and future segmentation backends without cycle risk.

pub mod asset;
pub mod backend;
pub mod cache;
pub mod combine;
pub mod error;
pub mod geometry;
pub mod inference;
pub mod manifest;
pub mod matte;
pub mod matte_input;
pub mod ort_probe;
pub mod ort_sys;
pub mod preprocess;
pub mod provider;
pub mod provider_dir;
pub mod registry;
pub mod refine;
pub mod sam2_engine;
pub mod source;
pub mod staging;
pub mod staging_gc;
pub mod store;
pub mod time;
pub mod vos_memory;
pub mod worker;

pub use asset::{CorrectionEvent, CorrectionKind, MaskAsset, MatteSettings, TrackingSettings};
pub use backend::{
    BackendCapabilities, MockSegmentationBackend, SegmentationBackend, SegmentationRequest,
    SegmentationResult, TrackStatusReport, TrackingState,
};
pub use cache::{cache_key, CacheEntry, MatteCache, MATTE_CACHE_BYTE_BUDGET};
pub use combine::{combine_stack, CombineMode};
pub use error::{MaskError, MaskResult};
pub use geometry::{extract_contour_points, select_connected_foreground, BezierPath, PathVertex, KAPPA};
pub use inference::{NativePromptSegmentationEngine, QualityMode};
pub use manifest::{
    compute_file_sha256, BundleArtifact, ModelInstallState, ModelManifest, ModelPackManager,
    ModelStatusReport, Sam2VideoBundleManifest,
};
pub use matte::{f16_to_f32, f32_to_f16, MatteFormat, MatteFrame};
pub use matte_input::{
    MatteAlpha, MatteInput, MatteTimeDomain, MissingMattePolicy, ResolvedMatte,
};
pub use preprocess::{
    preprocess_image_tensor, slice_and_resample_logits, PreprocessGeometry, LOGIT_SIZE, SAM_MEAN,
    SAM_STD, TARGET_SIZE,
};
pub use provider::{InMemoryMatteProvider, MatteFrameProvider};
pub use provider_dir::DirectoryMatteProvider;
pub use registry::MaskRegistry;
pub use refine::{refine_frame, MatteRefine};
pub use source::{
    CompositeLayer, GeometryKind, MaskSource, MatteSequence, PaintedSource, PromptPolarity,
    SegmentationSource, SelectionPrompt, TrackDirection, TrackStrategy, TrackedSource,
};
pub use staging::{
    gc_unreferenced_versions, sweep_stale_staging, MatteSetSpec, MatteSetStager, StagedMatteSet,
    STAGING_BACKEND_ID,
};
pub use store::{MaskManifest, MatteStore};
pub use time::{FrameKey, MediaTime, RationalTimeBase, SourceFrameKey};
pub use vos_memory::{
    MemorySlot, VosMemoryBank, MAX_MEMORY_SLOTS, MAX_OBJECT_POINTERS, MEMORY_FEATURE_DIM,
};
pub use worker::{HostResidentSession, InferenceTask, InferenceWorkerHandle};

#[cfg(test)]
mod provider_dir_tests;
#[cfg(test)]
mod staging_tests;

/// Current on-disk matte file format version.
pub const MATTE_FILE_VERSION: u8 = 1;
