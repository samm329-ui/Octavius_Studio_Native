//! Core executor loop, frame lifecycle, and node dispatcher.

use super::*;

impl RenderGraphExecutor {
    pub fn new(device: GpuDevice) -> Self {
        let sampler = device.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("default_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            device,
            shaders: ShaderCache::new(),
            readback_ring: ReadbackRing::new(),
            sampler,
            font_store: std::sync::Arc::new(ner_evaluation::text_renderer::FontStore::new()),
            copy_pipeline: None,
            transform_pipeline: None,
            crop_pipeline: None,
            dissolve_pipeline: None,
            additive_dissolve_pipeline: None,
            push_pipeline: None,
            wipe_pipeline: None,
            iris_circle_pipeline: None,
            iris_box_pipeline: None,
            clock_wipe_pipeline: None,
            dip_to_black_pipeline: None,
            dip_to_white_pipeline: None,
            star_pipeline: None,
            page_peel_pipeline: None,
            page_turn_pipeline: None,
            iris_diamond_pipeline: None,
            iris_cross_pipeline: None,
            non_additive_dissolve_pipeline: None,
            film_dissolve_pipeline: None,
            fi_mosaic_impact_pipeline: None,
            mask_wipe_pipeline: None,
            transform_core_pipeline: None,
            mask_pipeline: None,
            mask_zero: None,
            matte_provider: None,
            matte_textures: HashMap::new(),
            over_blend_pipeline: None,
            composite_pipeline: None,
            grading_pipeline: None,
            effect_pipelines: HashMap::new(),
            perspective_pipelines: HashMap::new(),
            distortion_pipelines: HashMap::new(),
            overlay_pipelines: HashMap::new(),
            wipe_pipelines: HashMap::new(),
            transform_pipelines: HashMap::new(),
            cancellation: None,
            debug_first_frame: false,
            last_good_media: HashMap::new(),
            last_good_media_order: VecDeque::new(),
            last_good_media_bytes: 0,
            fetch_failures: Vec::new(),
            live_nonblocking: false,
            live_underruns: 0,
            live_tick: 0,
            pipeline_builds: std::cell::Cell::new(0),
            node_timings: GpuNodeTimings::default(),
            text_supersample: {
                // Bisect default is 1.0 (see field doc). Override via env for
                // production SSAA quality (e.g. `NER_RASTER_SCALE=2`).
                std::env::var("NER_RASTER_SCALE")
                    .ok()
                    .and_then(|v| v.parse::<f64>().ok())
                    .filter(|s| *s > 0.0)
                    .unwrap_or(1.0)
            },
        }
    }

    /// Set a cancellation cancel. When cancelled, execute() will bail early.
    pub fn set_cancel_token(&mut self, cancel: tokio_util::sync::CancellationToken) {
        self.cancellation = Some(cancel);
    }

    /// Set the font store used for CPU text rasterization. Text nodes are
    /// rasterized on CPU and uploaded as GPU textures; the executor never
    /// computes layout itself.
    pub fn set_font_store(
        &mut self,
        store: std::sync::Arc<ner_evaluation::text_renderer::FontStore>,
    ) {
        self.font_store = store;
    }

    /// Attach the matte provider used to resolve mask mattes. Replacing the
    /// provider invalidates every uploaded matte texture.
    pub fn set_matte_provider(
        &mut self,
        provider: Option<Arc<dyn ner_mask_intel::MatteFrameProvider>>,
    ) {
        self.matte_provider = provider;
        self.matte_textures.clear();
    }

    /// Check whether execution has been cancelled.
    pub(crate) fn is_cancelled(&self) -> bool {
        self.cancellation
            .as_ref()
            .map_or(false, |t| t.is_cancelled())
    }

    /// Whether wgpu has reported THIS executor's device lost (the flag the
    /// device-loss callback sets). The per-frame `execute` gate
    /// (`device.is_lost()`) bails on it; the preview's recovery boundary uses
    /// it to retire the whole GPU pipeline. False when the device is healthy.
    pub fn is_device_lost(&self) -> bool {
        self.device.is_lost()
    }

    /// Store the render worker's per-tick counter for correlated logging.
    pub fn set_live_tick(&mut self, tick: u64) {
        self.live_tick = tick;
    }

    /// Record a failed primary-frame media fetch. Called at every
    /// hold-last-good / blank-fallback site in `decode_and_upload`, next to
    /// the `[MEDIA_DECODE]` log line, so the record and the log can never
    /// disagree about what failed.
    ///
    /// `node_id` is carried so a shared-`src` transition attributes the miss to
    /// the Media node that actually failed, not to whichever clip happens to
    /// share the source.
    pub(crate) fn record_fetch_failure(
        &mut self,
        node_id: &str,
        src: &str,
        local_time_ms: f64,
        reason: GpuFetchFailureReason,
    ) {
        self.fetch_failures.push(GpuFetchFailure {
            node_id: node_id.to_string(),
            src: src.to_string(),
            local_time_ms,
            reason,
        });
    }

    /// Drain the current `execute` call's fetch failures (clears the record).
    /// Empty when the last execution fetched cleanly. The pipeline converts
    /// these into the shared failure type so stills can fail loudly on GPU
    /// frames exactly like they do on CPU frames.
    pub fn take_fetch_failures(&mut self) -> Vec<GpuFetchFailure> {
        std::mem::take(&mut self.fetch_failures)
    }

    /// Drain the current `execute` call's live-underrun count (clears it).
    pub fn take_live_underruns(&mut self) -> u64 {
        std::mem::replace(&mut self.live_underruns, 0)
    }

    /// Per-kind node wall times accumulated by the last `execute` call.
    /// `Copy` out: the caller owns the snapshot, the executor keeps counting.
    pub fn last_node_timings(&self) -> GpuNodeTimings {
        self.node_timings
    }

    /// Execute the render graph completely on the GPU and return the final composited texture.
    ///
    /// This bypasses CPU readback entirely, enabling zero-copy GPU presentation.
    pub fn execute_to_textures(
        &mut self,
        graph: &RenderGraph,
        frame_providers: &HashMap<String, Arc<dyn FrameProvider>>,
        frame_idx: u64,
        _exec_idx: usize,
    ) -> Result<(Arc<wgpu::Texture>, Option<Arc<wgpu::Texture>>)> {
        // SUBSYSTEM PROBE: GPU ENTER (opt-in diagnostic only)
        let stage_readback_enabled = std::env::var("OCTAVIUS_STAGE_READBACK").is_ok();
        if frame_idx == 0 && stage_readback_enabled {
            tracing::info!("[DIAG] frame=0 GPU ENTER");
        }
        self.debug_first_frame = frame_idx == 0 && stage_readback_enabled;
        // A new execution owns a new failure record: last frame's holds must
        // not leak into this frame's fail-loudly verdict. Same for the
        // per-kind node timings below.
        self.fetch_failures.clear();
        // Matte frames are per-frame inputs: a cached texture from the previous
        // execute must never leak into this one (invalidation contract).
        self.matte_textures.clear();
        self.live_underruns = 0;
        self.pipeline_builds.set(0);
        self.node_timings = GpuNodeTimings::default();

        validate::validate(graph)?;
        {
            let kinds: Vec<&str> = graph
                .nodes
                .iter()
                .map(|n| match n {
                    RenderNode::SolidColor { .. } => "SolidColor",
                    RenderNode::Transform { .. } => "Transform",
                    RenderNode::Composite { .. } => "Composite",
                    RenderNode::EffectStack { .. } => "EffectStack",
                    RenderNode::Output { .. } => "Output",
                    _ => "Other",
                })
                .collect();
            tracing::info!(
                "[GRAPH_EXEC] nodes={:?} output={}",
                kinds,
                graph.output_node
            );
        }

        if self.device.is_lost() {
            if frame_idx == 0 {
                tracing::info!("[DIAG] frame=0 GPU EXIT error=device_lost");
            }
            anyhow::bail!("GPU device lost");
        }

        if self.is_cancelled() {
            if frame_idx == 0 {
                tracing::info!("[DIAG] frame=0 GPU EXIT error=cancelled");
            }
            anyhow::bail!("GPU execution cancelled");
        }

        let node_map: HashMap<&str, &RenderNode> =
            graph.nodes.iter().map(|n| (n.node_id(), n)).collect();
        let sorted = topological_order(graph)?;

        let mut outputs: HashMap<String, Arc<wgpu::Texture>> = HashMap::new();

        for (exec_idx, &node_id) in sorted.iter().enumerate() {
            if self.is_cancelled() {
                if frame_idx == 0 {
                    tracing::info!("[DIAG] frame=0 GPU EXIT error=cancelled_in_loop");
                }
                anyhow::bail!("GPU execution cancelled");
            }
            let node = node_map[node_id];
            let texture =
                self.execute_node(node, &outputs, graph, frame_providers, frame_idx, exec_idx)?;
            outputs.insert(node_id.to_string(), texture);
        }

        let output_texture = outputs
            .get(graph.output_node.as_str())
            .context("Output node produced no texture")?
            .clone();

        // Identify before_texture (for Compare View):
        // If there is a GlobalGrading or Adjustment or EffectStack before Output,
        // the input to that node represents the ungraded / pre-effect composite.
        let mut before_texture = None;
        if let Some(RenderNode::Output { input, .. }) = node_map.get(graph.output_node.as_str()) {
            if let Some(target_node) = node_map.get(input.node_id.as_str()) {
                let pre_node_id = match target_node {
                    RenderNode::GlobalGrading { input: prev, .. } => Some(prev.node_id.as_str()),
                    RenderNode::Adjustment { input: prev, .. } => Some(prev.node_id.as_str()),
                    RenderNode::EffectStack { input: prev, .. } => Some(prev.node_id.as_str()),
                    _ => None,
                };
                if let Some(prev_id) = pre_node_id {
                    before_texture = outputs.get(prev_id).cloned();
                }
            }
        }

        self.node_timings.pipeline_builds = self.pipeline_builds.get();

        {
            let perf = ner_protocol::perf::perf();
            if self.node_timings.pipeline_builds > 0 {
                perf.pipelines_built(self.node_timings.pipeline_builds as u64);
            }
            if self.live_underruns > 0 {
                perf.live_underruns(self.live_underruns as u64);
            }
        }

        Ok((output_texture, before_texture))
    }

    /// This bypasses CPU readback entirely, enabling zero-copy GPU presentation.
    pub fn execute_to_texture(
        &mut self,
        graph: &RenderGraph,
        frame_providers: &HashMap<String, Arc<dyn FrameProvider>>,
        frame_idx: u64,
        exec_idx: usize,
    ) -> Result<Arc<wgpu::Texture>> {
        self.execute_to_textures(graph, frame_providers, frame_idx, exec_idx).map(|(tex, _)| tex)
    }

    pub fn execute_with_textures(
        &mut self,
        graph: &RenderGraph,
        frame_providers: &HashMap<String, Arc<dyn FrameProvider>>,
        frame_idx: u64,
        exec_idx: usize,
        readback: bool,
    ) -> Result<(Option<Vec<u8>>, Arc<wgpu::Texture>, Option<Arc<wgpu::Texture>>)> {
        let (output_texture, before_texture) =
            self.execute_to_textures(graph, frame_providers, frame_idx, exec_idx)?;

        let rgba = if readback {
            let t_readback = std::time::Instant::now();
            let data = self.readback_texture(
                &output_texture,
                graph.frame_width,
                graph.frame_height,
                frame_idx,
            )?;
            self.node_timings.readback_us += t_readback.elapsed().as_micros() as u64;
            Some(data)
        } else {
            None
        };
        Ok((rgba, output_texture, before_texture))
    }

    pub fn execute(
        &mut self,
        graph: &RenderGraph,
        frame_providers: &HashMap<String, Arc<dyn FrameProvider>>,
        frame_idx: u64,
        exec_idx: usize,
    ) -> Result<Vec<u8>> {
        let output_texture = self.execute_to_texture(graph, frame_providers, frame_idx, exec_idx)?;

        // Presentation span: GPU→CPU readback of the composited frame. Timed
        // explicitly because it is the one cost every GPU frame pays that no
        // graph node owns — without this it hides inside the frame total.
        let t_readback = std::time::Instant::now();
        let rgba = self.readback_texture(
            &output_texture,
            graph.frame_width,
            graph.frame_height,
            frame_idx,
        )?;
        self.node_timings.readback_us += t_readback.elapsed().as_micros() as u64;
        self.node_timings.pipeline_builds = self.pipeline_builds.get();

        // Into the shared performance registry: this frame's pipeline builds
        // and its live decode underruns. Both are the numbers that separate
        // "the GPU is slow" from "this frame compiled a shader" and from "the
        // decoder was not ready".
        {
            let perf = ner_protocol::perf::perf();
            if self.node_timings.pipeline_builds > 0 {
                perf.pipelines_built(self.node_timings.pipeline_builds as u64);
            }
            if self.live_underruns > 0 {
                perf.live_underruns(self.live_underruns as u64);
            }
        }

        // GPU outlier attribution. A frame that takes hundreds of
        // milliseconds has exactly three possible causes: this frame compiled
        // pipeline variants (first use of an effect/transition variant), a
        // provider decode ran inside a Media/Transition node (already in
        // `media_us`/`transition_us`), or the GPU itself stalled. The first
        // two are named by the numbers below; only a build-free, decode-free
        // outlier is a genuine GPU/sync signal, and the line says so instead
        // of letting "GPU=452ms" imply hardware guilt.
        let total_us = self.node_timings.media_us
            + self.node_timings.effect_us
            + self.node_timings.transition_us
            + self.node_timings.composite_us
            + self.node_timings.grading_us
            + self.node_timings.readback_us
            + self.node_timings.other_us;
        if total_us > 100_000 || self.node_timings.pipeline_builds > 0 {
            let decode_us = self.node_timings.media_us + self.node_timings.transition_us;
            if self.node_timings.pipeline_builds > 0 {
                tracing::info!(
                    "[GPU_PREPARE] frame={} pipeline_builds={} (first-use shader/pipeline compile; warm_pipelines() moves this off playback)",
                    frame_idx,
                    self.node_timings.pipeline_builds,
                );
            }
            if total_us > 100_000 {
                tracing::info!(
                    "[GPU_SLOW_FRAME] frame={} total_us={} decode_us={} pipeline_builds={} effect_us={} composite_us={} readback_us={} other_us={}",
                    frame_idx,
                    total_us,
                    decode_us,
                    self.node_timings.pipeline_builds,
                    self.node_timings.effect_us,
                    self.node_timings.composite_us,
                    self.node_timings.readback_us,
                    self.node_timings.other_us,
                );
            }
        }

        // Forensic: record the GPU composited full frame (after readback).
        if let Some(f) = ner_forensic::forensic() {
            if f.should_capture(frame_idx) {
                f.record_rgba(
                    "composite",
                    ner_forensic::StageKind::Composite,
                    frame_idx,
                    &graph.output_node,
                    &rgba,
                    graph.frame_width,
                    graph.frame_height,
                    None,
                );

                // Record the text region cropped out of the GPU readback at each
                // Text node's `bounds`, keyed by the same node_id as `cpu_raster`,
                // so the forensic pair `cpu_raster â†” gpu_readback` diffs the CPU
                // rasterized text against what actually landed in the frame.
                for node in &graph.nodes {
                    if let RenderNode::Text {
                        node_id, bounds, ..
                    } = node
                    {
                        if let Some((crop, cw, ch)) =
                            crop_rgba(&rgba, graph.frame_width, graph.frame_height, *bounds)
                        {
                            f.record_rgba(
                                "gpu_readback",
                                ner_forensic::StageKind::GpuReadback,
                                frame_idx,
                                node_id,
                                &crop,
                                cw,
                                ch,
                                None,
                            );
                        }
                    }
                }
            }
        }
        if frame_idx == 0 {
            let total_pixels = rgba.len() / 4;
            let mut r_min = 255u8;
            let mut r_max = 0u8;
            let mut g_min = 255u8;
            let mut g_max = 0u8;
            let mut b_min = 255u8;
            let mut b_max = 0u8;
            let mut a_min = 255u8;
            let mut a_max = 0u8;
            let mut rgba_zero = 0u32;
            let mut alpha_nonzero = 0u32;
            let mut luminance_sum = 0u64;
            for chunk in rgba.chunks_exact(4) {
                let (r, g, b, a) = (chunk[0], chunk[1], chunk[2], chunk[3]);
                if r < r_min {
                    r_min = r;
                }
                if r > r_max {
                    r_max = r;
                }
                if g < g_min {
                    g_min = g;
                }
                if g > g_max {
                    g_max = g;
                }
                if b < b_min {
                    b_min = b;
                }
                if b > b_max {
                    b_max = b;
                }
                if a < a_min {
                    a_min = a;
                }
                if a > a_max {
                    a_max = a;
                }
                if r == 0 && g == 0 && b == 0 && a == 0 {
                    rgba_zero += 1;
                }
                if a > 0 {
                    alpha_nonzero += 1;
                }
                luminance_sum += (0.299 * r as f64 + 0.587 * g as f64 + 0.114 * b as f64) as u64;
            }
            let zero_pct = (rgba_zero as f64 / total_pixels as f64) * 100.0;
            let alpha_pct = (alpha_nonzero as f64 / total_pixels as f64) * 100.0;
            let avg_lum = luminance_sum as f64 / total_pixels as f64;
            tracing::info!(
                "[GPU_PIXELS] frame=0 pixels={} rgba_zero={:.2}% alpha_nonzero={:.2}% R=[{},{}] G=[{},{}] B=[{},{}] A=[{},{}] avg_luminance={:.1}",
                total_pixels, zero_pct, alpha_pct, r_min, r_max, g_min, g_max, b_min, b_max, a_min, a_max, avg_lum
            );
        }
        Ok(rgba)
    }

    pub(crate) fn execute_node(
        &mut self,
        node: &RenderNode,
        previous: &HashMap<String, Arc<wgpu::Texture>>,
        graph: &RenderGraph,
        frame_providers: &HashMap<String, Arc<dyn FrameProvider>>,
        frame_idx: u64,
        exec_idx: usize,
    ) -> Result<Arc<wgpu::Texture>> {
        let (kind, node_id) = match node {
            RenderNode::Media { node_id, .. } => ("Media", node_id.as_str()),
            RenderNode::Copy { node_id, .. } => ("Copy", node_id.as_str()),
            RenderNode::SolidColor { node_id, .. } => ("SolidColor", node_id.as_str()),
            RenderNode::Shape { node_id, .. } => ("Shape", node_id.as_str()),
            RenderNode::Transform { node_id, .. } => ("Transform", node_id.as_str()),
            RenderNode::Crop { node_id, .. } => ("Crop", node_id.as_str()),
            RenderNode::EffectStack { node_id, .. } => ("EffectStack", node_id.as_str()),
            RenderNode::Transition { node_id, .. } => ("Transition", node_id.as_str()),
            RenderNode::Composite { node_id, .. } => ("Composite", node_id.as_str()),
            RenderNode::Adjustment { node_id, .. } => ("Adjustment", node_id.as_str()),
            RenderNode::MaskNode { node_id, .. } => ("MaskNode", node_id.as_str()),
            RenderNode::GlobalGrading { node_id, .. } => ("GlobalGrading", node_id.as_str()),
            RenderNode::Output { node_id, .. } => ("Output", node_id.as_str()),
            RenderNode::Text { node_id, .. } => ("Text", node_id.as_str()),
        };

        // DIAGNOSTIC: Log execution intent before calling execute_node_inner
        if frame_idx == 0 {
            tracing::info!(
                "[NODE_EXEC_BEGIN] frame={} exec={} node={} kind={}",
                frame_idx,
                exec_idx,
                node_id,
                kind,
            );
        }

        let node_start = std::time::Instant::now();
        let result =
            self.execute_node_inner(node, previous, graph, frame_providers, frame_idx, exec_idx);
        let node_elapsed = node_start.elapsed();
        let node_elapsed_ms = node_elapsed.as_millis();
        // Per-kind accumulation (µs) for the frame summary: without this the
        // pipeline reports zeroed stages on the GPU path and a summary can
        // show `decode=0.0` while a Media node waited hundreds of ms.
        // `Instant` reads here cost ~20ns against ms-scale nodes — noise.
        let node_us = node_elapsed.as_micros() as u64;
        let accum = &mut self.node_timings;
        match kind {
            "Media" => accum.media_us += node_us,
            "EffectStack" | "Adjustment" | "MaskNode" => accum.effect_us += node_us,
            "Transition" => accum.transition_us += node_us,
            "Composite" => accum.composite_us += node_us,
            "GlobalGrading" => accum.grading_us += node_us,
            _ => accum.other_us += node_us,
        }

        // PER-NODE TIMING: log every 15 frames (frame 0 always)
        if frame_idx == 0 || frame_idx % 15 == 0 {
            let status = if result.is_ok() { "OK" } else { "FAIL" };
            tracing::info!(
                "[NODE_TIMING] frame={} exec={} node={} kind={} ms={} status={}",
                frame_idx,
                exec_idx,
                node_id,
                kind,
                node_elapsed_ms,
                status,
            );
        }

        // DIAGNOSTIC: Log execution outcome after execute_node_inner returns
        if frame_idx == 0 {
            match &result {
                Ok(_) => {
                    tracing::info!(
                        "[NODE_EXEC_END] frame={} exec={} node={} status=OK",
                        frame_idx,
                        exec_idx,
                        node_id,
                    );
                }
                Err(err) => {
                    tracing::error!(
                        "[NODE_EXEC_END] frame={} exec={} node={} status=FAIL error={:?}",
                        frame_idx,
                        exec_idx,
                        node_id,
                        err,
                    );
                }
            }

            // DIAGNOSTIC: Texture flow â€” log input nodes and output size
            if let Ok(ref tex) = result {
                let s = tex.size();
                let input_info = match node {
                    RenderNode::Media { .. }
                    | RenderNode::SolidColor { .. }
                    | RenderNode::Shape { .. }
                    | RenderNode::Text { .. } => "input=NONE".to_string(),
                    RenderNode::Copy { input, .. }
                    | RenderNode::Transform { input, .. }
                    | RenderNode::Crop { input, .. }
                    | RenderNode::EffectStack { input, .. }
                    | RenderNode::MaskNode { input, .. }
                    | RenderNode::Output { input, .. }
                    | RenderNode::Adjustment { input, .. }
                    | RenderNode::GlobalGrading { input, .. } => {
                        format!("input_node={}", input.node_id)
                    }
                    RenderNode::Transition {
                        input_a, input_b, ..
                    } => format!("input_nodes=[{}, {}]", input_a.node_id, input_b.node_id),
                    RenderNode::Composite { layers, .. } => {
                        let ids: Vec<&str> =
                            layers.iter().map(|l| l.input.node_id.as_str()).collect();
                        format!("input_nodes=[{}]", ids.join(", "))
                    }
                };
                tracing::info!(
                    "[TEX_FLOW] frame=0 exec={} node={} kind={} {} output_w={} output_h={}",
                    exec_idx,
                    node_id,
                    kind,
                    input_info,
                    s.width,
                    s.height,
                );
            }
        }

        // Stage 8: GPU Node logging
        if diag_enabled() && should_log_frame(frame_idx) {
            let status = match &result {
                Ok(_) => "SUCCESS",
                Err(_) => "FAIL",
            };
            tracing::info!(
                "[GPU] #{} {} ({}) frame={} Status: {}",
                exec_idx,
                kind,
                node_id,
                frame_idx,
                status,
            );

            // Stage 10: Texture checkpoint after successful node execution
            if let Ok(ref tex) = result {
                let size = tex.size();
                let buf_size = (size.width * size.height * 4) as usize;
                // Only log texture stats for non-trivial textures
                if buf_size > 0 && buf_size < 100_000_000 {
                    // Readback is expensive, so we only log the final output texture stats
                    // For intermediate textures, we log the size only
                    tracing::info!(
                        "[GPU] Texture: frame={} node={} checkpoint=After {} size={}x{}",
                        frame_idx,
                        node_id,
                        kind,
                        size.width,
                        size.height,
                    );
                }
            }
        }

        result
    }

    pub(crate) fn execute_node_inner(
        &mut self,
        node: &RenderNode,
        previous: &HashMap<String, Arc<wgpu::Texture>>,
        graph: &RenderGraph,
        frame_providers: &HashMap<String, Arc<dyn FrameProvider>>,
        frame_idx: u64,
        _exec_idx: usize,
    ) -> Result<Arc<wgpu::Texture>> {
        match node {
            RenderNode::Media {
                node_id,
                src,
                provider_key,
                local_time_ms,
                width,
                height,
            } => self.decode_and_upload(
                node_id,
                src,
                provider_key,
                *local_time_ms,
                *width,
                *height,
                frame_providers,
                frame_idx,
            ),
            RenderNode::Copy { node_id, input } => self.render_copy(node_id, input, previous),
            RenderNode::SolidColor {
                node_id,
                color,
                width,
                height,
                ..
            } => {
                tracing::info!(
                    "[SOLID_COLOR] node={} rgba=[{:.2},{:.2},{:.2},{:.2}] width={} height={}",
                    node_id,
                    color[0],
                    color[1],
                    color[2],
                    color[3],
                    width,
                    height,
                );
                self.create_solid_color(node_id, *color, *width, *height, 0.0)
            }
            RenderNode::Shape {
                node_id,
                color,
                border_radius_norm,
                width,
                height,
            } => {
                tracing::info!(
                    "[SHAPE] node={} rgba=[{:.2},{:.2},{:.2},{:.2}] width={} height={} radius={:.2}",
                    node_id, color[0], color[1], color[2], color[3], width, height, border_radius_norm,
                );
                self.create_solid_color(node_id, *color, *width, *height, *border_radius_norm)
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
            } => {
                let tex = self.render_transform(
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
                    previous,
                    frame_idx,
                )?;
                if let Some(f) = ner_forensic::forensic() {
                    if f.should_capture(frame_idx) {
                        let (tw, th) = (tex.size().width, tex.size().height);
                        if let Ok(pixels) = self.readback_texture(&tex, tw, th, frame_idx) {
                            f.record_rgba(
                                "gpu_transform",
                                ner_forensic::StageKind::Transform,
                                frame_idx,
                                node_id,
                                &pixels,
                                tw,
                                th,
                                None,
                            );
                        }
                    }
                }
                Ok(tex)
            }

            RenderNode::Crop {
                node_id,
                input,
                top,
                right,
                bottom,
                left,
            } => self.render_crop(node_id, input, *top, *right, *bottom, *left, previous),

            RenderNode::EffectStack {
                node_id,
                input,
                effects,
            } => self.render_effect_stack(node_id, input, effects, previous),

            RenderNode::Transition {
                node_id,
                input_a,
                input_b,
                progress,
                kind,
                params,
            } => {
                self.render_transition(node_id, input_a, input_b, *progress, kind, params, previous)
            }

            RenderNode::Composite { node_id, layers } => {
                let tex = self.render_composite(
                    node_id,
                    layers,
                    previous,
                    graph.frame_width,
                    graph.frame_height,
                    frame_idx,
                    graph.background_color,
                )?;
                if let Some(f) = ner_forensic::forensic() {
                    if f.should_capture(frame_idx) {
                        if let Ok(pixels) = self.readback_texture(
                            &tex,
                            graph.frame_width,
                            graph.frame_height,
                            frame_idx,
                        ) {
                            f.record_rgba(
                                "gpu_composite",
                                ner_forensic::StageKind::Composite,
                                frame_idx,
                                node_id,
                                &pixels,
                                graph.frame_width,
                                graph.frame_height,
                                None,
                            );
                        }
                    }
                }
                Ok(tex)
            }

            RenderNode::Adjustment {
                node_id,
                input,
                effects,
                opacity,
            } => self.render_adjustment(
                node_id,
                input,
                effects,
                *opacity,
                previous,
                graph.frame_width,
                graph.frame_height,
            ),

            RenderNode::Text {
                node_id,
                typography,
                position_x,
                position_y,
                opacity,
                bounds,
                ..
            } => self.render_text_node(
                node_id,
                typography,
                *position_x,
                *position_y,
                *opacity,
                *bounds,
                graph,
                frame_idx,
            ),

            RenderNode::MaskNode {
                node_id,
                input,
                masks,
            } => self.render_mask(
                node_id,
                input,
                masks,
                previous,
                graph.frame_width,
                graph.frame_height,
            ),

            RenderNode::GlobalGrading {
                node_id,
                input,
                params,
            } => self.render_global_grading(node_id, input, params, previous),

            RenderNode::Output { node_id, input } => self.render_copy(node_id, input, previous),
        }
    }

    // â”€â”€ Low-level helpers â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
}
