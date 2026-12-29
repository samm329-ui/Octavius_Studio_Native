//! Media frame decoding, GPU texture uploading, and last-good frame LRU cache.

use super::*;

impl RenderGraphExecutor {
    pub(crate) fn decode_and_upload(
        &mut self,
        node_id: &str,
        src: &str,
        provider_key: &str,
        local_time_ms: f64,
        width: f32,
        height: f32,
        providers: &HashMap<String, Arc<dyn FrameProvider>>,
        frame_idx: u64,
    ) -> Result<Arc<wgpu::Texture>> {
        let w = width.max(1.0) as u32;
        let h = height.max(1.0) as u32;
        // Stable per-clip identity for the held (last-good) frame. The
        // graph's node ids are POSITIONAL, so they are NOT a valid hold key.
        let hold_key = media_hold_key(provider_key, node_id);

        // Stage 1: Provider lookup — hold last good frame on failure so
        // transition-window dead-zone seeks show real content, not black.
        //
        // Lookup is by the opaque `provider_key` (the decoder CURSOR identity);
        // `src` is the canonical file identity used for attribution. The `src`
        // fallback keeps unmigrated snapshots/tests working and is logged so an
        // incomplete migration is visible rather than silent.
        let provider = match providers.get(provider_key).or_else(|| {
            if provider_key != src {
                tracing::debug!(
                    target: "native_preview",
                    node = node_id,
                    src = src,
                    provider_key = provider_key,
                    "media-provider-key-miss (falling back to src lookup)",
                );
            }
            providers.get(src)
        }) {
            Some(p) => {
                if frame_idx == 0 || frame_idx % 60 == 0 {
                    tracing::info!(
                        "[MEDIA_DECODE] node={} src={} provider_found=true frame={}",
                        node_id,
                        src,
                        frame_idx,
                    );
                }
                p
            }
            None => {
                // Loud on every occurrence (was frame_idx==0 only — hid transition failures).
                if let Some(cached) = self.last_good_media_for(&hold_key) {
                    tracing::error!(
                        "[MEDIA_DECODE] node={} src={} frame={} provider_missing — holding last good frame ({}x{})",
                        node_id, src, frame_idx, cached.size().width, cached.size().height,
                    );
                    self.record_fetch_failure(
                        node_id,
                        src,
                        local_time_ms,
                        GpuFetchFailureReason::ProviderNotFound,
                    );
                    return Ok(cached);
                }
                let available: Vec<&str> = providers.keys().map(|k| k.as_str()).collect();
                tracing::error!(
                    "[MEDIA_DECODE] node={} src={} frame={} provider_found=false provider_count={} available={:?} fallback=create_blank_texture reason=provider_not_found",
                    node_id, src, frame_idx, providers.len(), available,
                );
                self.record_fetch_failure(
                    node_id,
                    src,
                    local_time_ms,
                    GpuFetchFailureReason::ProviderNotFound,
                );
                return self.create_blank_texture(w, h);
            }
        };

        // Stage 2: Decode result — hold last good on error, detect gray fallback.
        // Live non-blocking first: peek only, never wait on FFmpeg. A miss
        // holds last-good at the clip level and records an underrun; the
        // live worker additionally holds the full frame so a transition
        // never publishes a half-held blend. Stills use the blocking path.
        // A live hit flows into the SHARED Stage 3 upload below.
        //
        // The fetch is timed and slow fetches are logged with the worker
        // tick (Task 1): a live fetch that waited is the blocking-contract
        // violation this log exists to catch.
        let fetch_t0 = std::time::Instant::now();
        let live_tick = self.live_tick;
        let live_mode = self.live_nonblocking;
        let provider_us;
        let frame = if self.live_nonblocking {
            let provider_started = std::time::Instant::now();
            let fetched = provider.try_get_frame_for(provider_key, local_time_ms);
            provider_us = provider_started.elapsed().as_micros() as u64;
            match fetched {
                Some(f) => {
                    // The frame ARRIVED. It is either usable, or the provider
                    // handed back broken data — which is a genuine fault and
                    // must be reported as one. Frame validity is decided by
                    // TRANSPORT METADATA (dimensions + byte count) and by the
                    // producer's explicit synthetic flag, never by the pixel
                    // pattern: a legitimately flat frame is not a failure.
                    if let Some(problem) = ner_decoder::frame_payload_problem(&f) {
                        tracing::error!(
                            "[MEDIA_DECODE] node={} src={} frame={} local_ms={:.1} invalid frame payload: {}",
                            node_id, src, frame_idx, local_time_ms, problem,
                        );
                        self.record_fetch_failure(
                            node_id,
                            src,
                            local_time_ms,
                            GpuFetchFailureReason::InvalidFrame,
                        );
                        if let Some(cached) = self.last_good_media_for(&hold_key) {
                            return Ok(cached);
                        }
                        return Err(anyhow::anyhow!(
                            "[MEDIA_DECODE] node={} src={} frame={} invalid frame payload: {}",
                            node_id,
                            src,
                            frame_idx,
                            problem,
                        ));
                    }
                    if f.synthetic {
                        tracing::error!(
                            "[MEDIA_DECODE] node={} src={} frame={} local_ms={:.1} provider returned a synthetic placeholder",
                            node_id, src, frame_idx, local_time_ms,
                        );
                        self.record_fetch_failure(
                            node_id,
                            src,
                            local_time_ms,
                            GpuFetchFailureReason::InvalidFrame,
                        );
                        if let Some(cached) = self.last_good_media_for(&hold_key) {
                            return Ok(cached);
                        }
                        return Err(anyhow::anyhow!(
                            "[MEDIA_DECODE] node={} src={} frame={} provider returned a synthetic placeholder",
                            node_id, src, frame_idx,
                        ));
                    }
                    f
                }
                None => {
                    // NOT READY — the decoder has not produced this frame yet.
                    //
                    // This is a TIMING outcome, not a decoder fault: there is
                    // no evidence that the source is broken. It is counted as
                    // a live underrun, the held frame is replayed when there
                    // is one, and NO hard decode failure is recorded — the
                    // worker's underrun gate holds the last complete frame
                    // while the playback clock keeps moving.
                    //
                    // WHY the frame was missing — not just THAT it was.
                    let diagnostics = provider.stream_diagnostics();
                    let diag_summary = match &diagnostics {
                        Some(d) => format!(
                            "windows={} deferrals={} recycled={} restarts={} stall_respawns={} hits={} misses={} pushed={} consumed={} buf={}/{} hwm={} dropped_stale={} last_prod_pts={:?} last_cons_pts={:?} prod_age_ms={:?} cons_age_ms={:?} last_miss={}",
                            d.live_windows,
                            d.capacity_deferrals,
                            d.recycled_windows,
                            d.restarts,
                            d.stall_respawns,
                            d.try_hits,
                            d.try_misses,
                            d.frames_pushed,
                            d.frames_consumed,
                            d.buffer_depth,
                            d.buffer_capacity,
                            d.buffer_high_watermark,
                            d.dropped_stale,
                            d.last_produced_pts_ms,
                            d.last_consumed_pts_ms,
                            d.ms_since_last_produce,
                            d.ms_since_last_consume,
                            if d.last_miss_reason.is_empty() {
                                "-"
                            } else {
                                d.last_miss_reason.as_str()
                            }
                        ),
                        None => "provider=diagnostics-unavailable".to_string(),
                    };

                    // F6 — COLD-START BOUNDED FIRST-FRAME WAIT.
                    // A mid-stream miss holds the last good frame (the hold
                    // path above is correct and is NOT changed). A COLD decoder
                    // has nothing to hold: it blanks immediately and loses the
                    // race against a multi-hundred-ms first decode. Eligibility
                    // is PER-CLIP publication history, not the provider-global
                    // `frames_pushed` sum (which includes other clips' windows).
                    // The peeks stay NON-BLOCKING
                    // (`try_get_frame_for`) and each one returns immediately;
                    // no blocking `get_frame` is ever issued on the live path.
                    // The warm window NEVER blocks the render worker: one
                    // bounded classification window per clip. While it is open
                    // a cold miss returns the transparent placeholder at once
                    // and the next tick peeks again; the off-loop warmer is
                    // what actually primes the decoder. After the budget, the
                    // miss is a normal underrun. Peeking stays NON-BLOCKING
                    // (`try_get_frame_for`); no blocking `get_frame` is issued
                    // on the live path. (Runtime evidence: a blocking warm
                    // overshot its 500 ms budget to 2.06 s when the provider
                    // briefly held its window lock, stalling the worker.)
                    let never_produced = !self.cold_ever_published.contains(&hold_key);
                    let mut warming_open = false;
                    let mut warming_opened_now = false;
                    let mut warming_timed_out = false;
                    let mut warming_wait_us = 0u64;
                    if never_produced && !self.cold_first_frame_wait.is_zero() {
                        let (started, is_new) =
                            match self.cold_wait_started.entry(hold_key.clone()) {
                                std::collections::hash_map::Entry::Occupied(e) => {
                                    (*e.get(), false)
                                }
                                std::collections::hash_map::Entry::Vacant(e) => {
                                    (*e.insert(std::time::Instant::now()), true)
                                }
                            };
                        warming_wait_us = started.elapsed().as_micros() as u64;
                        warming_opened_now = is_new;
                        if started.elapsed() < self.cold_first_frame_wait {
                            warming_open = true;
                        } else {
                            warming_timed_out = true;
                        }
                    }

                    // Always a timing outcome, never a hard decode failure.
                    self.live_underruns += 1;
                    tracing::debug!(
                        target: "native_preview",
                        live_tick = live_tick,
                        node = node_id,
                        src = src,
                        provider_key = provider_key,
                        local_ms = local_time_ms,
                        frame = frame_idx,
                        fetch_us = fetch_t0.elapsed().as_micros() as u64,
                        "gpu.media-not-ready (holding last good, clock continues)",
                    );
                    if let Some(cached) = self.last_good_media_for(&hold_key) {
                        return Ok(cached);
                    }
                    // Nothing to hold and nothing to show. The placeholder is
                    // TRANSPARENT (not opaque black) so a composite that
                    // escapes the underrun gate degrades to "missing layer",
                    // never to a wrong black picture.
                    if warming_open {
                        if warming_opened_now {
                            tracing::info!(
                                target: "native_preview",
                                live_tick = live_tick,
                                node = node_id,
                                src = src,
                                provider_key = provider_key,
                                frame = frame_idx,
                                local_ms = local_time_ms,
                                "gpu.media-warming (cold start; worker stays free)",
                            );
                        }
                    } else if warming_timed_out {
                        // One line per clip, not one per tick after expiry.
                        if self.cold_warm_expired.insert(hold_key.clone()) {
                            tracing::info!(
                                target: "native_preview",
                                live_tick = live_tick,
                                node = node_id,
                                src = src,
                                provider_key = provider_key,
                                frame = frame_idx,
                                local_ms = local_time_ms,
                                waited_us = warming_wait_us,
                                diag = diag_summary.as_str(),
                                "gpu.media-warming-timeout (cold decoder produced no first frame in budget; layer left empty)",
                            );
                        }
                    } else {
                        tracing::warn!(
                            target: "native_preview",
                            live_tick = live_tick,
                            node = node_id,
                            src = src,
                            provider_key = provider_key,
                            frame = frame_idx,
                            local_ms = local_time_ms,
                            diag = diag_summary.as_str(),
                            "gpu.media-not-ready with no held frame; layer left empty (worker holds the last complete frame)",
                        );
                    }
                    return self.create_blank_texture(w, h);
                }
            }
        } else {
            let provider_started = std::time::Instant::now();
            let fetched = provider.get_frame(local_time_ms);
            provider_us = provider_started.elapsed().as_micros() as u64;
            match fetched {
                Ok(f) => {
                    // Metadata validation: the shape the transport promised must
                    // match the bytes it delivered. A synthetic placeholder is
                    // rejected explicitly (the producer says so) — neither check
                    // looks at the pixel values.
                    if let Some(problem) = ner_decoder::frame_payload_problem(&f) {
                        tracing::error!(
                        "[MEDIA_DECODE] node={} src={} frame={} local_ms={:.1} invalid frame payload: {} — holding last good frame",
                        node_id, src, frame_idx, local_time_ms, problem,
                    );
                        self.record_fetch_failure(
                            node_id,
                            src,
                            local_time_ms,
                            GpuFetchFailureReason::InvalidFrame,
                        );
                        if let Some(cached) = self.last_good_media_for(&hold_key) {
                            return Ok(cached);
                        }
                        return Err(anyhow::anyhow!(
                            "[MEDIA_DECODE] node={} src={} frame={} invalid frame payload: {}",
                            node_id,
                            src,
                            frame_idx,
                            problem,
                        ));
                    }
                    if f.synthetic {
                        tracing::error!(
                        "[MEDIA_DECODE] node={} src={} frame={} local_ms={:.1} provider returned a synthetic placeholder — holding last good frame",
                        node_id, src, frame_idx, local_time_ms,
                    );
                        self.record_fetch_failure(
                            node_id,
                            src,
                            local_time_ms,
                            GpuFetchFailureReason::InvalidFrame,
                        );
                        if let Some(cached) = self.last_good_media_for(&hold_key) {
                            return Ok(cached);
                        }
                        return Err(anyhow::anyhow!(
                        "[MEDIA_DECODE] node={} src={} frame={} provider returned a synthetic placeholder",
                        node_id, src, frame_idx,
                    ));
                    }
                    if frame_idx == 0 || frame_idx % 60 == 0 {
                        tracing::info!(
                            target: "native_preview",
                            live_tick = live_tick,
                            "[MEDIA_DECODE] node={} src={} frame={} decoded=true local_ms={:.1} {}x{} bytes={} live_mode={}",
                            node_id, src, frame_idx, local_time_ms, f.width, f.height, f.data.len(), live_mode,
                        );
                    }
                    f
                }
                Err(e) => {
                    let cancelled = ner_decoder::is_preview_cancel_error(&e);
                    let failure_reason = if cancelled {
                        GpuFetchFailureReason::Cancelled
                    } else {
                        GpuFetchFailureReason::DecodeFailed
                    };
                    if let Some(cached) = self.last_good_media_for(&hold_key) {
                        if cancelled {
                            tracing::debug!(
                                target: "native_preview",
                                node = node_id,
                                frame = frame_idx,
                                "GPU media request cancelled by a newer preview generation; holding last good frame",
                            );
                        } else {
                            tracing::error!(
                            "[MEDIA_DECODE] node={} src={} frame={} local_ms={:.1} decode_failed={:?} — holding last good frame",
                            node_id, src, frame_idx, local_time_ms, e,
                        );
                        }
                        self.record_fetch_failure(node_id, src, local_time_ms, failure_reason);
                        return Ok(cached);
                    }
                    if cancelled {
                        tracing::debug!(
                            target: "native_preview",
                            node = node_id,
                            frame = frame_idx,
                            "GPU media request cancelled by a newer preview generation; no frame published",
                        );
                    } else {
                        tracing::error!(
                        "[MEDIA_DECODE] node={} src={} frame={} local_ms={:.1} decoded=false error={:?} fallback=create_blank_texture reason=decode_failed",
                        node_id, src, frame_idx, local_time_ms, e,
                    );
                    }
                    self.record_fetch_failure(node_id, src, local_time_ms, failure_reason);
                    return self.create_blank_texture(w, h);
                }
            }
        };
        let format_started = std::time::Instant::now();
        let frame = ner_decoder::video_frame_for_renderer(frame, &provider.decoded_color())?;
        let format_us = format_started.elapsed().as_micros() as u64;
        // Slow-fetch attribution (Task 1): a live fetch that waited is the
        // blocking-contract violation this log exists to catch. Thresholded
        // so healthy streams stay silent.
        //
        // The PATH matters as much as the duration: the live path must never
        // block (a live miss returns "not ready" and the worker holds its
        // last frame), while a PAUSED still legitimately decodes — a still
        // has to produce real pixels NOW. Saying which path it was turns
        // "a slow media fetch" from an accusation into a measurement.
        {
            let fetch_us = fetch_t0.elapsed().as_micros() as u64;
            self.node_timings.media_fetch_us += fetch_us;
            if fetch_us > 50_000 {
                let path = if live_mode {
                    "LIVE (provider, validation and format conversion)"
                } else {
                    "PAUSED still (a blocking decode is expected here)"
                };
                let frame_index = provider.frame_context();
                tracing::warn!(
                    target: "native_preview",
                    live_tick = live_tick,
                    node = node_id,
                    src = src,
                    provider_key = provider_key,
                    local_ms = local_time_ms,
                    frame = frame_idx,
                    transport_frame = frame_index.unwrap_or(0),
                    fetch_us = fetch_us,
                    provider_us = provider_us,
                    format_us = format_us,
                    live_mode = live_mode,
                    path = path,
                    "[GPU] slow media fetch ({path})",
                );
            }
        }

        // Phase 1.2 diagnostic (gated by NATIVE_DIAG): name the provider
        // instance, the requested vs SERVED source timestamp, and a CPU-side
        // frame identity. `served_pts_ms - requested_ms` is the ground truth
        // for "did this clip actually get the frame it asked for, or a held
        // neighbor?" and `checksum` distinguishes a genuinely new frame from a
        // replayed one. STRICTLY observational: reads the already-resident
        // pixel buffer (no GPU readback, no extra decode, no pipeline change).
        if std::env::var("NATIVE_DIAG").is_ok() {
            let checksum = frame
                .data
                .iter()
                .step_by((frame.data.len() / 4096).max(1))
                .fold(0xcbf2_9ce4_8422_2325u64, |h, &b| {
                    (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
                });
            tracing::info!(
                target: "native_preview",
                "[MEDIA_FETCH_DIAG] node={} src={} provider={:p} requested_ms={:.1} served_pts_ms={:.1} delta_ms={:.1} checksum={:#018x} len={} synthetic={} live_mode={}",
                node_id,
                src,
                Arc::as_ptr(provider) as *const (),
                local_time_ms,
                frame.pts_ms,
                frame.pts_ms - local_time_ms,
                checksum,
                frame.data.len(),
                ner_decoder::is_synthetic_fallback(&frame),
                live_mode,
            );
        }

        // Stage 3: Upload result
        if frame_idx == 0 {
            tracing::info!(
                "[MEDIA_DECODE] node={} src={} uploading_texture width={} height={} bytes={}",
                node_id,
                src,
                frame.width,
                frame.height,
                frame.data.len(),
            );
        }

        // DIAGNOSTIC: CPU-side frame data before GPU upload
        if self.debug_first_frame {
            let (r_min, r_max, g_min, g_max, b_min, b_max, a_min, a_max) =
                min_max_rgba(&frame.data);
            let first_pixels: Vec<String> = frame
                .data
                .chunks_exact(4)
                .take(4)
                .map(|c| format!("[{},{},{},{}]", c[0], c[1], c[2], c[3]))
                .collect();
            tracing::info!(
                "[STAGE_READBACK] frame=0 node={} kind=Media CPU_DATA w={} h={} R=[{},{}] G=[{},{}] B=[{},{}] A=[{},{}] pixels={:?}",
                node_id, frame.width, frame.height, r_min, r_max, g_min, g_max, b_min, b_max, a_min, a_max, first_pixels,
            );
        }

        // VALIDATION: Ensure decoded frame dimensions match upload size
        let expected_bytes = (frame.width as usize)
            .saturating_mul(frame.height as usize)
            .saturating_mul(4);
        let actual_w = frame.width as u32;
        let _actual_h = frame.height as u32;
        if frame.data.len() != expected_bytes {
            let decoded_w = (frame.data.len() as u32 / 4).max(1);
            // Derive height from data length if width is known; otherwise use sqrt
            let decoded_h = if actual_w > 0 && decoded_w % actual_w == 0 {
                decoded_w / actual_w
            } else {
                (decoded_w as f64).sqrt().ceil() as u32
            };
            tracing::warn!(
                "[MEDIA_DECODE] node={} src={} DIMENSION_MISMATCH frame.data.len()={} expected={} frame.w={} frame.h={} using actual {}x{}",
                node_id, src, frame.data.len(), expected_bytes, frame.width, frame.height, decoded_w, decoded_h,
            );
            // Use actual decoded dimensions for texture creation and upload
            let alloc_t0 = std::time::Instant::now();
            let (texture, _view) =
                self.create_render_target(decoded_w, decoded_h, &format!("media_{}", node_id));
            self.node_timings.media_alloc_us += alloc_t0.elapsed().as_micros() as u64;
            let upload_t0 = std::time::Instant::now();
            self.write_texture_aligned(
                &texture,
                &frame.data,
                decoded_w,
                decoded_h,
                &format!("media_{}", node_id),
            );
            self.node_timings.media_upload_us += upload_t0.elapsed().as_micros() as u64;
            if frame_idx == 0 {
                tracing::info!(
                    "[MEDIA_DECODE] node={} src={} texture_uploaded width={} height={} (corrected)",
                    node_id,
                    src,
                    decoded_w,
                    decoded_h,
                );
            }
            // DIAGNOSTIC: Stage readback for corrected Media upload
            if self.debug_first_frame {
                if let Ok(pixels) =
                    self.readback_texture(&texture, decoded_w.min(4), decoded_h.min(4), frame_idx)
                {
                    let (r_min, r_max, g_min, g_max, b_min, b_max, a_min, a_max) =
                        min_max_rgba(&pixels);
                    tracing::info!(
                        "[STAGE_READBACK] frame=0 node={} kind=Media CORRECTED w={} h={} R=[{},{}] G=[{},{}] B=[{},{}] A=[{},{}]",
                        node_id, decoded_w, decoded_h, r_min, r_max, g_min, g_max, b_min, b_max, a_min, a_max,
                    );
                }
            }
            let arc = Arc::new(texture);
            self.hold_last_good_media(hold_key.clone(), arc.clone());
            return Ok(arc);
        }

        // Hard validation: frame data must match declared dimensions
        let expected_bytes = (frame.width as usize)
            .saturating_mul(frame.height as usize)
            .saturating_mul(4);
        if frame.data.len() != expected_bytes {
            return Err(anyhow::anyhow!(
                "[MEDIA_DECODE] node={} src={} DATA_SIZE_MISMATCH frame.data.len()={} expected={} (w={} h={})",
                node_id, src, frame.data.len(), expected_bytes, frame.width, frame.height,
            ));
        }

        let alloc_t0 = std::time::Instant::now();
        let (texture, _view) =
            self.create_render_target(frame.width, frame.height, &format!("media_{}", node_id));
        self.node_timings.media_alloc_us += alloc_t0.elapsed().as_micros() as u64;

        let upload_t0 = std::time::Instant::now();
        self.write_texture_aligned(
            &texture,
            &frame.data,
            frame.width,
            frame.height,
            &format!("media_{}", node_id),
        );
        self.node_timings.media_upload_us += upload_t0.elapsed().as_micros() as u64;

        if frame_idx == 0 {
            tracing::info!(
                "[MEDIA_DECODE] node={} src={} texture_uploaded width={} height={}",
                node_id,
                src,
                frame.width,
                frame.height,
            );
        }

        // DIAGNOSTIC: Stage readback for Media output
        if self.debug_first_frame {
            // Read back a small 4x4 region from the top-left corner for upload verification
            let probe_w = (frame.width / 2).max(1);
            let probe_h = (frame.height / 2).max(1);
            if let Ok(pixels) = self.readback_texture(&texture, probe_w, probe_h, frame_idx) {
                let (r_min, r_max, g_min, g_max, b_min, b_max, a_min, a_max) =
                    min_max_rgba(&pixels);

                // Compare uploaded CPU data against GPU-readback bytes for the probe region
                let probe_bytes = (probe_w as usize * probe_h as usize * 4).min(pixels.len());
                let pixel_count = (probe_w as usize * probe_h as usize).min(frame.data.len() / 4);
                let cpu_probe: &[u8] = &frame.data[..pixel_count * 4];
                let matching = cpu_probe
                    .iter()
                    .zip(pixels.iter())
                    .take(probe_bytes)
                    .filter(|(a, b)| a == b)
                    .count();
                let cpu_min_max = min_max_rgba(cpu_probe);

                tracing::info!(
                    "[STAGE_READBACK] frame=0 node={} kind=Media OUTPUT probe={}x{} R=[{},{}] G=[{},{}] B=[{},{}] A=[{},{}] \
                     CPU_R=[{},{}] CPU_G=[{},{}] CPU_B=[{},{}] CPU_A=[{},{}] \
                     gpu_cpu_match={}/{} bytes",
                    node_id, probe_w, probe_h,
                    r_min, r_max, g_min, g_max, b_min, b_max, a_min, a_max,
                    cpu_min_max.0, cpu_min_max.1, cpu_min_max.2, cpu_min_max.3,
                    cpu_min_max.4, cpu_min_max.5, cpu_min_max.6, cpu_min_max.7,
                    matching, probe_bytes,
                );
            }
        }

        let arc = Arc::new(texture);
        self.hold_last_good_media(hold_key.clone(), arc.clone());
        Ok(arc)
    }

    /// Hold a decoded media texture as the "last good" frame for `hold_key`.
    ///
    /// The hold is what keeps the preview from going black when a live fetch
    /// fails. The map is BOUNDED: by entry count and by the GPU texture
    /// byte budget, because each entry is a full-resolution GPU texture that
    /// the old unbounded map never released.
    pub(crate) fn hold_last_good_media(&mut self, hold_key: String, texture: Arc<wgpu::Texture>) {
        let bytes = Self::texture_bytes(&texture);
        let existing_bytes = self
            .last_good_media
            .get(&hold_key)
            .map_or(0, |t| Self::texture_bytes(t));
        if bytes > existing_bytes {
            let delta = (bytes - existing_bytes) as u64;
            if matches!(
                ner_protocol::resource_pressure::check_memory_budget_no_reclaim(delta),
                ner_protocol::resource_pressure::MemoryBudgetCheck::OverBudget { .. }
            ) {
                return;
            }
        }
        // This clip has now produced a real decoded frame. From here on a
        // miss is a mid-stream underrun (hold the last good frame), not a cold
        // start — regardless of what OTHER clips did on the same provider.
        self.cold_ever_published.insert(hold_key.clone());
        if let Some(old) = self.last_good_media.insert(hold_key.clone(), texture) {
            // A re-hold replaces the old texture: the old bytes leave the
            // running total. Recycle it into the EXISTING render-target pool
            // when no graph/presentation owner remains, so consecutive frames
            // of the same size stop allocating a fresh texture every time.
            // A still-referenced texture is skipped and released by its owner.
            self.last_good_media_bytes = self
                .last_good_media_bytes
                .saturating_sub(Self::texture_bytes(&old));
            self.last_good_media_order.retain(|k| k != &hold_key);
            self.recycle_texture_if_unused(old);
        }
        self.last_good_media_bytes = self.last_good_media_bytes.saturating_add(bytes);
        self.last_good_media_order.push_back(hold_key);

        let effective_budget = match ner_protocol::resource_pressure::current_pressure_tier() {
            ner_protocol::resource_pressure::ResourcePressureTier::Critical => {
                GPU_MEDIA_TEXTURE_BUDGET_BYTES / 2
            }
            _ => GPU_MEDIA_TEXTURE_BUDGET_BYTES,
        };
        // Evict least-recently-used until BOTH bounds hold.
        while self.last_good_media.len() > GPU_LAST_GOOD_MEDIA_MAX_ENTRIES
            || self.last_good_media_bytes > effective_budget
        {
            let Some(oldest) = self.last_good_media_order.pop_front() else {
                break;
            };
            if let Some(evicted) = self.last_good_media.remove(&oldest) {
                self.last_good_media_bytes = self
                    .last_good_media_bytes
                    .saturating_sub(Self::texture_bytes(&evicted));
                // Same lifecycle rule as replacement: an LRU-evicted texture
                // with no external owner goes back to the pool instead of
                // being destroyed.
                self.recycle_texture_if_unused(evicted);
            }
        }
        self.held_media_accounting
            .set(self.last_good_media_bytes as u64);
    }

    /// The GPU memory held by the supported media target formats.
    pub(crate) fn texture_bytes(texture: &wgpu::Texture) -> usize {
        let size = texture.size();
        let bytes_per_pixel = match texture.format() {
            wgpu::TextureFormat::Rgba16Float => 8,
            _ => 4,
        };
        (size.width as usize)
            .saturating_mul(size.height as usize)
            .saturating_mul(bytes_per_pixel)
    }

    /// Read the held "last good" texture for `hold_key`, marking it as the
    /// most recently used.
    pub(crate) fn last_good_media_for(&mut self, hold_key: &str) -> Option<Arc<wgpu::Texture>> {
        let texture = self.last_good_media.get(hold_key).cloned()?;
        // LRU bump: the most recently read hold is the one most likely to be
        // needed next, so it must not be the next eviction.
        self.last_good_media_order.retain(|k| k != hold_key);
        self.last_good_media_order.push_back(hold_key.to_string());
        Some(texture)
    }

    /// Drop every held "last good" media texture.
    ///
    /// The hold exists so a failed live fetch replays the previous frame
    /// instead of going black. That is only correct WITHIN one session and
    /// one device:
    ///
    ///   * a SESSION change (a different project) makes every held frame
    ///     foreign — replaying it would publish the previous project's
    ///     picture in the new one, which is the "silent wrong picture" the
    ///     contract forbids;
    ///   * a DEVICE change (a lost adapter, a recreated device) makes every
    ///     held texture a texture of a dead device.
    ///
    /// Today the export runtime creates a fresh `RenderPipeline` — and
    /// therefore a fresh executor — per job, so the hold never survives a
    /// session boundary by construction. This method makes that explicit
    /// rather than incidental, and gives a long-lived pipeline the hook it
    /// would need.
    pub fn invalidate_held_media(&mut self) {
        self.last_good_media.clear();
        self.last_good_media_order.clear();
        self.last_good_media_bytes = 0;
        self.held_media_accounting.set(0);
        // A session boundary is a NEW cold start: forget old warm windows AND
        // the old per-clip publication history (a new session has new cursors).
        self.cold_wait_started.clear();
        self.cold_ever_published.clear();
        // The readback ring holds buffers of the SAME device; drop them too
        // so a recreated device is not served the old device's buffers.
        self.readback_ring.clear();
    }

    /// How many cold-start warm windows have been opened this session.
    /// One per clip; used by the limitation-1 regression (a cold clip on an
    /// already-warm shared provider must still be classified cold).
    pub fn cold_warm_window_count(&self) -> usize {
        self.cold_wait_started.len()
    }

    /// How many "last good" media textures are currently held.
    pub fn held_media_count(&self) -> usize {
        self.last_good_media.len()
    }

    /// The GPU texture bytes currently held by the "last good" cache.
    pub fn held_media_bytes(&self) -> usize {
        self.last_good_media_bytes
    }
}
