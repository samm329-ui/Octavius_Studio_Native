//! `ner-curves`: Authoritative native keyframe evaluation, Bézier solvers, easing catalogs and time conversion.
//!
//! Provides the single source of truth for parameter curve interpolation across
//! timeline editing, preview rendering, and production video export.

pub mod curves;
pub mod derivatives;
pub mod easing;
pub mod sampler;
pub mod time;

pub use curves::{
    align_continuous_bezier_handles, compute_auto_bezier_handles, solve_cubic_bezier,
    solve_cubic_bezier_derivative, InterpolationMode,
};
pub use derivatives::evaluate_preset_derivative;

pub use easing::evaluate_preset;
pub use sampler::{sample_track, segment_progress, cubic_segment_controls, cubic_progress_integral, CurveKeyframe};
pub use time::{RationalFrameRate, Ticks, TICKS_PER_SECOND};
