use super::helpers::*;
use ner_gpu::RenderGraphExecutor;
use ner_render_graph::types::*;
use std::collections::HashMap;
use std::sync::Arc;

fn effect_stack_graph(effects: Vec<EffectOp>, w: u32, h: u32) -> RenderGraph {
    RenderGraph {
        nodes: vec![
            RenderNode::SolidColor {
                node_id: "solid".into(),
                color: [0.5, 0.5, 0.5, 1.0],
                width: w as f32,
                height: h as f32,
            },
            RenderNode::EffectStack {
                node_id: "effects".into(),
                input: Port::new("solid"),
                effects,
            },
            RenderNode::Output {
                node_id: "output".into(),
                input: Port::new("effects"),
            },
        ],
        output_node: "output".into(),
        frame_width: w,
        frame_height: h,
        background_color: [0.0, 0.0, 0.0, 1.0],
        working_format: WorkingFormat::Rgba8Srgb,
        alpha_mode: AlphaMode::Straight,
        color_space: ColorSpace::Srgb,
    }
}

fn fp16_solid_graph(color: [f32; 4], w: u32, h: u32) -> RenderGraph {
    let mut graph = solid_graph(color, w, h);
    graph.working_format = WorkingFormat::Rgba16FloatLinear;
    graph.alpha_mode = AlphaMode::Premultiplied;
    graph.color_space = ColorSpace::Linear;
    graph
}

fn f16_pixel(frame: &ner_color::frame::CanonicalFrame, pixel_index: usize) -> [f32; 4] {
    let start = pixel_index * 8;
    let mut out = [0.0f32; 4];
    for (i, out_channel) in out.iter_mut().enumerate() {
        let off = start + i * 2;
        *out_channel =
            ner_color::frame::f16_to_f32(u16::from_le_bytes([frame.data[off], frame.data[off + 1]]));
    }
    out
}

#[tokio::test]
async fn fp16_unqualified_transition_and_effect_fail_before_any_pass() {
    let Some(mut executor) = init_gpu().await.map(RenderGraphExecutor::new) else { return };
    let mut graph = fp16_solid_graph([1.0, 0.0, 0.0, 1.0], 2, 2);
    graph.nodes.insert(
        1,
        RenderNode::Transition {
            node_id: "tr".into(),
            input_a: Port::new("solid"),
            input_b: Port::new("solid"),
            progress: 0.5,
            kind: "ocx-push".into(),
            params: HashMap::new(),
            dest_rect_a: None,
            dest_rect_b: None,
        },
    );
    if let RenderNode::Output { input, .. } = graph.nodes.last_mut().unwrap() {
        *input = Port::new("tr");
    }
    let error = executor.execute_to_textures(&graph, &HashMap::new(), 0, 0).unwrap_err().to_string();
    assert!(error.contains("ocx-push") && error.contains("not qualified"), "{error}");
    assert_eq!(executor.last_node_timings().pipeline_builds, 0);

    let mut graph = fp16_solid_graph([0.5, 0.5, 0.5, 1.0], 2, 2);
    graph.nodes.insert(
        1,
        RenderNode::EffectStack {
            node_id: "fx".into(),
            input: Port::new("solid"),
            effects: vec![EffectOp {
                effect_id: "e1".into(),
                kind: "no-such-effect".into(),
                params: EffectParams::default(),
                pipeline_stage: PipelineStage::PreCrop,
                masks: Vec::new(),
            }],
        },
    );
    if let RenderNode::Output { input, .. } = graph.nodes.last_mut().unwrap() {
        *input = Port::new("fx");
    }
    let error = executor.execute_to_textures(&graph, &HashMap::new(), 0, 0).unwrap_err().to_string();
    assert!(error.contains("no-such-effect") && error.contains("not qualified"), "{error}");
    assert_eq!(executor.last_node_timings().pipeline_builds, 0);
}

#[tokio::test]
async fn fp16_non_normal_blend_multiplies_linear_premultiplied_layers() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    let mut graph = fp16_solid_graph([0.5, 0.5, 0.5, 1.0], 2, 2);
    graph.nodes.insert(
        1,
        RenderNode::SolidColor {
            node_id: "top".into(),
            color: [0.5, 0.5, 0.5, 1.0],
            width: 2.0,
            height: 2.0,
        },
    );
    graph.nodes.insert(
        2,
        RenderNode::Composite {
            node_id: "blend".into(),
            layers: vec![
                CompositeLayer { input: Port::new("solid"), ..Default::default() },
                CompositeLayer {
                    input: Port::new("top"),
                    blend_mode: BlendMode::Multiply,
                    ..Default::default()
                },
            ],
        },
    );
    if let RenderNode::Output { input, .. } = graph.nodes.last_mut().unwrap() {
        *input = Port::new("blend");
    }
    let (texture, _) = executor.execute_to_textures(&graph, &HashMap::new(), 0, 0).unwrap();
    let frame = ner_gpu::readback_canonical(&executor.device, &texture).unwrap();
    let px = f16_pixel(&frame, 0);
    let linear = ner_color::srgb_to_linear(0.5);
    let expected = linear * linear;
    for actual in &px[..3] {
        assert!((actual - expected).abs() < 0.003, "px={px:?}, expected={expected}");
    }
    assert!((px[3] - 1.0).abs() < 0.003, "px={px:?}");
}

#[tokio::test]
async fn fp16_effect_stack_and_adjustment_apply_in_linear_premultiplied() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    let mut graph = fp16_solid_graph([0.5, 0.5, 0.5, 1.0], 2, 2);
    graph.nodes.insert(
        1,
        RenderNode::EffectStack {
            node_id: "fx".into(),
            input: Port::new("solid"),
            effects: vec![EffectOp {
                effect_id: "e1".into(),
                kind: "brightness".into(),
                params: EffectParams { brightness: 2.0, ..Default::default() },
                pipeline_stage: PipelineStage::PreCrop,
                masks: Vec::new(),
            }],
        },
    );
    if let RenderNode::Output { input, .. } = graph.nodes.last_mut().unwrap() {
        *input = Port::new("fx");
    }
    let (texture, _) = executor.execute_to_textures(&graph, &HashMap::new(), 0, 0).unwrap();
    let frame = ner_gpu::readback_canonical(&executor.device, &texture).unwrap();
    let px = f16_pixel(&frame, 0);
    assert!((px[0] - 1.0).abs() < 0.004, "brightness x2 byte-space should reach linear 1.0: {px:?}");
    assert!((px[3] - 1.0).abs() < 0.003, "px={px:?}");

    let mut graph = fp16_solid_graph([1.0, 0.0, 0.0, 1.0], 2, 2);
    graph.nodes.insert(
        1,
        RenderNode::Adjustment {
            node_id: "adj".into(),
            input: Port::new("solid"),
            effects: vec![EffectOp {
                effect_id: "e1".into(),
                kind: "brightness".into(),
                params: EffectParams { brightness: 0.5, ..Default::default() },
                pipeline_stage: PipelineStage::PreCrop,
                masks: Vec::new(),
            }],
            opacity: 1.0,
        },
    );
    if let RenderNode::Output { input, .. } = graph.nodes.last_mut().unwrap() {
        *input = Port::new("adj");
    }
    let (texture, _) = executor.execute_to_textures(&graph, &HashMap::new(), 0, 0).unwrap();
    let frame = ner_gpu::readback_canonical(&executor.device, &texture).unwrap();
    let px = f16_pixel(&frame, 0);
    let expected = ner_color::srgb_to_linear(0.5);
    assert!((px[0] - expected).abs() < 0.003, "px={px:?}, expected={expected}");
    assert!((px[3] - 1.0).abs() < 0.003, "px={px:?}");
}

#[tokio::test]
async fn fp16_global_grading_applies_in_linear_premultiplied() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    let mut graph = fp16_solid_graph([0.5, 0.5, 0.5, 1.0], 2, 2);
    let mut grading = GlobalGradingParams::default();
    grading.enabled = true;
    grading.exposure = 1.0;
    graph.nodes.insert(
        1,
        RenderNode::GlobalGrading {
            node_id: "grade".into(),
            input: Port::new("solid"),
            params: grading,
        },
    );
    if let RenderNode::Output { input, .. } = graph.nodes.last_mut().unwrap() {
        *input = Port::new("grade");
    }
    let (texture, _) = executor.execute_to_textures(&graph, &HashMap::new(), 0, 0).unwrap();
    let frame = ner_gpu::readback_canonical(&executor.device, &texture).unwrap();
    let px = f16_pixel(&frame, 0);
    for actual in &px[..3] {
        assert!((actual - 1.0).abs() < 0.004, "exposure +1 should reach linear 1.0: {px:?}");
    }
    assert!((px[3] - 1.0).abs() < 0.003, "px={px:?}");
}

#[tokio::test]
async fn fp16_mask_clips_premultiplied_linear_input() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    let mut graph = fp16_solid_graph([0.5, 0.5, 0.5, 1.0], 4, 4);
    graph.nodes.insert(
        1,
        RenderNode::MaskNode {
            node_id: "mask".into(),
            input: Port::new("solid"),
            masks: vec![MaskParams {
                shape: MaskShape::Rectangle,
                x: 0.25,
                y: 0.5,
                width: 0.5,
                height: 1.0,
                ..Default::default()
            }],
        },
    );
    if let RenderNode::Output { input, .. } = graph.nodes.last_mut().unwrap() {
        *input = Port::new("mask");
    }
    let (texture, _) = executor.execute_to_textures(&graph, &HashMap::new(), 0, 0).unwrap();
    let frame = ner_gpu::readback_canonical(&executor.device, &texture).unwrap();
    let inside = f16_pixel(&frame, 0);
    let outside = f16_pixel(&frame, 3);
    let expected = ner_color::srgb_to_linear(0.5);
    assert!((inside[0] - expected).abs() < 0.003, "inside={inside:?}");
    assert!((inside[3] - 1.0).abs() < 0.003, "inside={inside:?}");
    assert!(outside.iter().all(|c| *c < 0.001), "outside={outside:?}");
}

#[tokio::test]
async fn fp16_shape_renders_linear_premultiplied_rounded_rect() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    let mut graph = fp16_solid_graph([1.0, 0.0, 0.0, 1.0], 8, 8);
    graph.nodes[0] = RenderNode::Shape {
        node_id: "solid".into(),
        color: [1.0, 0.0, 0.0, 1.0],
        border_radius_norm: 0.5,
        width: 8.0,
        height: 8.0,
    };
    let (texture, _) = executor.execute_to_textures(&graph, &HashMap::new(), 0, 0).unwrap();
    let frame = ner_gpu::readback_canonical(&executor.device, &texture).unwrap();
    let corner = f16_pixel(&frame, 0);
    let center = f16_pixel(&frame, 4 * 8 + 4);
    assert!(corner[3] < 0.001, "rounded corner must stay transparent: {corner:?}");
    assert!((center[0] - 1.0).abs() < 0.003, "center={center:?}");
    assert!(center[1] < 0.001 && center[2] < 0.001, "center={center:?}");
    assert!((center[3] - 1.0).abs() < 0.003, "center={center:?}");
}

#[tokio::test]
async fn fp16_fade_transition_blends_linear_premultiplied() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    let mut graph = fp16_solid_graph([1.0, 0.0, 0.0, 1.0], 2, 2);
    graph.nodes.insert(
        1,
        RenderNode::SolidColor {
            node_id: "blue".into(),
            color: [0.0, 0.0, 1.0, 1.0],
            width: 2.0,
            height: 2.0,
        },
    );
    graph.nodes.insert(
        2,
        RenderNode::Transition {
            node_id: "tr".into(),
            input_a: Port::new("solid"),
            input_b: Port::new("blue"),
            progress: 0.5,
            kind: "fade".into(),
            params: HashMap::new(),
            dest_rect_a: None,
            dest_rect_b: None,
        },
    );
    if let RenderNode::Output { input, .. } = graph.nodes.last_mut().unwrap() {
        *input = Port::new("tr");
    }
    let (texture, _) = executor.execute_to_textures(&graph, &HashMap::new(), 0, 0).unwrap();
    let frame = ner_gpu::readback_canonical(&executor.device, &texture).unwrap();
    let px = f16_pixel(&frame, 0);
    for (actual, expected) in px.iter().zip([0.5, 0.0, 0.5, 1.0]) {
        assert!((actual - expected).abs() < 0.003, "px={px:?}");
    }
}

#[tokio::test]
async fn fp16_solid_copy_and_linear_premultiplied_composite() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    let mut graph = solid_graph([1.0, 0.0, 0.0, 0.5], 2, 2);
    graph.working_format = WorkingFormat::Rgba16FloatLinear;
    graph.alpha_mode = AlphaMode::Premultiplied;
    graph.color_space = ColorSpace::Linear;
    graph.background_color = [0.0, 0.0, 0.0, 0.0];
    let (solid_texture, _) = executor.execute_to_textures(&graph, &HashMap::new(), 0, 0).unwrap();
    let solid_frame = ner_gpu::readback_canonical(&executor.device, &solid_texture).unwrap();
    let solid_red = ner_color::frame::f16_to_f32(u16::from_le_bytes(solid_frame.data[..2].try_into().unwrap()));
    assert!((solid_red - 0.5).abs() < 0.003, "solid_red={solid_red}");
    graph.nodes.insert(1, RenderNode::Copy { node_id: "copy".into(), input: Port::new("solid") });
    graph.nodes.insert(2, RenderNode::SolidColor {
        node_id: "blue".into(), color: [0.0, 0.0, 1.0, 0.5], width: 2.0, height: 2.0,
    });
    graph.nodes.insert(3, RenderNode::Composite {
        node_id: "composite".into(),
        layers: vec![
            CompositeLayer { input: Port::new("copy"), ..Default::default() },
            CompositeLayer { input: Port::new("blue"), ..Default::default() },
        ],
    });
    graph.nodes.last_mut().map(|node| {
        if let RenderNode::Output { input, .. } = node { *input = Port::new("composite"); }
    });
    let (texture, _) = executor.execute_to_textures(&graph, &HashMap::new(), 0, 0).unwrap();
    assert_eq!(texture.format(), wgpu::TextureFormat::Rgba16Float);
    let frame = ner_gpu::readback_canonical(&executor.device, &texture).unwrap();
    assert_eq!(frame.descriptor.format, ner_color::frame::PixelFormat::Rgba16Float);
    let channels: Vec<f32> = frame.data[..8].chunks_exact(2)
        .map(|bytes| ner_color::frame::f16_to_f32(u16::from_le_bytes([bytes[0], bytes[1]])))
        .collect();
    for (actual, expected) in channels.iter().zip([0.25, 0.0, 0.5, 0.75]) {
        assert!((actual - expected).abs() < 0.003, "channels={channels:?}");
    }
    let preview_texture = executor.convert_fp16_for_preview(&texture).unwrap();
    assert_eq!(preview_texture.format(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let preview = ner_gpu::readback_canonical(&executor.device, &preview_texture).unwrap();
    let generation = executor.device.generation();
    ner_gpu::GpuCanonicalFrame::for_preview(preview_texture, Some(generation), 0.0, 0).unwrap();
    let rgba8_output = executor.execute(&graph, &HashMap::new(), 0, 0).unwrap();
    assert_eq!(rgba8_output.len(), 16);
    assert!((rgba8_output[0] as i32 - 156).abs() <= 2, "{rgba8_output:?}");
    assert_eq!(rgba8_output[3], 191);
    for (gpu, cpu) in preview.data[..4].iter().zip(&rgba8_output[..4]) {
        assert!((i32::from(*gpu) - i32::from(*cpu)).abs() <= 1,
            "preview={:?} cpu={:?}", &preview.data[..4], &rgba8_output[..4]);
    }
}

struct CanonicalMediaProvider;

impl ner_decoder::FrameProvider for CanonicalMediaProvider {
    fn dimensions(&self) -> (u32, u32) { (1, 1) }
    fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
        anyhow::bail!("legacy RGBA8 fetch must not run for this FP16 media test")
    }
    fn canonical_source_bits(&self) -> Option<u8> { Some(16) }
    fn get_canonical_frame(&self, _time_ms: f64) -> anyhow::Result<ner_color::frame::CanonicalFrame> {
        use ner_color::frame::{AlphaMode as FrameAlpha, CanonicalFrame, FrameDescriptor, PixelFormat};
        let descriptor = FrameDescriptor::tight(
            1, 1, PixelFormat::Rgba16, FrameAlpha::Straight, ner_color::ColorInfo::SRGB_FULL,
        )?;
        let mut data = Vec::new();
        for value in [40000u16, 0, 0, 65535] { data.extend_from_slice(&value.to_le_bytes()); }
        Ok(CanonicalFrame::new(descriptor, data)?)
    }
}

struct LegacyRgba8Provider;

impl ner_decoder::FrameProvider for LegacyRgba8Provider {
    fn dimensions(&self) -> (u32, u32) { (1, 1) }
    fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
        anyhow::bail!("legacy RGBA8 fetch must not run for an unqualified FP16 provider")
    }
}

#[tokio::test]
async fn fp16_unqualified_provider_is_rejected_before_execution() {
    let Some(mut executor) = init_gpu().await.map(RenderGraphExecutor::new) else { return };
    let mut graph = solid_graph([0.0; 4], 1, 1);
    graph.working_format = WorkingFormat::Rgba16FloatLinear;
    graph.alpha_mode = AlphaMode::Premultiplied;
    graph.color_space = ColorSpace::Linear;
    graph.nodes[0] = RenderNode::Media {
        node_id: "solid".into(), src: "legacy".into(), provider_key: "legacy".into(),
        local_time_ms: 0.0, width: 1.0, height: 1.0,

        temporal_blend: None,
    };
    let mut providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    providers.insert("legacy".into(), Arc::new(LegacyRgba8Provider));
    let err = executor.execute_to_textures(&graph, &providers, 0, 0).unwrap_err().to_string();
    assert!(err.contains("legacy") && err.contains("precision"), "{err}");
    assert_eq!(executor.last_node_timings().pipeline_builds, 0);
}

#[tokio::test]
async fn fp16_media_uses_canonical_samples_without_rgba8_transport() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    let mut graph = solid_graph([0.0; 4], 1, 1);
    graph.working_format = WorkingFormat::Rgba16FloatLinear;
    graph.alpha_mode = AlphaMode::Premultiplied;
    graph.color_space = ColorSpace::Linear;
    graph.nodes[0] = RenderNode::Media {
        node_id: "solid".into(), src: "source".into(), provider_key: "source".into(),
        local_time_ms: 0.0, width: 1.0, height: 1.0,

        temporal_blend: None,
    };
    let mut providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    providers.insert("source".into(), Arc::new(CanonicalMediaProvider));
    let (texture, _) = executor.execute_to_textures(&graph, &providers, 0, 0).unwrap();
    let readback = ner_gpu::readback_canonical(&executor.device, &texture).unwrap();
    let red = ner_color::frame::f16_to_f32(u16::from_le_bytes(readback.data[..2].try_into().unwrap()));
    let expected = ner_color::srgb_to_linear(40000.0 / 65535.0);
    assert!((red - expected).abs() < 0.001, "red={red}, expected={expected}");
}

/// WP3.1: a missing FP16 media provider is isolated to its node
/// (ProviderNotFound + transparent fallback) — the composite still renders
/// the present layer instead of aborting the whole graph.
#[tokio::test]
async fn fp16_missing_provider_is_isolated_and_other_layers_render() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    let mut graph = solid_graph([0.0; 4], 1, 1);
    graph.working_format = WorkingFormat::Rgba16FloatLinear;
    graph.alpha_mode = AlphaMode::Premultiplied;
    graph.color_space = ColorSpace::Linear;
    graph.nodes[0] = RenderNode::Media {
        node_id: "gone".into(), src: "gone".into(), provider_key: "gone".into(),
        local_time_ms: 0.0, width: 1.0, height: 1.0,
        temporal_blend: None,
    };
    graph.nodes.insert(1, RenderNode::Media {
        node_id: "solid".into(), src: "source".into(), provider_key: "source".into(),
        local_time_ms: 0.0, width: 1.0, height: 1.0,
        temporal_blend: None,
    });
    graph.nodes.insert(2, RenderNode::Composite {
        node_id: "blend".into(),
        layers: vec![
            CompositeLayer { input: Port::new("gone"), ..Default::default() },
            CompositeLayer { input: Port::new("solid"), ..Default::default() },
        ],
    });
    if let RenderNode::Output { input, .. } = graph.nodes.last_mut().unwrap() {
        *input = Port::new("blend");
    }
    let mut providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    providers.insert("source".into(), Arc::new(CanonicalMediaProvider));
    // No provider for "gone": execution must NOT bail.
    let (texture, _) = executor.execute_to_textures(&graph, &providers, 0, 0).unwrap();
    let failures = executor.take_fetch_failures();
    assert!(
        failures.iter().any(|f| f.reason == ner_gpu::GpuFetchFailureReason::ProviderNotFound),
        "missing provider must be recorded, got {failures:?}"
    );
    let readback = ner_gpu::readback_canonical(&executor.device, &texture).unwrap();
    let red = ner_color::frame::f16_to_f32(u16::from_le_bytes(readback.data[..2].try_into().unwrap()));
    let expected = ner_color::srgb_to_linear(40000.0 / 65535.0);
    assert!(
        (red - expected).abs() < 0.001,
        "present layer must composite over the isolated missing node (red={red})"
    );
}

#[tokio::test]
async fn fp16_transform_and_crop_keep_linear_premultiplied_pixels() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    let mut graph = solid_graph([0.5, 0.25, 0.0, 0.5], 4, 4);
    graph.working_format = WorkingFormat::Rgba16FloatLinear;
    graph.alpha_mode = AlphaMode::Premultiplied;
    graph.color_space = ColorSpace::Linear;
    graph.nodes.insert(1, RenderNode::Transform {
        node_id: "transform".into(), input: Port::new("solid"),
        x: 2.0, y: 2.0, scale_x: 1.0, scale_y: 1.0, rotate: 0.0,
        anchor_x: 0.5, anchor_y: 0.5, flip_x: false, flip_y: false,
        source_width: 4.0, source_height: 4.0,
    });
    graph.nodes.insert(2, RenderNode::Crop {
        node_id: "crop".into(), input: Port::new("transform"),
        top: 1.0, right: 1.0, bottom: 1.0, left: 1.0,
    });
    if let RenderNode::Output { input, .. } = graph.nodes.last_mut().unwrap() {
        *input = Port::new("crop");
    }
    let (texture, _) = executor.execute_to_textures(&graph, &HashMap::new(), 0, 0).unwrap();
    assert_eq!(texture.size().width, 2);
    assert_eq!(texture.size().height, 2);
    assert_eq!(texture.format(), wgpu::TextureFormat::Rgba16Float);
    let frame = ner_gpu::readback_canonical(&executor.device, &texture).unwrap();
    let red = ner_color::frame::f16_to_f32(u16::from_le_bytes(frame.data[..2].try_into().unwrap()));
    let expected = ner_color::srgb_to_linear(0.5) * 0.5;
    assert!((red - expected).abs() < 0.003, "red={red}, expected={expected}");
}

#[tokio::test]
async fn test_solid_color_red() {
    let Some(mut executor) = init_gpu().await.map(RenderGraphExecutor::new) else {
        return;
    };
    let graph = solid_graph([1.0, 0.0, 0.0, 1.0], 2, 2);
    let pixels = executor.execute(&graph, &HashMap::new(), 0, 0).unwrap();
    assert_eq!(pixels.len(), 16);
    for chunk in pixels.chunks(4) {
        assert_eq!(chunk[0], 255);
        assert_eq!(chunk[1], 0);
        assert_eq!(chunk[2], 0);
        assert_eq!(chunk[3], 255);
    }
}

#[tokio::test]
async fn test_solid_color_green() {
    let Some(mut executor) = init_gpu().await.map(RenderGraphExecutor::new) else {
        return;
    };
    let graph = copy_graph(2, 2);
    let pixels = executor.execute(&graph, &HashMap::new(), 0, 0).unwrap();
    for chunk in pixels.chunks(4) {
        assert_eq!(chunk[0], 0);
        assert_eq!(chunk[1], 127);
        assert_eq!(chunk[2], 0);
        assert_eq!(chunk[3], 255);
    }
}

#[tokio::test]
async fn test_brightness_effect() {
    let effects = vec![EffectOp {
        effect_id: "e1".into(),
        kind: "brightness".into(),
        params: EffectParams {
            brightness: 0.5,
            ..Default::default()
        },
        pipeline_stage: PipelineStage::PreCrop,
        masks: Vec::new(),
    }];
    let Some(mut executor) = init_gpu().await.map(RenderGraphExecutor::new) else {
        return;
    };
    let graph = effect_stack_graph(effects, 2, 2);
    let pixels = executor.execute(&graph, &HashMap::new(), 0, 0).unwrap();
    for chunk in pixels.chunks(4) {
        assert_eq!(chunk[0], chunk[1], "R and G should be equal");
        assert_eq!(chunk[1], chunk[2], "G and B should be equal");
        assert!(chunk[0] > 60, "Should be > 60 (brightness-reduced gray)");
        assert!(chunk[0] < 130, "Should be < 130 (not original gray)");
        assert_eq!(chunk[3], 255);
    }
}

#[tokio::test]
async fn test_adjustment_layer_applies_full_frame_over_accumulator() {
    // Phase 2 (Issue #3) regression: the render-graph builder emits an
    // Adjustment node whose input is the "__composite_accumulator"
    // placeholder (builder.rs Adjustment arm). The GPU executor used to
    // resolve that port against its texture map verbatim, find nothing,
    // and fail the whole graph — preview then fell back to a CPU frame
    // that presented shrunk in the monitor. The adjustment must instead
    // execute over the composite of the layers below it, full-frame.
    let effects = vec![EffectOp {
        effect_id: "adj1".into(),
        kind: "brightness".into(),
        params: EffectParams {
            brightness: 0.5,
            ..Default::default()
        },
        pipeline_stage: PipelineStage::PreCrop,
        masks: Vec::new(),
    }];
    let graph = RenderGraph {
        nodes: vec![
            RenderNode::SolidColor {
                node_id: "solid".into(),
                color: [1.0, 0.0, 0.0, 1.0],
                width: 4.0,
                height: 4.0,
            },
            RenderNode::Adjustment {
                node_id: "adj".into(),
                input: Port::new("__composite_accumulator"),
                effects,
                opacity: 1.0,
            },
            RenderNode::Composite {
                node_id: "comp".into(),
                layers: vec![
                    CompositeLayer {
                        input: Port::new("solid"),
                        opacity: 1.0,
                        z_index: 0,
                        ..Default::default()
                    },
                    CompositeLayer {
                        input: Port::new("adj"),
                        opacity: 1.0,
                        z_index: 1500,
                        ..Default::default()
                    },
                ],
            },
            RenderNode::Output {
                node_id: "output".into(),
                input: Port::new("comp"),
            },
        ],
        output_node: "output".into(),
        frame_width: 4,
        frame_height: 4,
        background_color: [0.0, 0.0, 0.0, 1.0],
        working_format: WorkingFormat::Rgba8Srgb,
        alpha_mode: AlphaMode::Straight,
        color_space: ColorSpace::Srgb,
    };
    let Some(mut executor) = init_gpu().await.map(RenderGraphExecutor::new) else {
        return;
    };
    let pixels = executor
        .execute(&graph, &HashMap::new(), 0, 0)
        .expect("adjustment graph must execute (accumulator resolved)");
    assert_eq!(pixels.len(), 4 * 4 * 4);
    for chunk in pixels.chunks(4) {
        assert!(
            (100..=160).contains(&chunk[0]),
            "every pixel must carry the brightness-effected red, got {}",
            chunk[0]
        );
        assert!(chunk[1] < 10 && chunk[2] < 10, "effected red stays red-dominant: {chunk:?}");
        assert_eq!(chunk[3], 255, "full-frame coverage — no shrink/transparent corners");
    }
}

fn adjustment_chain_graph(steps: &[f32], format: WorkingFormat) -> RenderGraph {
    let mut nodes = vec![RenderNode::SolidColor {
        node_id: "solid".into(), color: [1.0, 0.0, 0.0, 1.0], width: 4.0, height: 4.0,
    }];
    let mut layers = vec![CompositeLayer {
        input: Port::new("solid"), z_index: 0, ..Default::default()
    }];
    for (index, brightness) in steps.iter().enumerate() {
        let id = format!("adjustment_{index}");
        nodes.push(RenderNode::Adjustment {
            node_id: id.clone(),
            input: Port::new("__composite_accumulator"),
            effects: vec![EffectOp {
                effect_id: format!("brightness_{index}"),
                kind: "brightness".into(),
                params: EffectParams { brightness: *brightness, ..Default::default() },
                pipeline_stage: PipelineStage::PreCrop,
                masks: Vec::new(),
            }],
            opacity: 1.0,
        });
        layers.push(CompositeLayer {
            input: Port::new(&id), z_index: index as i32 + 1, ..Default::default()
        });
    }
    nodes.push(RenderNode::Composite { node_id: "comp".into(), layers });
    nodes.push(RenderNode::Output { node_id: "output".into(), input: Port::new("comp") });
    let quality = format == WorkingFormat::Rgba16FloatLinear;
    RenderGraph {
        nodes,
        output_node: "output".into(),
        frame_width: 4, frame_height: 4,
        background_color: [0.0, 0.0, 0.0, 1.0],
        working_format: format,
        alpha_mode: if quality { AlphaMode::Premultiplied } else { AlphaMode::Straight },
        color_space: if quality { ColorSpace::Linear } else { ColorSpace::Srgb },
    }
}

#[tokio::test]
async fn release_0_2_two_adjustments_compose_sequentially() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    let graph = adjustment_chain_graph(&[0.5, 0.5], WorkingFormat::Rgba8Srgb);
    let pixels = executor.execute(&graph, &HashMap::new(), 0, 0).unwrap();
    // Two half-brightness operations over opaque red should produce 1/4 red
    // (about 64 in RGBA8), independent of the current executor implementation.
    for pixel in pixels.chunks_exact(4) {
        assert!((pixel[0] as i32 - 64).abs() <= 4, "second adjustment must see first: {pixel:?}");
        assert_eq!(pixel[3], 255);
    }
}

#[tokio::test]
async fn release_0_3_adjustment_chain_lengths_and_frame_isolation_rgba8() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    for (frame, (steps, expected)) in [
        (vec![0.5], 128),
        (vec![0.5, 0.5, 0.5], 32),
        (vec![0.5, 0.25], 32),
        (vec![0.25], 64),
    ].into_iter().enumerate() {
        let graph = adjustment_chain_graph(&steps, WorkingFormat::Rgba8Srgb);
        let pixels = executor.execute(&graph, &HashMap::new(), frame as u64, frame).unwrap();
        for pixel in pixels.chunks_exact(4) {
            assert!((pixel[0] as i32 - expected).abs() <= 4, "frame={frame} steps={steps:?} pixel={pixel:?}");
            assert_eq!(pixel[3], 255);
        }
    }
}

#[tokio::test]
async fn release_0_3_adjustment_chain_fp16_preserves_sequential_input() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    for (steps, expected) in [
        (vec![0.5], 128),
        (vec![0.5, 0.5], 64),
        (vec![0.5, 0.5, 0.5], 32),
        (vec![0.5, 0.25], 32),
    ] {
        let graph = adjustment_chain_graph(&steps, WorkingFormat::Rgba16FloatLinear);
        let (texture, _) = executor.execute_to_textures(&graph, &HashMap::new(), 0, 0).unwrap();
        let working = ner_gpu::readback_canonical(&executor.device, &texture).unwrap();
        assert!(working.descriptor.is_canonical_working());
        let delivered = working.to_rgba8_srgb_straight().unwrap();
        for pixel in delivered.data.chunks_exact(4) {
            assert!((pixel[0] as i32 - expected).abs() <= 4, "steps={steps:?} pixel={pixel:?}");
            assert_eq!(pixel[3], 255);
        }
    }
}

#[tokio::test]
async fn release_0_3_adjustment_layer_order_changes_noncommuting_output() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    for format in [WorkingFormat::Rgba8Srgb, WorkingFormat::Rgba16FloatLinear] {
        for reversed in [false, true] {
            let mut graph = adjustment_chain_graph(&[0.5, 1.0], format);
            if let RenderNode::Adjustment { effects, .. } = &mut graph.nodes[2] {
                effects[0].kind = "invert".into();
                effects[0].params.invert = 1.0;
            }
            if reversed {
                if let RenderNode::Composite { layers, .. } = &mut graph.nodes[3] {
                    layers.swap(1, 2);
                }
            }
            let bytes = if format == WorkingFormat::Rgba8Srgb {
                executor.execute(&graph, &HashMap::new(), 0, 0).unwrap()
            } else {
                let (texture, _) = executor.execute_to_textures(&graph, &HashMap::new(), 0, 0).unwrap();
                ner_gpu::readback_canonical(&executor.device, &texture).unwrap()
                    .to_rgba8_srgb_straight().unwrap().data
            };
            let pixel = &bytes[..4];
            let expected = if reversed { [0, 128, 128] } else { [128, 255, 255] };
            for channel in 0..3 {
                assert!((pixel[channel] as i32 - expected[channel]).abs() <= 4,
                    "format={format:?} reversed={reversed} pixel={pixel:?} expected={expected:?}");
            }
            assert_eq!(pixel[3], 255);
        }
    }
}

#[tokio::test]
async fn release_0_3_blur_transform_order_produces_distinct_pixels() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    for format in [WorkingFormat::Rgba8Srgb, WorkingFormat::Rgba16FloatLinear] {
        let mut outputs = Vec::new();
        for effect_before_transform in [true, false] {
            let blur = RenderNode::EffectStack {
                node_id: "blur".into(),
                input: Port::new(if effect_before_transform { "shape" } else { "transform" }),
                effects: vec![EffectOp {
                    effect_id: "blur_fx".into(), kind: "blur".into(),
                    params: EffectParams { blur_radius: 2.0, ..Default::default() },
                    pipeline_stage: PipelineStage::PreCrop, masks: Vec::new(),
                }],
            };
            let transform = RenderNode::Transform {
                node_id: "transform".into(),
                input: Port::new(if effect_before_transform { "blur" } else { "shape" }),
                x: 8.0, y: 8.0, scale_x: 2.0, scale_y: 2.0, rotate: 0.0,
                anchor_x: 0.5, anchor_y: 0.5, flip_x: false, flip_y: false,
                source_width: 8.0, source_height: 8.0,
            };
            let quality = format == WorkingFormat::Rgba16FloatLinear;
            let graph = RenderGraph {
                nodes: vec![
                    RenderNode::Shape { node_id: "shape".into(), color: [1.0, 0.0, 0.0, 1.0], border_radius_norm: 1.0, width: 8.0, height: 8.0 },
                    blur, transform,
                    RenderNode::Output { node_id: "output".into(), input: Port::new(if effect_before_transform { "transform" } else { "blur" }) },
                ],
                output_node: "output".into(), frame_width: 16, frame_height: 16,
                background_color: [0.0, 0.0, 0.0, 0.0], working_format: format,
                alpha_mode: if quality { AlphaMode::Premultiplied } else { AlphaMode::Straight },
                color_space: if quality { ColorSpace::Linear } else { ColorSpace::Srgb },
            };
            let bytes = if quality {
                let (texture, _) = executor.execute_to_textures(&graph, &HashMap::new(), 0, 0).unwrap();
                ner_gpu::readback_canonical(&executor.device, &texture).unwrap()
                    .to_rgba8_srgb_straight().unwrap().data
            } else {
                executor.execute(&graph, &HashMap::new(), 0, 0).unwrap()
            };
            outputs.push(bytes);
        }
        let max_delta = outputs[0].iter().zip(&outputs[1])
            .map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        eprintln!("effect-order fixture format={format:?} max_rgba8_delta={max_delta}");
        assert!(max_delta >= 5, "format={format:?} failed to distinguish effect order: max_delta={max_delta}");
        // Semantic expectation (independent of either legacy backend): a blur
        // authored in SOURCE space (radius 2 source px) and then scaled 2x
        // spreads the shape's alpha edge over roughly twice the output width
        // of the same blur applied after the transform. Count intermediate-
        // alpha pixels over the whole frame: effect-before must be wider.
        // (The center row lies entirely inside the shape, so it cannot see
        // the edge; the full-frame alpha band can.)
        let band = |bytes: &[u8]| -> usize {
            bytes
                .chunks_exact(4)
                .filter(|p| (20..235).contains(&p[3]))
                .count()
        };
        let (before_band, after_band) = (band(&outputs[0]), band(&outputs[1]));
        eprintln!("effect-order fixture format={format:?} alphaband_before={before_band} alphaband_after={after_band}");
        assert!(
            before_band > after_band,
            "format={format:?} source-space blur must be wider after 2x scale: before={before_band} after={after_band}"
        );
    }
}

#[tokio::test]
async fn release_0_3_adjustment_effect_mask_is_honored_both_profiles() {
    // R0-B1: a per-effect mask inside an Adjustment gates that effect, exactly
    // like EffectStack. Expected (independent): invert applies only on the
    // masked right half; the left half stays red.
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    for format in [WorkingFormat::Rgba8Srgb, WorkingFormat::Rgba16FloatLinear] {
        let mut graph = adjustment_chain_graph(&[0.5], format);
        if let RenderNode::Adjustment { effects, .. } = &mut graph.nodes[1] {
            effects[0].kind = "invert".into();
            effects[0].params.invert = 1.0;
            effects[0].masks = vec![MaskParams {
                shape: MaskShape::Rectangle,
                x: 0.75,
                y: 0.5,
                width: 0.5,
                height: 1.0,
                ..Default::default()
            }];
        } else {
            panic!("adjustment node expected at index 1");
        }
        let bytes = if format == WorkingFormat::Rgba8Srgb {
            executor.execute(&graph, &HashMap::new(), 0, 0).unwrap()
        } else {
            let (texture, _) = executor.execute_to_textures(&graph, &HashMap::new(), 0, 0).unwrap();
            ner_gpu::readback_canonical(&executor.device, &texture).unwrap()
                .to_rgba8_srgb_straight().unwrap().data
        };
        let px = |x: usize| -> [u8; 4] {
            let i = x * 4;
            [bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]
        };
        for x in 0..2 {
            let p = px(x);
            assert!(p[0] > 200 && p[1] < 60 && p[2] < 60, "format={format:?} left half must stay red: px({x})={p:?}");
        }
        for x in 2..4 {
            let p = px(x);
            assert!(p[0] < 60 && p[1] > 200 && p[2] > 200, "format={format:?} right half must be inverted: px({x})={p:?}");
        }
    }
}

#[tokio::test]
async fn test_tint_effect_duotone() {
    // Duotone mapping (preview parity): gray maps to mix(tintBlack, tintWhite, L).
    let effects = vec![EffectOp {
        effect_id: "e1".into(),
        kind: "tint".into(),
        params: EffectParams {
            tint_black: [255.0, 0.0, 0.0],
            tint_white: [0.0, 0.0, 255.0],
            tint_amount: 1.0,
            ..Default::default()
        },
        pipeline_stage: PipelineStage::PreCrop,
        masks: Vec::new(),
    }];
    let Some(mut executor) = init_gpu().await.map(RenderGraphExecutor::new) else {
        return;
    };
    let graph = effect_stack_graph(effects, 2, 2);
    let pixels = executor.execute(&graph, &HashMap::new(), 0, 0).unwrap();
    for chunk in pixels.chunks(4) {
        assert!(
            chunk[1] <= 4,
            "green channel collapses to black endpoint, got {}",
            chunk[1]
        );
        assert!(
            (chunk[0] as i32 - 127).abs() <= 3,
            "R = mix(red, blue, 0.5) ≈ 127, got {}",
            chunk[0]
        );
        assert!(
            (chunk[2] as i32 - 128).abs() <= 3,
            "B = mix(red, blue, 0.5) ≈ 128, got {}",
            chunk[2]
        );
    }
}

#[tokio::test]
async fn test_color_balance_midtone_offset() {
    // Gray input (luma 0.5) lands in the midtone band: midtone red +1.0
    // (canonical) pushes red to the ceiling without touching green/blue.
    let effects = vec![EffectOp {
        effect_id: "e1".into(),
        kind: "color-balance".into(),
        params: EffectParams {
            midtones: [1.0, 0.0, 0.0],
            ..Default::default()
        },
        pipeline_stage: PipelineStage::PreCrop,
        masks: Vec::new(),
    }];
    let Some(mut executor) = init_gpu().await.map(RenderGraphExecutor::new) else {
        return;
    };
    let graph = effect_stack_graph(effects, 2, 2);
    let pixels = executor.execute(&graph, &HashMap::new(), 0, 0).unwrap();
    for chunk in pixels.chunks(4) {
        assert!(
            chunk[0] >= 250,
            "midtone red +1.0 saturates red, got {}",
            chunk[0]
        );
        assert!(
            (chunk[1] as i32 - 128).abs() <= 3,
            "green untouched, got {}",
            chunk[1]
        );
        assert!(
            (chunk[2] as i32 - 128).abs() <= 3,
            "blue untouched, got {}",
            chunk[2]
        );
    }
}

#[tokio::test]
async fn test_lighting_directional_white_identity_and_spot() {
    let Some(mut executor) = init_gpu().await.map(RenderGraphExecutor::new) else {
        return;
    };

    // Directional + white light at defaults: gain = ambient(0.3)+intensity(1)*0.7 = 1.0 → identity.
    let effects = vec![EffectOp {
        effect_id: "e1".into(),
        kind: "lighting-effects".into(),
        params: EffectParams {
            lighting_light_type: 1,
            ..Default::default()
        },
        pipeline_stage: PipelineStage::PreCrop,
        masks: Vec::new(),
    }];
    let graph = effect_stack_graph(effects, 2, 2);
    let pixels = executor.execute(&graph, &HashMap::new(), 0, 0).unwrap();
    for chunk in pixels.chunks(4) {
        assert!(
            (chunk[0] as i32 - 128).abs() <= 3,
            "directional white default is identity, got {}",
            chunk[0]
        );
        assert_eq!(chunk[0], chunk[2], "white light keeps channels neutral");
    }

    // Spot: texel centers sit at d=0.5 → falloff ≈ 0.624 → gain ≈ 0.737 → ≈94.
    let effects = vec![EffectOp {
        effect_id: "e2".into(),
        kind: "lighting-effects".into(),
        params: EffectParams {
            lighting_light_type: 0,
            ..Default::default()
        },
        pipeline_stage: PipelineStage::PreCrop,
        masks: Vec::new(),
    }];
    let graph = effect_stack_graph(effects, 2, 2);
    let pixels = executor.execute(&graph, &HashMap::new(), 0, 0).unwrap();
    for chunk in pixels.chunks(4) {
        assert!(
            chunk[0] >= 85 && chunk[0] <= 100,
            "spot dims mid-frame to ≈94, got {}",
            chunk[0]
        );
        assert_eq!(chunk[0], chunk[2], "white light keeps channels neutral");
    }
}

#[tokio::test]
async fn test_blur_and_sharpen_flat_input_identity() {
    // Flat input has zero gradient: blurs and sharpeners must be exact
    // no-ops (proves the kernels are normalized and the pipelines run).
    let cases = vec![
        (
            "gaussian-blur",
            EffectParams {
                blur_radius: 20.0,
                ..Default::default()
            },
        ),
        (
            "camera-blur",
            EffectParams {
                camera_blur_percent: 50.0,
                ..Default::default()
            },
        ),
        (
            "directional-blur",
            EffectParams {
                directional_blur_angle: 45.0,
                directional_blur_length: 50.0,
                ..Default::default()
            },
        ),
        (
            "sharpen",
            EffectParams {
                sharpen: 0.5,
                ..Default::default()
            },
        ),
        (
            "unsharp-mask",
            EffectParams {
                unsharp_amount: 5.0,
                unsharp_radius: 2.0,
                ..Default::default()
            },
        ),
    ];
    let Some(mut executor) = init_gpu().await.map(RenderGraphExecutor::new) else {
        return;
    };
    for (kind, params) in cases {
        let effects = vec![EffectOp {
            effect_id: "e1".into(),
            kind: kind.into(),
            params,
            pipeline_stage: PipelineStage::PreCrop,
            masks: Vec::new(),
        }];
        let graph = effect_stack_graph(effects, 2, 2);
        let pixels = executor.execute(&graph, &HashMap::new(), 0, 0).unwrap();
        for chunk in pixels.chunks(4) {
            assert!(
                (chunk[0] as i32 - 128).abs() <= 2,
                "{} must leave flat input unchanged, got {}",
                kind,
                chunk[0]
            );
            assert_eq!(chunk[0], chunk[2], "{} keeps gray neutral", kind);
        }
    }
}

/// A non-flat source (a circle with an alpha edge) so blur has something to do.
fn blur_fixture_graph(
    effects: Vec<EffectOp>,
    format: WorkingFormat,
    width: u32,
    height: u32,
) -> RenderGraph {
    let quality = format == WorkingFormat::Rgba16FloatLinear;
    RenderGraph {
        nodes: vec![
            RenderNode::Shape {
                node_id: "shape".into(),
                color: [1.0, 0.25, 0.0, 1.0],
                border_radius_norm: 1.0,
                width: width as f32 * 0.6,
                height: height as f32 * 0.6,
            },
            RenderNode::EffectStack {
                node_id: "effects".into(),
                input: Port::new("shape"),
                effects,
            },
            RenderNode::Output {
                node_id: "output".into(),
                input: Port::new("effects"),
            },
        ],
        output_node: "output".into(),
        frame_width: width,
        frame_height: height,
        background_color: [0.0, 0.0, 0.0, 1.0],
        working_format: format,
        alpha_mode: if quality { AlphaMode::Premultiplied } else { AlphaMode::Straight },
        color_space: if quality { ColorSpace::Linear } else { ColorSpace::Srgb },
    }
}

#[tokio::test]
async fn separable_blur_matches_explicit_two_axis_passes() {
    // The 2D Gaussian is separable: one both-axes blur must produce the same
    // convolution as a horizontal pass followed by a vertical pass. This is
    // the invariant the two-pass implementation relies on, checked through
    // the real executor in both working formats (including edge clamping).
    let Some(mut executor) = init_gpu().await.map(RenderGraphExecutor::new) else {
        return;
    };
    let op = |dims: f32| EffectOp {
        effect_id: format!("blur_{dims}"),
        kind: "blur".into(),
        params: EffectParams {
            blur_radius: 4.0,
            gaussian_dimensions: dims,
            gaussian_repeat_edge: true,
            ..Default::default()
        },
        pipeline_stage: PipelineStage::PreCrop,
        masks: Vec::new(),
    };
    for format in [WorkingFormat::Rgba8Srgb, WorkingFormat::Rgba16FloatLinear] {
        let render = |executor: &mut RenderGraphExecutor, effects: Vec<EffectOp>| -> Vec<u8> {
            let graph = blur_fixture_graph(effects, format, 24, 24);
            if format == WorkingFormat::Rgba8Srgb {
                executor.execute(&graph, &HashMap::new(), 0, 0).unwrap()
            } else {
                let (texture, _) = executor
                    .execute_to_textures(&graph, &HashMap::new(), 0, 0)
                    .unwrap();
                ner_gpu::readback_canonical(&executor.device, &texture)
                    .unwrap()
                    .to_rgba8_srgb_straight()
                    .unwrap()
                    .data
            }
        };
        let both = render(&mut executor, vec![op(0.0)]);
        let split = render(&mut executor, vec![op(1.0), op(2.0)]);
        assert_eq!(both.len(), split.len());
        let max_delta = both
            .iter()
            .zip(&split)
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(
            max_delta <= 2,
            "format={format:?}: separable path differs from explicit axis passes by {max_delta}"
        );
    }
}

#[tokio::test]
#[ignore = "timing benchmark; run explicitly on a GPU host"]
async fn benchmark_gaussian_blur_radius_and_resolution() {
    let Some(mut executor) = init_gpu().await.map(RenderGraphExecutor::new) else {
        return;
    };
    let op = |radius: f32| EffectOp {
        effect_id: format!("blur_{radius}"),
        kind: "blur".into(),
        params: EffectParams {
            blur_radius: radius,
            gaussian_dimensions: 0.0,
            gaussian_repeat_edge: true,
            ..Default::default()
        },
        pipeline_stage: PipelineStage::PreCrop,
        masks: Vec::new(),
    };
    for (width, height) in [(640u32, 360u32), (1280, 720), (1920, 1080)] {
        for radius in [2.0f32, 8.0, 24.0] {
            let graph =
                blur_fixture_graph(vec![op(radius)], WorkingFormat::Rgba8Srgb, width, height);
            // Warm the pipeline cache before timing.
            let _ = executor.execute(&graph, &HashMap::new(), 0, 0).unwrap();
            let mut samples = Vec::new();
            for _ in 0..5 {
                let started = std::time::Instant::now();
                let _ = executor.execute(&graph, &HashMap::new(), 0, 0).unwrap();
                samples.push(started.elapsed().as_secs_f64() * 1000.0);
            }
            samples.sort_by(f64::total_cmp);
            eprintln!(
                "blur radius={radius} {width}x{height} median={:.2} ms",
                samples[samples.len() / 2]
            );
        }
    }
}

#[tokio::test]
async fn test_levels_effect_identity_and_gamma() {
    let Some(mut executor) = init_gpu().await.map(RenderGraphExecutor::new) else {
        return;
    };

    // Identity levels (defaults): mid-gray in → mid-gray out.
    let effects = vec![EffectOp {
        effect_id: "e1".into(),
        kind: "levels".into(),
        params: EffectParams {
            levels_input_black: 0.0,
            levels_input_white: 255.0,
            levels_gamma: 1.0,
            levels_output_black: 0.0,
            levels_output_white: 255.0,
            ..Default::default()
        },
        pipeline_stage: PipelineStage::PreCrop,
        masks: Vec::new(),
    }];
    let graph = effect_stack_graph(effects, 2, 2);
    let pixels = executor.execute(&graph, &HashMap::new(), 0, 0).unwrap();
    for chunk in pixels.chunks(4) {
        assert_eq!(
            chunk[0], chunk[1],
            "identity levels keeps gray neutral (R==G)"
        );
        assert_eq!(
            chunk[1], chunk[2],
            "identity levels keeps gray neutral (G==B)"
        );
        assert!(
            (chunk[0] as i32 - 128).abs() <= 6,
            "identity levels ≈ input gray 128, got {}",
            chunk[0]
        );
        assert_eq!(chunk[3], 255);
    }

    // Gamma 2.0: pow(0.5, 1/2) ≈ 0.707 → ≈180.
    let effects = vec![EffectOp {
        effect_id: "e2".into(),
        kind: "levels".into(),
        params: EffectParams {
            levels_input_black: 0.0,
            levels_input_white: 255.0,
            levels_gamma: 2.0,
            levels_output_black: 0.0,
            levels_output_white: 255.0,
            ..Default::default()
        },
        pipeline_stage: PipelineStage::PreCrop,
        masks: Vec::new(),
    }];
    let graph = effect_stack_graph(effects, 2, 2);
    let pixels = executor.execute(&graph, &HashMap::new(), 0, 0).unwrap();
    for chunk in pixels.chunks(4) {
        assert!(
            (chunk[0] as i32 - 180).abs() <= 8,
            "gamma 2.0 lifts mid-gray to ≈180, got {}",
            chunk[0]
        );
    }

    // Output range compression: outputWhite=128 → mid-gray maps to ≈64.
    let effects = vec![EffectOp {
        effect_id: "e3".into(),
        kind: "levels".into(),
        params: EffectParams {
            levels_input_black: 0.0,
            levels_input_white: 255.0,
            levels_gamma: 1.0,
            levels_output_black: 0.0,
            levels_output_white: 128.0,
            ..Default::default()
        },
        pipeline_stage: PipelineStage::PreCrop,
        masks: Vec::new(),
    }];
    let graph = effect_stack_graph(effects, 2, 2);
    let pixels = executor.execute(&graph, &HashMap::new(), 0, 0).unwrap();
    for chunk in pixels.chunks(4) {
        assert!(
            (chunk[0] as i32 - 64).abs() <= 8,
            "outputWhite=128 maps mid-gray to ≈64, got {}",
            chunk[0]
        );
    }
}

/// Canonical provider whose frame colour depends on the requested source
/// time: blue before 100 ms, red from 100 ms on. Used to prove the FP16
/// temporal neighbour blend fetches the neighbour at its own time and mixes
/// the two frames in linear premultiplied working space.
struct TwoFrameCanonicalProvider;

impl ner_decoder::FrameProvider for TwoFrameCanonicalProvider {
    fn dimensions(&self) -> (u32, u32) { (1, 1) }
    fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
        anyhow::bail!("legacy RGBA8 fetch must not run for an FP16 temporal blend test")
    }
    fn canonical_source_bits(&self) -> Option<u8> { Some(8) }
    fn get_canonical_frame(&self, time_ms: f64) -> anyhow::Result<ner_color::frame::CanonicalFrame> {
        use ner_color::frame::{AlphaMode as FrameAlpha, CanonicalFrame, FrameDescriptor, PixelFormat};
        let descriptor = FrameDescriptor::tight(
            1, 1, PixelFormat::Rgba16, FrameAlpha::Straight, ner_color::ColorInfo::SRGB_FULL,
        )?;
        let values: [u16; 4] = if time_ms < 100.0 {
            [0, 0, 65535, 65535]
        } else {
            [65535, 0, 0, 65535]
        };
        let mut data = Vec::new();
        for value in values { data.extend_from_slice(&value.to_le_bytes()); }
        Ok(CanonicalFrame::new(descriptor, data)?)
    }
}

/// Canonical provider that fails the neighbour fetch (time >= 100 ms) to
/// prove the FP16 quality path errors explicitly instead of silently
/// returning the unblended primary.
struct FailingNeighbourProvider;

impl ner_decoder::FrameProvider for FailingNeighbourProvider {
    fn dimensions(&self) -> (u32, u32) { (1, 1) }
    fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
        anyhow::bail!("legacy RGBA8 fetch must not run for an FP16 temporal blend test")
    }
    fn canonical_source_bits(&self) -> Option<u8> { Some(8) }
    fn get_canonical_frame(&self, time_ms: f64) -> anyhow::Result<ner_color::frame::CanonicalFrame> {
        if time_ms >= 100.0 {
            anyhow::bail!("neighbour source frame unavailable");
        }
        TwoFrameCanonicalProvider.get_canonical_frame(time_ms)
    }
}

#[tokio::test]
async fn fp16_media_temporal_blend_mixes_linear_premultiplied_neighbour() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    let mut graph = solid_graph([0.0; 4], 1, 1);
    graph.working_format = WorkingFormat::Rgba16FloatLinear;
    graph.alpha_mode = AlphaMode::Premultiplied;
    graph.color_space = ColorSpace::Linear;
    graph.nodes[0] = RenderNode::Media {
        node_id: "solid".into(), src: "two".into(), provider_key: "two".into(),
        local_time_ms: 50.0, width: 1.0, height: 1.0,
        temporal_blend: Some(MediaTemporalBlend {
            neighbour_time_ms: 150.0,
            weight: 0.5,
        }),
    };
    let mut providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    providers.insert("two".into(), Arc::new(TwoFrameCanonicalProvider));
    let (texture, _) = executor.execute_to_textures(&graph, &providers, 0, 0).unwrap();
    assert_eq!(texture.format(), wgpu::TextureFormat::Rgba16Float);
    let readback = ner_gpu::readback_canonical(&executor.device, &texture).unwrap();
    let channels: Vec<f32> = readback.data[..8].chunks_exact(2)
        .map(|bytes| ner_color::frame::f16_to_f32(u16::from_le_bytes([bytes[0], bytes[1]])))
        .collect();
    for (actual, expected) in channels.iter().zip([0.5, 0.0, 0.5, 1.0]) {
        assert!((actual - expected).abs() < 0.003, "channels={channels:?}");
    }
}

#[tokio::test]
async fn fp16_media_temporal_neighbour_failure_is_explicit() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    let mut graph = solid_graph([0.0; 4], 1, 1);
    graph.working_format = WorkingFormat::Rgba16FloatLinear;
    graph.alpha_mode = AlphaMode::Premultiplied;
    graph.color_space = ColorSpace::Linear;
    graph.nodes[0] = RenderNode::Media {
        node_id: "solid".into(), src: "flaky".into(), provider_key: "flaky".into(),
        local_time_ms: 50.0, width: 1.0, height: 1.0,
        temporal_blend: Some(MediaTemporalBlend {
            neighbour_time_ms: 150.0,
            weight: 0.5,
        }),
    };
    let mut providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::new();
    providers.insert("flaky".into(), Arc::new(FailingNeighbourProvider));
    let error = executor.execute_to_textures(&graph, &providers, 0, 0)
        .expect_err("missing temporal neighbour must fail explicitly")
        .to_string();
    assert!(error.contains("temporal neighbour decode failed"), "{error}");
    assert!(error.contains("150.000"), "{error}");
}

#[tokio::test]
async fn fp16_all_blend_modes_render_finite_premultiplied_pixels() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    let modes = [
        BlendMode::Normal,
        BlendMode::Dissolve,
        BlendMode::Multiply,
        BlendMode::Screen,
        BlendMode::Overlay,
        BlendMode::Darken,
        BlendMode::Lighten,
        BlendMode::ColorDodge,
        BlendMode::ColorBurn,
        BlendMode::HardLight,
        BlendMode::SoftLight,
        BlendMode::Difference,
        BlendMode::Exclusion,
        BlendMode::Hue,
        BlendMode::Saturation,
        BlendMode::Color,
        BlendMode::Luminosity,
        BlendMode::LinearBurn,
        BlendMode::DarkerColor,
        BlendMode::LinearDodge,
        BlendMode::LighterColor,
        BlendMode::VividLight,
        BlendMode::LinearLight,
        BlendMode::PinLight,
        BlendMode::HardMix,
        BlendMode::Subtract,
        BlendMode::Divide,
    ];
    for mode in modes {
        let mut graph = solid_graph([0.6, 0.2, 0.1, 1.0], 2, 2);
        graph.working_format = WorkingFormat::Rgba16FloatLinear;
        graph.alpha_mode = AlphaMode::Premultiplied;
        graph.color_space = ColorSpace::Linear;
        graph.nodes.insert(
            1,
            RenderNode::SolidColor {
                node_id: "src".into(),
                color: [0.1, 0.3, 0.8, 1.0],
                width: 2.0,
                height: 2.0,
            },
        );
        graph.nodes.insert(
            2,
            RenderNode::Composite {
                node_id: "composite".into(),
                layers: vec![
                    CompositeLayer {
                        input: Port::new("solid"),
                        ..Default::default()
                    },
                    CompositeLayer {
                        input: Port::new("src"),
                        blend_mode: mode,
                        ..Default::default()
                    },
                ],
            },
        );
        if let RenderNode::Output { input, .. } = graph.nodes.last_mut().unwrap() {
            *input = Port::new("composite");
        }
        let (texture, _) = executor
            .execute_to_textures(&graph, &HashMap::new(), 0, 0)
            .unwrap_or_else(|e| panic!("blend mode {mode:?} failed: {e}"));
        let frame = ner_gpu::readback_canonical(&executor.device, &texture).unwrap();
        let px = f16_pixel(&frame, 0);
        assert!(px.iter().all(|v| v.is_finite()), "mode {mode:?}: {px:?}");
        assert!(
            (-0.001..=1.001).contains(&px[3]),
            "mode {mode:?}: alpha out of range: {px:?}"
        );
    }
}

#[tokio::test]
async fn fp16_qualified_transition_family_renders_finite_premultiplied_pixels() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);
    let kinds = [
        "fade",
        "ocx-cross-dissolve",
        "ocx-additive-dissolve",
        "ocx-non-additive-dissolve",
        "ocx-film-dissolve",
        "ocx-dip-to-black",
        "ocx-dip-to-white",
    ];
    for kind in kinds {
        let mut graph = fp16_solid_graph([1.0, 0.0, 0.0, 1.0], 2, 2);
        graph.nodes.insert(
            1,
            RenderNode::SolidColor {
                node_id: "blue".into(),
                color: [0.0, 0.0, 1.0, 1.0],
                width: 2.0,
                height: 2.0,
            },
        );
        graph.nodes.insert(
            2,
            RenderNode::Transition {
                node_id: "tr".into(),
                input_a: Port::new("solid"),
                input_b: Port::new("blue"),
                progress: 0.5,
                kind: kind.to_string(),
                params: HashMap::new(),
                dest_rect_a: None,
                dest_rect_b: None,
            },
        );
        if let RenderNode::Output { input, .. } = graph.nodes.last_mut().unwrap() {
            *input = Port::new("tr");
        }
        let (texture, _) = executor
            .execute_to_textures(&graph, &HashMap::new(), 0, 0)
            .unwrap_or_else(|e| panic!("transition {kind} failed: {e}"));
        let frame = ner_gpu::readback_canonical(&executor.device, &texture).unwrap();
        let px = f16_pixel(&frame, 0);
        assert!(px.iter().all(|v| v.is_finite()), "transition {kind}: {px:?}");
        assert!(
            (-0.001..=1.001).contains(&px[3]),
            "transition {kind}: alpha out of range: {px:?}"
        );
    }
}

/// Phase 1: Solid-source effect & keyframed-opacity parity in FP16 vs RGBA8.
/// Verifies that semi-transparent solids with color effects remain in linear
/// premultiplied FP16 (no silent downgrade), preserve source alpha exactly,
/// match the analytical byte-space effect contract, and match the RGBA8 path
/// after preview conversion (including keyframed opacity scaling).
#[tokio::test]
async fn fp16_solid_source_effects_match_rgba8_and_preserve_alpha() {
    let Some(device) = init_gpu().await else { return };
    let mut executor = RenderGraphExecutor::new(device);

    let srgb_base = [0.8f32, 0.4, 0.2];
    let cases: [(&str, EffectParams); 7] = [
        ("brightness", EffectParams { brightness: 1.25, ..Default::default() }),
        ("contrast", EffectParams { contrast: 1.4, ..Default::default() }),
        ("saturate", EffectParams { saturation: 0.5, ..Default::default() }),
        ("grayscale", EffectParams { grayscale: 0.6, ..Default::default() }),
        ("invert", EffectParams { invert: 0.75, ..Default::default() }),
        ("sepia", EffectParams { sepia: 0.8, ..Default::default() }),
        ("hue-rotate", EffectParams { hue_rotate_deg: 90.0, ..Default::default() }),
    ];

    for alpha in [0.5f32, 0.25f32] {
        let color = [srgb_base[0], srgb_base[1], srgb_base[2], alpha];
        for (kind, params) in &cases {
            let mut fp16_graph = fp16_solid_graph(color, 4, 4);
            fp16_graph.nodes.insert(
                1,
                RenderNode::EffectStack {
                    node_id: "fx".into(),
                    input: Port::new("solid"),
                    effects: vec![EffectOp {
                        effect_id: format!("e_{kind}"),
                        kind: (*kind).to_string(),
                        params: *params,
                        pipeline_stage: PipelineStage::PreCrop,
                        masks: Vec::new(),
                    }],
                },
            );
            if let RenderNode::Output { input, .. } = fp16_graph.nodes.last_mut().unwrap() {
                *input = Port::new("fx");
            }

            let (fp16_tex, _) = executor
                .execute_to_textures(&fp16_graph, &HashMap::new(), 0, 0)
                .unwrap_or_else(|e| panic!("FP16 solid effect {kind} (a={alpha}) failed: {e}"));
            assert_eq!(
                fp16_tex.format(),
                wgpu::TextureFormat::Rgba16Float,
                "FP16 solid effect {kind} must stay Rgba16Float"
            );
            let fp16_frame = ner_gpu::readback_canonical(&executor.device, &fp16_tex).unwrap();
            let px = f16_pixel(&fp16_frame, 0);
            assert!(px.iter().all(|v| v.is_finite()), "{kind} (a={alpha}): non-finite {px:?}");
            assert!(
                (px[3] - alpha).abs() < 0.004,
                "{kind} (a={alpha}): alpha drifted: {px:?}"
            );
            // Premultiplied invariant: rgb <= a (with small f16 rounding slack).
            for (c, v) in px[..3].iter().enumerate() {
                assert!(
                    *v >= -0.002 && *v <= px[3] + 0.004,
                    "{kind} (a={alpha}) ch={c} violates premultiplied bound: {px:?}"
                );
            }

            // Analytical reference matching CPU color_matrix (CSS/SVG byte-space contract).
            let [r, g, b] = srgb_base;
            let expected_srgb: [f32; 3] = match *kind {
                "brightness" => [
                    (r * params.brightness).clamp(0.0, 1.0),
                    (g * params.brightness).clamp(0.0, 1.0),
                    (b * params.brightness).clamp(0.0, 1.0),
                ],
                "contrast" => [
                    (0.5 + (r - 0.5) * params.contrast).clamp(0.0, 1.0),
                    (0.5 + (g - 0.5) * params.contrast).clamp(0.0, 1.0),
                    (0.5 + (b - 0.5) * params.contrast).clamp(0.0, 1.0),
                ],
                "saturate" => {
                    let gray = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    let s = params.saturation;
                    [
                        (gray + s * (r - gray)).clamp(0.0, 1.0),
                        (gray + s * (g - gray)).clamp(0.0, 1.0),
                        (gray + s * (b - gray)).clamp(0.0, 1.0),
                    ]
                }
                "grayscale" => {
                    let gray = 0.2126 * r + 0.7152 * g + 0.0722 * b;
                    let t = params.grayscale;
                    [r + (gray - r) * t, g + (gray - g) * t, b + (gray - b) * t]
                }
                "invert" => {
                    let t = params.invert;
                    [r + (1.0 - 2.0 * r) * t, g + (1.0 - 2.0 * g) * t, b + (1.0 - 2.0 * b) * t]
                }
                "sepia" => {
                    let t = params.sepia;
                    let sr = 0.393 * r + 0.769 * g + 0.189 * b;
                    let sg = 0.349 * r + 0.686 * g + 0.168 * b;
                    let sb = 0.272 * r + 0.534 * g + 0.131 * b;
                    [
                        (r + (sr - r) * t).clamp(0.0, 1.0),
                        (g + (sg - g) * t).clamp(0.0, 1.0),
                        (b + (sb - b) * t).clamp(0.0, 1.0),
                    ]
                }
                "hue-rotate" => {
                    let rad = params.hue_rotate_deg * std::f32::consts::PI / 180.0;
                    let c = rad.cos();
                    let s = rad.sin();
                    let m = [
                        0.213 + c * 0.787 - s * 0.213,
                        0.715 - c * 0.715 - s * 0.715,
                        0.072 - c * 0.072 + s * 0.928,
                        0.213 - c * 0.213 + s * 0.143,
                        0.715 + c * 0.285 + s * 0.140,
                        0.072 - c * 0.072 - s * 0.283,
                        0.213 - c * 0.213 - s * 0.787,
                        0.715 - c * 0.715 + s * 0.715,
                        0.072 + c * 0.928 + s * 0.072,
                    ];
                    [
                        (m[0] * r + m[1] * g + m[2] * b).clamp(0.0, 1.0),
                        (m[3] * r + m[4] * g + m[5] * b).clamp(0.0, 1.0),
                        (m[6] * r + m[7] * g + m[8] * b).clamp(0.0, 1.0),
                    ]
                }
                _ => unreachable!(),
            };
            let expected_lin_premul = [
                ner_color::srgb_to_linear(expected_srgb[0]) * alpha,
                ner_color::srgb_to_linear(expected_srgb[1]) * alpha,
                ner_color::srgb_to_linear(expected_srgb[2]) * alpha,
                alpha,
            ];
            for (c, (actual, exp)) in px.iter().zip(expected_lin_premul.iter()).enumerate() {
                assert!(
                    (actual - exp).abs() < 0.008,
                    "{kind} (a={alpha}) ch={c}: fp16={px:?} expected_lin_premul={expected_lin_premul:?}"
                );
            }

            // Also verify preview conversion agrees with the RGBA8 executor path.
            let preview_tex = executor.convert_fp16_for_preview(&fp16_tex).unwrap();
            let preview = ner_gpu::readback_canonical(&executor.device, &preview_tex).unwrap();
            let mut rgba8_graph = fp16_graph.clone();
            rgba8_graph.working_format = WorkingFormat::Rgba8Srgb;
            rgba8_graph.alpha_mode = AlphaMode::Straight;
            rgba8_graph.color_space = ColorSpace::Srgb;
            let rgba8 = executor.execute(&rgba8_graph, &HashMap::new(), 0, 0).unwrap();
            for c in 0..4 {
                let diff = i32::from(preview.data[c]) - i32::from(rgba8[c]);
                assert!(
                    diff.abs() <= 3,
                    "{kind} (a={alpha}) ch={c}: fp16_preview={:?} rgba8={:?}",
                    &preview.data[..4],
                    &rgba8[..4]
                );
            }
        }
    }
}
