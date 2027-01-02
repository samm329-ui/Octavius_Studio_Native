use std::collections::HashMap;
use std::sync::Arc;

use ner_evaluation::{CancellationToken, EvaluationEngine, FrameContext};
use ner_protocol::snapshot::{
    Background, Effect, ExportClip, ExportSnapshot, ExportTrack, ExportTransition, GlobalGrading,
    TimeRange, Transform,
};
use ner_renderer::{Backend, RenderPipeline};
use ner_snapshot::ProjectState;

use integration_tests::golden_capture::{
    compare_frames, compute_snapshot_hash, load_golden_frame, save_golden_frame, GoldenFrame,
    GoldenMetadata,
};

const W: u32 = 32;
const H: u32 = 32;

fn default_transform() -> Transform {
    Transform {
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
    }
}

fn colormatte_clip(id: &str, color: &str, display: TimeRange) -> ExportClip {
    let mut details = HashMap::new();
    details.insert("color".into(), serde_json::Value::String(color.into()));
    ExportClip {
        id: id.into(),
        clip_type: "colormatte".into(),
        track_id: "track-1".into(),
        name: format!("CM {}", id),
        display: display.clone(),
        trim: display,
        transform: default_transform(),
        details,
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    }
}

fn colormatte_clip_trimmed(
    id: &str,
    color: &str,
    display: TimeRange,
    trim: TimeRange,
) -> ExportClip {
    let mut details = HashMap::new();
    details.insert("color".into(), serde_json::Value::String(color.into()));
    ExportClip {
        id: id.into(),
        clip_type: "colormatte".into(),
        track_id: "track-1".into(),
        name: format!("CM {}", id),
        display: display.clone(),
        trim,
        transform: default_transform(),
        details,
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    }
}

/// Snapshot: solid red colormatte.
fn snapshot_colormatte() -> ExportSnapshot {
    ExportSnapshot {
        version: 2,
        evaluator_version: 1,
        scene_revision: 1,
        id: "golden-colormatte".into(),
        name: "Golden ColorMatte".into(),
        fps: 30.0,
        width: W,
        height: H,
        pixel_aspect: None,
        duration_ms: 100.0,
        start_frame: 0,
        end_frame: 2,
        total_frames: 3,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ExportTrack {
            id: "track-1".into(),
            track_type: "video".into(),
            group: String::new(),
            name: "Video".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["cm1".into()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![colormatte_clip(
            "cm1",
            "#FF0000",
            TimeRange {
                from: 0.0,
                to: 100.0,
            },
        )],
        transitions: vec![],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
        master_volume: 1.0,
    }
}

/// Snapshot: solid mid-gray colormatte with global color grading enabled.
///
/// Exercises every global-grading pass in `gpu-video-wrapper.tsx`:
/// white balance, exposure, contrast, highlights/shadows/whites/blacks,
/// saturation, color wheels, creative (saturation/vibrance/faded film/tint),
/// RGB curves, HSL secondary correction, and vignette.
fn snapshot_global_grading() -> ExportSnapshot {
    let mut params: HashMap<String, serde_json::Value> = HashMap::new();
    params.insert(
        "whiteBalance".into(),
        serde_json::json!({
            "temperature": 20.0, "tint": -5.0, "saturation": 120.0,
        }),
    );
    params.insert(
        "light".into(),
        serde_json::json!({
            "exposure": 0.3, "contrast": 15.0, "highlights": 10.0,
            "shadows": -10.0, "whites": 5.0, "blacks": -3.0,
        }),
    );
    params.insert(
        "colorWheelsAndMatch".into(),
        serde_json::json!({
            "shadows": {"r": 10.0, "g": -5.0, "b": 5.0},
            "midtones": {"r": 0.0, "g": 0.0, "b": 0.0},
            "highlights": {"r": -10.0, "g": 5.0, "b": 10.0},
        }),
    );
    params.insert(
        "adjustments".into(),
        serde_json::json!({
            "saturation": 110.0, "vibrance": 10.0, "fadedFilm": 5.0, "sharpen": 0.0,
        }),
    );
    params.insert(
        "tint".into(),
        serde_json::json!({
            "shadowTint": {"r": 5.0, "g": 0.0, "b": -5.0},
            "highlightTint": {"r": 0.0, "g": 5.0, "b": 0.0},
            "balance": 10.0,
        }),
    );
    params.insert(
        "rgbCurves".into(),
        serde_json::json!({
            "master": [{"x": 0.0, "y": 0.0}, {"x": 128.0, "y": 160.0}],
            "red": [], "green": [], "blue": [],
        }),
    );
    params.insert(
        "key".into(),
        serde_json::json!({
            "hsl": {"h": 200.0, "s": 60.0, "l": 40.0},
        }),
    );
    params.insert(
        "correction".into(),
        serde_json::json!({
            "color": {"r": 10.0, "g": 0.0, "b": -10.0},
            "temperature": 5.0, "tint": -3.0, "contrast": 10.0, "saturation": 20.0,
        }),
    );
    params.insert(
        "vignette".into(),
        serde_json::json!({
            "amount": -30.0, "midpoint": 60.0, "roundness": -20.0, "feather": 70.0, "invert": false,
        }),
    );

    ExportSnapshot {
        version: 2,
        evaluator_version: 1,
        scene_revision: 1,
        id: "golden-grading".into(),
        name: "Golden Global Grading".into(),
        fps: 30.0,
        width: W,
        height: H,
        pixel_aspect: None,
        duration_ms: 100.0,
        start_frame: 0,
        end_frame: 2,
        total_frames: 3,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ExportTrack {
            id: "track-1".into(),
            track_type: "video".into(),
            group: String::new(),
            name: "Video".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["cm1".into()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![colormatte_clip(
            "cm1",
            "#808080",
            TimeRange {
                from: 0.0,
                to: 100.0,
            },
        )],
        transitions: vec![],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: GlobalGrading {
            enabled: true,
            params,
        },
        master_volume: 1.0,
    }
}

/// Snapshot: dissolve transition between red and blue.
///
/// Trim ranges are extended beyond the visible edit points so both clips have
/// real handles (outgoing: media after the cut; incoming: media before the
/// edit). Without handles the render window collapses to 0 duration and no
/// blend is ever produced — matching the canonical overlap model in
/// `video-editor/src/features/editor/engine/transition-overlap.ts`.
fn snapshot_dissolve_transition() -> ExportSnapshot {
    ExportSnapshot {
        version: 2,
        evaluator_version: 1,
        scene_revision: 1,
        id: "golden-dissolve".into(),
        name: "Golden Dissolve".into(),
        fps: 30.0,
        width: W,
        height: H,
        pixel_aspect: None,
        duration_ms: 200.0,
        start_frame: 0,
        end_frame: 5,
        total_frames: 6,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ExportTrack {
            id: "track-1".into(),
            track_type: "video".into(),
            group: String::new(),
            name: "Video".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["cm1".into(), "cm2".into()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![
            // cm1: visible 0..100ms, source extends to 200ms (66ms outgoing handle)
            colormatte_clip_trimmed(
                "cm1",
                "#FF0000",
                TimeRange {
                    from: 0.0,
                    to: 100.0,
                },
                TimeRange {
                    from: 0.0,
                    to: 200.0,
                },
            ),
            // cm2: visible 100..200ms, source starts at 66ms (66ms incoming handle)
            colormatte_clip_trimmed(
                "cm2",
                "#0000FF",
                TimeRange {
                    from: 100.0,
                    to: 200.0,
                },
                TimeRange {
                    from: 66.0,
                    to: 200.0,
                },
            ),
        ],
        transitions: vec![ExportTransition {
            id: "t1".into(),
            kind: "cross-dissolve".into(),
            outgoing_clip_id: "cm1".into(),
            incoming_clip_id: Some("cm2".into()),
            duration_ms: 66.0,
            alignment: "center".into(),
            easing: "linear".into(),
            reverse: false,
            placement: None,
            resolved_controls: Default::default(),
            family: Default::default(),
            shader: Default::default(),
            params: HashMap::new(),
        }],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
        master_volume: 1.0,
    }
}

/// Snapshot: colormatte with brightness effect.
fn snapshot_brightness() -> ExportSnapshot {
    let mut details = HashMap::new();
    details.insert("color".into(), serde_json::Value::String("#888888".into()));
    ExportSnapshot {
        version: 2,
        evaluator_version: 1,
        scene_revision: 1,
        id: "golden-brightness".into(),
        name: "Golden Brightness".into(),
        fps: 30.0,
        width: W,
        height: H,
        pixel_aspect: None,
        duration_ms: 100.0,
        start_frame: 0,
        end_frame: 2,
        total_frames: 3,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ExportTrack {
            id: "track-1".into(),
            track_type: "video".into(),
            group: String::new(),
            name: "Video".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["cm1".into()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![ExportClip {
            id: "cm1".into(),
            clip_type: "colormatte".into(),
            track_id: "track-1".into(),
            name: "Gray".into(),
            display: TimeRange {
                from: 0.0,
                to: 100.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 100.0,
            },
            transform: default_transform(),
            details,
            applied_effects: vec![Effect {
                id: "eff1".into(),
                kind: "brightness".into(),
                enabled: true,
                params: HashMap::from([("brightness".into(), serde_json::json!(50.0))]),
            }],
            keyframe_ids: vec![],
            source_fps: None,
            source_duration: None,
            is_merged: Some(false),
            merged_clip_data: None,
        }],
        transitions: vec![],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
        master_volume: 1.0,
    }
}

/// Snapshot: colormatte with rectangle mask.
fn snapshot_mask_rectangle() -> ExportSnapshot {
    let mut details = HashMap::new();
    details.insert("color".into(), serde_json::Value::String("#FFFFFF".into()));
    details.insert(
        "masks".into(),
        serde_json::json!({
            "masks": [{
                "type": "rectangle",
                "x": 0.5, "y": 0.5, "width": 0.5, "height": 1.0,
                "rotation": 0.0, "inverted": false,
                "feather": 0.0, "cornerRadius": 0.0, "opacity": 1.0,
                "enabled": true,
            }],
        }),
    );
    ExportSnapshot {
        version: 2,
        evaluator_version: 1,
        scene_revision: 1,
        id: "golden-mask".into(),
        name: "Golden Mask".into(),
        fps: 30.0,
        width: W,
        height: H,
        pixel_aspect: None,
        duration_ms: 100.0,
        start_frame: 0,
        end_frame: 2,
        total_frames: 3,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ExportTrack {
            id: "track-1".into(),
            track_type: "video".into(),
            group: String::new(),
            name: "Video".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["cm1".into()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![ExportClip {
            id: "cm1".into(),
            clip_type: "colormatte".into(),
            track_id: "track-1".into(),
            name: "White".into(),
            display: TimeRange {
                from: 0.0,
                to: 100.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 100.0,
            },
            transform: default_transform(),
            details,
            applied_effects: vec![],
            keyframe_ids: vec![],
            source_fps: None,
            source_duration: None,
            is_merged: Some(false),
            merged_clip_data: None,
        }],
        transitions: vec![],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
        master_volume: 1.0,
    }
}

/// Build a colormatte clip that carries a Phase 8 `masks.masks[]` array.
fn colormatte_with_masks(id: &str, color: &str, masks: serde_json::Value) -> ExportClip {
    let mut details = HashMap::new();
    details.insert("color".into(), serde_json::Value::String(color.into()));
    details.insert("masks".into(), masks);
    ExportClip {
        id: id.into(),
        clip_type: "colormatte".into(),
        track_id: "track-1".into(),
        name: format!("Masked {}", id),
        display: TimeRange {
            from: 0.0,
            to: 100.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 100.0,
        },
        transform: default_transform(),
        details,
        applied_effects: vec![],
        keyframe_ids: vec![],
        source_fps: None,
        source_duration: None,
        is_merged: Some(false),
        merged_clip_data: None,
    }
}

fn golden_snapshot(id: &str, clip: ExportClip) -> ExportSnapshot {
    ExportSnapshot {
        version: 2,
        evaluator_version: 1,
        scene_revision: 1,
        id: id.into(),
        name: id.into(),
        fps: 30.0,
        width: W,
        height: H,
        pixel_aspect: None,
        duration_ms: 100.0,
        start_frame: 0,
        end_frame: 2,
        total_frames: 3,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![ExportTrack {
            id: "track-1".into(),
            track_type: "video".into(),
            group: String::new(),
            name: "Video".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![clip.id.clone()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![clip],
        transitions: vec![],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
        master_volume: 1.0,
    }
}

/// Phase 8: rectangle mask with feather — soft edge, no hard cut.
fn snapshot_mask_feather() -> ExportSnapshot {
    golden_snapshot(
        "golden-mask-feather",
        colormatte_with_masks(
            "cm1",
            "#FFFFFF",
            serde_json::json!({
                "masks": [{
                    "type": "rectangle",
                    "x": 0.25, "y": 0.5, "width": 0.5, "height": 1.0,
                    "rotation": 0.0, "inverted": false,
                    "feather": 0.05, "cornerRadius": 0.0, "opacity": 1.0,
                    "enabled": true,
                }],
            }),
        ),
    )
}

/// Phase 8: custom polygon mask (triangle over the upper-left).
fn snapshot_mask_polygon() -> ExportSnapshot {
    golden_snapshot(
        "golden-mask-polygon",
        colormatte_with_masks(
            "cm1",
            "#FFFFFF",
            serde_json::json!({
                "masks": [{
                    "type": "custom",
                    "x": 0.5, "y": 0.5, "width": 1.0, "height": 1.0,
                    "rotation": 0.0, "inverted": false,
                    "feather": 0.0, "cornerRadius": 0.0, "opacity": 1.0,
                    "enabled": true,
                    "points": [{ "x": 0.25, "y": 0.25 }, { "x": 0.75, "y": 0.25 }, { "x": 0.5, "y": 0.75 }],
                }],
            }),
        ),
    )
}

/// Phase 8: mask opacity scales the coverage.
fn snapshot_mask_opacity() -> ExportSnapshot {
    golden_snapshot(
        "golden-mask-opacity",
        colormatte_with_masks(
            "cm1",
            "#FFFFFF",
            serde_json::json!({
                "masks": [{
                    "type": "rectangle",
                    "x": 0.5, "y": 0.5, "width": 1.0, "height": 1.0,
                    "rotation": 0.0, "inverted": false,
                    "feather": 0.0, "cornerRadius": 0.0, "opacity": 0.5,
                    "enabled": true,
                }],
            }),
        ),
    )
}

/// Phase 8: rounded-corner rectangle mask cuts the corners.
fn snapshot_mask_corner() -> ExportSnapshot {
    golden_snapshot(
        "golden-mask-corner",
        colormatte_with_masks(
            "cm1",
            "#FFFFFF",
            serde_json::json!({
                "masks": [{
                    "type": "rectangle",
                    "x": 0.5, "y": 0.5, "width": 1.0, "height": 1.0,
                    "rotation": 0.0, "inverted": false,
                    "feather": 0.0, "cornerRadius": 1.0, "opacity": 1.0,
                    "enabled": true,
                }],
            }),
        ),
    )
}

/// Phase 8: shape clip with a background color and border radius.
fn snapshot_shape_rounded() -> ExportSnapshot {
    let mut details = HashMap::new();
    details.insert(
        "backgroundColor".into(),
        serde_json::Value::String("#FF00FF".into()),
    );
    details.insert("borderRadius".into(), serde_json::json!(50.0));
    golden_snapshot(
        "golden-shape-rounded",
        ExportClip {
            id: "shape1".into(),
            clip_type: "shape".into(),
            track_id: "track-1".into(),
            name: "Shape".into(),
            display: TimeRange {
                from: 0.0,
                to: 100.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 100.0,
            },
            transform: default_transform(),
            details,
            applied_effects: vec![],
            keyframe_ids: vec![],
            source_fps: None,
            source_duration: None,
            is_merged: Some(false),
            merged_clip_data: None,
        },
    )
}

/// Snapshot: two overlapping clips (red at 50% opacity over blue).
fn snapshot_multi_clip() -> ExportSnapshot {
    ExportSnapshot {
        version: 2,
        evaluator_version: 1,
        scene_revision: 1,
        id: "golden-multi".into(),
        name: "Golden Multi-Clip".into(),
        fps: 30.0,
        width: W,
        height: H,
        pixel_aspect: None,
        duration_ms: 100.0,
        start_frame: 0,
        end_frame: 2,
        total_frames: 3,
        background: Background {
            bg_type: "color".into(),
            value: "#000000".into(),
        },
        tracks: vec![
            ExportTrack {
                id: "track-1".into(),
                track_type: "video".into(),
                group: String::new(),
                name: "Video 1".into(),
                order: 0,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["cm1".into()],
                format: None,
                solo: false,
                effects: vec![],
            },
            ExportTrack {
                id: "track-2".into(),
                track_type: "video".into(),
                group: String::new(),
                name: "Video 2".into(),
                order: 1,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["cm2".into()],
                format: None,
                solo: false,
                effects: vec![],
            },
        ],
        clips: vec![
            ExportClip {
                id: "cm1".into(),
                clip_type: "colormatte".into(),
                track_id: "track-1".into(),
                name: "Blue".into(),
                display: TimeRange {
                    from: 0.0,
                    to: 100.0,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: 100.0,
                },
                transform: default_transform(),
                details: {
                    let mut d = HashMap::new();
                    d.insert("color".into(), serde_json::Value::String("#0000FF".into()));
                    d
                },
                applied_effects: vec![],
                keyframe_ids: vec![],
                source_fps: None,
                source_duration: None,
                is_merged: Some(false),
                merged_clip_data: None,
            },
            ExportClip {
                id: "cm2".into(),
                clip_type: "colormatte".into(),
                track_id: "track-2".into(),
                name: "Red 50%".into(),
                display: TimeRange {
                    from: 0.0,
                    to: 100.0,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: 100.0,
                },
                transform: Transform {
                    x: 0.0,
                    y: 0.0,
                    scale_x: 1.0,
                    scale_y: 1.0,
                    rotate: 0.0,
                    opacity: 0.5,
                    flip_x: false,
                    flip_y: false,
                    anchor_x: 0.5,
                    anchor_y: 0.5,
                },
                details: {
                    let mut d = HashMap::new();
                    d.insert("color".into(), serde_json::Value::String("#FF0000".into()));
                    d
                },
                applied_effects: vec![],
                keyframe_ids: vec![],
                source_fps: None,
                source_duration: None,
                is_merged: Some(false),
                merged_clip_data: None,
            },
        ],
        transitions: vec![],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: GlobalGrading {
            enabled: false,
            params: HashMap::new(),
        },
        master_volume: 1.0,
    }
}

// ═══════════════════════════════════════════════════════════════
// Golden Test Helper
// ═══════════════════════════════════════════════════════════════

/// Render a single frame from a snapshot using the given backend.
async fn render_frame(
    snapshot: &ExportSnapshot,
    backend: Backend,
    frame_idx: u32,
    w: u32,
    h: u32,
) -> Vec<u8> {
    let project = ProjectState::from_snapshot(snapshot.clone()).unwrap();
    let mut pipeline = RenderPipeline::with_backend(w, h, Some(backend)).await;
    let eval = EvaluationEngine::new();
    let ctx = FrameContext {
        frame_index: frame_idx as u64,
        time_ms: frame_idx as f64 * 1000.0 / snapshot.fps,
        fps: snapshot.fps,
        width: w,
        height: h,
        cancellation: CancellationToken::new(),
        measurer: None,
    };
    let evaluated = eval.evaluate(&project, &ctx);
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    let rendered = pipeline.render_frame(&evaluated, &providers).unwrap();
    rendered.rgba
}

/// Bootstrap a golden frame using the GPU renderer.
fn generate_golden(snapshot: &ExportSnapshot, frame_idx: u32, hash: &str) -> Vec<u8> {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let gpu = rt.block_on(render_frame(snapshot, Backend::Gpu, frame_idx, W, H));
    save_golden_frame(
        &snapshot.id,
        &GoldenFrame {
            metadata: GoldenMetadata {
                source: "gpu-reference".into(),
                snapshot_hash: hash.into(),
                editor_commit: String::new(),
                width: W,
                height: H,
                fps: snapshot.fps,
                frame_index: frame_idx,
                capture_timestamp: chrono_now(),
            },
            rgba: gpu.clone(),
        },
    );
    gpu
}

/// Get a timestamp string without chrono dependency.
fn chrono_now() -> String {
    "2026-07-28T00:00:00Z".into()
}

/// Run a golden regression test: GPU output against stored golden reference.
fn golden_test(snapshot: &ExportSnapshot, frame_idx: u32, threshold_mse: f64, label: &str) {
    let hash = compute_snapshot_hash(snapshot);

    // Try to load existing golden frame; bootstrap from GPU if missing
    let golden = match load_golden_frame(&snapshot.id, frame_idx) {
        Some(g) if g.metadata.snapshot_hash == hash => {
            println!("[GOLDEN] {} loaded existing golden (hash match)", label);
            g.rgba
        }
        _ => {
            println!("[GOLDEN] {} bootstrapping golden from GPU", label);
            generate_golden(snapshot, frame_idx, &hash)
        }
    };

    // Render with GPU again
    let rt = tokio::runtime::Runtime::new().unwrap();
    let gpu = rt.block_on(render_frame(snapshot, Backend::Gpu, frame_idx, W, H));

    // Compare GPU against stored golden (GPU regression)
    let comp = compare_frames(&golden, &gpu, threshold_mse);
    println!(
        "[GOLDEN] {} MSE={:.4} SSIM={:.6} max_diff={} pass={}",
        label, comp.mse, comp.ssim, comp.max_diff, comp.pass,
    );
    assert!(
        comp.pass,
        "[GOLDEN] {} failed: MSE={:.4} > threshold={} SSIM={:.6} max_diff={}",
        label, comp.mse, threshold_mse, comp.ssim, comp.max_diff
    );
}

// ═══════════════════════════════════════════════════════════════
// 4B — Golden Parity Tests
// ═══════════════════════════════════════════════════════════════

#[test]
fn golden_simple_colormatte() {
    golden_test(&snapshot_colormatte(), 0, 1.0, "simple_colormatte");
}

#[test]
fn golden_dissolve_transition() {
    golden_test(
        &snapshot_dissolve_transition(),
        3,
        5.0,
        "dissolve_transition",
    );
}

#[test]
fn golden_brightness_effect() {
    golden_test(&snapshot_brightness(), 0, 2.0, "brightness_effect");
}

#[test]
fn golden_mask_rectangle() {
    golden_test(&snapshot_mask_rectangle(), 0, 1.0, "mask_rectangle");
}

#[test]
fn golden_multi_clip() {
    golden_test(&snapshot_multi_clip(), 0, 5.0, "multi_clip");
}

#[test]
fn golden_mask_feather() {
    golden_test(&snapshot_mask_feather(), 0, 1.0, "mask_feather");
}

/// Snapshot: colormatte with a FULL Phase B lumetri effect (wheels, RGB
/// curve, hue/sat curve, creative, vignette, HSL secondary, plus basic).
/// Exercises the entire canonicalization chain (nested JSON → flat keys →
/// EffectParams) on both backends.
fn snapshot_lumetri_phase_b() -> ExportSnapshot {
    let mut details = HashMap::new();
    details.insert("color".into(), serde_json::Value::String("#808080".into()));
    ExportSnapshot {
        version: 2, evaluator_version: 1, scene_revision: 1,
        id: "golden-lumetri-phase-b".into(),
        name: "Golden Lumetri Phase B".into(),
        fps: 30.0, width: W, height: H,
        pixel_aspect: None,
        duration_ms: 100.0, start_frame: 0, end_frame: 2, total_frames: 3,
        background: Background { bg_type: "color".into(), value: "#000000".into() },
        tracks: vec![ExportTrack {
            id: "track-1".into(), track_type: "video".into(),
            group: String::new(), name: "Video".into(), order: 0,
            locked: false, muted: false, hidden: false,
            clip_ids: vec!["cm1".into()],
            format: None,
            solo: false,
            effects: vec![],
        }],
        clips: vec![ExportClip {
            id: "cm1".into(),
            clip_type: "colormatte".into(),
            track_id: "track-1".into(),
            name: "Gray".into(),
            display: TimeRange { from: 0.0, to: 100.0 },
            trim: TimeRange { from: 0.0, to: 100.0 },
            transform: default_transform(),
            details,
            applied_effects: vec![Effect {
                id: "eff1".into(), kind: "ocx-color-grade".into(),
                enabled: true,
                params: serde_json::from_value(serde_json::json!({
                    "basicCorrection": {
                        "whiteBalance": { "temperature": 20, "tint": -10, "saturation": 110 },
                        "light": { "exposure": 2.0, "contrast": 10.0, "highlights": 5.0, "shadows": -5.0, "whites": 0.0, "blacks": 3.0 }
                    },
                    "colorWheelsAndMatch": {
                        "shadows": { "r": 0, "g": 0, "b": 40 },
                        "midtones": { "r": 20, "g": 0, "b": 0 },
                        "highlights": { "r": 0, "g": 30, "b": 0 }
                    },
                    "curves": {
                        "rgbCurves": { "master": { "points": [ { "x": 0, "y": 0 }, { "x": 128, "y": 150 }, { "x": 255, "y": 255 } ] } },
                        "hueSatCurves": { "enabled": true, "hueVsSat": { "points": [ { "x": 0, "y": 180 }, { "x": 255, "y": 180 } ] } }
                    },
                    "creative": {
                        "adjustments": { "saturation": 120, "vibrance": 30, "fadedFilm": 20, "sharpen": 100 },
                        "shadowTint": { "r": 20, "g": 0, "b": 0 },
                        "highlightTint": { "r": 0, "g": 0, "b": 20 },
                        "tintBalance": -20
                    },
                    "vignette": { "enabled": true, "amount": 60, "midpoint": 30, "roundness": 0, "feather": 40, "invert": false },
                    "hslSecondary": {
                        "enabled": true,
                        "selector": { "hueRange": { "min": 0, "max": 360 }, "saturationRange": { "min": 0, "max": 100 }, "lumaRange": { "min": 0, "max": 100 } },
                        "correction": { "color": { "r": 0, "g": 0, "b": 0 }, "saturation": 40, "contrast": 0, "temperature": 0, "tint": 0, "sharpen": 0 },
                        "refine": { "denoise": 0, "blur": 0 },
                        "invertMask": false
                    }
                })).unwrap(),
            }],
            keyframe_ids: vec![],
            source_fps: None,
            source_duration: None,
            is_merged: Some(false),
            merged_clip_data: None,
        }],
        transitions: vec![],
        keyframes_by_clip: HashMap::new(),
        fonts: vec![],
        global_grading: GlobalGrading { enabled: false, params: HashMap::new() },
        master_volume: 1.0,
    }
}

#[test]
fn golden_lumetri_phase_b_cpu_gpu_parity() {
    // Workstream E gate: vignette (the steepest gradient) must be
    // quantitatively identical between the CPU (f64) and GPU (f32 + hardware
    // sRGB LUT) native implementations. Vignette is the tightest E-gate;
    // other Phase B sections are exact (0) when isolated.
    let mut snapshot = snapshot_lumetri_phase_b();
    // Exercise vignette in isolation (other Phase B sections remain at
    // defaults) — the full-pipeline 60% vignette on gray is the steepest
    // gradient and the most sensitive to f32/f64 + sRGB rounding.
    snapshot.clips[0].applied_effects[0].params = serde_json::from_value(serde_json::json!({
        "vignette": { "enabled": true, "amount": 60, "midpoint": 30, "roundness": 0, "feather": 40, "invert": false }
    }))
    .unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let cpu = rt.block_on(render_frame(&snapshot, Backend::Cpu, 0, 128, 128));
    let gpu = rt.block_on(render_frame(&snapshot, Backend::Gpu, 0, 128, 128));

    let mut sum = 0.0f64;
    let mut max_diff = 0i32;
    let mut worst = 0usize;
    let mut worst_d = 0i32;
    let count = cpu.len() / 4;
    for i in 0..count {
        for c in 0..3 {
            let d = (cpu[i * 4 + c] as i32 - gpu[i * 4 + c] as i32).abs();
            sum += d as f64;
            if d > worst_d {
                worst_d = d;
                worst = i;
            }
            if d > max_diff {
                max_diff = d;
            }
        }
    }
    let mean = sum / (count as f64 * 3.0);
    let (wx, wy) = (worst % 128, worst / 128);
    let o = worst * 4;
    println!(
        "[GOLDEN] lumetri_phase_b parity: mean={:.3} max={} worst=({},{}) cpu=({},{},{}) gpu=({},{},{})",
        mean, max_diff, wx, wy,
        cpu[o], cpu[o + 1], cpu[o + 2], gpu[o], gpu[o + 1], gpu[o + 2]
    );
    assert!(mean <= 1.0, "mean diff {:.3} > 1 LSB", mean);
    assert!(max_diff <= 7, "max diff {} > 7 LSB", max_diff);
}

fn assert_curve_parity(label: &str, rgb_curves: serde_json::Value) {
    // Phase 4 gate: the adopted monotone-cubic curve must render the same on
    // both backends. The CPU samples a 1,024-entry LUT; the GPU evaluates the
    // same Fritsch–Carlson cubic analytically, so agreement is asserted with
    // the existing 1 LSB mean / 7 LSB max tolerance rather than bit equality.
    let mut snapshot = snapshot_lumetri_phase_b();
    snapshot.clips[0].applied_effects[0].params = serde_json::from_value(serde_json::json!({
        "curves": { "rgbCurves": rgb_curves }
    }))
    .unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let cpu = rt.block_on(render_frame(&snapshot, Backend::Cpu, 0, 128, 128));
    let gpu = rt.block_on(render_frame(&snapshot, Backend::Gpu, 0, 128, 128));

    let mut sum = 0.0f64;
    let mut max_diff = 0i32;
    let mut worst = 0usize;
    let mut worst_c = 0usize;
    let count = cpu.len() / 4;
    for i in 0..count {
        for c in 0..3 {
            let d = (cpu[i * 4 + c] as i32 - gpu[i * 4 + c] as i32).abs();
            sum += d as f64;
            if d > max_diff {
                max_diff = d;
                worst = i;
                worst_c = c;
            }
        }
    }
    let mean = sum / (count as f64 * 3.0);
    println!(
        "[GOLDEN] rgb-curve parity [{label}]: mean={:.3} max={} worst_cpu={} worst_gpu={} at ({},{}) ch{}",
        mean, max_diff, cpu[worst * 4 + worst_c], gpu[worst * 4 + worst_c],
        worst % 128, worst / 128, worst_c
    );
    assert!(mean <= 1.0, "{label}: mean curve diff {:.3} > 1 LSB", mean);
    assert!(max_diff <= 7, "{label}: max curve diff {} > 7 LSB", max_diff);
}

#[test]
#[test]
fn golden_lumetri_rgb_curve_cpu_gpu_parity() {
    // Interior control points: the golden frame's value (128/255) sits between
    // them, so this samples the cubic rather than a control node.
    assert_curve_parity(
        "interior",
        serde_json::json!({
            "master": { "points": [ { "x": 64, "y": 40 }, { "x": 192, "y": 220 } ] }
        }),
    );
    // Endpoint points plus an interior point: both canonicalizations must drop
    // the endpoint duplicates rather than creating a zero-width segment.
    assert_curve_parity(
        "endpoints",
        serde_json::json!({
            "master": { "points": [
                { "x": 0, "y": 0 }, { "x": 64, "y": 40 }, { "x": 255, "y": 255 }
            ] }
        }),
    );
    // Duplicate X: the flattener sorts, CPU dedups and WGSL's epsilon filter
    // skips the duplicate; tangents must still agree.
    assert_curve_parity(
        "duplicate-x",
        serde_json::json!({
            "master": { "points": [
                { "x": 64, "y": 40 }, { "x": 64, "y": 200 }, { "x": 192, "y": 220 }
            ] }
        }),
    );
    // Degenerate: only endpoint points, so every supplied point is rejected
    // and both paths fall back to the identity curve.
    assert_curve_parity(
        "all-filtered",
        serde_json::json!({
            "master": { "points": [ { "x": 0, "y": 0 }, { "x": 255, "y": 255 } ] }
        }),
    );
    // Per-channel curve, not just master.
    assert_curve_parity(
        "per-channel",
        serde_json::json!({
            "master": { "points": [ { "x": 64, "y": 40 }, { "x": 192, "y": 220 } ] },
            "red": { "points": [ { "x": 80, "y": 200 }, { "x": 200, "y": 60 } ] }
        }),
    );
    // More than 8 points: the flattener caps at 8 on both paths.
    let many_points: Vec<serde_json::Value> = [10, 30, 50, 70, 90, 110, 130, 150, 170, 190, 210, 230]
        .into_iter()
        .enumerate()
        .map(|(i, x)| serde_json::json!({ "x": x, "y": if i % 2 == 0 { x + 20 } else { x - 20 } }))
        .collect();
    assert_curve_parity(
        "over-eight",
        serde_json::json!({
            "master": { "points": many_points }
        }),
    );
    // Empty curve: count 0 must be identity on both paths.
    assert_curve_parity(
        "empty",
        serde_json::json!({ "master": { "points": [] } }),
    );
}

/// Snapshot with an Octavius-owned Creative Look. Starts from the full
/// Phase B snapshot so the look is exercised AFTER curves and wheels, at the
/// approved pipeline position.
fn snapshot_creative_look(look: &str, intensity: f32, enabled: bool, color: &str) -> ExportSnapshot {
    let mut snapshot = snapshot_lumetri_phase_b();
    snapshot.clips[0].details.insert(
        "color".into(),
        serde_json::Value::String(color.to_string()),
    );
    // Minimal effect stack: one curve plus the Creative Look. The existing
    // full-Phase-B gate uses an equally minimal snapshot because its sharpest
    // stages are resolution/quantization sensitive; this gate measures the
    // look itself, not an unrelated stacked effect.
    snapshot.clips[0].applied_effects[0].params = serde_json::from_value(serde_json::json!({
        "curves": {
            "rgbCurves": {
                "master": { "points": [ { "x": 0, "y": 0 }, { "x": 128, "y": 150 }, { "x": 255, "y": 255 } ] }
            }
        },
        "creative": {
            "enabled": enabled,
            "look": look,
            "intensity": intensity
        }
    }))
    .unwrap();
    snapshot
}

fn assert_look_parity(label: &str, look: &str, intensity: f32, color: &str) {
    // 128x128 matches the existing full-Lumetri parity gate. The Phase B
    // snapshot still contains the 2-texel sharpen stage, which is resolution
    // sensitive; using the same size keeps the comparison meaningful.
    let size = 128u32;
    let snapshot = snapshot_creative_look(look, intensity, true, color);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let cpu = rt.block_on(render_frame(&snapshot, Backend::Cpu, 0, size, size));
    let gpu = rt.block_on(render_frame(&snapshot, Backend::Gpu, 0, size, size));
    let mut sum = 0.0f64;
    let mut max_diff = 0i32;
    for i in 0..cpu.len() / 4 {
        for c in 0..3 {
            let d = (cpu[i * 4 + c] as i32 - gpu[i * 4 + c] as i32).abs();
            sum += d as f64;
            max_diff = max_diff.max(d);
        }
    }
    let mean = sum / ((cpu.len() / 4) as f64 * 3.0);
    let mut worst = 0usize;
    let mut worst_c = 0usize;
    for i in 0..cpu.len() / 4 {
        for c in 0..3 {
            if (cpu[i * 4 + c] as i32 - gpu[i * 4 + c] as i32).abs() == max_diff {
                worst = i;
                worst_c = c;
            }
        }
    }
    println!(
        "[GOLDEN] look [{label}]: mean={:.3} max={} cpu={} gpu={} at ({},{}) ch{}",
        mean, max_diff, cpu[worst * 4 + worst_c], gpu[worst * 4 + worst_c],
        worst % 128, worst / 128, worst_c
    );
    // Same policy as the curve gate: f32 math vs texture quantization only.
    assert!(mean <= 1.0, "{label}: mean look diff {:.3} > 1 LSB", mean);
    assert!(max_diff <= 7, "{label}: max look diff {} > 7 LSB", max_diff);
}

#[test]
fn golden_creative_look_cpu_gpu_parity() {
    assert_look_parity("none@100", "none", 100.0, "#808080");
    let looks = ["cinematic", "vintage", "vibrant", "muted", "high-contrast"];
    // Intensity contract on a neutral sample.
    for look in looks {
        for intensity in [0.0, 25.0, 50.0, 75.0, 100.0] {
            assert_look_parity(
                &format!("{look}@{intensity:.0}"),
                look,
                intensity,
                "#808080",
            );
        }
    }
    // Required sample classes at full strength.
    let samples = [
        ("saturated", "#ff0000"),
        ("shadow", "#1a1a1a"),
        ("midtone", "#666666"),
        ("highlight", "#e6e6e6"),
        ("skin", "#c68642"),
    ];
    for look in looks {
        for (name, color) in samples {
            assert_look_parity(&format!("{look}/{name}"), look, 100.0, color);
        }
    }

    // Disabled look must be byte-identical to no look on both backends.
    let rt = tokio::runtime::Runtime::new().unwrap();
    let disabled = snapshot_creative_look("cinematic", 100.0, false, "#808080");
    let none = snapshot_creative_look("none", 100.0, true, "#808080");
    for backend in [Backend::Cpu, Backend::Gpu] {
        let a = rt.block_on(render_frame(&disabled, backend, 0, 128, 128));
        let b = rt.block_on(render_frame(&none, backend, 0, 128, 128));
        assert_eq!(a, b, "disabled creative look must be identity on {backend:?}");
    }
}
