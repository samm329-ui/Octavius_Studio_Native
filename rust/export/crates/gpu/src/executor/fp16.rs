//! Linear, premultiplied FP16 execution for the quality rendering profile.
//!
//! Every node produces an `Rgba16Float` texture holding linear-light,
//! premultiplied RGBA. Capability checks run over the whole graph before the
//! first GPU operation so an unsupported component fails explicitly instead of
//! rendering a partial or silently downgraded frame.

use super::*;
use wgpu::util::DeviceExt;

const F16_FORMAT: TextureFormat = TextureFormat::Rgba16Float;

/// Uniform layout for `FP16_TRANSITION_FRAGMENT` (32 bytes):
/// progress (0), exposure (4), padding (8..16), dip colour (16..32).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Fp16TransitionParams {
    progress: f32,
    exposure: f32,
    _pad0: f32,
    _pad1: f32,
    dip: [f32; 4],
}

/// Uniform layout for `FP16_TEMPORAL_BLEND_FRAGMENT` (16 bytes):
/// weight (0), padding (4..16).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Fp16TemporalParams {
    weight: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
}

/// Resolved transition kinds the FP16 transition shader family implements.
fn fp16_transition_entry(kind: &str) -> Option<&'static str> {
    match kind {
        "fade" | "ocx-cross-dissolve" => Some("fs_fp16_dissolve"),
        "ocx-additive-dissolve" => Some("fs_fp16_additive"),
        "ocx-non-additive-dissolve" => Some("fs_fp16_non_additive"),
        "ocx-film-dissolve" => Some("fs_fp16_film"),
        "ocx-dip-to-black" => Some("fs_fp16_dip_black"),
        "ocx-dip-to-white" => Some("fs_fp16_dip_white"),
        _ => None,
    }
}

const PREVIEW_FROM_FP16: &str = r#"
@group(0) @binding(0) var input_texture: texture_2d<f32>;
@group(0) @binding(1) var input_sampler: sampler;
struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};
@fragment
fn fs_fp16_preview(input: VertexOutput) -> @location(0) vec4<f32> {
    let premul = textureSample(input_texture, input_sampler, input.uv);
    let straight = select(vec3<f32>(0.0), premul.rgb / max(premul.a, 0.000001), premul.a > 0.000001);
    // The RGBA8 sRGB attachment encodes linear RGB on write.
    return vec4<f32>(straight, premul.a);
}
"#;

fn linear_premultiplied(color: [f32; 4]) -> wgpu::Color {
    let a = color[3].clamp(0.0, 1.0) as f64;
    wgpu::Color {
        r: (ner_color::srgb_to_linear(color[0]) as f64) * a,
        g: (ner_color::srgb_to_linear(color[1]) as f64) * a,
        b: (ner_color::srgb_to_linear(color[2]) as f64) * a,
        a,
    }
}

fn f16_bytes_for_linear_premultiplied(color: [f32; 4], out: &mut Vec<u8>) {
    let a = color[3].clamp(0.0, 1.0);
    let values = [
        ner_color::srgb_to_linear(color[0]) * a,
        ner_color::srgb_to_linear(color[1]) * a,
        ner_color::srgb_to_linear(color[2]) * a,
        a,
    ];
    for v in values {
        out.extend_from_slice(&ner_color::frame::f32_to_f16(v).to_le_bytes());
    }
}

impl RenderGraphExecutor {
    /// Convert a linear-premultiplied working texture into the presenter's
    /// sRGB straight-alpha format. No working texture is modified.
    pub fn convert_fp16_for_preview(
        &mut self,
        source: &wgpu::Texture,
    ) -> Result<Arc<wgpu::Texture>> {
        if source.format() != TextureFormat::Rgba16Float {
            bail!(
                "preview conversion requires Rgba16Float, got {:?}",
                source.format()
            );
        }
        if self.fp16_preview_pipeline.is_none() {
            let layout =
                self.device
                    .device
                    .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                        label: Some("fp16_preview_layout"),
                        entries: &[
                            wgpu::BindGroupLayoutEntry {
                                binding: 0,
                                visibility: wgpu::ShaderStages::FRAGMENT,
                                ty: wgpu::BindingType::Texture {
                                    sample_type: wgpu::TextureSampleType::Float {
                                        filterable: true,
                                    },
                                    view_dimension: wgpu::TextureViewDimension::D2,
                                    multisampled: false,
                                },
                                count: None,
                            },
                            wgpu::BindGroupLayoutEntry {
                                binding: 1,
                                visibility: wgpu::ShaderStages::FRAGMENT,
                                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                                count: None,
                            },
                        ],
                    });
            let _ = self.shaders.get_or_compile(
                &self.device.device,
                "fullscreen_quad",
                shaders::FULLSCREEN_QUAD_VERT,
            );
            let _ = self.shaders.get_or_compile(
                &self.device.device,
                "fp16_preview_frag",
                PREVIEW_FROM_FP16,
            );
            let pipeline = self.build_fullscreen_pipeline_for_format(
                "fp16_preview_pipeline",
                self.shader("fullscreen_quad")?,
                self.shader("fp16_preview_frag")?,
                "fs_fp16_preview",
                &layout,
                TextureFormat::Rgba8UnormSrgb,
            );
            self.fp16_preview_pipeline = Some(Arc::new((pipeline, layout)));
        }
        let pair = self
            .fp16_preview_pipeline
            .as_ref()
            .context("FP16 preview pipeline missing")?;
        let source_view = source.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self
            .device
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fp16_preview_bind_group"),
                layout: &pair.1,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&source_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
        let (target, view) = self.create_render_target(
            source.size().width,
            source.size().height,
            "fp16_preview_output",
        );
        self.run_fullscreen_pass(
            &pair.0,
            &view,
            &bind_group,
            source.size().width,
            source.size().height,
        );
        Ok(Arc::new(target))
    }

    fn check_fp16_effects(node_id: &str, effects: &[EffectOp]) -> Result<()> {
        for effect in effects {
            if !crate::executor::effects::has_shader_for(&effect.kind) {
                bail!(
                    "FP16 node '{}' effect '{}' kind '{}' is not qualified for the FP16 renderer",
                    node_id,
                    effect.effect_id,
                    effect.kind
                );
            }
        }
        Ok(())
    }

    fn check_fp16_graph(
        graph: &RenderGraph,
        providers: &HashMap<String, Arc<dyn FrameProvider>>,
    ) -> Result<()> {
        for node in &graph.nodes {
            match node {
                RenderNode::Media {
                    node_id,
                    provider_key,
                    src,
                    ..
                } => {
                    // WP3.1: a MISSING provider is not a graph failure. It
                    // records ProviderNotFound and the node falls back to
                    // last-good/transparent at execution — exact RGBA8 parity
                    // (executor/media.rs). A PRESENT provider with no
                    // qualified precision path remains a hard, named failure:
                    // missing media and unsupported precision are different
                    // cases and must stay distinct (WP3.3).
                    if let Some(provider) = providers
                        .get(provider_key)
                        .or_else(|| providers.get(src))
                    {
                        if provider.canonical_source_bits().is_none() {
                            bail!(
                                "FP16 media '{}' provider '{}' has no qualified precision frame path \
                                 (provider cannot deliver the required precision)",
                                node_id,
                                provider_key
                            );
                        }
                    }
                }
                RenderNode::SolidColor { .. }
                | RenderNode::Shape { .. }
                | RenderNode::Copy { .. }
                | RenderNode::Transform { .. }
                | RenderNode::Crop { .. }
                | RenderNode::Text { .. }
                | RenderNode::MaskNode { .. }
                | RenderNode::GlobalGrading { .. }
                | RenderNode::Output { .. } => {}
                RenderNode::EffectStack { node_id, effects, .. }
                | RenderNode::Adjustment { node_id, effects, .. } => {
                    Self::check_fp16_effects(node_id, effects)?;
                }
                RenderNode::Composite { node_id, layers } => {
                    for layer in layers {
                        if layer.transform.is_some() {
                            bail!(
                                "FP16 composite '{}' has unsupported layer transform",
                                node_id
                            );
                        }
                    }
                }
                RenderNode::Transition { node_id, kind, .. } => {
                    let resolved =
                        ner_evaluation::types::resolve_transition_kind(kind).with_context(
                            || {
                                format!(
                                    "FP16 transition '{}' has unsupported transition kind '{}'",
                                    node_id, kind
                                )
                            },
                        )?;
                    if fp16_transition_entry(resolved).is_none() {
                        bail!(
                            "FP16 transition '{}' kind '{}' is not qualified for the FP16 renderer",
                            node_id,
                            resolved
                        );
                    }
                }
            }
        }
        Ok(())
    }

    fn clear_fp16_target(
        &self,
        width: u32,
        height: u32,
        label: &str,
        color: wgpu::Color,
    ) -> Arc<wgpu::Texture> {
        let (target, view) =
            self.create_render_target_for_format(width, height, label, F16_FORMAT);
        self.with_batch_encoder(|encoder| {
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("fp16_clear_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(color),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
        });
        Arc::new(target)
    }

    fn copy_fp16_target(&self, src: &wgpu::Texture, label: &str) -> Arc<wgpu::Texture> {
        let size = src.size();
        let (target, _) =
            self.create_render_target_for_format(size.width, size.height, label, F16_FORMAT);
        self.with_batch_encoder(|encoder| {
            encoder.copy_texture_to_texture(
                wgpu::ImageCopyTexture {
                    texture: src,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::ImageCopyTexture {
                    texture: &target,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                size,
            );
        });
        Arc::new(target)
    }

    fn fp16_composite_pipeline(&mut self) -> Result<Arc<PipelinePair>> {
        if let Some(pair) = &self.fp16_composite_pipeline {
            return Ok(Arc::clone(pair));
        }
        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout =
            self.device
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("fp16_composite_layout"),
                    entries: &[
                        texture_entry(0),
                        texture_entry(1),
                        wgpu::BindGroupLayoutEntry {
                            binding: 2,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 3,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Uniform,
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                    ],
                });
        let _ = self.shaders.get_or_compile(
            &self.device.device,
            "fullscreen_quad",
            shaders::FULLSCREEN_QUAD_VERT,
        );
        let _ = self.shaders.get_or_compile(
            &self.device.device,
            "fp16_composite_frag",
            shaders::FP16_COMPOSITE_FRAGMENT,
        );
        let pipeline = self.build_fullscreen_pipeline_for_format(
            "fp16_composite_pipeline",
            self.shader("fullscreen_quad")?,
            self.shader("fp16_composite_frag")?,
            "fs_fp16_composite",
            &layout,
            F16_FORMAT,
        );
        let pair = Arc::new((pipeline, layout));
        self.fp16_composite_pipeline = Some(Arc::clone(&pair));
        Ok(pair)
    }

    fn composite_fp16_layer(
        &mut self,
        dst: &wgpu::Texture,
        src: &wgpu::Texture,
        layer: &CompositeLayer,
        frame_width: u32,
        frame_height: u32,
    ) -> Result<Arc<wgpu::Texture>> {
        let pair = self.fp16_composite_pipeline()?;
        let src_size = src.size();
        let source_rect = layer.source_rect.unwrap_or(LayerRect {
            x: 0.0,
            y: 0.0,
            width: src_size.width as f64,
            height: src_size.height as f64,
        });
        let dest_rect = layer.dest_rect.unwrap_or(LayerRect {
            x: 0.0,
            y: 0.0,
            width: frame_width as f64,
            height: frame_height as f64,
        });
        let blend_param: f32 = if let Some(p) = layer.blend_mode_param {
            p as f32
        } else {
            match layer.blend_mode {
                BlendMode::Dissolve
                | BlendMode::Hue
                | BlendMode::Saturation
                | BlendMode::Color
                | BlendMode::Luminosity => 0.5,
                _ => 0.0,
            }
        };
        let params = shaders::CompositeParams::new(
            frame_width as f32,
            frame_height as f32,
            [
                source_rect.x as f32,
                source_rect.y as f32,
                source_rect.width as f32,
                source_rect.height as f32,
            ],
            [
                dest_rect.x as f32,
                dest_rect.y as f32,
                dest_rect.width as f32,
                dest_rect.height as f32,
            ],
            layer.opacity.clamp(0.0, 1.0) as f32,
            blend_mode_to_f32(&layer.blend_mode),
            blend_param,
        );
        let (uniform, uniform_offset, uniform_size) =
            self.next_uniform_slot(bytemuck::bytes_of(&params).len());
        self.device
            .queue
            .write_buffer(&uniform, uniform_offset, bytemuck::bytes_of(&params));
        let dst_view = dst.create_view(&wgpu::TextureViewDescriptor::default());
        let src_view = src.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self
            .device
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("fp16_composite_bind_group"),
                layout: &pair.1,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&dst_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&src_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &uniform,
                            offset: uniform_offset,
                            size: Some(uniform_size),
                        }),
                    },
                ],
            });
        let (target, target_view) = self.create_render_target_for_format(
            frame_width,
            frame_height,
            "fp16_composite_target",
            F16_FORMAT,
        );
        self.run_fullscreen_pass(
            &pair.0,
            &target_view,
            &bind_group,
            frame_width,
            frame_height,
        );
        Ok(Arc::new(target))
    }

    fn render_composite_fp16(
        &mut self,
        node_id: &str,
        layers: &[CompositeLayer],
        previous: &HashMap<String, Arc<wgpu::Texture>>,
        frame_width: u32,
        frame_height: u32,
        background_color: [f32; 4],
    ) -> Result<Arc<wgpu::Texture>> {
        let mut accumulator = self.clear_fp16_target(
            frame_width,
            frame_height,
            &format!("fp16_background_{}", node_id),
            linear_premultiplied(background_color),
        );
        for layer in layers {
            let src = previous
                .get(&layer.input.node_id)
                .with_context(|| {
                    format!(
                        "FP16 composite '{}' layer '{}' not found",
                        node_id, layer.input.node_id
                    )
                })?;
            accumulator =
                self.composite_fp16_layer(&accumulator, src, layer, frame_width, frame_height)?;
        }
        Ok(accumulator)
    }

    fn create_shape_fp16(
        &self,
        node_id: &str,
        color: [f32; 4],
        width: f32,
        height: f32,
        border_radius_norm: f32,
    ) -> Result<Arc<wgpu::Texture>> {
        let w = width.max(1.0) as u32;
        let h = height.max(1.0) as u32;
        let mut bytes = Vec::with_capacity(w as usize * h as usize * 8);
        let r = border_radius_norm.clamp(0.0, 1.0) as f64;
        if r <= 0.0 {
            let mut pixel = Vec::with_capacity(8);
            f16_bytes_for_linear_premultiplied(color, &mut pixel);
            for _ in 0..(w as usize * h as usize) {
                bytes.extend_from_slice(&pixel);
            }
        } else {
            let hw = w as f64 / 2.0;
            let hh = h as f64 / 2.0;
            let half_min = hw.min(hh);
            for i in 0..(w as usize * h as usize) {
                let px = (i % w as usize) as f64 + 0.5;
                let py = (i / w as usize) as f64 + 0.5;
                if rounded_rect_hit(px, py, w as f64, h as f64, r * half_min) {
                    f16_bytes_for_linear_premultiplied(color, &mut bytes);
                } else {
                    bytes.extend_from_slice(&[0u8; 8]);
                }
            }
        }
        let (texture, _view) =
            self.create_render_target_for_format(w, h, &format!("shape_fp16_{}", node_id), F16_FORMAT);
        self.write_texture_fp16_aligned(&texture, &bytes, w, h, &format!("shape_fp16_{}", node_id));
        Ok(Arc::new(texture))
    }

    fn render_effect_stack_fp16(
        &mut self,
        node_id: &str,
        input: &Port,
        effects: &[EffectOp],
        previous: &HashMap<String, Arc<wgpu::Texture>>,
    ) -> Result<Arc<wgpu::Texture>> {
        let src_texture = previous.get(&input.node_id).with_context(|| {
            format!("FP16 EffectStack '{}' input '{}' not found", node_id, input.node_id)
        })?;
        let src_w = src_texture.size().width;
        let src_h = src_texture.size().height;
        if effects.is_empty() {
            return Ok(Arc::clone(src_texture));
        }
        let mut current_tex = self.copy_fp16_target(src_texture, &format!("effect_input_fp16_{}", node_id));
        for (i, effect) in effects.iter().enumerate() {
            let pair = self.effect_pipeline_for_format(effect, F16_FORMAT)?;
            let (ref pipeline, ref layout) = *pair;
            let next_tex = self.run_effect_passes(
                effect,
                pipeline,
                layout,
                Arc::clone(&current_tex),
                src_w,
                src_h,
                &format!("effect_fp16_{}_{}", node_id, i),
                F16_FORMAT,
            )?;

            let composited = if !effect.masks.is_empty() {
                let mut prev = HashMap::new();
                prev.insert("__fx_masked_input".to_string(), Arc::clone(&next_tex));
                let effected_masked = self.render_mask_fp16(
                    &format!("{}_{}", node_id, i),
                    &Port::new("__fx_masked_input"),
                    &effect.masks,
                    &prev,
                    src_w,
                    src_h,
                )?;
                let layer = CompositeLayer {
                    input: Port::new("__fx_masked_input"),
                    blend_mode: BlendMode::Normal,
                    opacity: 1.0,
                    ..Default::default()
                };
                Some(self.composite_fp16_layer(
                    &current_tex,
                    &effected_masked,
                    &layer,
                    src_w,
                    src_h,
                )?)
            } else {
                None
            };
            current_tex = match composited {
                Some(tex) => tex,
                None => next_tex,
            };
        }
        Ok(current_tex)
    }

    fn render_adjustment_fp16(
        &mut self,
        node_id: &str,
        input: &Port,
        effects: &[EffectOp],
        previous: &HashMap<String, Arc<wgpu::Texture>>,
        frame_width: u32,
        frame_height: u32,
    ) -> Result<Arc<wgpu::Texture>> {
        let src_texture = previous.get(&input.node_id).with_context(|| {
            format!("FP16 Adjustment '{}' input '{}' not found", node_id, input.node_id)
        })?;
        if effects.is_empty() {
            return Ok(self.copy_fp16_target(src_texture, &format!("adj_input_fp16_{}", node_id)));
        }
        let mut current_tex =
            self.copy_fp16_target(src_texture, &format!("adj_input_fp16_{}", node_id));
        for (i, effect) in effects.iter().enumerate() {
            let pair = self.effect_pipeline_for_format(effect, F16_FORMAT)?;
            let (ref pipeline, ref layout) = *pair;
            let next_arc = self.run_effect_passes(
                effect,
                pipeline,
                layout,
                Arc::clone(&current_tex),
                frame_width,
                frame_height,
                &format!("adj_effect_fp16_{}_{}", node_id, i),
                F16_FORMAT,
            )?;

            // Per-effect masks (R0-B1): same masked-contribution composite as
            // the FP16 EffectStack above. (Previously ignored here.)
            let composited = if !effect.masks.is_empty() {
                let mut prev = HashMap::new();
                prev.insert("__fx_masked_input".to_string(), Arc::clone(&next_arc));
                let effected_masked = self.render_mask_fp16(
                    &format!("{}_{}", node_id, i),
                    &Port::new("__fx_masked_input"),
                    &effect.masks,
                    &prev,
                    frame_width,
                    frame_height,
                )?;
                let layer = CompositeLayer {
                    input: Port::new("__fx_masked_input"),
                    blend_mode: BlendMode::Normal,
                    opacity: 1.0,
                    ..Default::default()
                };
                Some(self.composite_fp16_layer(
                    &current_tex,
                    &effected_masked,
                    &layer,
                    frame_width,
                    frame_height,
                )?)
            } else {
                None
            };
            current_tex = match composited {
                Some(tex) => tex,
                None => next_arc,
            };
        }
        Ok(current_tex)
    }

    fn render_global_grading_fp16(
        &mut self,
        node_id: &str,
        input: &Port,
        params: &GlobalGradingParams,
        previous: &HashMap<String, Arc<wgpu::Texture>>,
    ) -> Result<Arc<wgpu::Texture>> {
        let src_texture = previous.get(&input.node_id).with_context(|| {
            format!("FP16 GlobalGrading '{}' input '{}' not found", node_id, input.node_id)
        })?;
        if !params.enabled {
            return Ok(Arc::clone(src_texture));
        }
        let src_w = src_texture.size().width;
        let src_h = src_texture.size().height;
        let (target, target_view) = self.create_render_target_for_format(
            src_w,
            src_h,
            &format!("grading_fp16_out_{}", node_id),
            F16_FORMAT,
        );
        let pair = self.grading_pipeline_for_format(F16_FORMAT)?;
        let (ref pipeline, ref layout) = *pair;
        let uniform_vec = params.to_uniform_vec();
        let (uniform_buf, uniform_offset, uniform_size) =
            self.next_uniform_slot(uniform_vec.len() * 4);
        self.device.queue.write_buffer(
            &uniform_buf,
            uniform_offset,
            bytemuck::cast_slice(&uniform_vec[..]),
        );
        let src_view = src_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self
            .device
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("grading_fp16_bg_{}", node_id)),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&src_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &uniform_buf,
                            offset: uniform_offset,
                            size: Some(uniform_size),
                        }),
                    },
                ],
            });
        self.run_fullscreen_pass(pipeline, &target_view, &bind_group, src_w, src_h);
        Ok(Arc::new(target))
    }

    fn create_fp16_mask_pipeline(&mut self) -> Result<()> {
        if self.mask_zero.is_none() {
            self.create_mask_pipeline()?;
        }
        let layout =
            self.device
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("mask_fp16_layout"),
                    entries: &[
                        wgpu::BindGroupLayoutEntry {
                            binding: 0,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Texture {
                                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                                view_dimension: wgpu::TextureViewDimension::D2,
                                multisampled: false,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 1,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 2,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Uniform,
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 3,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Storage { read_only: true },
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 4,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Texture {
                                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                                view_dimension: wgpu::TextureViewDimension::D2,
                                multisampled: false,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 5,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Texture {
                                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                                view_dimension: wgpu::TextureViewDimension::D2,
                                multisampled: false,
                            },
                            count: None,
                        },
                    ],
                });
        let _ = self.shaders.get_or_compile(
            &self.device.device,
            "fullscreen_quad",
            shaders::FULLSCREEN_QUAD_VERT,
        );
        let source = shaders::fp16_mask_fragment();
        let _ = self
            .shaders
            .get_or_compile(&self.device.device, "mask_fp16_frag", &source);
        let vert = self.shader("fullscreen_quad")?;
        let frag = self.shader("mask_fp16_frag")?;
        let pipe = self.build_fullscreen_pipeline_for_format(
            "mask_pipeline_fp16",
            vert,
            frag,
            "fs_mask",
            &layout,
            F16_FORMAT,
        );
        self.fp16_mask_pipeline = Some(Arc::new((pipe, layout)));
        Ok(())
    }

    fn render_mask_fp16(
        &mut self,
        node_id: &str,
        input: &Port,
        masks: &[MaskParams],
        previous: &HashMap<String, Arc<wgpu::Texture>>,
        frame_width: u32,
        frame_height: u32,
    ) -> Result<Arc<wgpu::Texture>> {
        let original = previous.get(&input.node_id).with_context(|| {
            format!("FP16 MaskNode '{}' input '{}' not found", node_id, input.node_id)
        })?;
        if masks.is_empty() {
            return Ok(Arc::clone(original));
        }
        if self.fp16_mask_pipeline.is_none() {
            self.create_fp16_mask_pipeline()?;
        }
        let matte_bindings = self.resolve_matte_bindings(masks)?;
        let arc = self
            .fp16_mask_pipeline
            .as_ref()
            .context("FP16 mask pipeline not created")?
            .clone();
        let (ref pipeline, ref layout) = *arc;
        let mut current = self
            .mask_zero
            .clone()
            .context("Mask zero texture not created")?;
        for (i, mask) in masks.iter().enumerate() {
            let (target, target_view) = self.create_render_target_for_format(
                frame_width,
                frame_height,
                &format!("mask_fp16_out_{}_{}", node_id, i),
                F16_FORMAT,
            );
            let shape_code: f32 = match mask.shape {
                MaskShape::Oval => 0.0,
                MaskShape::Rectangle => 1.0,
                MaskShape::Custom => 2.0,
            };
            let matte = &matte_bindings[i];
            let (matte_w, matte_h) = matte
                .texture
                .as_ref()
                .map(|t| {
                    let size = t.size();
                    (size.width as f32, size.height as f32)
                })
                .unwrap_or((1.0, 1.0));
            let uniform = shaders::MaskUniformParams::new(
                mask.x,
                mask.y,
                mask.width,
                mask.height,
                shape_code,
                mask.inverted,
                mask.feather_norm,
                mask.corner_radius,
                mask.opacity,
                mask.points.len() as u32,
                mask.expansion_norm,
                mask.combine.index() as f32,
                i == 0,
                [matte.mode, matte.alpha, matte_w, matte_h],
            );
            let uniform_bytes = bytemuck::bytes_of(&uniform);
            let (uniform_buf, uniform_offset, uniform_size) =
                self.next_uniform_slot(uniform_bytes.len());
            self.device
                .queue
                .write_buffer(&uniform_buf, uniform_offset, uniform_bytes);
            let (poly_buf, poly_bytes): (wgpu::Buffer, Vec<f32>) = if mask.points.len() >= 3 {
                let flat: Vec<f32> = mask
                    .points
                    .iter()
                    .flat_map(|(x, y)| vec![*x as f32, *y as f32])
                    .collect();
                let b = self.device.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(&format!("mask_fp16_poly_{}_{}", node_id, i)),
                    size: (flat.len() * 4) as u64,
                    usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                (b, flat)
            } else {
                let b = self.device.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(&format!("mask_fp16_poly_dummy_{}_{}", node_id, i)),
                    size: 8,
                    usage: BufferUsages::STORAGE | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                (b, vec![0.0f32, 0.0])
            };
            self.device
                .queue
                .write_buffer(&poly_buf, 0, bytemuck::cast_slice(&poly_bytes[..]));
            let src_view = original.create_view(&wgpu::TextureViewDescriptor::default());
            let cov_view = current.create_view(&wgpu::TextureViewDescriptor::default());
            let matte_tex = matte
                .texture
                .as_deref()
                .or(self.mask_zero.as_deref())
                .context("Mask zero texture not created")?;
            let matte_view = matte_tex.create_view(&wgpu::TextureViewDescriptor::default());
            let bind_group = self
                .device
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(&format!("mask_fp16_bg_{}_{}", node_id, i)),
                    layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&src_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                                buffer: &uniform_buf,
                                offset: uniform_offset,
                                size: Some(uniform_size),
                        }),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: poly_buf.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 4,
                            resource: wgpu::BindingResource::TextureView(&cov_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 5,
                            resource: wgpu::BindingResource::TextureView(&matte_view),
                        },
                    ],
                });
            self.run_fullscreen_pass(pipeline, &target_view, &bind_group, frame_width, frame_height);
            current = Arc::new(target);
        }
        Ok(current)
    }

    fn render_text_node_fp16(
        &mut self,
        node_id: &str,
        typography: &ner_evaluation::types::EvaluatedTypography,
        opacity: f64,
        bounds: (f64, f64, f64, f64),
        frame_idx: u64,
    ) -> Result<Arc<wgpu::Texture>> {
        let raster_scale = self.text_supersample;
        let (bx0, by0, bx1, by1) = bounds;
        let bbox_w = ((bx1 - bx0).max(1.0)) as u32;
        let bbox_h = ((by1 - by0).max(1.0)) as u32;
        let tex_w = (bbox_w as f64 * raster_scale).ceil().max(1.0) as u32;
        let tex_h = (bbox_h as f64 * raster_scale).ceil().max(1.0) as u32;
        let len = ner_protocol::resource_pressure::checked_rgba_bytes("text_fp16_raster", tex_w, tex_h)
            .map_err(|p| anyhow::anyhow!("allocation pressure allocating text raster ({} bytes)", p.requested_bytes))?;
        let mut rgba = ner_protocol::resource_pressure::try_zeroed_bytes("text_fp16_raster", len)
            .map_err(|p| anyhow::anyhow!("allocation pressure allocating text raster ({} bytes)", p.requested_bytes))?;
        let mut typography = typography.clone();
        for w in &mut typography.words {
            w.x = (w.x - bx0) * raster_scale;
            w.y = (w.y - by0) * raster_scale;
            w.width *= raster_scale;
            w.height *= raster_scale;
            w.font_size *= raster_scale;
            w.offset_x *= raster_scale;
            w.offset_y *= raster_scale;
            if raster_scale != 1.0 {
                if let Some(b) = w.word_box.as_mut() {
                    scale_box_geometry(b, raster_scale);
                }
            }
        }
        if raster_scale != 1.0 {
            if let Some(gb) = typography.caption_group_box.as_mut() {
                scale_box_geometry(gb, raster_scale);
            }
        }
        ner_evaluation::text_renderer::render_text(
            &mut rgba,
            bbox_w,
            bbox_h,
            &typography,
            opacity,
            &self.font_store,
            frame_idx,
            frame_idx == 0,
            node_id,
        );
        // Convert the straight-alpha sRGB raster into linear premultiplied f16.
        let mut f16 = Vec::with_capacity(rgba.len() * 2);
        for px in rgba.chunks_exact(4) {
            let a = px[3] as f32 / 255.0;
            let values = [
                ner_color::srgb_to_linear(px[0] as f32 / 255.0) * a,
                ner_color::srgb_to_linear(px[1] as f32 / 255.0) * a,
                ner_color::srgb_to_linear(px[2] as f32 / 255.0) * a,
                a,
            ];
            for v in values {
                f16.extend_from_slice(&ner_color::frame::f32_to_f16(v).to_le_bytes());
            }
        }
        let texture = Arc::new(
            self.create_render_target_for_format(
                tex_w,
                tex_h,
                &format!("text_fp16_{}", node_id),
                F16_FORMAT,
            )
            .0,
        );
        self.write_texture_fp16_aligned(&texture, &f16, tex_w, tex_h, &format!("text_fp16_{}", node_id));
        if raster_scale != 1.0 {
            self.downscale_text_raster(node_id, texture, tex_w, tex_h, raster_scale, frame_idx)
        } else {
            Ok(texture)
        }
    }

    fn fp16_transition_pipeline(&mut self, entry: &str) -> Result<Arc<PipelinePair>> {
        if let Some(arc) = self.fp16_transition_pipelines.get(entry) {
            return Ok(Arc::clone(arc));
        }
        let layout = self.blend_layout(&format!("fp16_transition_{}", entry));
        let _ = self.shaders.get_or_compile(
            &self.device.device,
            "fullscreen_quad",
            shaders::FULLSCREEN_QUAD_VERT,
        );
        let _ = self.shaders.get_or_compile(
            &self.device.device,
            "fp16_transition_frag",
            shaders::FP16_TRANSITION_FRAGMENT,
        );
        let vert = self.shader("fullscreen_quad")?;
        let frag = self.shader("fp16_transition_frag")?;
        let pipe = self.build_fullscreen_pipeline_for_format(
            &format!("fp16_transition_pipeline_{}", entry),
            vert,
            frag,
            entry,
            &layout,
            F16_FORMAT,
        );
        let pair = Arc::new((pipe, layout));
        self.fp16_transition_pipelines
            .insert(entry.to_string(), Arc::clone(&pair));
        Ok(pair)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_transition_fp16(
        &mut self,
        node_id: &str,
        input_a: &Port,
        input_b: &Port,
        progress: f64,
        kind: &str,
        params: &HashMap<String, f64>,
        dest_rect_a: Option<LayerRect>,
        dest_rect_b: Option<LayerRect>,
        canvas_w: u32,
        canvas_h: u32,
        previous: &HashMap<String, Arc<wgpu::Texture>>,
    ) -> Result<Arc<wgpu::Texture>> {
        let tex_a = previous.get(&input_a.node_id).with_context(|| {
            format!("FP16 Transition '{}' input_a '{}' not found", node_id, input_a.node_id)
        })?;
        let tex_b = previous.get(&input_b.node_id).with_context(|| {
            format!("FP16 Transition '{}' input_b '{}' not found", node_id, input_b.node_id)
        })?;
        let full = LayerRect {
            x: 0.0,
            y: 0.0,
            width: canvas_w as f64,
            height: canvas_h as f64,
        };
        let rect_a = dest_rect_a.unwrap_or(full);
        let rect_b = dest_rect_b.unwrap_or(full);
        let (placed_a, placed_b);
        let (tex_a, tex_b): (&Arc<wgpu::Texture>, &Arc<wgpu::Texture>) = if rect_a != rect_b {
            let layer_for = |input: &Port, rect: LayerRect| CompositeLayer {
                input: input.clone(),
                blend_mode: BlendMode::Normal,
                opacity: 1.0,
                z_index: 0,
                source_rect: None,
                dest_rect: Some(rect),
                transform: None,
                source_has_alpha: true,
                blend_mode_param: None,
                order_rank: 0,
            };
            placed_a = self.render_composite_fp16(
                &format!("{node_id}_place_a"),
                &[layer_for(input_a, rect_a)],
                previous,
                canvas_w,
                canvas_h,
                [0.0, 0.0, 0.0, 0.0],
            )?;
            placed_b = self.render_composite_fp16(
                &format!("{node_id}_place_b"),
                &[layer_for(input_b, rect_b)],
                previous,
                canvas_w,
                canvas_h,
                [0.0, 0.0, 0.0, 0.0],
            )?;
            (&placed_a, &placed_b)
        } else {
            (tex_a, tex_b)
        };
        let kind = ner_evaluation::types::resolve_transition_kind(kind).ok_or_else(|| {
            anyhow::anyhow!(
                "[RENDERER_TRANSITION] unsupported transition kind '{kind}' on node '{node_id}' — \
                 the frame is not rendered (the caller holds its last complete frame)"
            )
        })?;
        let entry = fp16_transition_entry(kind).ok_or_else(|| {
            anyhow::anyhow!(
                "FP16 transition '{kind}' on node '{node_id}' is not qualified for the FP16 renderer"
            )
        })?;
        let pair = self.fp16_transition_pipeline(entry)?;
        let (ref pipeline, ref layout) = *pair;
        let w = tex_a.size().width.max(tex_b.size().width);
        let h = tex_a.size().height.max(tex_b.size().height);
        let (target, target_view) = self.create_render_target_for_format(
            w,
            h,
            &format!("transition_fp16_out_{}", node_id),
            F16_FORMAT,
        );
        let exposure = params
            .get("u_exposure")
            .or_else(|| params.get("exposure"))
            .copied()
            .unwrap_or(30.0) as f32;
        let dip = [
            params.get("dipColorR").copied().unwrap_or(1.0).clamp(0.0, 1.0) as f32,
            params.get("dipColorG").copied().unwrap_or(1.0).clamp(0.0, 1.0) as f32,
            params.get("dipColorB").copied().unwrap_or(1.0).clamp(0.0, 1.0) as f32,
            1.0,
        ];
        let uniform = Fp16TransitionParams {
            progress: progress.clamp(0.0, 1.0) as f32,
            exposure,
            _pad0: 0.0,
            _pad1: 0.0,
            dip,
        };
        let (uniform_buf, uniform_offset, uniform_size) =
            self.next_uniform_slot(bytemuck::bytes_of(&uniform).len());
        self.device
            .queue
            .write_buffer(&uniform_buf, uniform_offset, bytemuck::bytes_of(&uniform));
        let view_a = tex_a.create_view(&wgpu::TextureViewDescriptor::default());
        let view_b = tex_b.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self
            .device
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("fp16_transition_bg_{}", node_id)),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view_a),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view_b),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &uniform_buf,
                            offset: uniform_offset,
                            size: Some(uniform_size),
                        }),
                    },
                ],
            });
        self.run_fullscreen_pass(pipeline, &target_view, &bind_group, w, h);
        Ok(Arc::new(target))
    }

    fn fp16_temporal_pipeline(&mut self) -> Result<Arc<PipelinePair>> {
        if let Some(arc) = &self.fp16_temporal_pipeline {
            return Ok(Arc::clone(arc));
        }
        let layout = self.blend_layout("fp16_temporal_blend");
        let _ = self.shaders.get_or_compile(
            &self.device.device,
            "fullscreen_quad",
            shaders::FULLSCREEN_QUAD_VERT,
        );
        let _ = self.shaders.get_or_compile(
            &self.device.device,
            "fp16_temporal_frag",
            shaders::FP16_TEMPORAL_BLEND_FRAGMENT,
        );
        let vert = self.shader("fullscreen_quad")?;
        let frag = self.shader("fp16_temporal_frag")?;
        let pipe = self.build_fullscreen_pipeline_for_format(
            "fp16_temporal_pipeline",
            vert,
            frag,
            "fs_fp16_temporal_blend",
            &layout,
            F16_FORMAT,
        );
        let pair = Arc::new((pipe, layout));
        self.fp16_temporal_pipeline = Some(Arc::clone(&pair));
        Ok(pair)
    }

    /// Cross-fade two linear premultiplied FP16 textures: `mix(primary,
    /// neighbour, weight)` per channel. Mirrors the CPU `blend_frames` helper
    /// (all four premultiplied channels blend linearly).
    fn blend_fp16_temporal(
        &mut self,
        primary: &wgpu::Texture,
        neighbour: &wgpu::Texture,
        weight: f32,
        label: &str,
    ) -> Result<wgpu::Texture> {
        let pair = self.fp16_temporal_pipeline()?;
        let (ref pipeline, ref layout) = *pair;
        let w = primary.size().width;
        let h = primary.size().height;
        let (target, target_view) = self.create_render_target_for_format(
            w,
            h,
            &format!("fp16_temporal_out_{}", label),
            F16_FORMAT,
        );
        let uniform = Fp16TemporalParams {
            weight: weight.clamp(0.0, 1.0),
            _pad0: 0.0,
            _pad1: 0.0,
            _pad2: 0.0,
        };
        let (uniform_buf, uniform_offset, uniform_size) =
            self.next_uniform_slot(bytemuck::bytes_of(&uniform).len());
        self.device
            .queue
            .write_buffer(&uniform_buf, uniform_offset, bytemuck::bytes_of(&uniform));
        let view_a = primary.create_view(&wgpu::TextureViewDescriptor::default());
        let view_b = neighbour.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self
            .device
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("fp16_temporal_bg_{}", label)),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view_a),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&view_b),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &uniform_buf,
                            offset: uniform_offset,
                            size: Some(uniform_size),
                        }),
                    },
                ],
            });
        self.run_fullscreen_pass(pipeline, &target_view, &bind_group, w, h);
        Ok(target)
    }

    fn upload_profiled_fp16_media(
        &mut self,
        frame: &ner_color::frame::CanonicalFrame,
        label: &str,
    ) -> Result<wgpu::Texture> {
        let (texture, timing) = crate::canonical::upload_canonical_working_texture_timed(
            &self.device, frame, label,
        )?;
        self.node_timings.media_convert_us += timing.convert_us;
        self.node_timings.media_alloc_us += timing.alloc_us;
        self.node_timings.media_upload_us += timing.upload_us;
        Ok(texture)
    }

    pub(crate) fn execute_fp16_to_textures(
        &mut self,
        graph: &RenderGraph,
        providers: &HashMap<String, Arc<dyn FrameProvider>>,
        frame_idx: u64,
    ) -> Result<(Arc<wgpu::Texture>, Option<Arc<wgpu::Texture>>)> {
        Self::check_fp16_graph(graph, providers)?;
        // Verify the actual adapter can render/sample/copy the FP16 working
        // format before any allocation or pass creation.
        self.check_working_format_support(TextureFormat::Rgba16Float)?;
        if self.device.is_lost() {
            bail!("GPU device lost");
        }
        if self.is_cancelled() {
            bail!("GPU execution cancelled");
        }
        // Phase 5: one batched submission for the whole FP16 execute,
        // same guard contract as the RGBA8 path (discard on any bail).
        let batch_guard = SubmissionBatchGuard::begin(self);
        let sorted = topological_order(graph)?;
        let nodes: HashMap<&str, &RenderNode> =
            graph.nodes.iter().map(|n| (n.node_id(), n)).collect();
        let mut outputs: HashMap<String, Arc<wgpu::Texture>> = HashMap::new();
        for id in sorted {
            let node_started = std::time::Instant::now();
            if let RenderNode::Adjustment { node_id, input, .. } = nodes[id] {
                if input.node_id == "__composite_accumulator" {
                    let below = adjustment_below_layers(graph, node_id)?;
                    let accumulator = self.render_composite_fp16(
                        &format!("{node_id}_accumulator"),
                        below,
                        &outputs,
                        graph.frame_width,
                        graph.frame_height,
                        graph.background_color,
                    )?;
                    outputs.insert("__composite_accumulator".into(), accumulator);
                }
            }
            let texture = match nodes[id] {
                RenderNode::Media {
                    node_id,
                    provider_key,
                    src,
                    local_time_ms,
                    width,
                    height,
                    temporal_blend,
                } => 'media: {
                    let hold_key = media_hold_key(provider_key, node_id);
                    let provider = providers
                        .get(provider_key)
                        .or_else(|| providers.get(src));
                    // WP3.1/WP3.3: missing provider = isolated node failure
                    // with last-good/transparent fallback (RGBA8 parity);
                    // the rest of the graph proceeds.
                    let Some(provider) = provider else {
                        self.record_fetch_failure(
                            node_id,
                            src,
                            *local_time_ms,
                            GpuFetchFailureReason::ProviderNotFound,
                        );
                        if let Some(cached) = self.last_good_media_for(&hold_key) {
                            break 'media cached;
                        }
                        break 'media self.clear_fp16_target(
                            (*width).max(1.0) as u32,
                            (*height).max(1.0) as u32,
                            "fp16_missing_provider",
                            linear_premultiplied([0.0, 0.0, 0.0, 0.0]),
                        );
                    };
                    // Resolve the primary canonical frame. Live rendering
                    // MUST NOT block: peek only, hold last frame on miss.
                    // Still rendering blocks through the (wrapped, bounded)
                    // provider and fails explicitly on error.
                    let frame = if self.live_nonblocking {
                        let fetch_started = std::time::Instant::now();
                        let fetched = provider.try_get_canonical_frame_for(provider_key, *local_time_ms);
                        self.node_timings.media_fetch_us += fetch_started.elapsed().as_micros() as u64;
                        match fetched {
                            Ok(ner_decoder::CanonicalFetch::Frame(f)) => {
                                let declared = provider.canonical_source_bits();
                                let valid = match declared {
                                    Some(b) => matches!(f.format(), ner_color::frame::PixelFormat::Rgba8 | ner_color::frame::PixelFormat::Bgra8 | ner_color::frame::PixelFormat::Rgba16) && f.format().bits_per_component() >= b as u32,
                                    None => false,
                                };
                                if !valid {
                                    self.record_fetch_failure(
                                        node_id,
                                        src,
                                        *local_time_ms,
                                        GpuFetchFailureReason::InvalidFrame,
                                    );
                                    bail!(
                                        "FP16 media '{}' invalid canonical frame: delivered format {:?} does not match declared precision {:?}",
                                        node_id,
                                        f.format(),
                                        declared
                                    );
                                }
                                let tex = self.upload_profiled_fp16_media(&f, "fp16_media")?;
                                let tex = Arc::new(tex);
                                self.hold_last_good_media(hold_key.clone(), Arc::clone(&tex));
                                tex
                            }
                            Ok(ner_decoder::CanonicalFetch::NotReady) => {
                                self.live_underruns += 1;
                                if let Some(cached) = self.last_good_media_for(&hold_key) {
                                    cached
                                } else {
                                    self.clear_fp16_target(
                                        (*width).max(1.0) as u32,
                                        (*height).max(1.0) as u32,
                                        "fp16_live_not_ready",
                                        linear_premultiplied([0.0, 0.0, 0.0, 0.0]),
                                    )
                                }
                            },
                            Ok(ner_decoder::CanonicalFetch::UnsupportedPrecision) => {
                                bail!(
                                    "FP16 media '{}' provider '{}' cannot deliver qualified canonical precision",
                                    node_id, provider_key
                                )
                            }
                            Err(e) => {
                                self.record_fetch_failure(
                                    node_id,
                                    src,
                                    *local_time_ms,
                                    GpuFetchFailureReason::DecodeFailed,
                                );
                                tracing::error!(
                                    "[FP16_MEDIA_DECODE] node={} src={} live canonical peek failed: {e:#} — holding last good/blank",
                                    node_id, src,
                                );
                                if let Some(cached) = self.last_good_media_for(&hold_key) {
                                    cached
                                } else {
                                    self.clear_fp16_target(
                                        (*width).max(1.0) as u32,
                                        (*height).max(1.0) as u32,
                                        "fp16_live_decode_failed",
                                        linear_premultiplied([0.0, 0.0, 0.0, 0.0]),
                                    )
                                }
                            }
                        }
                    } else {
                        let fetch_started = std::time::Instant::now();
                        let fetched = provider.get_canonical_frame(*local_time_ms);
                        self.node_timings.media_fetch_us += fetch_started.elapsed().as_micros() as u64;
                        let frame = fetched.with_context(|| format!("FP16 media '{}' decode failed", node_id))?;
                        // WP1.2/WP3.2: delivered precision must match the
                        // provider declaration before upload. A mismatch is
                        // an explicit InvalidCanonicalFrame, never a silent
                        // quantization presented as qualified.
                        let declared = provider.canonical_source_bits();
                        let valid = match declared {
                            Some(b) => matches!(frame.format(), ner_color::frame::PixelFormat::Rgba8 | ner_color::frame::PixelFormat::Bgra8 | ner_color::frame::PixelFormat::Rgba16) && frame.format().bits_per_component() >= b as u32,
                            None => false,
                        };
                        if !valid {
                            bail!(
                                "FP16 media '{}' invalid canonical frame: delivered format {:?} does not match declared precision {:?}",
                                node_id,
                                frame.format(),
                                declared
                            );
                        }
                        let tex = self.upload_profiled_fp16_media(&frame, "fp16_media")?;
                        let tex = Arc::new(tex);
                        self.hold_last_good_media(hold_key.clone(), Arc::clone(&tex));
                        tex
                    };
                    // Live path returns a texture directly above via the
                    // hold/blank arms; unify by re-wrapping: the live arms
                    // already produced Arc<Texture>, the still arm too.
                    let primary_arc: Arc<wgpu::Texture> = frame;
                    match temporal_blend {
                        None => primary_arc,
                        Some(blend) => 'temporal: {
                            // Temporal neighbour (Time Interpolation / Frame
                            // Blend %): decode the neighbour canonical frame
                            // and cross-fade both in linear premultiplied
                            // working space. Still path: a missing neighbour
                            // is an explicit error in the quality profile,
                            // never a silent fallback to the unblended
                            // primary. Live path: a not-ready neighbour holds
                            // the primary (the established live behaviour).
                            let neighbour_frame = if self.live_nonblocking {
                                match provider.try_get_canonical_frame_for(
                                    provider_key,
                                    blend.neighbour_time_ms,
                                ) {
                                    Ok(ner_decoder::CanonicalFetch::Frame(f)) => Some(f),
                                    Ok(ner_decoder::CanonicalFetch::NotReady) => {
                                        self.live_underruns += 1;
                                        None
                                    }
                                    Ok(ner_decoder::CanonicalFetch::UnsupportedPrecision) => {
                                        bail!(
                                            "FP16 media '{}' temporal neighbour precision unsupported",
                                            node_id
                                        )
                                    }
                                    Err(e) => {
                                        self.record_fetch_failure(
                                            node_id,
                                            src,
                                            blend.neighbour_time_ms,
                                            GpuFetchFailureReason::DecodeFailed,
                                        );
                                        tracing::error!(
                                            "[FP16_MEDIA_DECODE] node={} temporal neighbour peek failed: {e:#}",
                                            node_id,
                                        );
                                        None
                                    }
                                }
                            } else {
                                Some(
                                    provider
                                        .get_canonical_frame(blend.neighbour_time_ms)
                                        .with_context(|| {
                                            format!(
                                                "FP16 media '{}' temporal neighbour decode failed at {:.3} ms",
                                                node_id, blend.neighbour_time_ms
                                            )
                                        })?,
                                )
                            };
                            let Some(neighbour) = neighbour_frame else {
                                break 'temporal primary_arc;
                            };
                            let (nw, nh) = (neighbour.width(), neighbour.height());
                            let (pw, ph) = {
                                let s = primary_arc.size();
                                (s.width, s.height)
                            };
                            if nw != pw || nh != ph {
                                bail!(
                                    "FP16 media '{}' temporal neighbour is {}x{} but the primary is {}x{}",
                                    node_id, nw, nh, pw, ph,
                                );
                            }
                            let neighbour_tex =
                                self.upload_profiled_fp16_media(&neighbour, "fp16_media_temporal_neighbour")?;
                            Arc::new(self.blend_fp16_temporal(
                                &primary_arc,
                                &neighbour_tex,
                                blend.weight,
                                node_id,
                            )?)
                        }
                    }
                }
                RenderNode::SolidColor {
                    color,
                    width,
                    height,
                    ..
                } => self.clear_fp16_target(
                    *width as u32,
                    *height as u32,
                    "fp16_solid",
                    linear_premultiplied(*color),
                ),
                RenderNode::Shape {
                    node_id,
                    color,
                    border_radius_norm,
                    width,
                    height,
                } => {
                    if *border_radius_norm <= 0.0 {
                        self.clear_fp16_target(
                            *width as u32,
                            *height as u32,
                            "fp16_shape",
                            linear_premultiplied(*color),
                        )
                    } else {
                        self.create_shape_fp16(node_id, *color, *width, *height, *border_radius_norm)?
                    }
                }
                RenderNode::Copy { input, .. } => {
                    let src = outputs
                        .get(input.node_id.as_str())
                        .context("FP16 copy source missing")?;
                    self.copy_fp16_target(src, "fp16_copy")
                }
                RenderNode::Transform {
                    node_id,
                    input,
                    x,
                    y,
                    scale_x,
                    scale_y,
                    rotate,
                    anchor_x,
                    anchor_y,
                    flip_x,
                    flip_y,
                    source_width,
                    source_height,
                } => self.render_transform(
                    node_id,
                    input,
                    *x,
                    *y,
                    *scale_x,
                    *scale_y,
                    *rotate,
                    *anchor_x,
                    *anchor_y,
                    *flip_x,
                    *flip_y,
                    *source_width,
                    *source_height,
                    &outputs,
                    frame_idx,
                )?,
                RenderNode::Crop {
                    node_id,
                    input,
                    top,
                    right,
                    bottom,
                    left,
                } => self.render_crop(node_id, input, *top, *right, *bottom, *left, &outputs)?,
                RenderNode::EffectStack {
                    node_id,
                    input,
                    effects,
                } => self.render_effect_stack_fp16(node_id, input, effects, &outputs)?,
                RenderNode::Transition {
                    node_id,
                    input_a,
                    input_b,
                    progress,
                    kind,
                    params,
                    dest_rect_a,
                    dest_rect_b,
                } => self.render_transition_fp16(
                    node_id,
                    input_a,
                    input_b,
                    *progress,
                    kind,
                    params,
                    *dest_rect_a,
                    *dest_rect_b,
                    graph.frame_width,
                    graph.frame_height,
                    &outputs,
                )?,
                RenderNode::Composite { node_id, layers } => {
                    let bg = if node_id.starts_with("group_") {
                        [0.0, 0.0, 0.0, 0.0]
                    } else {
                        graph.background_color
                    };
                    self.render_composite_fp16(
                        node_id,
                        layers,
                        &outputs,
                        graph.frame_width,
                        graph.frame_height,
                        bg,
                    )?
                }
                RenderNode::Adjustment {
                    node_id,
                    input,
                    effects,
                    ..
                } => self.render_adjustment_fp16(
                    node_id,
                    input,
                    effects,
                    &outputs,
                    graph.frame_width,
                    graph.frame_height,
                )?,
                RenderNode::Text {
                    node_id,
                    typography,
                    opacity,
                    bounds,
                    ..
                } => self.render_text_node_fp16(node_id, typography, *opacity, *bounds, frame_idx)?,
                RenderNode::MaskNode {
                    node_id,
                    input,
                    masks,
                } => self.render_mask_fp16(
                    node_id,
                    input,
                    masks,
                    &outputs,
                    graph.frame_width,
                    graph.frame_height,
                )?,
                RenderNode::GlobalGrading {
                    node_id,
                    input,
                    params,
                } => self.render_global_grading_fp16(node_id, input, params, &outputs)?,
                RenderNode::Output { input, .. } => Arc::clone(
                    outputs
                        .get(input.node_id.as_str())
                        .context("FP16 output source missing")?,
                ),
            };
            let node_us = node_started.elapsed().as_micros() as u64;
            match nodes[id] {
                RenderNode::Media { .. } => self.node_timings.media_us += node_us,
                RenderNode::EffectStack { .. } | RenderNode::Adjustment { .. } | RenderNode::MaskNode { .. } => self.node_timings.effect_us += node_us,
                RenderNode::Transition { .. } => self.node_timings.transition_us += node_us,
                RenderNode::Composite { .. } => self.node_timings.composite_us += node_us,
                RenderNode::GlobalGrading { .. } => self.node_timings.grading_us += node_us,
                _ => self.node_timings.other_us += node_us,
            }
            outputs.insert(id.to_string(), texture);
            if matches!(nodes[id], RenderNode::Adjustment { .. }) {
                outputs.remove("__composite_accumulator");
            }
        }
        let output = Arc::clone(
            outputs
                .get(graph.output_node.as_str())
                .context("FP16 output missing")?,
        );
        let submit_started = std::time::Instant::now();
        batch_guard.commit();
        self.node_timings.submit_us = submit_started.elapsed().as_micros() as u64;
        Ok((output, None))
    }
}
