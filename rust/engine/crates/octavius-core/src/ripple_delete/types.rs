use crate::commands::RippleScope;
use crate::model::{Clip, TimeRange, Transition};
use std::collections::BTreeMap;
use serde::Serialize;

pub const MIN_CLIP_MS: f64 = 100.0;

#[derive(Debug, Clone, PartialEq)]
pub struct RippleOperation {
    pub regions: Vec<TimeRange>,
    pub scope: RippleScope,
    pub preserve_linked_sync: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeResolution {
    pub explicit_track_ids: Vec<String>,
    pub implicit_linked_track_ids: Vec<String>,
    pub blocked_track_ids: Vec<String>,
    pub effective_track_ids: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RippleBlock {
    pub kind: String,
    pub track_id: Option<String>,
    pub clip_id: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RippleWarning {
    pub kind: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RippleUpdate {
    pub new_display: TimeRange,
    pub new_trim: TimeRange,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MarkerDelta {
    pub marker_id: String,
    pub new_time_ms: f64,
    pub new_end_time_ms: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClipVersion {
    pub from: f64,
    pub to: f64,
    pub track_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RippleSummary {
    pub removed_ms: f64,
    pub affected_tracks: usize,
    pub clips_removed: usize,
    pub clips_split: usize,
    pub clips_trimmed: usize,
    pub clips_moved: usize,
    pub empty_range: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RipplePlan {
    pub regions: Vec<TimeRange>,
    pub scope: ScopeResolution,
    pub deletes: Vec<String>,
    pub updates: BTreeMap<String, RippleUpdate>,
    pub creates: Vec<Clip>,
    pub split_new_ids_by_original: BTreeMap<String, Vec<String>>,
    pub moves: BTreeMap<String, f64>,
    pub transition_removed_ids: Vec<String>,
    pub transition_updated: BTreeMap<String, Transition>,
    pub playhead_to: f64,
    pub selection_to: Vec<String>,
    pub marker_deltas: Vec<MarkerDelta>,
    pub blocked: Vec<RippleBlock>,
    pub warnings: Vec<RippleWarning>,
    pub summary: RippleSummary,
    pub baseline: BTreeMap<String, ClipVersion>,
    pub region_key: String,
    pub valid: bool,
    pub validation_errors: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RippleImpactPolicy {
    pub duration_threshold_ms: f64,
    pub clip_count_threshold: usize,
    pub track_count_threshold: usize,
    pub confirm_on_protected_conflict: bool,
}

pub const DEFAULT_RIPPLE_IMPACT_POLICY: RippleImpactPolicy = RippleImpactPolicy {
    duration_threshold_ms: 10_000.0,
    clip_count_threshold: 20,
    track_count_threshold: 4,
    confirm_on_protected_conflict: true,
};
