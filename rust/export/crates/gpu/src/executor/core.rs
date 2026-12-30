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
            fp16_transform_pipeline: None,
            crop_pipeline: None,
            fp16_crop_pipeline: None,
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
            fp16_mask_pipeline: None,
            mask_zero: None,
            matte_provider: None,
            matte_textures: HashMap::new(),
            over_blend_pipeline: None,
            composite_pipeline: None,
            fp16_composite_pipeline: None,
            fp16_preview_pipeline: None,
            grading_pipeline: None,
            fp16_grading_pipeline: None,
            effect_pipelines: HashMap::new(),
            fp16_transition_pipelines: HashMap::new(),
            fp16_temporal_pipeline: None,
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
            held_media_accounting: ner_protocol::resource_pressure::SubsystemAccounting::new(
                ner_protocol::resource_pressure::SubsystemMemory::GpuHeldMedia,
            ),
            pool_accounting: ner_protocol::resource_pressure::SubsystemAccounting::new(
                ner_protocol::resource_pressure::SubsystemMemory::GpuTexturePool,
            ),
            fetch_failures: Vec::new(),
            live_nonblocking: false,
            live_underruns: 0,
            cold_first_frame_wait: std::time::Duration::from_millis(
                std::env::var("NER_COLD_FIRST_FRAME_WAIT_MS")
                    .ok()
                    .and_then(|v| v.parse::<u64>().ok())
                    .unwrap_or(500),
            ),
            cold_wait_started: HashMap::new(),
            cold_ever_published: HashSet::new(),
            cold_warm_expired: HashSet::new(),
            live_tick: 0,
            pipeline_builds: std::cell::Cell::new(0),
            upload_scratch: std::cell::RefCell::new(Vec::new()),
            texture_pool: std::cell::RefCell::new(HashMap::new()),
            pool_fence: std::cell::RefCell::new(Some(Arc::new(std::sync::atomic::AtomicBool::new(true)))),
            batch: Arc::new(std::sync::Mutex::new(SubmissionBatchState::default())),
            uniform_ring: std::cell::RefCell::new(None),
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

    /// Set the bounded cold-start first-frame wait budget. `Duration::ZERO`
    /// disables the wait entirely (the pre-F6 behaviour). Test seam and tuner:
    /// production reads `NER_COLD_FIRST_FRAME_WAIT_MS` in `new`.
    pub fn set_cold_first_frame_wait(&mut self, budget: std::time::Duration) {
        self.cold_first_frame_wait = budget;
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

    /// How long one frame may wait for another executor to release VRAM.
    /// Bounded so a busy preview can never turn an export into an unbounded
    /// stall, and a starved preview can still fall back to the CPU path.
    const VRAM_ADMISSION_WAIT: std::time::Duration = std::time::Duration::from_millis(200);

    /// Execute the render graph completely on the GPU and return the final
    /// composited texture. This variant has no readback buffer to include in
    /// the reservation; callers that read back use the leased path below.
    pub fn execute_to_textures(
        &mut self,
        graph: &RenderGraph,
        frame_providers: &HashMap<String, Arc<dyn FrameProvider>>,
        frame_idx: u64,
        exec_idx: usize,
    ) -> Result<(Arc<wgpu::Texture>, Option<Arc<wgpu::Texture>>)> {
        self.execute_to_textures_with_lease(
            graph,
            frame_providers,
            frame_idx,
            exec_idx,
            false,
        )
        .map(|(output, before, _lease)| (output, before))
    }

    /// Estimate the peak incremental VRAM needed by one graph execution.
    ///
    /// The executor keeps every node output alive until the graph finishes, so
    /// the live set is proportional to node count rather than graph depth. The
    /// extra three surfaces cover the composite accumulator, the output, and
    /// one pass scratch target. Held media, the texture pool, and the readback
    /// ring are already in the shared accounting base and are NOT charged here.
    fn estimated_frame_vram_bytes(&self, graph: &RenderGraph, include_readback: bool) -> u64 {
        let bytes_per_pixel: u64 = match graph.working_format {
            WorkingFormat::Rgba16FloatLinear => 8,
            WorkingFormat::Rgba8Srgb => 4,
        };
        let pixels = u64::from(graph.frame_width).saturating_mul(u64::from(graph.frame_height));
        let surfaces = (graph.nodes.len() as u64).saturating_add(3);
        let working = pixels.saturating_mul(bytes_per_pixel).saturating_mul(surfaces);
        let readback = if include_readback {
            pixels.saturating_mul(bytes_per_pixel)
        } else {
            0
        };
        working.saturating_add(readback)
    }

    /// Admit one frame against the process-wide VRAM budget.
    ///
    /// On denial, drop only reclaimable caches owned by this executor, then
    /// retry once with the bounded wait. The second failure is final: callers
    /// must not keep allocating, and the renderer's CPU fallback / export error
    /// path is the defined behaviour.
    fn admit_frame_vram(
        &mut self,
        graph: &RenderGraph,
        include_readback: bool,
    ) -> Result<ner_protocol::vram::VramReservation> {
        let bytes = self.estimated_frame_vram_bytes(graph, include_readback);
        if let Ok(lease) = ner_protocol::vram::try_reserve(bytes) {
            return Ok(lease);
        }

        // Reclaim this executor's caches before asking another consumer to
        // release. Clearing drops only cached Arc owners; live graph textures
        // keep their own references and remain valid.
        self.texture_pool.borrow_mut().clear();
        self.pool_accounting.set(0);
        self.last_good_media.clear();
        self.last_good_media_order.clear();
        self.last_good_media_bytes = 0;
        self.held_media_accounting.set(0);

        match ner_protocol::vram::reserve(bytes, Self::VRAM_ADMISSION_WAIT) {
            Ok(lease) => Ok(lease),
            Err(denied) => {
                tracing::warn!(
                    requested_bytes = bytes,
                    app_budget_bytes = denied.app_budget_bytes,
                    sampled_used_bytes = denied.used_bytes,
                    gpu_accounted_bytes = denied.accounted_bytes,
                    reserved_bytes = denied.reserved_bytes,
                    "VRAM admission denied after cache reclamation"
                );
                anyhow::bail!("GPU VRAM admission denied for this frame: {denied}")
            }
        }
    }

    fn execute_to_textures_with_lease(
        &mut self,
        graph: &RenderGraph,
        frame_providers: &HashMap<String, Arc<dyn FrameProvider>>,
        frame_idx: u64,
        _exec_idx: usize,
        include_readback: bool,
    ) -> Result<(
        Arc<wgpu::Texture>,
        Option<Arc<wgpu::Texture>>,
        ner_protocol::vram::VramReservation,
    )> {
        let lease = self.admit_frame_vram(graph, include_readback)?;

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
        if graph.working_format == WorkingFormat::Rgba16FloatLinear {
            let (output, before) =
                self.execute_fp16_to_textures(graph, frame_providers, frame_idx)?;
            return Ok((output, before, lease));
        }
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

        // Phase 5: record every node pass into ONE encoder and submit once
        // (flush-before-readback inside helpers still applies). Any bail
        // below drops the guard, discarding the unsubmitted batch.
        let batch_guard = SubmissionBatchGuard::begin(self);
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
            // Executed early by adjustment-accumulator injection below;
            // running the same pure node again would only repeat work.
            if outputs.contains_key(node_id) {
                continue;
            }
            // Issue #3 (Phase 2): Adjustment nodes carry the builder's
            // "__composite_accumulator" placeholder input, meaning "the
            // composite of every layer below this adjustment". Nothing ever
            // inserted that texture, so every adjustment graph failed GPU
            // execution ("input not found") and preview fell back to a CPU
            // frame presented shrunk in the monitor. Materialize it here.
            if let RenderNode::Adjustment { input, .. } = node {
                if input.node_id == "__composite_accumulator" {
                    self.inject_adjustment_accumulator(
                        node_id,
                        graph,
                        &node_map,
                        &mut outputs,
                        frame_providers,
                        frame_idx,
                        exec_idx,
                    )?;
                }
            }
            let texture =
                self.execute_node(node, &outputs, graph, frame_providers, frame_idx, exec_idx)?;
            outputs.insert(node_id.to_string(), texture);
            if matches!(node, RenderNode::Adjustment { .. }) {
                outputs.remove("__composite_accumulator");
            }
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

        batch_guard.commit();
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

        // Reclaim intermediate textures that have no external owners (not
        // `output_texture`, not `before_texture`, not `last_good_media`).
        // `Arc::strong_count(&tex) == 1` guarantees zero resource aliasing.
        {
            let tier = ner_protocol::resource_pressure::current_pressure_tier();
            let max_pool_bytes = self.pool_budget(tier);
            let mut pool = self.texture_pool.borrow_mut();
            if tier == ner_protocol::resource_pressure::ResourcePressureTier::Critical {
                pool.clear();
            }
            let mut total: usize = pool.values().map(|v| v.len()).sum();
            let mut pool_bytes: usize = pool
                .values()
                .flatten()
                .filter_map(|t| TexturePoolKey::from_texture(t).bytes())
                .sum();
            // Evict excess pooled textures when the pressure-adjusted budget shrank.
            while pool_bytes > max_pool_bytes {
                let mut evicted_any = false;
                for bucket in pool.values_mut() {
                    if let Some(tex) = bucket.pop() {
                        let b = TexturePoolKey::from_texture(&tex).bytes().unwrap_or(0);
                        pool_bytes = pool_bytes.saturating_sub(b);
                        total = total.saturating_sub(1);
                        evicted_any = true;
                        break;
                    }
                }
                if !evicted_any {
                    break;
                }
            }
            for (_id, tex) in outputs.drain() {
                if total >= MAX_POOL_TOTAL || pool_bytes >= max_pool_bytes {
                    break;
                }
                self.pool_try_insert(&mut pool, &mut total, &mut pool_bytes, max_pool_bytes, tex);
            }
            self.pool_accounting.set(pool_bytes as u64);
        }

        self.seal_pool_fence();
        Ok((output_texture, before_texture, lease))
    }

    /// Gate reuse until all work submitted before the pool was sealed completes.
    /// This polls without waiting. A failed batch leaves the pool sealed shut
    /// until a later successful submission establishes a new fence.
    pub(crate) fn pool_reuse_ready(&self) -> bool {
        use std::sync::atomic::Ordering;
        let fence = self.pool_fence.borrow().clone();
        let Some(fence) = fence else { return false; };
        if !fence.load(Ordering::Acquire) && !self.device.is_lost() {
            self.device.device.poll(wgpu::Maintain::Poll);
        }
        fence.load(Ordering::Acquire) && !self.device.is_lost()
    }

    pub(crate) fn seal_pool_fence(&self) {
        use std::sync::atomic::{AtomicBool, Ordering};
        if self.pool_fence.borrow().is_some() { return; }
        let ready = Arc::new(AtomicBool::new(false));
        let signal = ready.clone();
        self.device.queue.on_submitted_work_done(move || signal.store(true, Ordering::Release));
        *self.pool_fence.borrow_mut() = Some(ready);
    }

    /// This executor's pool byte budget for a tier (Phase 7): integrated
    /// GPUs share system memory, so their pool is halved vs discrete.
    fn pool_budget(&self, tier: ner_protocol::resource_pressure::ResourcePressureTier) -> usize {
        pool_max_bytes(
            tier,
            self.device.adapter_info.device_type == wgpu::DeviceType::IntegratedGpu,
        )
    }

    /// Shared pool admission for both refill paths (end-of-execute drain and
    /// `recycle_texture_if_unused`): sole-owner check, format byte count,
    /// total/per-size/budget caps, and the existing hard-ceiling memory
    /// admission. Returns true iff the texture was pooled (and accounted).
    fn pool_try_insert(
        &self,
        pool: &mut HashMap<TexturePoolKey, Vec<Arc<wgpu::Texture>>>,
        total: &mut usize,
        pool_bytes: &mut usize,
        max_pool_bytes: usize,
        texture: Arc<wgpu::Texture>,
    ) -> bool {
        if Arc::strong_count(&texture) != 1 {
            return false;
        }
        let key = TexturePoolKey::from_texture(&texture);
        let Some(tex_bytes) = key.bytes() else {
            return false;
        };
        if *total >= MAX_POOL_TOTAL || *pool_bytes >= max_pool_bytes {
            return false;
        }
        if pool_bytes
            .checked_add(tex_bytes)
            .is_none_or(|b| b > max_pool_bytes)
        {
            return false;
        }
        // Pool retention is optional. Never run global reclaimers while
        // returning a render target to its owner-local pool.
        if matches!(
            ner_protocol::resource_pressure::check_memory_budget_no_reclaim(tex_bytes as u64),
            ner_protocol::resource_pressure::MemoryBudgetCheck::OverBudget { .. }
        ) {
            return false;
        }
        let bucket = pool.entry(key).or_default();
        if bucket.len() >= MAX_POOL_PER_SIZE {
            return false;
        }
        bucket.push(texture);
        *self.pool_fence.borrow_mut() = None;
        *total += 1;
        *pool_bytes += tex_bytes;
        true
    }

    /// Return a texture to the EXISTING render-target pool when it has no
    /// remaining owners. This is the missing half of the media-texture
    /// lifecycle: `hold_last_good_media` keeps the CURRENT frame alive, which
    /// correctly prevents `outputs.drain()` from pooling it, so without this
    /// hook the previously held texture is destroyed on every successful
    /// frame instead of being reused by the next decode of the same size.
    ///
    /// Safety: a texture still referenced by a render graph or a presentation
    /// operation has `strong_count > 1` and is left strictly alone — its owner
    /// releases it, and pooling it here would hand a live texture to another
    /// node. The same bounded admission/pressure rules as the normal pool
    /// refill apply, so this cannot grow GPU memory without limit.
    pub(crate) fn recycle_texture_if_unused(&self, texture: Arc<wgpu::Texture>) {
        if Arc::strong_count(&texture) != 1 {
            return;
        }
        let tier = ner_protocol::resource_pressure::current_pressure_tier();
        if tier == ner_protocol::resource_pressure::ResourcePressureTier::Critical {
            return;
        }
        let max_pool_bytes = self.pool_budget(tier);
        let mut pool = self.texture_pool.borrow_mut();
        let mut total: usize = pool.values().map(|v| v.len()).sum();
        let mut pool_bytes: usize = pool
            .values()
            .flatten()
            .filter_map(|t| TexturePoolKey::from_texture(t).bytes())
            .sum();
        if self.pool_try_insert(
            &mut pool,
            &mut total,
            &mut pool_bytes,
            max_pool_bytes,
            texture,
        ) {
            self.pool_accounting.set(pool_bytes as u64);
            if lock_batch(&self.batch).depth == 0 {
                self.seal_pool_fence();
            }
        }
    }

    /// Materialize the builder's "__composite_accumulator" placeholder for
    /// one Adjustment node: composite every layer below that adjustment's
    /// layer (ensuring their nodes ran first), publish the result under the
    /// placeholder key, and let the adjustment execute against it. Nested
    /// adjustments resolve recursively (strictly lower layers each time).
    #[allow(clippy::too_many_arguments)]
    fn inject_adjustment_accumulator(
        &mut self,
        adj_node_id: &str,
        graph: &RenderGraph,
        node_map: &HashMap<&str, &RenderNode>,
        outputs: &mut HashMap<String, Arc<wgpu::Texture>>,
        frame_providers: &HashMap<String, Arc<dyn FrameProvider>>,
        frame_idx: u64,
        exec_idx: usize,
    ) -> Result<()> {
        let below_layers = adjustment_below_layers(graph, adj_node_id)?;
        for layer in below_layers {
            let input_id = layer.input.node_id.clone();
            self.ensure_node_executed(
                &input_id,
                graph,
                node_map,
                outputs,
                frame_providers,
                frame_idx,
                exec_idx,
            )?;
        }
        let tex = if below_layers.is_empty() {
            // Nothing below: the accumulator is the scene background,
            // matching the CPU renderer's initial canvas.
            let bg = RenderNode::SolidColor {
                node_id: format!("{}_accum_bg", adj_node_id),
                color: graph.background_color,
                width: graph.frame_width as f32,
                height: graph.frame_height as f32,
            };
            self.execute_node(&bg, outputs, graph, frame_providers, frame_idx, exec_idx)?
        } else {
            self.render_composite(
                &format!("{}_accum", adj_node_id),
                below_layers,
                outputs,
                graph.frame_width,
                graph.frame_height,
                frame_idx,
                graph.background_color,
            )?
        };
        outputs.insert("__composite_accumulator".to_string(), tex);
        Ok(())
    }

    /// Execute `node_id` (and its real dependencies) into `outputs` if it
    /// has not run yet. Used only to prepare adjustment accumulators; the
    /// main topo loop skips nodes this already produced.
    #[allow(clippy::too_many_arguments)]
    fn ensure_node_executed(
        &mut self,
        node_id: &str,
        graph: &RenderGraph,
        node_map: &HashMap<&str, &RenderNode>,
        outputs: &mut HashMap<String, Arc<wgpu::Texture>>,
        frame_providers: &HashMap<String, Arc<dyn FrameProvider>>,
        frame_idx: u64,
        exec_idx: usize,
    ) -> Result<()> {
        if outputs.contains_key(node_id) {
            return Ok(());
        }
        let node = node_map
            .get(node_id)
            .with_context(|| format!("node '{}' not found", node_id))?;
        if let RenderNode::Adjustment { input, .. } = node {
            if input.node_id == "__composite_accumulator" {
                self.inject_adjustment_accumulator(
                    node_id,
                    graph,
                    node_map,
                    outputs,
                    frame_providers,
                    frame_idx,
                    exec_idx,
                )?;
            }
        }
        let deps: Vec<&str> = match node {
            RenderNode::Transform { input, .. }
            | RenderNode::Crop { input, .. }
            | RenderNode::Copy { input, .. }
            | RenderNode::EffectStack { input, .. }
            | RenderNode::MaskNode { input, .. }
            | RenderNode::GlobalGrading { input, .. }
            | RenderNode::Output { input, .. }
            | RenderNode::Adjustment { input, .. } => vec![&input.node_id],
            RenderNode::Transition {
                input_a, input_b, ..
            } => vec![&input_a.node_id, &input_b.node_id],
            RenderNode::Composite { layers, .. } => {
                layers.iter().map(|l| l.input.node_id.as_str()).collect()
            }
            _ => vec![],
        };
        for dep in deps {
            if dep == "__composite_accumulator" {
                continue;
            }
            let dep = dep.to_string();
            self.ensure_node_executed(
                &dep,
                graph,
                node_map,
                outputs,
                frame_providers,
                frame_idx,
                exec_idx,
            )?;
        }
        let tex = self.execute_node(node, outputs, graph, frame_providers, frame_idx, exec_idx)?;
        outputs.insert(node_id.to_string(), tex);
        if matches!(node, RenderNode::Adjustment { .. }) {
            outputs.remove("__composite_accumulator");
        }
        Ok(())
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

    /// Verify the actual adapter supports `format` as a sampled render target
    /// with copy source/destination support before any GPU resource is created.
    ///
    /// The FP16 production profile must reject an adapter that cannot render
    /// to, sample, and read back `Rgba16Float` instead of silently falling
    /// back to the RGBA8 profile.
    pub fn check_working_format_support(&self, format: wgpu::TextureFormat) -> Result<()> {
        let features = self.device.adapter.get_texture_format_features(format);
        let required = TextureUsages::RENDER_ATTACHMENT
            | TextureUsages::TEXTURE_BINDING
            | TextureUsages::COPY_SRC
            | TextureUsages::COPY_DST;
        let filterable = features
            .flags
            .contains(wgpu::TextureFormatFeatureFlags::FILTERABLE);
        if !features.allowed_usages.contains(required) || !filterable {
            bail!(
                "GPU adapter '{}' does not support {format:?} as a render-graph working format \
                 (missing usages: {:?}, filterable: {})",
                self.device.adapter_info.name,
                required.difference(features.allowed_usages),
                filterable
            );
        }
        Ok(())
    }

    /// Explicit CPU output boundary. The working FP16 texture stays linear
    /// and premultiplied until readback; only callers requesting RGBA8 pixels
    /// pay the sRGB encoding and quantisation cost.
    fn readback_output_rgba8(
        &self,
        texture: &wgpu::Texture,
        graph: &RenderGraph,
        frame_idx: u64,
    ) -> Result<Vec<u8>> {
        match graph.working_format {
            WorkingFormat::Rgba8Srgb => self.readback_texture(
                texture, graph.frame_width, graph.frame_height, frame_idx,
            ),
            WorkingFormat::Rgba16FloatLinear => {
                let working = crate::canonical::readback_canonical(&self.device, texture)?;
                Ok(working.to_rgba8_srgb_straight()?.data)
            }
        }
    }

    /// Read back the output texture in the graph's own working representation:
    /// RGBA8 sRGB straight bytes for `Rgba8Srgb`, tightly packed
    /// `Rgba16Float` linear-premultiplied bytes for `Rgba16FloatLinear`.
    ///
    /// This is the readback used by `execute_with_textures`, so a production
    /// FP16 render delivers an FP16 frame rather than an already-quantised
    /// RGBA8 one.
    fn readback_output_working(
        &self,
        texture: &wgpu::Texture,
        graph: &RenderGraph,
        frame_idx: u64,
    ) -> Result<Vec<u8>> {
        match graph.working_format {
            WorkingFormat::Rgba8Srgb => self.readback_texture(
                texture, graph.frame_width, graph.frame_height, frame_idx,
            ),
            WorkingFormat::Rgba16FloatLinear => {
                Ok(crate::canonical::readback_canonical(&self.device, texture)?.data)
            }
        }
    }

    pub fn execute_with_textures(
        &mut self,
        graph: &RenderGraph,
        frame_providers: &HashMap<String, Arc<dyn FrameProvider>>,
        frame_idx: u64,
        exec_idx: usize,
        readback: bool,
    ) -> Result<(Option<Vec<u8>>, Arc<wgpu::Texture>, Option<Arc<wgpu::Texture>>)> {
        // Keep the frame lease alive through the readback: that staging buffer
        // is incremental GPU memory too, and the estimate includes it.
        let (output_texture, before_texture, _lease) = self
            .execute_to_textures_with_lease(
                graph,
                frame_providers,
                frame_idx,
                exec_idx,
                readback,
            )?;

        let rgba = if readback {
            let t_readback = std::time::Instant::now();
            let data = self.readback_output_working(&output_texture, graph, frame_idx)?;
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
        let (output_texture, _before, _lease) = self.execute_to_textures_with_lease(
            graph,
            frame_providers,
            frame_idx,
            exec_idx,
            true,
        )?;

        // Presentation span: GPU→CPU readback of the composited frame. Timed
        // explicitly because it is the one cost every GPU frame pays that no
        // graph node owns — without this it hides inside the frame total.
        let t_readback = std::time::Instant::now();
        let rgba = self.readback_output_rgba8(&output_texture, graph, frame_idx)?;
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
                temporal_blend,
            } => {
                if temporal_blend.is_some() {
                    // Temporal blending is qualified only on the FP16 path;
                    // the RGBA8 profile routes temporal frames to the CPU
                    // compositor before graph execution. Never ignore it.
                    anyhow::bail!(
                        "RGBA8 GPU executor does not support temporal blend on media '{}'",
                        node_id
                    );
                }
                self.decode_and_upload(
                    node_id,
                    src,
                    provider_key,
                    *local_time_ms,
                    *width,
                    *height,
                    frame_providers,
                    frame_idx,
                )
            }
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
                dest_rect_a,
                dest_rect_b,
            } => self.render_transition(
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
                frame_idx,
                previous,
            ),

            RenderNode::Composite { node_id, layers } => {
                let bg = if node_id.starts_with("group_") {
                    [0.0, 0.0, 0.0, 0.0]
                } else {
                    graph.background_color
                };
                let tex = self.render_composite(
                    node_id,
                    layers,
                    previous,
                    graph.frame_width,
                    graph.frame_height,
                    frame_idx,
                    bg,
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
                // Clip mask feeds fs_composite (straight-alpha consumer).
                false,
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
