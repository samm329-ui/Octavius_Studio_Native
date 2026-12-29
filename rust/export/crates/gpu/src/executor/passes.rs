//! Render pass execution, fullscreen blits, and texture readbacks.

use super::*;

// Bound retained CPU row-padding storage. Oversize uploads still use their
// full dimensions and precision through a temporary allocation.
fn upload_scratch_limit() -> usize {
    use ner_protocol::resource_pressure::{current_pressure_tier, ResourcePressureTier};
    match current_pressure_tier() {
        ResourcePressureTier::Normal => 32 * 1024 * 1024,
        ResourcePressureTier::Elevated => 8 * 1024 * 1024,
        ResourcePressureTier::Critical => 0,
    }
}

impl RenderGraphExecutor {
    pub(crate) fn shader(&self, name: &str) -> Result<&wgpu::ShaderModule> {
        self.shaders.get(name).with_context(|| {
            format!(
                "Shader '{}' not found â€” compilation may have failed",
                name
            )
        })
    }

    pub(crate) fn create_render_target(
        &self,
        width: u32,
        height: u32,
        label: &str,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        self.create_render_target_for_format(width, height, label, TextureFormat::Rgba8UnormSrgb)
    }

    /// Format-specific allocation shared by the RGBA8 and supported FP16 passes.
    pub(crate) fn create_render_target_for_format(
        &self,
        width: u32,
        height: u32,
        label: &str,
        format: TextureFormat,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        assert!(matches!(format, TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba16Float));
        let w = width.max(1);
        let h = height.max(1);
        let limit = self.device.limits.max_texture_dimension_2d;
        if w > limit || h > limit {
            tracing::warn!(
                "[GPU] Texture {}x{} exceeds device limit {} â€” clamping",
                w,
                h,
                limit,
            );
        }
        let w = w.min(limit).max(1);
        let h = h.min(limit).max(1);
        let reuse_ready = self.pool_reuse_ready();
        let popped = {
            if !reuse_ready { None } else {
            let mut pool = self.texture_pool.borrow_mut();
            let key = TexturePoolKey { width: w, height: h, format, usage: RENDER_TARGET_USAGE };
            let tex = pool.get_mut(&key).and_then(|bucket| bucket.pop());
            if tex.is_some() {
                let remaining_bytes: u64 = pool
                    .values()
                    .flatten()
                    .filter_map(|t| {
                        TexturePoolKey::from_texture(t).bytes().map(|b| b as u64)
                    })
                    .sum();
                self.pool_accounting.set(remaining_bytes);
            }
            tex
            }
        };
        if let Some(pooled) = popped {
            if let Ok(texture) = Arc::try_unwrap(pooled) {
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                return (texture, view);
            }
        }
        let size = wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        };
        let texture = self.device.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: RENDER_TARGET_USAGE,
            view_formats: &[format],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        (texture, view)
    }

    /// Upload CPU RGBA data to a GPU texture, padding each row to the 256-byte
    /// alignment required by WebGPU `write_texture` (the same padding used by
    /// `readback_texture`). When the source row width is already aligned the
    /// data is written tightly-packed with no copy; otherwise a padded CPU
    /// copy is built so the declared `bytes_per_row` matches the buffer layout.
    ///
    /// `label` is used only for diagnostics; it never affects the upload.
    pub(crate) fn write_texture_aligned(
        &self,
        texture: &wgpu::Texture,
        data: &[u8],
        width: u32,
        height: u32,
        label: &str,
    ) {
        let row_bytes = width * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_row_bytes = ((row_bytes + align - 1) / align) * align;

        if padded_row_bytes != row_bytes {
            // The CPU buffer must be laid out with the same padding we declare,
            // otherwise every row after the first would be read at a wrong offset.
            let Some(needed) = (padded_row_bytes as usize).checked_mul(height as usize) else {
                ner_protocol::resource_pressure::record_allocation_pressure(
                    ner_protocol::resource_pressure::AllocationPressure {
                        tag: "gpu_upload_scratch",
                        requested_bytes: usize::MAX,
                    },
                );
                tracing::error!(
                    target: "native_preview",
                    subsystem = "gpu_upload",
                    label = label,
                    width = width,
                    height = height,
                    "checked size overflow in write_texture_aligned; skipping upload"
                );
                return;
            };
            let mut scratch = self.upload_scratch.borrow_mut();
            let limit = upload_scratch_limit();
            if scratch.capacity() > limit { *scratch = Vec::new(); }
            let mut temporary = Vec::new();
            let padded = if needed > limit { &mut temporary } else { &mut *scratch };
            if padded.len() < needed {
                let extra = needed - padded.len();
                if padded.try_reserve_exact(extra).is_err() {
                    ner_protocol::resource_pressure::record_allocation_pressure(
                        ner_protocol::resource_pressure::AllocationPressure {
                            tag: "gpu_upload_scratch",
                            requested_bytes: needed,
                        },
                    );
                    tracing::error!(
                        target: "native_preview",
                        subsystem = "gpu_upload",
                        label = label,
                        requested_bytes = needed,
                        width = width,
                        height = height,
                        "allocation pressure in write_texture_aligned; skipping upload"
                    );
                    return;
                }
                padded.resize(needed, 0);
            }
            for (row, dst) in padded[..needed].chunks_mut(padded_row_bytes as usize).enumerate() {
                let src_off = row * row_bytes as usize;
                let end = (src_off + row_bytes as usize).min(data.len());
                if src_off < end {
                    let copy_len = end - src_off;
                    dst[..copy_len].copy_from_slice(&data[src_off..end]);
                    if copy_len < dst.len() {
                        dst[copy_len..].fill(0);
                    }
                } else {
                    dst.fill(0);
                }
            }
            if diag_enabled() {
                tracing::info!(
                    "[GPU] write_texture_aligned: {} {}x{} row_bytes={} padded_to={}",
                    label,
                    width,
                    height,
                    row_bytes,
                    padded_row_bytes,
                );
            }
            self.device.queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &padded[..needed],
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row_bytes),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            return;
        }

        self.device.queue.write_texture(
            wgpu::ImageCopyTexture {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            data,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(row_bytes),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Upload CPU RGBA16F data (`width * height * 8` bytes, row-major) to an
    /// `Rgba16Float` texture, padding rows to the 256-byte copy alignment.
    pub(crate) fn write_texture_fp16_aligned(
        &self,
        texture: &wgpu::Texture,
        data: &[u8],
        width: u32,
        height: u32,
        label: &str,
    ) {
        let row_bytes = width * 8;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_row_bytes = ((row_bytes + align - 1) / align) * align;
        if padded_row_bytes == row_bytes {
            self.device.queue.write_texture(
                wgpu::ImageCopyTexture {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(row_bytes),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            return;
        }
        let Some(needed) = (padded_row_bytes as usize).checked_mul(height as usize) else {
            tracing::error!(
                target: "native_preview",
                subsystem = "gpu_upload",
                label = label,
                "checked size overflow in write_texture_fp16_aligned; skipping upload"
            );
            return;
        };
        let mut scratch = self.upload_scratch.borrow_mut();
        let limit = upload_scratch_limit();
        if scratch.capacity() > limit { *scratch = Vec::new(); }
        let mut temporary = Vec::new();
        let padded = if needed > limit { &mut temporary } else { &mut *scratch };
        if padded.len() < needed {
            let extra = needed - padded.len();
            if padded.try_reserve_exact(extra).is_err() {
                tracing::error!(
                    target: "native_preview",
                    subsystem = "gpu_upload",
                    label = label,
                    requested_bytes = needed,
                    "allocation pressure in write_texture_fp16_aligned; skipping upload"
                );
                return;
            }
            padded.resize(needed, 0);
        }
        for (row, dst) in padded[..needed].chunks_mut(padded_row_bytes as usize).enumerate() {
            let src_off = row * row_bytes as usize;
            let end = (src_off + row_bytes as usize).min(data.len());
            if src_off < end {
                let copy_len = end - src_off;
                dst[..copy_len].copy_from_slice(&data[src_off..end]);
                if copy_len < dst.len() {
                    dst[copy_len..].fill(0);
                }
            } else {
                dst.fill(0);
            }
        }
        self.device.queue.write_texture(
            wgpu::ImageCopyTexture {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &padded[..needed],
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(padded_row_bytes),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Write a CPU RGBA buffer to disk as a PNG (diagnostics only).
    pub(crate) fn dump_png_diag(label: &str, rgba: &[u8], width: u32, height: u32) {
        if !diag_enabled() {
            return;
        }
        let dir = std::env::current_dir()
            .unwrap_or_default()
            .join("diag_dump");
        if let Err(e) = std::fs::create_dir_all(&dir) {
            tracing::warn!("[DIAG] failed to create diag_dump dir: {:?}", e);
            return;
        }
        let path = dir.join(format!("{}.png", label));
        match image::save_buffer(
            &path,
            rgba,
            width.max(1),
            height.max(1),
            image::ColorType::Rgba8,
        ) {
            Ok(()) => tracing::info!("[DIAG] wrote {}", path.display()),
            Err(e) => tracing::warn!("[DIAG] failed to write {}: {:?}", path.display(), e),
        }
    }

    /// Lifetime submissions made by this executor (batched flushes plus
    /// standalone pass/readback submits). Phase 5 observability: a batched
    /// `execute` of N passes increments this by 1, not N.
    pub fn submission_count(&self) -> u64 {
        lock_batch(&self.batch).submissions
    }

    fn new_batch_encoder(&self) -> wgpu::CommandEncoder {
        self.device
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("executor_batch"),
            })
    }

    /// Submit the accumulated batch encoder now (no-op when nothing
    /// recorded). Called before any CPU readback, whose copy must observe
    /// the completed frame; batch commit goes through
    /// [`SubmissionBatchGuard::commit`].
    pub(crate) fn flush_submission_batch(&self) {
        let mut state = lock_batch(&self.batch);
        if let Some(encoder) = state.encoder.take() {
            self.device.queue.submit(Some(encoder.finish()));
            state.submissions += 1;
            // Submission is the proven-safe uniform-ring boundary: draws
            // in the submitted batch read their slots before any later
            // queue write can reuse them.
            state.uniform_slots_used = 0;
        }
    }

    /// Record `record` into the batch encoder when a batch is open
    /// (see [`SubmissionBatchGuard`]); otherwise record into a fresh
    /// encoder and submit it immediately (standalone probes/tests keep
    /// their exact prior behaviour). Pass boundaries, ordering and
    /// load/store semantics are unchanged either way.
    pub(crate) fn with_batch_encoder<R>(
        &self,
        record: impl FnOnce(&mut wgpu::CommandEncoder) -> R,
    ) -> R {
        if lock_batch(&self.batch).depth > 0 {
            let mut state = lock_batch(&self.batch);
            let encoder = state.encoder.get_or_insert_with(|| self.new_batch_encoder());
            record(encoder)
        } else {
            let mut encoder = self.new_batch_encoder();
            let out = record(&mut encoder);
            self.device.queue.submit(Some(encoder.finish()));
            lock_batch(&self.batch).submissions += 1;
            out
        }
    }

    /// Next uniform slot: `(buffer, offset, size)` for a `size`-byte uniform
    /// binding. Slots are device-aligned strides in one bounded ring buffer,
    /// handed out round-robin. Reuse is safe across SUBMISSIONS (queue FIFO:
    /// a later write cannot affect an already-submitted draw) but never
    /// within one unsubmitted batch — at ring capacity the batch flushes
    /// first (see the flush logic below). Requests larger than one slot
    /// fall back to a dedicated buffer of the exact requested size.
    pub(crate) fn next_uniform_slot(
        &self,
        size: usize,
    ) -> (Arc<wgpu::Buffer>, u64, std::num::NonZeroU64) {
        const RING_BYTES: u64 = 64 * 1024;
        let align = (self.device.device.limits().min_uniform_buffer_offset_alignment as u64).max(16);
        let stride = align.max(256);
        let needed = (size as u64).max(4);
        if needed > stride {
            let buffer = self.device.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("uniform_oversize"),
                size: needed,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            return (
                Arc::new(buffer),
                0,
                std::num::NonZeroU64::new(needed).unwrap(),
            );
        }
        let mut ring = self.uniform_ring.borrow_mut();
        let state = ring.get_or_insert_with(|| UniformRingState {
            buffer: Arc::new(self.device.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("uniform_ring"),
                size: RING_BYTES,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })),
            stride,
            capacity: RING_BYTES,
            next_offset: 0,
        });
        // Same-batch safety (Phase 5.1): queue writes execute BEFORE the
        // batch submit, so re-handing a slot inside one unsubmitted batch
        // would let a later write overwrite data an earlier recorded draw
        // still reads. Count handouts per batch (any starting offset gives
        // `slot_count` DISTINCT slots) and flush — a real submission
        // boundary — instead of wrapping inside the batch. Standalone
        // (depth 0) draws submit per draw, where reuse is FIFO-safe.
        let slot_count = (state.capacity / state.stride) as usize;
        let flush_first = {
            let mut batch = lock_batch(&self.batch);
            if batch.depth > 0 && batch.uniform_slots_used >= slot_count {
                true
            } else {
                if batch.depth > 0 {
                    batch.uniform_slots_used += 1;
                }
                false
            }
        };
        if flush_first {
            self.flush_submission_batch();
            lock_batch(&self.batch).uniform_slots_used = 1;
        }
        let mut offset = state.next_offset;
        if offset + needed > state.capacity {
            offset = 0;
        }
        state.next_offset = if offset + state.stride > state.capacity {
            0
        } else {
            offset + state.stride
        };
        (
            Arc::clone(&state.buffer),
            offset,
            std::num::NonZeroU64::new(needed).unwrap(),
        )
    }

    pub(crate) fn run_fullscreen_pass(
        &self,
        pipeline: &wgpu::RenderPipeline,
        target_view: &wgpu::TextureView,
        bind_group: &wgpu::BindGroup,
        _width: u32,
        _height: u32,
    ) {
        self.with_batch_encoder(|encoder| {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("fullscreen_render_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 0.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            rpass.set_pipeline(pipeline);
            rpass.set_bind_group(0, bind_group, &[]);
            rpass.draw(0..6, 0..1);
        });
    }

    /// Build a common fullscreen pipeline with given vertex/fragment modules.
    pub(crate) fn build_fullscreen_pipeline(
        &self,
        label: &str,
        vert_module: &wgpu::ShaderModule,
        frag_module: &wgpu::ShaderModule,
        entry_point: &str,
        layout: &wgpu::BindGroupLayout,
    ) -> wgpu::RenderPipeline {
        self.build_fullscreen_pipeline_for_format(
            label, vert_module, frag_module, entry_point, layout,
            TextureFormat::Rgba8UnormSrgb,
        )
    }

    pub(crate) fn build_fullscreen_pipeline_for_format(
        &self,
        label: &str,
        vert_module: &wgpu::ShaderModule,
        frag_module: &wgpu::ShaderModule,
        entry_point: &str,
        layout: &wgpu::BindGroupLayout,
        target_format: TextureFormat,
    ) -> wgpu::RenderPipeline {
        // Counted so a slow frame can be attributed to "this frame compiled
        // N pipeline variants" rather than to the GPU hardware. Compiled once
        // per variant per executor, cached in the maps above. Each build is
        // logged with its variant name and wall time (Task 1/3): a 452 ms
        // GPU outlier is only "shader compile" if a build line of matching
        // size exists next to it — otherwise the cause is sync or upload.
        self.pipeline_builds.set(self.pipeline_builds.get() + 1);
        let build_t0 = std::time::Instant::now();
        let pipeline_layout =
            self.device
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some(&format!("{}_layout", label)),
                    bind_group_layouts: &[layout],
                    push_constant_ranges: &[],
                });
        let pipeline = self
            .device
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: vert_module,
                    entry_point: "vs_fullscreen_quad",
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: frag_module,
                    entry_point,
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target_format,
                        blend: Some(wgpu::BlendState {
                            // Fullscreen passes render onto freshly-cleared targets
                            // (load = Clear(0,0,0,0)) and every fragment shader below
                            // computes the *complete* output pixel â€” i.e. the non-
                            // premultiplied color AND alpha â€” and writes it back as
                            // straight (non-premultiplied) data. Examples:
                            //   fs_transform / fs_composite / fs_crop / fs_copy / fs_effect
                            //   fs_mask       returns vec4(color.rgb, color.a * coverage)
                            //   fs_dissolve   returns mix(color_a, color_b, progress)
                            //
                            // A source-over blend here would premultiply that result by
                            // its own alpha on the cleared target, corrupting any pixel
                            // with alpha < 1 â€” e.g. a half-alpha glyph edge written as
                            // 0.5*0.5 = 0.25 instead of 0.5 (the transform parity bug).
                            // The CPU renderer also emits straight-alpha data and
                            // composites source-over by hand in linear space, so a
                            // no-op (replace) blend keeps the two backends bit-close.
                            color: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::One,
                                dst_factor: wgpu::BlendFactor::Zero,
                                operation: wgpu::BlendOperation::Add,
                            },
                            alpha: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::One,
                                dst_factor: wgpu::BlendFactor::Zero,
                                operation: wgpu::BlendOperation::Add,
                            },
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
            });
        let build_us = build_t0.elapsed().as_micros() as u64;
        tracing::info!(
            target: "native_preview",
            live_tick = self.live_tick,
            variant = label,
            entry = entry_point,
            build_us = build_us,
            "[GPU] pipeline first-use compile",
        );
        pipeline
    }

    // â”€â”€ Copy pipeline â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

    /// Premultiplied source-over blend: out = src + dst * (1 - src.a).
    /// Used to composite a masked effect contribution (premultiplied by its
    /// coverage, as produced by the mask pipeline) over the un-masked input â€”
    /// i.e. `output = mix(input, effect(input), maskCoverage)`.
    pub(crate) fn create_over_blend_pipeline(&mut self) -> Result<()> {
        let layout =
            self.device
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("over_blend_layout"),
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
                    ],
                });
        let _ = self.shaders.get_or_compile(
            &self.device.device,
            "fullscreen_quad",
            shaders::FULLSCREEN_QUAD_VERT,
        );
        let _ =
            self.shaders
                .get_or_compile(&self.device.device, "copy_frag", shaders::COPY_FRAGMENT);
        let vert = self.shader("fullscreen_quad")?;
        let frag = self.shader("copy_frag")?;
        let pipeline_layout =
            self.device
                .device
                .create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("over_blend_pipeline_layout"),
                    bind_group_layouts: &[&layout],
                    push_constant_ranges: &[],
                });
        let pipe = self
            .device
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("over_blend_pipeline"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: vert,
                    entry_point: "vs_fullscreen_quad",
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: frag,
                    entry_point: "fs_copy",
                    targets: &[Some(wgpu::ColorTargetState {
                        format: TextureFormat::Rgba8UnormSrgb,
                        blend: Some(wgpu::BlendState {
                            color: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::One,
                                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                                operation: wgpu::BlendOperation::Add,
                            },
                            alpha: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::One,
                                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                                operation: wgpu::BlendOperation::Add,
                            },
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
            });
        self.over_blend_pipeline = Some(Arc::new((pipe, layout)));
        Ok(())
    }

    /// Blend a masked (premultiplied) effect output over the un-masked input:
    /// copy `pre` into a fresh target, then source-over `effected_masked`
    /// onto it with a load-op pass.
    pub(crate) fn over_blend_composite(
        &mut self,
        node_id: &str,
        i: usize,
        pre: &wgpu::Texture,
        effected_masked: &Arc<wgpu::Texture>,
        w: u32,
        h: u32,
    ) -> Result<wgpu::Texture> {
        if self.over_blend_pipeline.is_none() {
            self.create_over_blend_pipeline()?;
        }
        let over_pair = self
            .over_blend_pipeline
            .as_ref()
            .context("Over-blend pipeline not created")?
            .clone();
        let copy_pair = self.copy_pipeline()?.clone();

        // 1. Copy the pre-effect input into the composite target (replace blend).
        let (target, target_view) =
            self.create_render_target(w, h, &format!("fxmask_out_{}_{}", node_id, i));
        {
            let pair = &copy_pair;
            let pre_view = pre.create_view(&wgpu::TextureViewDescriptor::default());
            let bg = self
                .device
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(&format!("fxmask_copy_bg_{}_{}", node_id, i)),
                    layout: &pair.1,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&pre_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                    ],
                });
            self.run_fullscreen_pass(&pair.0, &target_view, &bg, w, h);
        }

        // 2. Premultiplied source-over of the masked contribution (load pass).
        let src_view = effected_masked.create_view(&wgpu::TextureViewDescriptor::default());
        let bg = self
            .device
            .device
            .create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("fxmask_over_bg_{}_{}", node_id, i)),
                layout: &over_pair.1,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&src_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
        self.run_blended_load_pass(&over_pair.0, &target_view, &bg, w, h);
        Ok(target)
    }

    pub(crate) fn run_blended_load_pass(
        &self,
        pipeline: &wgpu::RenderPipeline,
        target_view: &wgpu::TextureView,
        bind_group: &wgpu::BindGroup,
        _width: u32,
        _height: u32,
    ) {
        self.with_batch_encoder(|encoder| {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("blended_load_render_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rpass.set_pipeline(pipeline);
            rpass.set_bind_group(0, bind_group, &[]);
            rpass.draw(0..6, 0..1);
        });
    }

    pub(crate) fn copy_pipeline(&mut self) -> Result<Arc<PipelinePair>> {
        if let Some(ref arc) = self.copy_pipeline {
            return Ok(arc.clone());
        }
        let layout =
            self.device
                .device
                .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("copy_layout"),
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
                    ],
                });
        // Compile shaders sequentially to avoid double &mut borrow on self.shaders
        let _ = self.shaders.get_or_compile(
            &self.device.device,
            "fullscreen_quad",
            shaders::FULLSCREEN_QUAD_VERT,
        );
        let _ =
            self.shaders
                .get_or_compile(&self.device.device, "copy_frag", shaders::COPY_FRAGMENT);
        // Retrieve cached references with immutable borrow
        let vert = self.shader("fullscreen_quad")?;
        let frag = self.shader("copy_frag")?;
        let pipe = self.build_fullscreen_pipeline("copy_pipeline", vert, frag, "fs_copy", &layout);
        let pair = Arc::new((pipe, layout));
        self.copy_pipeline = Some(pair.clone());
        Ok(pair)
    }

    // â”€â”€ Node handlers â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€

    pub(crate) fn create_blank_texture(
        &self,
        width: u32,
        height: u32,
    ) -> Result<Arc<wgpu::Texture>> {
        let w = width.max(1);
        let h = height.max(1);
        let (texture, view) = self.create_render_target(w, h, "blank");

        // Clear on the GPU with a zero-draw render pass. `clear_texture`
        // requires the optional wgpu CLEAR_TEXTURE feature, which this device
        // does not request (device.rs uses Features::empty()). Calling it
        // produced a validation error on EVERY missed live frame; the errors
        // flooded the dev toolchain and exhausted the Node dev process.
        // A render-pass LoadOp::Clear needs no optional feature and allocates
        // no full-frame CPU buffer, so the original OOM fix is preserved.
        self.with_batch_encoder(|encoder| {
            let _rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("blank-texture-clear-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.0,
                            g: 0.0,
                            b: 0.0,
                            a: 0.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
        });
        Ok(Arc::new(texture))
    }

    /// Read an RGBA8 delivery texture through the bounded readback ring.
    /// The format check in `readback_texture` rejects working FP16 textures.
    pub fn readback_rgba8_delivery(
        &self,
        texture: &wgpu::Texture,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>> {
        if texture.size().width != width || texture.size().height != height {
            bail!("RGBA8 delivery texture dimensions do not match the rendered frame");
        }
        self.readback_texture(texture, width, height, 0)
    }

    pub(crate) fn readback_texture(
        &self,
        texture: &wgpu::Texture,
        width: u32,
        height: u32,
        frame_idx: u64,
    ) -> Result<Vec<u8>> {
        // This production helper returns packed four-byte RGBA pixels.
        // FP16 uses the separate canonical readback boundary until pass
        // migration supplies a format-aware output conversion.
        if !matches!(texture.format(), TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm) {
            bail!("production RGBA8 readback does not support {:?}", texture.format());
        }
        // Clamp readback dimensions to actual texture size to avoid GPU copy errors
        let tex_w = texture.size().width;
        let tex_h = texture.size().height;
        let readback_w = width.min(tex_w).max(1);
        let readback_h = height.min(tex_h).max(1);

        let row_pitch = readback_w * 4;

        // The copy below must observe the finished frame: submit any
        // batched encoder first (queue FIFO then orders the copy after it).
        self.flush_submission_batch();

        // A REUSABLE slot from the bounded ring wrapped in an RAII lease.
        // The lease tracks in-flight bytes immediately, guarantees a single
        // release on every return/error/timeout/cancel/panic path, and drops
        // (never parks) any buffer still marked mapped.
        let mut lease = self
            .readback_ring
            .acquire_leased(&self.device.device, readback_w, readback_h);
        let padded_row_pitch = lease.padded_row_pitch();

        let mut encoder = self
            .device
            .device
            .create_command_encoder(&CommandEncoderDescriptor {
                label: Some("readback"),
            });

        encoder.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: lease.buffer(),
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row_pitch),
                    rows_per_image: Some(readback_h),
                },
            },
            wgpu::Extent3d {
                width: readback_w,
                height: readback_h,
                depth_or_array_layers: 1,
            },
        );

        self.device.queue.submit(Some(encoder.finish()));
        lock_batch(&self.batch).submissions += 1;

        let (tx, rx) = std::sync::mpsc::channel();
        lease.mark_mapped();
        lease.buffer().slice(..).map_async(wgpu::MapMode::Read, move |result| {
            tx.send(result).ok();
        });

        // A BOUNDED POLL LOOP, not `poll(Maintain::Wait)`.
        //
        // `Maintain::Wait` blocks the CPU until the ENTIRE device queue is
        // idle — including work that has nothing to do with this readback —
        // so a preview frame waits on the whole pipeline. `Maintain::Poll`
        // returns as soon as the queue has been ticked, which keeps the CPU
        // responsive and lets the loop observe the map callback as soon as
        // the copy completes.
        //
        // The loop is also BOUNDED: a lost device, a reset adapter or a
        // stuck queue must not hang the render thread forever. The timeout
        // turns a hang into an error the caller can report — and the
        // retired `rx.recv()` had no timeout at all.
        //
        // The sleep BACKS OFF monotonically (clamped at 5000 µs, never wraps).
        const READBACK_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
        const POLL_BACKOFF: [std::time::Duration; 4] = [
            std::time::Duration::from_micros(50),
            std::time::Duration::from_micros(200),
            std::time::Duration::from_micros(1000),
            std::time::Duration::from_micros(5000),
        ];
        let deadline = std::time::Instant::now() + READBACK_TIMEOUT;
        let mut attempt: u32 = 0;
        let map_result = loop {
            if self
                .cancellation
                .as_ref()
                .is_some_and(tokio_util::sync::CancellationToken::is_cancelled)
            {
                anyhow::bail!(
                    "[GPU_READBACK] cancelled waiting for the GPU readback (frame {frame_idx})"
                );
            }
            self.device.device.poll(wgpu::Maintain::Poll);
            match rx.try_recv() {
                Ok(result) => {
                    break result;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    anyhow::bail!(
                        "[GPU_READBACK] the map callback channel closed before the readback resolved (frame {frame_idx})"
                    );
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    if std::time::Instant::now() >= deadline {
                        anyhow::bail!(
                            "[GPU_READBACK] timed out after {READBACK_TIMEOUT:?} waiting for the GPU readback (frame {frame_idx})"
                        );
                    }
                    // A short sleep, not a hot spin: clamped at max backoff.
                    std::thread::sleep(
                        POLL_BACKOFF[((attempt / 8) as usize).min(POLL_BACKOFF.len() - 1)],
                    );
                    attempt = attempt.saturating_add(1);
                }
            }
        };
        map_result.context("Failed to map the readback buffer")?;

        let buffer_slice = lease.buffer().slice(..);
        let data = buffer_slice.get_mapped_range();
        let Some(rgba_bytes) = (row_pitch as usize).checked_mul(readback_h as usize) else {
            drop(data);
            lease.buffer().unmap();
            lease.mark_unmapped();
            drop(lease);
            ner_protocol::resource_pressure::record_allocation_pressure(
                ner_protocol::resource_pressure::AllocationPressure {
                    tag: "gpu_readback",
                    requested_bytes: usize::MAX,
                },
            );
            anyhow::bail!("[GPU_READBACK] checked byte size overflow for {readback_w}x{readback_h}");
        };
        let mut rgba = Vec::new();
        if let Err(err) = rgba.try_reserve_exact(rgba_bytes) {
            drop(data);
            lease.buffer().unmap();
            lease.mark_unmapped();
            drop(lease);
            ner_protocol::resource_pressure::record_allocation_pressure(
                ner_protocol::resource_pressure::AllocationPressure {
                    tag: "gpu_readback",
                    requested_bytes: rgba_bytes,
                },
            );
            tracing::error!(
                target: "native_preview",
                subsystem = "gpu_readback",
                requested_bytes = rgba_bytes,
                width = readback_w,
                height = readback_h,
                purpose = "readback_rgba",
                error = %err,
                "memory allocation failed; dropping readback frame"
            );
            anyhow::bail!(
                "[GPU_READBACK] memory allocation failed ({rgba_bytes} bytes for {readback_w}x{readback_h}): {err}"
            );
        }
        for row in 0..readback_h as usize {
            let offset = row * padded_row_pitch as usize;
            rgba.extend_from_slice(&data[offset..offset + row_pitch as usize]);
        }
        drop(data);
        lease.buffer().unmap();
        lease.mark_unmapped();
        lease.release();

        // Stage 10: Final Output texture stats
        log_texture_diag(
            frame_idx, "readback", "readback", &rgba, readback_w, readback_h,
        );

        Ok(rgba)
    }
}
