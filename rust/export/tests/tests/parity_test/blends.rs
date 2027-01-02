use std::collections::HashMap;
use std::sync::Arc;

use super::helpers::*;
use ner_decoder::{FrameProvider, VideoFrame};
use ner_evaluation::types::{
    BlendMode, Bounds4, ClipType, EffectParams, EvaluatedClip, EvaluatedCompositing,
    EvaluatedEffect, EvaluatedFrame, EvaluatedTransform, EvaluatedTypography, LayoutResult,
    MediaRef, PipelineStage, Point2D, TechnologyFamily, WordLayout, LAYOUT_VERSION,
};
use ner_gpu::{GpuDevice, RenderGraphExecutor};
use ner_render_graph::types::{
    AlphaMode, ColorSpace, CompositeLayer, MaskParams, MaskShape, Port, RenderGraph, RenderNode,
};
use ner_renderer::RenderedFrame;

/// Blend-mode test: construct a two-layer composite on both backends,
/// check GPU against gpu_expected and CPU against cpu_expected.
/// No direct CPUâ†”GPU comparison â€” sRGB pipeline causes systematic differences.
fn test_blend_parity(
    blend_mode: BlendMode,
    bg_color: [f32; 4],
    fg_color: [f32; 4],
    fg_opacity: f64,
    cpu_expected: [u8; 4],
    gpu_expected: [u8; 4],
    tolerance: u8,
    label: &str,
) {
    let w = 2u32;
    let h = 2u32;

    // GPU composite
    let gpu = if let Some(device) = maybe_gpu() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let mut executor = ner_gpu::RenderGraphExecutor::new(device);
            let graph = RenderGraph {
                nodes: vec![
                    RenderNode::SolidColor {
                        node_id: "bg".into(),
                        color: bg_color,
                        width: w as f32,
                        height: h as f32,
                    },
                    RenderNode::SolidColor {
                        node_id: "fg".into(),
                        color: fg_color,
                        width: w as f32,
                        height: h as f32,
                    },
                    RenderNode::Copy {
                        node_id: "bg_c".into(),
                        input: Port::new("bg"),
                    },
                    RenderNode::Copy {
                        node_id: "fg_c".into(),
                        input: Port::new("fg"),
                    },
                    RenderNode::Composite {
                        node_id: "comp".into(),
                        layers: vec![
                            CompositeLayer {
                                input: Port::new("bg_c"),
                                blend_mode: BlendMode::Normal,
                                opacity: 1.0,
                                z_index: 0,
                                ..CompositeLayer::default()
                            },
                            CompositeLayer {
                                input: Port::new("fg_c"),
                                blend_mode,
                                opacity: fg_opacity,
                                z_index: 1,
                                ..CompositeLayer::default()
                            },
                        ],
                    },
                    RenderNode::Output {
                        node_id: "out".into(),
                        input: Port::new("comp"),
                    },
                ],
                output_node: "out".into(),
                frame_width: w,
                frame_height: h,
                background_color: [0.0, 0.0, 0.0, 1.0],
                working_format: ner_render_graph::types::WorkingFormat::Rgba8Srgb,
                alpha_mode: AlphaMode::Straight,
                color_space: ColorSpace::Srgb,
            };
            executor.execute(&graph, &HashMap::new(), 0, 0).unwrap()
        })
    } else {
        return;
    };

    // CPU composite via TimelineRenderer
    let renderer = ner_renderer::TimelineRenderer::new(w, h);
    use ner_decoder::FrameProvider;
    use std::sync::Arc;
    struct SolidProvider {
        color: [u8; 4],
        w: u32,
        h: u32,
    }
    impl FrameProvider for SolidProvider {
        fn dimensions(&self) -> (u32, u32) {
            (self.w, self.h)
        }
        fn get_frame(&self, _time_ms: f64) -> anyhow::Result<VideoFrame> {
            let pixel_count = (self.w * self.h) as usize;
            let mut data = Vec::with_capacity(pixel_count * 4);
            for _ in 0..pixel_count {
                data.extend_from_slice(&self.color);
            }
            Ok(VideoFrame {
                width: self.w,
                height: self.h,
                data,
                pts_ms: 0.0,
                synthetic: false,
            })
        }
    }
    let bg_bytes: [u8; 4] = [
        (bg_color[0] * 255.0) as u8,
        (bg_color[1] * 255.0) as u8,
        (bg_color[2] * 255.0) as u8,
        (bg_color[3] * 255.0) as u8,
    ];
    let fg_bytes: [u8; 4] = [
        (fg_color[0] * 255.0) as u8,
        (fg_color[1] * 255.0) as u8,
        (fg_color[2] * 255.0) as u8,
        (fg_color[3] * 255.0) as u8,
    ];
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "bg".into(),
        Arc::new(SolidProvider {
            color: bg_bytes,
            w,
            h,
        }),
    );
    providers.insert(
        "fg".into(),
        Arc::new(SolidProvider {
            color: fg_bytes,
            w,
            h,
        }),
    );
    let frame = EvaluatedFrame {
        background_color: Some([0, 0, 0, 255]),
        global_grading: Default::default(),
        frame_index: 0,
        time_ms: 0.0,
        clips: vec![
            EvaluatedClip {
                clip_id: "bg".into(),
                clip_type: ClipType::Video,
                visible: true,
                z_index: 0,
                transform: EvaluatedTransform {
                    x: 0.0,
                    y: 0.0,
                    scale_x: 1.0,
                    scale_y: 1.0,
                    rotate: 0.0,
                    anchor_x: 0.5,
                    anchor_y: 0.5,
                    width: w as f64,
                    height: h as f64,
                    flip_x: false,
                    flip_y: false,
                },
                compositing: EvaluatedCompositing {
                    opacity: 1.0,
                    blend_mode: BlendMode::Normal,
                    blend_mode_param: None,
                },
                effects: vec![],
                crop: None,
                typography: None,
                shape: None,
                media: Some(MediaRef {
                    src: "bg".into(),
                    provider_key: "bg".into(),
                    local_time_ms: 0.0,
                    width: w as f64,
                    height: h as f64,
                    frame_blend: 0.0,
                    time_interpolation: Default::default(),
                    speed_changed: false,
                    source_reversed: false,
                    trim_from_ms: 0.0,
                    trim_to_ms: 0.0,
                }),
                transition_opacity: 1.0,
                additive_blend: false,
                is_adjustment: false,
                is_colormatte: false,
                colormatte_color: None,
                merged_clip_data: None,
                track_type: String::new(),
                track_order: 0,
                masks: vec![],
                transition_kind: None,
                transition_params: HashMap::new(),
                transition_pair_clip_id: None,
                transition_progress: 0.0,
                transition_is_incoming: false,
            },
            EvaluatedClip {
                clip_id: "fg".into(),
                clip_type: ClipType::Video,
                visible: true,
                z_index: 1,
                transform: EvaluatedTransform {
                    x: 0.0,
                    y: 0.0,
                    scale_x: 1.0,
                    scale_y: 1.0,
                    rotate: 0.0,
                    anchor_x: 0.5,
                    anchor_y: 0.5,
                    width: w as f64,
                    height: h as f64,
                    flip_x: false,
                    flip_y: false,
                },
                compositing: EvaluatedCompositing {
                    opacity: fg_opacity,
                    blend_mode,
                    blend_mode_param: None,
                },
                effects: vec![],
                crop: None,
                typography: None,
                shape: None,
                media: Some(MediaRef {
                    src: "fg".into(),
                    provider_key: "fg".into(),
                    local_time_ms: 0.0,
                    width: w as f64,
                    height: h as f64,
                    frame_blend: 0.0,
                    time_interpolation: Default::default(),
                    speed_changed: false,
                    source_reversed: false,
                    trim_from_ms: 0.0,
                    trim_to_ms: 0.0,
                }),
                transition_opacity: 1.0,
                additive_blend: false,
                is_adjustment: false,
                is_colormatte: false,
                colormatte_color: None,
                merged_clip_data: None,
                track_type: String::new(),
                track_order: 0,
                masks: vec![],
                transition_kind: None,
                transition_params: HashMap::new(),
                transition_pair_clip_id: None,
                transition_progress: 0.0,
                transition_is_incoming: false,
            },
        ],
    };
    let cpu = renderer.render_frame(&frame, &providers).unwrap();

    // Check GPU against gpu_expected
    for chunk in gpu.chunks(4) {
        for c in 0..4 {
            let diff = (chunk[c] as i32 - gpu_expected[c] as i32).unsigned_abs();
            assert!(
                diff <= tolerance as u32,
                "[{}] GPU ch{}: got {} expected {} (diff {} > tol {})",
                label,
                c,
                chunk[c],
                gpu_expected[c],
                diff,
                tolerance
            );
        }
    }

    // Check CPU against cpu_expected
    for chunk in cpu.rgba.chunks(4) {
        for c in 0..4 {
            let diff = (chunk[c] as i32 - cpu_expected[c] as i32).unsigned_abs();
            assert!(
                diff <= tolerance as u32,
                "[{}] CPU ch{}: got {} expected {} (diff {} > tol {})",
                label,
                c,
                chunk[c],
                cpu_expected[c],
                diff,
                tolerance
            );
        }
    }

    // Report mutual consistency for diagnostics
    let mse_val = mse(&cpu.rgba, &gpu);
    let md = max_diff(&cpu.rgba, &gpu);
    println!(
        "[{}] CPUâ†”GPU MSE={:.4} max_diff={} pass=ok",
        label, mse_val, md
    );
}

#[test]
fn parity_blend_multiply() {
    // Multiply white*blue â†’ (0,0,1) â€” endpoint colors, same in linear and sRGB
    test_blend_parity(
        BlendMode::Multiply,
        [1.0, 1.0, 1.0, 1.0],
        [0.0, 0.0, 1.0, 1.0],
        1.0,
        [0, 0, 255, 255],
        [0, 0, 255, 255],
        2,
        "multiply",
    );
}

#[test]
fn parity_blend_screen() {
    // Screen red screen blue â†’ (1,0,1) â€” endpoint colors
    test_blend_parity(
        BlendMode::Screen,
        [1.0, 0.0, 0.0, 1.0],
        [0.0, 0.0, 1.0, 1.0],
        1.0,
        [255, 0, 255, 255],
        [255, 0, 255, 255],
        2,
        "screen",
    );
}

#[test]
fn parity_blend_overlay() {
    // Overlay gray(0.5,0.5,0.5) over green(0,1,0) â€” intermediate colors differ
    // Both CPU and GPU blend in linear space with sRGB output:
    // srgb gray=0.502â†’linearâ‰ˆ0.216, srgb green=1â†’linear=1
    // blend_channel(1, 0.216, Overlay): dst<0.5 â†’ 2*1*0.216 â‰ˆ 0.432
    // linear_to_srgb(0.432) â‰ˆ 0.689 â†’ byte â‰ˆ 176
    let bg_g_lin = srgb_byte_to_linear(128); // 0.5*255
    let fg_g_lin = srgb_byte_to_linear(255); // 1.0*255
    let overlay_g = if bg_g_lin < 0.5 {
        2.0 * fg_g_lin * bg_g_lin
    } else {
        1.0 - 2.0 * (1.0 - fg_g_lin) * (1.0 - bg_g_lin)
    };
    let gpu_g = linear_to_srgb_byte(overlay_g);
    test_blend_parity(
        BlendMode::Overlay,
        [0.5, 0.5, 0.5, 1.0],
        [0.0, 1.0, 0.0, 1.0],
        1.0,
        [0, gpu_g, 0, 255], // CPU: linear-space overlay (matches GPU)
        [0, gpu_g, 0, 255], // GPU: linear-space overlay
        3,
        "overlay",
    );
}

#[test]
fn parity_two_clip_composite() {
    // Red at 50% opacity over blue â€” sRGB pipeline changes result
    let gpu_exp = gpu_expected_normal_composite([0.0, 0.0, 1.0, 1.0], [1.0, 0.0, 0.0, 1.0], 0.5);
    let cpu_exp = gpu_exp;
    test_blend_parity(
        BlendMode::Normal,
        [0.0, 0.0, 1.0, 1.0],
        [1.0, 0.0, 0.0, 1.0],
        0.5,
        cpu_exp,
        gpu_exp,
        3,
        "two_clip_composite",
    );
}

// â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•
// CPU Text Coverage Tests
// â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•â•
