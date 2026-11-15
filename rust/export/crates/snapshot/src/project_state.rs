use ner_protocol::snapshot::{Effect, ExportSnapshot, TimeRange, Transform as SnapshotTransform};
use std::collections::HashMap;

use anyhow::Result;

// ─── Canonical render contract ──────────────────────────────────────────────
//
// Mirrors video-editor/.../render/export/types.ts. The snapshot writer emits
// ONLY these names; from_snapshot consumes ONLY these names. Legacy editor
// names (positionX/positionY/rotation/scale) are migrated at the writer
// boundary and never flow into the snapshot. Effect-param keyframes follow the
// `effect.{effectId}.{param}` convention (canonical_keys::EFFECT_PARAM_KEY_PREFIX).

#[derive(Debug, Clone)]
pub struct ProjectState {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration_ms: f64,
    pub background: ner_protocol::snapshot::Background,
    pub tracks: Vec<Track>,
    pub clips: Vec<Clip>,
    pub transitions: Vec<Transition>,
    pub keyframe_tracks: HashMap<String, HashMap<String, KeyframeTrack>>,
    pub fonts: Vec<ner_protocol::snapshot::Font>,
    pub global_grading: ner_protocol::snapshot::GlobalGrading,
    pub total_frames: u64,
}

#[derive(Debug, Clone)]
pub struct Track {
    pub id: String,
    pub track_type: String,
    pub order: u32,
    pub muted: bool,
    pub hidden: bool,
    pub clip_ids: Vec<String>,
    /// Track solo (audio tracks only). Mirrors ExportTrack.solo.
    pub solo: bool,
    /// Track-scoped insert chain. Mirrors ExportTrack.effects.
    pub effects: Vec<Effect>,
}

#[derive(Debug, Clone)]
pub struct Clip {
    pub id: String,
    /// Display name (drives name burn-ins; never affects timing/geometry).
    pub name: String,
    pub clip_type: ClipType,
    pub track_id: String,
    pub display: TimeRange,
    pub trim: TimeRange,
    pub transform: SnapshotTransform,
    pub details: HashMap<String, serde_json::Value>,
    pub effects: Vec<Effect>,
    pub keyframe_ids: Vec<String>,
    pub source_fps: Option<f64>,
    pub source_duration: Option<f64>,
    pub is_merged: bool,
    pub merged_clip_data: Vec<MergedClipEntry>,
    pub colormatte_color: Option<[u8; 4]>,
}

impl Clip {
    pub fn with_details(mut self, details: HashMap<String, serde_json::Value>) -> Self {
        self.details = details;
        self
    }
}

#[derive(Debug, Clone)]
pub struct MergedClipEntry {
    pub id: String,
    pub clip_type: ClipType,
    pub display: TimeRange,
    pub trim: TimeRange,
    pub transform: SnapshotTransform,
    pub details: HashMap<String, serde_json::Value>,
    pub effects: Vec<Effect>,
    pub keyframe_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ClipType {
    Video,
    Image,
    Text,
    Caption,
    Audio,
    Adjustment,
    ColorMatte,
    Merged,
    Shape,
    MotionGraphic,
    Illustration,
    Overlay,
}

#[derive(Debug, Clone)]
pub struct Transition {
    pub id: String,
    pub kind: String,
    pub outgoing_clip_id: String,
    pub incoming_clip_id: Option<String>,
    pub duration_ms: f64,
    pub easing: String,
    pub params: HashMap<String, f64>,
    /// Resolved transition controls (JS `defaultUniforms` + user params merged),
    /// when the snapshot provided them. Used in preference to `params` so the
    /// native runtime renders the exact same values the editor preview shows.
    pub resolved_controls: HashMap<String, f64>,
    pub alignment: String,
    /// Editor placement: IN (fade in from black), OUT (fade out to black),
    /// BETWEEN (two real clips). Mirrors the editor's
    /// `placement ?? (incomingClipId ? "BETWEEN" : "OUT")` inference.
    pub placement: TransitionPlacement,
    /// Direction reversal flag from the timeline transition instance.
    pub reverse: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionPlacement {
    In,
    Out,
    Between,
}

impl TransitionPlacement {
    /// Resolve from the serialized placement field, falling back to the
    /// editor's inference rule when absent: null incoming ⇒ OUT.
    pub fn resolve(placement: Option<&str>, incoming_clip_id: Option<&str>) -> Self {
        match placement {
            Some("IN") | Some("in") => TransitionPlacement::In,
            Some("OUT") | Some("out") => TransitionPlacement::Out,
            Some("BETWEEN") | Some("between") => TransitionPlacement::Between,
            Some(other) => {
                tracing::warn!(
                    "[TRANSITION] unknown placement '{}' — inferring from incoming_clip_id",
                    other
                );
                match incoming_clip_id {
                    Some(_) => TransitionPlacement::Between,
                    None => TransitionPlacement::Out,
                }
            }
            None => match incoming_clip_id {
                Some(_) => TransitionPlacement::Between,
                None => TransitionPlacement::Out,
            },
        }
    }
}

#[derive(Debug, Clone)]
pub struct KeyframeTrack {
    pub property: String,
    pub keyframes: Vec<Keyframe>,
    pub default_value: f64,
}

#[derive(Debug, Clone)]
pub struct Keyframe {
    pub time: f64,
    pub value: f64,
    pub interpolation: String,
    /// Per-segment outgoing bezier handle [dx, dy] (only for bezier segments).
    pub out_handle: Option<[f64; 2]>,
    /// Per-segment incoming bezier handle [dx, dy] (only for bezier segments).
    pub in_handle: Option<[f64; 2]>,
    /// Preset id for "preset" interpolation segments.
    pub preset_id: Option<String>,
    /// Preset params (`amount` / `amplitude` / `frequency` / `damping` / ...).
    pub preset_params: Option<std::collections::HashMap<String, f64>>,
}

impl ProjectState {
    pub fn from_snapshot(snapshot: ExportSnapshot) -> Result<Self> {
        // Phase 1.5: Validate the snapshot before evaluation can assume it
        // is internally consistent. Validation never modifies rendering
        // behavior — it only validates and reports.
        let validation = crate::validate::validate_snapshot(&snapshot);
        if !validation.valid {
            let first = &validation.structural_errors[0];
            anyhow::bail!("snapshot validation failed: {}", first);
        }

        let tracks: Vec<Track> = snapshot
            .tracks
            .into_iter()
            .map(|t| Track {
                id: t.id,
                track_type: t.track_type,
                order: t.order,
                muted: t.muted,
                hidden: t.hidden,
                clip_ids: t.clip_ids,
                solo: t.solo,
                effects: t.effects,
            })
            .collect();

        let clips: Vec<Clip> = snapshot
            .clips
            .into_iter()
            .map(|c| -> Result<Clip> {
                let is_merged = c.is_merged.unwrap_or(false)
                    || c.clip_type == "merged"
                    || c.merged_clip_data.as_ref().map_or(false, |d| !d.is_empty());
                let clip_type = if is_merged {
                    ClipType::Merged
                } else {
                    match c.clip_type.as_str() {
                        "video" => ClipType::Video,
                        "image" => ClipType::Image,
                        "text" => ClipType::Text,
                        "caption" => ClipType::Caption,
                        "audio" => ClipType::Audio,
                        "adjustment" => ClipType::Adjustment,
                        "colormatte" | "color-matte" => ClipType::ColorMatte,
                        "merged" => ClipType::Merged,
                        "shape" => ClipType::Shape,
                        "motion-graphic" => ClipType::MotionGraphic,
                        "illustration" => ClipType::Illustration,
                        "overlay" => ClipType::Overlay,
                        // Never silently coerce unknown types into Video.
                        other => {
                            anyhow::bail!("unsupported clip type '{other}' in snapshot")
                        }
                    }
                };

                let colormatte_color = if clip_type == ClipType::ColorMatte {
                    c.details
                        .get("color")
                        .and_then(|v| v.as_str())
                        .and_then(|hex| parse_hex_color(hex))
                } else {
                    None
                };

                let merged_clip_data: Vec<MergedClipEntry> = c
                    .merged_clip_data
                    .unwrap_or_default()
                    .into_iter()
                    .map(|mc| -> Result<MergedClipEntry> {
                        let mc_type = match mc.clip_type.as_str() {
                            "video" => ClipType::Video,
                            "image" => ClipType::Image,
                            "text" => ClipType::Text,
                            "caption" => ClipType::Caption,
                            "colormatte" | "color-matte" => ClipType::ColorMatte,
                            "merged" => ClipType::Merged,
                            // Never silently coerce unknown types into Video.
                            other => {
                                anyhow::bail!("unsupported merged clip type '{other}' in snapshot")
                            }
                        };
                        Ok(MergedClipEntry {
                            id: mc.id,
                            clip_type: mc_type,
                            display: mc.display,
                            trim: mc.trim,
                            transform: mc.transform,
                            details: mc.details,
                            effects: mc.applied_effects,
                            keyframe_ids: mc.keyframe_ids,
                        })
                    })
                    .collect::<Result<Vec<_>>>()?;

                Ok(Clip {
                    id: c.id,
                    name: c.name,
                    clip_type,
                    track_id: c.track_id,
                    display: c.display,
                    trim: c.trim,
                    transform: c.transform,
                    details: c.details,
                    effects: c.applied_effects,
                    keyframe_ids: c.keyframe_ids,
                    source_fps: c.source_fps,
                    source_duration: c.source_duration,
                    is_merged,
                    merged_clip_data,
                    colormatte_color,
                })
            })
            .collect::<Result<Vec<_>>>()?;

        let transitions: Vec<Transition> = snapshot
            .transitions
            .into_iter()
            .map(|t| Transition {
                id: t.id,
                kind: t.kind,
                outgoing_clip_id: t.outgoing_clip_id,
                placement: TransitionPlacement::resolve(
                    t.placement.as_deref(),
                    t.incoming_clip_id.as_deref(),
                ),
                incoming_clip_id: t.incoming_clip_id,
                duration_ms: t.duration_ms,
                easing: t.easing,
                params: t.params,
                resolved_controls: t.resolved_controls.clone(),
                alignment: t.alignment,
                reverse: t.reverse,
            })
            .collect();

        let keyframe_tracks = snapshot
            .keyframes_by_clip
            .into_iter()
            .map(|(clip_id, tracks)| {
                let parsed = tracks
                    .into_iter()
                    .map(|(prop, kt)| {
                        (
                            prop,
                            KeyframeTrack {
                                property: kt.property,
                                keyframes: kt
                                    .keyframes
                                    .into_iter()
                                    .map(|k| Keyframe {
                                        time: k.time,
                                        value: k.value,
                                        // Per-segment semantics (spec §Phase 7):
                                        // the OUTGOING interpolation of the
                                        // left keyframe governs the segment.
                                        interpolation: k
                                            .outgoing_interpolation
                                            .clone()
                                            .unwrap_or(k.interpolation.clone()),
                                        out_handle: k.out_handle,
                                        in_handle: k.in_handle,
                                        preset_id: k.preset_id,
                                        preset_params: k.preset_params,
                                    })
                                    .collect(),
                                default_value: kt.default_value,
                            },
                        )
                    })
                    .collect();
                (clip_id, parsed)
            })
            .collect();

        Ok(Self {
            width: snapshot.width,
            height: snapshot.height,
            fps: snapshot.fps,
            duration_ms: snapshot.duration_ms,
            background: snapshot.background,
            tracks,
            clips,
            transitions,
            keyframe_tracks,
            fonts: snapshot.fonts,
            global_grading: snapshot.global_grading,
            total_frames: snapshot.total_frames as u64,
        })
    }
}

fn parse_hex_color(hex: &str) -> Option<[u8; 4]> {
    let hex = hex.trim_start_matches('#');
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some([r, g, b, 255])
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some([r, g, b, a])
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ner_protocol::snapshot::canonical;
    use ner_protocol::snapshot::{
        Background, ExportClip, ExportSnapshot, ExportTrack, GlobalGrading, TimeRange, Transform,
    };

    fn base_snapshot() -> ExportSnapshot {
        ExportSnapshot {
            version: ner_protocol::snapshot::SNAPSHOT_VERSION,
            evaluator_version: 1,
            scene_revision: 1,
            id: "test".to_string(),
            name: "Test".to_string(),
            fps: 30.0,
            width: 320,
            height: 180,
            duration_ms: 1000.0,
            start_frame: 0,
            end_frame: 30,
            total_frames: 31,
            background: Background {
                bg_type: "color".to_string(),
                value: "#000000".to_string(),
            },
            tracks: vec![ExportTrack {
                id: "track-1".to_string(),
                track_type: "video".to_string(),
                group: "video".to_string(),
                name: "Video".to_string(),
                order: 0,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["clip-1".to_string()],
                format: None,
                solo: false,
                effects: vec![],
            }],
            clips: vec![ExportClip {
                id: "clip-1".to_string(),
                clip_type: "colormatte".to_string(),
                track_id: "track-1".to_string(),
                name: "Red".to_string(),
                display: TimeRange {
                    from: 0.0,
                    to: 1000.0,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: 1000.0,
                },
                transform: Transform {
                    x: 0.0,
                    y: 0.0,
                    scale_x: 1.0,
                    scale_y: 1.0,
                    rotate: 0.0,
                    opacity: 1.0,
                    flip_x: false,
                    flip_y: false,
                    anchor_x: 0.5,
                    anchor_y: 0.5,
                },
                details: std::collections::HashMap::new(),
                applied_effects: vec![],
                keyframe_ids: vec![],
                source_fps: None,
                source_duration: None,
                is_merged: None,
                merged_clip_data: None,
            }],
            transitions: vec![],
            keyframes_by_clip: std::collections::HashMap::new(),
            fonts: vec![],
            global_grading: GlobalGrading {
                enabled: false,
                params: std::collections::HashMap::new(),
            },
            master_volume: 1.0,
        }
    }

    #[test]
    fn snapshot_version_is_frozen_at_contract() {
        assert_eq!(ner_protocol::snapshot::SNAPSHOT_VERSION, 2);
        // Canonical keyframe names are the frozen contract.
        assert_eq!(canonical::X, "x");
        assert_eq!(canonical::ROTATE, "rotate");
        assert_eq!(canonical::SCALE_X, "scaleX");
        assert_eq!(canonical::EFFECT_PARAM_KEY_PREFIX, "effect.");
    }

    #[test]
    fn from_snapshot_maps_unsupported_types_explicitly() {
        for (raw, expected) in [
            ("shape", ClipType::Shape),
            ("motion-graphic", ClipType::MotionGraphic),
            ("illustration", ClipType::Illustration),
            ("overlay", ClipType::Overlay),
        ] {
            let mut snap = base_snapshot();
            snap.clips[0].clip_type = raw.to_string();
            // Hide the track so validation does not block non-renderable types
            // in the export range — this test verifies type mapping, not the
            // export guard.
            snap.tracks[0].hidden = true;
            let state = ProjectState::from_snapshot(snap).unwrap();
            assert_eq!(state.clips[0].clip_type, expected, "type '{raw}'");
        }
    }

    #[test]
    fn from_snapshot_rejects_unknown_clip_type() {
        let mut snap = base_snapshot();
        snap.clips[0].clip_type = "mystery-clip".to_string();
        let err = ProjectState::from_snapshot(snap).unwrap_err();
        assert!(err.to_string().contains("unsupported clip type"));
    }

    #[test]
    fn from_snapshot_accepts_camelcase_scale_alias() {
        let json = r#"{
            "version": 2, "evaluator_version": 1, "scene_revision": 1,
            "id": "t", "name": "t", "fps": 30.0, "width": 320, "height": 180,
            "duration_ms": 1000.0, "start_frame": 0, "end_frame": 30, "total_frames": 31,
            "clips": [{
                "id": "c1", "type": "video", "track_id": "t1",
                "display": {"from": 0.0, "to": 1000.0},
                "trim": {"from": 0.0, "to": 1000.0},
                "transform": {"x": 0.0, "y": 0.0, "scaleX": 2.0, "scaleY": 3.0,
                              "rotate": 45.0, "opacity": 1.0, "anchorX": 0.5, "anchorY": 0.5}
            }]
        }"#;
        let snap: ExportSnapshot = serde_json::from_str(json).unwrap();
        let state = ProjectState::from_snapshot(snap).unwrap();
        let t = &state.clips[0].transform;
        assert_eq!(t.scale_x, 2.0);
        assert_eq!(t.scale_y, 3.0);
        assert_eq!(t.rotate, 45.0);
        assert_eq!(t.anchor_x, 0.5);
        assert_eq!(t.anchor_y, 0.5);
    }

    #[test]
    fn from_snapshot_maps_merged_clip_type() {
        let mut snap = base_snapshot();
        // Editor sends type "video" with is_merged: true
        snap.clips[0].clip_type = "video".to_string();
        snap.clips[0].is_merged = Some(true);
        let state = ProjectState::from_snapshot(snap).unwrap();
        assert_eq!(state.clips[0].clip_type, ClipType::Merged);
        assert!(state.clips[0].is_merged);
    }

    #[test]
    fn from_snapshot_bridges_transition_reverse() {
        let mut snap = base_snapshot();
        snap.transitions = vec![ner_protocol::snapshot::ExportTransition {
            id: "tr-rev".to_string(),
            kind: "slide".to_string(),
            outgoing_clip_id: "clip-1".to_string(),
            incoming_clip_id: None,
            duration_ms: 500.0,
            alignment: "center".to_string(),
            easing: "linear".to_string(),
            params: std::collections::HashMap::new(),
            resolved_controls: std::collections::HashMap::new(),
            family: String::new(),
            shader: String::new(),
            reverse: true,
            placement: Some("OUT".to_string()),
        }];
        let state = ProjectState::from_snapshot(snap).unwrap();
        assert_eq!(state.transitions.len(), 1);
        assert_eq!(
            state.transitions[0].reverse, true,
            "ExportTransition.reverse must be preserved in ProjectState"
        );
    }
}
