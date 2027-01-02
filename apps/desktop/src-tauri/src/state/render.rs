//! Domain module: render.rs

use crate::*;

impl AppState {
/// Still-path verdict over one frame's drained primary-fetch failures.
    ///
    /// Returns `Some(detail)` â€” and the still MUST fail â€” when a provider was
    /// present but its fetch failed (`DecodeError`/`SizeMismatch`): the pixels
    /// contain an unwritten (black) region for real media, and publishing
    /// them as valid is the silent-black symptom. Returns `None` when the
    /// frame is clean OR when the only failures are missing providers
    /// (offline media), which the skip list already reports and stills stay
    /// tolerant of. Pure so the policy is unit-testable without an AppState.
    pub(crate) fn hard_fetch_failure_detail(failures: &[FrameFetchFailure]) -> Option<String> {
        let hard: Vec<String> = failures
            .iter()
            .filter(|f| {
                matches!(
                    f.reason,
                    FrameFetchFailureReason::DecodeError | FrameFetchFailureReason::SizeMismatch
                )
            })
            .map(|f| {
                format!(
                    "clip={} node={} src={} t={:.2}ms {:?}",
                    f.clip_id, f.node_id, f.src, f.local_time_ms, f.reason
                )
            })
            .collect();
        if hard.is_empty() {
            None
        } else {
            Some(hard.join("; "))
        }
    }

    /// Identity stamped on every paused/on-demand still frame. Stills are a
    /// distinct context from live playback so the canvas can reject one from
    /// the other; generation/revision are this render's own epochs.
    fn still_publish_identity(
        &self,
        generation: u64,
        revision: u64,
        frame_index: u64,
        time_ms: f64,
    ) -> preview_identity::FramePublishIdentity {
        preview_identity::FramePublishIdentity {
            kind: preview_identity::PreviewContextKind::PausedStill,
            context_id: self.native_program_context_id,
            generation,
            revision,
            frame_index,
            timestamp_us: (time_ms * 1000.0).round() as i64,
        }
    }

    /// Phase 5: register the composition identity sidecar entry for a frame
    /// just published. The structure is derived from the snapshot's required
    /// media sources (every visible dependency), never from one provider_key.
    /// Trims/mapping ids are not carried by the ORPV v2 wire header, so those
    /// fields use the provider identity as a stable mapping tag; a candidate
    /// must still match every dependency's source position to be current.
    fn build_composition_identity(
        &self,
        snapshot: &preview_pipeline::RenderSnapshot,
        identity: &preview_identity::FramePublishIdentity,
        time_ms: f64,
    ) -> crate::monitor_presentation::CompositionIdentity {
        use crate::monitor_presentation::*;
        let sequence = self.frame_stream.last_sequence();
        let structure: Vec<CompositionStructureEntry> = snapshot.required_sources.iter()
            .enumerate()
            .map(|(i, key)| CompositionStructureEntry {
                clip_id: key.clone(),
                provider_key: key.clone(),
                trim_from_us: 0,
                trim_to_us: 0,
                source_mapping_id: format!("{key}#{i}"),
            })
            .collect();
        let positions: Vec<DependencyPosition> = structure.iter().enumerate()
            .map(|(i, _)| DependencyPosition {
                structure_index: i,
                source_media_us: (time_ms * 1000.0).round() as i64,
                frame_index: -1, // no genuine source frame id on the wire
            })
            .collect();
        let composition = CompositionIdentity {
            kind: identity.kind.as_u32(),
            context_id: identity.context_id,
            generation: identity.generation,
            revision: identity.revision,
            frame_index: identity.frame_index,
            timestamp_us: identity.timestamp_us,
            sequence,
            structure,
            frame_position: EvaluatedFramePosition { per_dependency: positions },
        };
        composition
    }

    /// Phase 5: gate a completed still frame on the two-layer identity contract
    /// BEFORE it can be marked as a valid current presentation. Fails closed.
    fn accept_presented_still(
        &self,
        snapshot: &preview_pipeline::RenderSnapshot,
        published: &preview_identity::FramePublishIdentity,
        time_ms: f64,
        sequence: u64,
        present_ready_at: std::time::Instant,
    ) {
        use crate::monitor_presentation::*;
        let mut candidate = self.build_composition_identity(snapshot, published, time_ms);
        candidate.sequence = sequence;
        let structure = candidate.structure.clone();
        let expected = CompositionRequestIdentity {
            kind: candidate.kind,
            context_id: candidate.context_id,
            generation: candidate.generation,
            revision: candidate.revision,
            structure,
            requested_positions: candidate.frame_position.clone(),
            requested_project_timeline_us: published.timestamp_us,
            sequence_at_decision: sequence,
        };
        let matches = composition_matches(&expected, &candidate, source_position_tolerance_us(25.0, 0));
        let first = self.monitor_state.counters().first_frame_accepted == 0;
        let state = self.monitor_state.snapshot();
        // P0: real timing on the on-demand path too. The age is the monotonic
        // time from frame-ready to this acceptance; deadline/grace come from
        // the exact rational frame rate; audio master/drift are the same
        // measured values the live path reads. A synchronous still has no
        // newer RING frame pending, so `newer_available` is factually false.
        let age_us = present_ready_at.elapsed().as_micros() as i64;
        let rate = octavius_core::selectors::select_frame_rate(&snapshot.project);
        let deadline_us = preview_pipeline::frame_deadline_rate(rate).as_micros() as i64;
        let grace_us = deadline_us.saturating_mul(4);
        let audio_master = self.audio_clock_master.load(Ordering::Relaxed);
        let drift_us = self.av_drift_us.load(Ordering::Relaxed);
        let coverage_us = deadline_us.saturating_sub(age_us);
        let decision = decide(&state, Some(&expected), &candidate,
            age_us, deadline_us, grace_us, audio_master, drift_us, false,
            coverage_us, matches);
        if matches && matches!(decision, PresentationDecision::Present | PresentationDecision::PresentLate) {
            self.note_composition_accepted(candidate, true);
        } else {
            self.presentation_sidecar.note_frame_rejected();
        }
        self.note_presentation_decision(decision, first);
    }


    /// Snapshot every reporting provider's cumulative stall counters.
    /// The still path captures this before a render and diffs it after
    /// ([`Self::stall_delta_detail`]), so one `done` line attributes its
    /// OWN decode time instead of showing process-lifetime totals.
    pub(crate) fn stall_snapshot(
        providers: &std::collections::HashMap<
            String,
            std::sync::Arc<dyn ner_decoder::FrameProvider>,
        >,
    ) -> Vec<(String, ner_decoder::DecodeStallSummary)> {
        providers
            .iter()
            .filter_map(|(src, provider)| {
                provider
                    .stall_summary()
                    .map(|summary| (src.clone(), summary))
            })
            .collect()
    }

    /// Per-request decode-stall attribution: diff two
    /// [`Self::stall_snapshot`] captures and describe what THIS request's
    /// decode time was spent on â€” cache hits (healthy), respawns (stream
    /// coverage), timeouts (starvation), fallbacks (one-shot decode), plus
    /// spawn/kill/wait/max wall times. Only providers touched by this
    /// request appear. `None` when nothing measurable happened (images,
    /// fully cached, or no streaming leg). Pure so the attribution is
    /// unit-testable without providers.
    pub(crate) fn stall_delta_detail(
        before: &[(String, ner_decoder::DecodeStallSummary)],
        after: &[(String, ner_decoder::DecodeStallSummary)],
    ) -> Option<String> {
        let ms = |us: u64| us / 1000;
        let parts: Vec<String> = after
            .iter()
            .filter_map(|(src, cur)| {
                let prev = before
                    .iter()
                    .find(|(s, _)| s == src)
                    .map(|(_, summary)| summary);
                let d = |get: fn(&ner_decoder::DecodeStallSummary) -> u64| {
                    get(cur).saturating_sub(prev.map(get).unwrap_or(0))
                };
                let calls = d(|s| s.calls);
                if calls == 0 {
                    return None;
                }
                Some(format!(
                    "{src}:calls={calls} hits={} covered={} respawns={} timeouts={} fallbacks={} tailskips={} spawn={}ms kill={}ms wait={}ms max={}ms",
                    d(|s| s.cache_hits),
                    d(|s| s.covered),
                    d(|s| s.respawns),
                    d(|s| s.timeouts),
                    d(|s| s.fallbacks),
                    d(|s| s.tail_skips),
                    ms(d(|s| s.spawn_us)),
                    ms(d(|s| s.kill_us)),
                    ms(d(|s| s.wait_us)),
                    ms(cur.max_total_us),
                ))
            })
            .collect();
        if parts.is_empty() {
            None
        } else {
            Some(parts.join(" | "))
        }
    }

    /// Render one program-monitor frame at `time_ms` to a base64 PNG.
    ///
    /// Shares the live render worker's [`RenderSnapshot`] (same providers, same
    /// font store, same revision) instead of opening a second provider set, so
    /// a paused one-shot request and live playback can never contend on two
    /// decoder states for the same source.
    ///
    /// SUPERSESSION: the current render generation and snapshot revision are
    /// captured up front; a Play / pause / seek / edit that lands mid-render
    /// makes this request obsolete and it returns `Err` instead of pixels, so
    /// the caller publishes nothing stale. The `Err` string is matched by the
    /// UI scrubber (`SUPERSEDED_RENDER_MESSAGE`), which treats it as benign.
    ///
    /// `width`/`height` of `0` mean "use the active preview configuration",
    /// matching the streamed render loop rather than emitting a full-canvas
    /// on-demand image.
    ///
    /// BLOCKING CONTRACT: this body blocks (ffmpeg, font I/O, rasterize). It
    /// must only run inside `spawn_blocking` ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€šÃ‚Â see `octavius_render_frame`.
    /// It never runs on the Tauri IPC thread directly.
    ///
    /// The returned body carries **no** `data:` prefix; the UI adds it. Both
    /// facts are pinned by tests, because a prefix on both sides paints nothing.
    ///
    /// `req_id`/`reason` come from the UI scrubber (`[PV] req=`) and are echoed
    /// in every log line so one frame can be followed across the IPC boundary.
    /// `None` = an older caller or test that predates correlation.
    #[allow(dead_code)]
    pub(crate) fn render_frame_png(
        &self,
        time_ms: f64,
        width: u32,
        height: u32,
        req_id: Option<u64>,
        reason: Option<&str>,
    ) -> Result<RenderedFrameView, String> {
        self.render_frame_with_app(None, time_ms, width, height, req_id, reason, None)
    }

    pub(crate) fn render_frame_with_app(
        &self,
        _app_handle: Option<&tauri::AppHandle>,
        time_ms: f64,
        width: u32,
        height: u32,
        req_id: Option<u64>,
        reason: Option<&str>,
        still_quality: Option<&str>,
    ) -> Result<RenderedFrameView, String> {
        self.render_frame_with_cancel(
            _app_handle,
            time_ms,
            width,
            height,
            req_id,
            reason,
            still_quality,
            None,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_frame_with_cancel(
        &self,
        // Kept for API compatibility with callers that hold an AppHandle;
        // the SharedBuffer handoff it supported is retired (no consumer in
        // the current UI), so the pre-attach still always goes PNG.
        _app_handle: Option<&tauri::AppHandle>,
        time_ms: f64,
        width: u32,
        height: u32,
        req_id: Option<u64>,
        reason: Option<&str>,
        still_quality: Option<&str>,
        job_cancel: Option<&crate::state::render_scheduler::RenderCancelToken>,
        // T1: identity allocated by `begin_still_request` before the scheduler
        // admitted this job. `Some` means the generation was already advanced
        // for this request and must NOT be bumped here (that bumped-then-
        // cancelled the job itself). `None` is the synchronous test/legacy
        // path, which keeps the self-contained allocation below.
        epoch: Option<StillEpoch>,
    ) -> Result<RenderedFrameView, String> {
        // Scheduled stills share the live presentation budget. Waiting occurs
        // only on the bounded blocking worker, and supersession interrupts it.
        // Legacy synchronous callers fail promptly when the budget is full.
        let admission_started = std::time::Instant::now();
        let _preview_permit = loop {
            if job_cancel.is_some_and(|c| c.is_cancelled())
                || epoch.as_ref().is_some_and(|e| e.cancel.load(Ordering::Acquire))
            {
                return Err(RENDER_SUPERSEDED_MESSAGE.to_string());
            }
            if let Some(permit) = self.preview_gpu_budget.lock().try_acquire(&self.shared_gpu_device) {
                break permit;
            }
            if epoch.is_none() || admission_started.elapsed() >= std::time::Duration::from_secs(45) {
                return Err("RENDER_OVERLOADED: preview GPU budget exhausted".to_string());
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        };
        use crate::state::render_scheduler::CancelCheckpoint;
        let private_cancel = epoch.as_ref().filter(|e| e.private_project_epoch.is_some())
            .map(|e| e.cancel.clone());
        let check_cancel = |cp: CancelCheckpoint| -> Result<(), String> {
            if job_cancel.is_some_and(|c| c.is_cancelled())
                || private_cancel.as_ref().is_some_and(|c| c.load(Ordering::Acquire)) {
                crate::preview_production_diag::event("cancel_checkpoint", || serde_json::json!({
                    "parent_render_request_id":req_id, "checkpoint":format!("{cp:?}"),
                    "scheduler_cancelled":job_cancel.is_some_and(|c| c.is_cancelled()),
                    "private_cancelled":private_cancel.as_ref().is_some_and(|c| c.load(Ordering::Acquire))
                }));
                self.render_scheduler.note_checkpoint_cancel(cp);
                return Err(RENDER_SUPERSEDED_MESSAGE.to_string());
            }
            Ok(())
        };
        let req = ReqLog::new(req_id, reason);
        let (width, height) = if width == 0 || height == 0 {
            let config = self.preview.lock();
            (config.width, config.height)
        } else {
            PreviewConfig::clamp_dimensions(width, height)
        };
        let transport_still = reason == Some("transport");
        let private_project_epoch = epoch.as_ref().and_then(|e| e.private_project_epoch);
        let (generation, revision, cancel) = match epoch {
            Some(epoch) => (epoch.generation, epoch.revision, epoch.cancel),
            None => {
                // A delayed Pause IPC must not invalidate the preroll of the Play
                // gesture that followed it, or replace a newer paused position.
                let _transition = self.transport_gate.lock();
                if transport_still {
                    let transport = self.playback.lock().transport;
                    if transport.playing
                        || self.playback_preroll.lock().is_some()
                        || (transport.playhead_ms - time_ms).abs() > 0.5
                    {
                        return Err(RENDER_SUPERSEDED_MESSAGE.to_string());
                    }
                }
                self.bump_still_generation();
                self.cancel_still_render();
                (
                    self.preview_generation.load(Ordering::Acquire),
                    self.preview_snapshot.revision(),
                    self.cancel_flag_for_still(),
                )
            }
        };
        crate::preview_production_diag::event("render_begin", || serde_json::json!({
            "request_id":req_id,"generation":generation,"revision":revision,
            "timeline_ms":time_ms,"reason":reason
        }));
        // Export inspection is independent of program seeks and playback generations.
        // It still belongs to one project lifetime and one content revision.
        let output_is_current = || match private_project_epoch {
            Some(epoch) => self.store.lock().epoch() == epoch
                && self.preview_snapshot.revision() == revision,
            None => self.render_output_is_current(generation, revision),
        };
        // Reason-derived quality base (the full display-need ladder runs after
        // the snapshot build): gesture intermediates render Half, everything
        // else Full. Logged here so even superseded renders show which path
        // they were on.
        let interactive = matches!(reason, Some("drag"));
        // PHASE 1 (startup readiness): the hydration emits a `reason=revision`
        // still immediately after attach. At Full quality that first still
        // rasterized the whole 3840x2160 source (measured 75 ms / 33 MB).
        // Serve just that first revision at the preview-resolution "attach"
        // raster; later revisions and every seek/manual/transport still keep
        // the Full base, so full-quality paused inspection is preserved.
        let provisional_initial =
            reason == Some("revision") && self.initial_still_pending.swap(false, Ordering::AcqRel);
        let raster_reason = if provisional_initial { Some("attach") } else { reason };
        // Inspection and interactive editor overlays need encoded pixels.
        // Program presentation uses the native swapchain.
        let force_png = matches!(reason, Some("snapshot") | Some("export") | Some("export-workspace-preview") | Some("editor-overlay-preview"));
        let wants_cpu_pixels = force_png;
        tracing::info!(
            target: "native_preview",
            "[NATIVE-PREVIEW][RENDER] {} request t={time_ms}ms out={width}x{height} gen={generation} rev={revision} qbase={} want_cpu={wants_cpu_pixels}",
            req.tag(),
            if interactive { "half" } else { "full" },
        );
        check_cancel(CancelCheckpoint::PreSnapshot)?;
        // WP4.2: one absolute deadline bounds snapshot rebuild + every
        // dependency decode for this render. Ticket waits clamp to the
        // remaining slice; the budget is never multiplied per media node.
        let render_deadline = std::time::Instant::now()
            + super::still_acquisition_types::STILL_RENDER_BUDGET;
        let snapshot_budget = render_deadline
            .saturating_duration_since(std::time::Instant::now())
            .min(preview_pipeline::SNAPSHOT_BUDGET);
        let snapshot_t0 = std::time::Instant::now();
        let snapshot = ensure_snapshot_with_budget(self, snapshot_budget).ok_or_else(|| {
            "preview snapshot unavailable: no render state has been built yet".to_string()
        })?;
        if snapshot.project_epoch != self.store.lock().epoch() {
            return Err(RENDER_SUPERSEDED_MESSAGE.to_string());
        }
        let snapshot_us = snapshot_t0.elapsed().as_micros() as u64;
        crate::preview_production_diag::event("snapshot_ready", || serde_json::json!({
            "request_id":req_id,"generation":generation,"revision":revision,"snapshot_us":snapshot_us,
            "project_epoch":snapshot.project_epoch.to_string(),
            "time_ms":time_ms,"snapshot_revision":snapshot.revision,"complete":snapshot.complete,
            "project_clip_count":snapshot.project.clips.len(),"state_clip_count":snapshot.state.clips.len(),
            "project_active":snapshot.project.clips.values()
                .filter(|c| c.display.from <= time_ms && time_ms < c.display.to).take(16)
                .map(|c| serde_json::json!({"id":c.id,"track":c.track_id,"from":c.display.from,"to":c.display.to}))
                .collect::<Vec<_>>(),
            "state_active":snapshot.state.clips.iter()
                .filter(|c| c.display.from <= time_ms && time_ms < c.display.to).take(16)
                .map(|c| serde_json::json!({"id":c.id,"track":c.track_id,"from":c.display.from,"to":c.display.to}))
                .collect::<Vec<_>>()
        }));
        // Phase 5: invalidate retained pixels when the expected composition
        // structure changes (clip transition, asset replacement, relink or a
        // relevant revision) — no explicit asset-replacement command needed.
        if private_project_epoch.is_none() {
            use crate::monitor_presentation::CompositionStructureEntry;
            let structure: Vec<CompositionStructureEntry> = snapshot.required_sources.iter()
                .enumerate()
                .map(|(i, key)| CompositionStructureEntry {
                    clip_id: key.clone(), provider_key: key.clone(),
                    trim_from_us: 0, trim_to_us: 0,
                    source_mapping_id: format!("{key}#{i}"),
                })
                .collect();
            self.note_expected_structure(&structure);
        }
        // Interactive stills warm the decoder at the monitor resolution so
        // starting playback can reuse that stream with a small RGBA pipe.
        let (decode_width, decode_height) = if force_png && reason != Some("editor-overlay-preview") {
            octavius_core::selectors::select_canvas(&snapshot.project)
        } else {
            (width, height)
        };
        // Same contract as the live path: an explicit two-axis output box,
        // still bounded by the CURRENT measured capability edge (1920). This
        // P0 change makes the geometry exact; it does not raise the cap.
        const STILL_MAX_DECODE_EDGE: u32 = 1920;
        // WP2.2: still geometry is STILL-SCOPED. It is carried by the
        // wrappers below into each provider's dedicated still field; the
        // shared providers' live decode configuration (and the cache config
        // for future opens) is NOT mutated by a still request, so live
        // playback windows/memos are never invalidated by paused renders.
        let decode_config = ner_decoder::PreviewDecodeConfig::with_output_box_limited(
            decode_width,
            decode_height,
            STILL_MAX_DECODE_EDGE,
        );
        check_cancel(CancelCheckpoint::PreRaster)?;
        if !output_is_current() {
            tracing::info!(
                target: "native_preview",
                "[NATIVE-PREVIEW][RENDER] {} superseded pre-render (generation moved during snapshot build)",
                req.tag(),
            );
            return Err(RENDER_SUPERSEDED_MESSAGE.to_string());
        }
        // CACHE FAST PATH (channel B, THE SAME resolver rule as live
        // playback): a validated cached segment covering this frame at the
        // requested size serves the still directly â€” the evaluator, the
        // providers and the effects graph are never touched. Missing,
        // disabled, stale-keyed or size-mismatched mean LIVE, never a best
        // guess: the cache is a second frame source beside the live path.
        let frame_index = {
            octavius_core::selectors::select_frame_rate(&snapshot.project)
                .frame_at_ms(time_ms.max(0.0))
        };
        if let Some(cached) = preview_render::still::cached_still_for(self, frame_index, width, height).filter(|_| force_png) {
            let cache_ready_at = std::time::Instant::now();
            tracing::info!(
                target: "preview_render",
                "[NATIVE-PREVIEW][RENDER] {} CACHE t={time_ms}ms out={width}x{height} frame={frame_index} rev={revision}",
                req.tag(),
            );
            check_cancel(CancelCheckpoint::PrePublish)?;
            if !output_is_current() { return Err(RENDER_SUPERSEDED_MESSAGE.to_string()); }
            let png_t0 = std::time::Instant::now();
            let png = encode_rgba_to_png(&cached.rgba, cached.width, cached.height)
                .map_err(|e| format!("{e:#}"))?;
            check_cancel(CancelCheckpoint::PrePublish)?;
            if !output_is_current() { return Err(RENDER_SUPERSEDED_MESSAGE.to_string()); }
            tracing::debug!(
                target: "preview_render",
                png_us = png_t0.elapsed().as_micros() as u64,
                "cache-still png encoded"
            );
            return Ok(RenderedFrameView {
                native_presented: false,
                width: cached.width,
                height: cached.height,
                png_base64: base64::engine::general_purpose::STANDARD.encode(&png),
                // The pixels are complete by contract; a skip list belongs
                // to a live render.
                skipped_sources: Vec::new(),
                revision,
            });
        }
        // Decode-stall baseline: cumulative provider counters captured here
        // are diffed after the render, so the `done` line attributes THIS
        // request's decode time (respawns/timeouts/fallbacks/cache) instead
        // of showing an opaque `decode=` total.
        let stall_before = Self::stall_snapshot(&snapshot.providers);
        // Interactive quality: throttled gesture intermediates (reason "drag")
        // render through the same display-need ladder as the live worker with
        // a Half-based cap â€” a full-canvas still can never track a slider,
        // while a contained-raster one completes inside the throttle window.
        // v13 Phase 2: the base is the contained DELIVERED geometry, not Full;
        // the stale MIN_RASTER_SCALE floor is gone from the still path. The
        // explicit `InspectRaster` quality opts back into a full-canvas raster.
        // Export is untouched (separate 1.0 call site).
        let (canvas_w, canvas_h) = select_canvas(&snapshot.project);
        let raster_scale = still_raster_scale(
            StillQuality::from_ipc(still_quality),
            raster_reason,
            width,
            height,
            canvas_w,
            canvas_h,
        );
        // Decode resolution is carried by the typed PreviewDecodeConfig
        // applied to this snapshot's providers below (Full edge for stills).
        // No process-global environment state is written here.
        let output = {
            let mut paused_ctx = if private_project_epoch.is_some() {
                self.export_preview_context.lock()
            } else {
                self.paused_preview_context.lock()
            };
            check_cancel(CancelCheckpoint::PreRaster)?;
            if private_project_epoch.is_some() {
                let profile = self.preview.lock().rendering_profile;
                paused_ctx.set_rendering_profile(profile);
            }
            // Same matte resolution as live playback and export: a scrub or
            // seek frame must show the staged matte, not a geometry stand-in
            // (or, with nothing staged, fail loudly the way the mask's
            // `missingMatte` policy says it should).
            paused_ctx.set_matte_provider(self.preview_matte_provider());
            // GPU-no-readback would be right for the attached zero-copy path,
            // but this request ends in the encoder or in a failed host:
            // produce CPU pixels instead of an empty RGBA. Restore the
            // context's flag afterwards so later attached stills stay
            // zero-readback.
            let previous_readback = paused_ctx.is_readback_enabled();
            paused_ctx.set_readback_enabled(wants_cpu_pixels);
            // The still's own token is passed to the cancellable renderer. It
            // is deliberately NOT injected into the snapshot's shared
            // providers: those same providers serve live playback, and a still
            // cancellation must never abort a live decode wait.
            // Render first, restore the zero-readback flag, THEN decide on
            // the result â€” an error here must not strand the context with
            // readback permanently enabled.
            // PREVIEW_FIX 2.5: paused stills reuse the dedicated paused-preview
            // context (evaluator/renderer setup survives across requests).
            // Never the live worker's context â€” stills must not inherit or
            // retain worker render state.
            // Phase 4: wrap the shared providers so a still never blocks on
            // the shared streaming decoder. The wrapper keeps `try_get_frame_for`
            // a pure non-blocking peek; a miss is served by the bounded
            // single-flight executor through a PRIVATE cancellable provider.
            // All dependencies of this render share one epoch (generation,
            // revision, request id) so they cannot supersede each other.
            let still_request_id = self.still_request_seq.fetch_add(1, Ordering::AcqRel);
            let still_quality = StillQuality::from_ipc(still_quality);
            let wrapped: std::collections::HashMap<String, std::sync::Arc<dyn ner_decoder::FrameProvider>> = snapshot
                .providers
                .iter()
                .map(|(key, provider)| {
                    let w = StillAcquiringProvider::new(
                        provider.clone(),
                        self.still_executor.clone(),
                        key.clone(),
                        generation,
                        revision,
                        still_request_id,
                        still_quality,
                        Arc::clone(&cancel),
                        decode_config,
                        Some(render_deadline),
                        job_cancel.map(|c| c.arc()),
                    ).with_parent_render_request_id(req_id);
                    (key.clone(), std::sync::Arc::new(w) as std::sync::Arc<dyn ner_decoder::FrameProvider>)
                })
                .collect();
            let still_snapshot = preview_pipeline::RenderSnapshot {
                project_epoch: snapshot.project_epoch,
                revision: snapshot.revision,
                complete: snapshot.complete,
                project: Arc::clone(&snapshot.project),
                state: Arc::clone(&snapshot.state),
                required_sources: snapshot.required_sources.clone(),
                providers: Arc::new(wrapped),
                font_store: Arc::clone(&snapshot.font_store),
                font_key: snapshot.font_key.clone(),
            };
            let raster_started = std::time::Instant::now();
            let render_result = preview_pipeline::render_frame_cancellable(
                &mut *paused_ctx,
                &still_snapshot,
                time_ms,
                width,
                height,
                select_fps(&snapshot.project).clamp(1.0, 120.0),
                octavius_core::selectors::select_frame_rate(&snapshot.project),
                &cancel,
                raster_scale,
            );
            crate::preview_production_diag::event("raster_complete", || serde_json::json!({
                "request_id":req_id,"generation":generation,"revision":revision,
                "project_epoch":snapshot.project_epoch.to_string(),
                "elapsed_us":raster_started.elapsed().as_micros() as u64,
                "success":render_result.is_ok(),
                "scene_timing":render_result.as_ref().ok().and_then(|r| r.as_ref())
                    .map(|(_, t)| crate::preview_production_diag::scene_timing(t))
            }));
            // Drain the frame's primary-fetch failures BEFORE releasing the
            // context: a provider-present fetch failure leaves unwritten
            // (black) pixels for real media, and publishing those as a valid
            // frame is the silent-black symptom. Fail loudly with clip +
            // source + timestamp so the UI keeps its last frame and surfaces
            // the error; the next request recovers. Missing providers
            // (offline media) stay tolerant â€” the skip list reports them.
            let fetch_failures = paused_ctx.take_fetch_failures();
            if !fetch_failures.is_empty() {
                crate::preview_production_diag::event("fetch_failures", || serde_json::json!({
                    "request_id":req_id,"generation":generation,"revision":revision,
                    "failures":fetch_failures.iter().map(|f| serde_json::json!({
                        "clip_id":f.clip_id,"node_id":f.node_id,"source_ms":f.local_time_ms,
                        "reason":format!("{:?}", f.reason)
                    })).collect::<Vec<_>>()
                }));
            }
            paused_ctx.set_readback_enabled(previous_readback);
            drop(paused_ctx);
            let render_result = complete_raster_if_current(render_result, || {
                check_cancel(CancelCheckpoint::PostRaster)
            })?;
            let output = render_result.map_err(|e| {
                if private_project_epoch.is_none() {
                    let _gate = self.native_presentation_gate.lock();
                    if output_is_current() { crate::preview_surface::clear_unavailable(self); }
                }
                tracing::warn!(
                    target: "native_preview",
                    "[NATIVE-PREVIEW][RENDER] {} render FAILED: {e:#}",
                    req.tag(),
                );
                format!("{e:#}")
            })?;
            if let Some(detail) = Self::hard_fetch_failure_detail(&fetch_failures) {
                if private_project_epoch.is_none() {
                    let _gate = self.native_presentation_gate.lock();
                    if output_is_current() { crate::preview_surface::clear_unavailable(self); }
                }
                tracing::warn!(
                    target: "native_preview",
                    "[NATIVE-PREVIEW][RENDER] {} fetch FAILED: {detail}",
                    req.tag(),
                );
                return Err(format!("preview frame fetch failed: {detail}"));
            }
            output
        };
        let Some((rendered, timing)) = output else {
            tracing::info!(
                target: "native_preview",
                "[NATIVE-PREVIEW][RENDER] {} superseded mid-render (cancel flag observed)",
                req.tag(),
            );
            return Err(RENDER_SUPERSEDED_MESSAGE.to_string());
        };
        // Monotonic ready stamp for the presentation decision: the on-demand
        // frame's age is measured from here to its acceptance, not invented.
        let still_ready_at = std::time::Instant::now();
        self.perf
            .record_timing(&timing.with_snapshot_us(snapshot_us));
        check_cancel(CancelCheckpoint::PreRaster)?;
        if !output_is_current() {
            tracing::info!(
                target: "native_preview",
                "[NATIVE-PREVIEW][RENDER] {} superseded post-render (generation moved during raster)",
                req.tag(),
            );
            return Err(RENDER_SUPERSEDED_MESSAGE.to_string());
        }

        let skipped = preview_pipeline::collect_skipped(&snapshot, time_ms);
        let stall_after = Self::stall_snapshot(&snapshot.providers);
        let stall_detail = Self::stall_delta_detail(&stall_before, &stall_after);

        if !force_png {
            let _presentation = self.native_presentation_gate.lock();
            check_cancel(CancelCheckpoint::PrePublish)?;
            if !output_is_current() {
                return Err(RENDER_SUPERSEDED_MESSAGE.to_string());
            }
            // Fence the physical present against Store::replace_project.
            // The store lock is released before tracing or updating caches.
            let store = self.store.lock();
            if snapshot.project_epoch != store.epoch() {
                return Err(RENDER_SUPERSEDED_MESSAGE.to_string());
            }
            let published = self.still_publish_identity(generation, revision, frame_index, time_ms);
            let present_started = std::time::Instant::now();
            let present_result = crate::preview_surface::present(self, &rendered);
            drop(store);
            crate::preview_production_diag::event("still_present", || serde_json::json!({
                "request_id":req_id,"generation":generation,"revision":revision,
                "project_epoch":snapshot.project_epoch.to_string(),
                "frame_index":frame_index,"timeline_ms":time_ms,
                "elapsed_us":present_started.elapsed().as_micros() as u64,
                "outcome":format!("{present_result:?}")
            }));
            match present_result? {
                ner_gpu::PresentResult::Presented => {
                    let sequence = self.native_presentation_sequence.fetch_add(1, Ordering::AcqRel) + 1;
                    crate::preview_surface::trace_frame(self, &rendered, published,
                        crate::preview_surface::source_fingerprint(&snapshot.required_sources),
                        sequence, "presented");
                    self.preview_tap.tap_native_still(&rendered, &published, sequence);
                    self.accept_presented_still(&snapshot, &published, time_ms, sequence, still_ready_at);
                    return Ok(RenderedFrameView {
                        native_presented: true,
                        width: rendered.width,
                        height: rendered.height,
                        png_base64: String::new(),
                        skipped_sources: skipped,
                        revision,
                    });
                }
                _ => return Err("NATIVE_PREVIEW_NOT_PRESENTED".into()),
            }
        }
        check_cancel(CancelCheckpoint::PrePublish)?;
        let png_t0 = std::time::Instant::now();
        let png =
            encode_rgba_to_png(&rendered.rgba, rendered.width, rendered.height).map_err(|e| {
                tracing::warn!(
                    target: "native_preview",
                    "[NATIVE-PREVIEW][RENDER] {} png-encode FAILED {}x{}: {e:#}",
                    req.tag(),
                    rendered.width,
                    rendered.height,
                );
                format!("{e:#}")
            })?;
        let png_us = png_t0.elapsed().as_micros() as u64;
        let png_kb = png.len() / 1024;
        check_cancel(CancelCheckpoint::PreRaster)?;
        if !output_is_current() {
            tracing::info!(
                target: "native_preview",
                "[NATIVE-PREVIEW][RENDER] {} superseded pre-encode (generation moved during raster)",
                req.tag(),
            );
            return Err(RENDER_SUPERSEDED_MESSAGE.to_string());
        }
        // Black-frame signal: the evaluator marked non-audio clips visible at
        // this playhead but no clip reached a compositing branch, so the
        // delivered PNG is background (usually black). Correlate with the
        // `fetch FAILED` / `[DECODE]` lines above for the stage that lost it;
        // `visible=0` here instead means a genuine gap (or an evaluation
        // miss â€” check `[EVAL_DATA]` for that frame).
        let (evaluated, visible, rendered_clips) = timing.clip_coverage();
        if visible > 0 && rendered_clips == 0 {
            tracing::warn!(
                target: "native_preview",
                "[NATIVE-PREVIEW][RENDER] {} BLACK-FRAME t={:.2}ms evaluated={} visible={} rendered=0 png={png_kb}KB skipped={} {skipped:?}",
                req.tag(),
                time_ms,
                evaluated,
                visible,
                skipped.len(),
            );
        }
        // Into the shared performance ring: the on-demand (scrub / seek)
        // frame's stage breakdown, with the PNG encode attributed to its own
        // stage. The live worker records the same way, so the two paths are
        // comparable.
        preview_perf::record_sample(
            &preview_diag::Correlation::new(timing.frame_index(), 0, generation, revision, time_ms),
            &timing
                .with_snapshot_us(snapshot_us)
                .with_output_size(rendered.width, rendered.height),
            "png",
            png_us,
            true,
            false,
            preview_perf::DEFAULT_BUDGET_US,
        );
        tracing::info!(
            target: "native_preview",
            "[NATIVE-PREVIEW][RENDER] {} done frame=#{} {} png={png_kb}KB skipped={} {skipped:?}{}",
            req.tag(),
            timing.frame_index(),
            timing
                .with_snapshot_us(snapshot_us)
                .with_output_size(rendered.width, rendered.height)
                .stage_summary(png_us, "png"),
            skipped.len(),
            stall_detail
                .map(|detail| format!(" fetchstat=[{detail}]"))
                .unwrap_or_default(),
        );
        Ok(RenderedFrameView {
                native_presented: false,
            width: rendered.width,
            height: rendered.height,
            png_base64: base64::engine::general_purpose::STANDARD.encode(&png),
            // The SAME skip computation the streaming worker emits
            // (`collect_skipped`): required snapshot sources minus provided
            // ones, plus unrenderable in-range clips. The failure map alone
            // would omit sources that timed out before ever being attempted â€”
            // a frame missing such a clip with an empty skip list is the
            // false green this diagnostic exists to prevent.
            skipped_sources: skipped,
            revision,
        })
    }
}

/// Check supersession before interpreting a completed raster's provider errors.
/// A cancelled provider wait can otherwise be reported as a decode failure.
fn complete_raster_if_current<T>(
    result: T,
    check_cancel: impl FnOnce() -> Result<(), String>,
) -> Result<T, String> {
    check_cancel()?;
    Ok(result)
}

#[cfg(test)]
mod raster_completion_tests {
    use super::complete_raster_if_current;

    #[test]
    fn superseded_raster_does_not_report_a_provider_error() {
        let provider_result: Result<(), &str> = Err("stream wait cancelled");
        assert_eq!(
            complete_raster_if_current(provider_result, || Err("superseded".into())),
            Err("superseded".into())
        );
        assert_eq!(
            complete_raster_if_current(provider_result, || Ok(())),
            Ok(Err("stream wait cancelled"))
        );
    }
}

