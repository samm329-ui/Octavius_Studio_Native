use super::*;

/// One preview frame’s staged costs, independent of transport encoding.
///
/// Snapshot acquisition is measured by the worker; scene stages come from the
/// renderer. Keeping these separate identifies whether a miss is input
/// preparation, decoding, effects, compositing, scaling, or presentation.
#[derive(Debug, Clone, Copy, Default)]
pub struct PreviewTiming {
    pub(crate) convert_us: u64,
    pub(crate) submit_us: u64,
    pub(crate) graph_build_us: u64,
    pub(crate) other_us: u64,
    pub(crate) frame_index: u64,
    pub(crate) snapshot_us: u64,
    pub(crate) project_to_state_us: u64,
    pub(crate) eval_us: u64,
    pub(crate) decode_us: u64,
    pub(crate) effects_us: u64,
    /// Clips the evaluator produced (visible or not). Zero with no content.
    pub(crate) evaluated_clips: u32,
    /// Clips the evaluator marked visible at this playhead.
    pub(crate) visible_clips: u32,
    /// Clips that reached a compositing branch.
    pub(crate) rendered_clips: u32,
    pub(crate) composite_us: u64,
    pub(crate) grading_us: u64,
    pub(crate) scale_us: u64,
    /// Transition-node span (GPU path). Split out because the transition
    /// overlap is where multi-hundred-ms frames concentrate: a single
    /// `comp=` number cannot tell "blend shader slow" from "one media leg
    /// starved the overlap".
    pub(crate) transition_us: u64,
    /// GPU→CPU readback span (GPU path; 0 on CPU). The one cost every GPU
    /// frame pays that no graph node owns.
    pub(crate) readback_us: u64,
    /// Sub-span of `decode_us` (GPU path): media texture creation.
    pub(crate) alloc_us: u64,
    /// Sub-span of `decode_us` (GPU path): CPU->GPU media texture upload.
    pub(crate) upload_us: u64,
    /// Sub-span of `decode_us` (GPU path): provider fetch only.
    pub(crate) fetch_only_us: u64,
    /// Desired-frame publish → worker pickup delay, measured by the worker.
    /// Answers "the frame was slow, or it was delayed behind another
    /// request": a large queue with a small total is scheduler contention,
    /// not render cost.
    pub(crate) queue_us: u64,
    /// End-to-end wall time of `render_frame_cancellable` (Phase 0).
    ///
    /// The stage counters above are the parts; this is the whole. Without it a
    /// frame-budget verdict has to be reconstructed by summing stages, which
    /// silently drops everything that is not a stage (frame construction,
    /// `collect_skipped`, the `RenderedFrame` move). The number to compare
    /// against `frame_deadline(fps)` is this one.
    pub(crate) frame_total_us: u64,
    /// Which renderer produced this frame's pixels: the CPU
    /// `TimelineRenderer` or the GPU `RenderPipeline`. Reported as
    /// `path=cpu|gpu` so GPU execution is checkable per frame rather than
    /// inferred from an adapter probe or an init log.
    pub(crate) backend: PreviewBackend,
    /// Width the scene was actually RASTERIZED at.
    ///
    /// NOT the delivered size. The renderer lays the scene out on the project's
    /// canvas (`state.width × state.height`) and only then downsamples to the
    /// preview edge, so a 640×360 monitor can be costing a 1920×1080 raster —
    /// nine times the pixels the delivered frame suggests. Reporting both is the
    /// only way a "the preview is tiny, why is it slow" question has an answer.
    pub(crate) internal_width: u32,
    /// Height the scene was actually rasterized at (see `internal_width`).
    pub(crate) internal_height: u32,
    /// Width actually delivered to the monitor.
    pub(crate) output_width: u32,
    /// Height actually delivered to the monitor.
    pub(crate) output_height: u32,
    pub(crate) dropped: bool,
}

impl PreviewTiming {
    pub(crate) fn for_render(
        frame_index: u64,
        snapshot_us: u64,
        stages: SceneStageTimings,
        dropped: bool,
    ) -> Self {
        Self {
            convert_us: stages.raster.convert_us,
            submit_us: stages.raster.submit_us,
            graph_build_us: stages.raster.graph_build_us,
            other_us: stages.raster.other_us,
            frame_index,
            snapshot_us,
            project_to_state_us: stages.project_to_state_us,
            eval_us: stages.eval_us,
            decode_us: stages.raster.media_fetch_us,
            effects_us: stages.raster.effects_us,
            evaluated_clips: stages.raster.evaluated_clips,
            visible_clips: stages.raster.visible_clips,
            rendered_clips: stages.raster.rendered_clips,
            composite_us: stages.raster.composite_us,
            grading_us: stages.raster.grading_us,
            scale_us: stages.scale_us,
            transition_us: stages.raster.transition_us,
            readback_us: stages.raster.readback_us,
            alloc_us: stages.raster.alloc_us,
            upload_us: stages.raster.upload_us,
            fetch_only_us: stages.raster.fetch_only_us,
            queue_us: 0,
            frame_total_us: 0,
            backend: stages.backend,
            internal_width: stages.internal_width,
            internal_height: stages.internal_height,
            output_width: 0,
            output_height: 0,
            dropped,
        }
    }

    pub(crate) fn frame_index(&self) -> u64 {
        self.frame_index
    }

    /// Backend that produced this frame's pixels (`path=cpu|gpu`).
    pub(crate) fn backend(&self) -> PreviewBackend {
        self.backend
    }

    /// End-to-end wall time of the render pass (µs). The render worker feeds
    /// it into the latency lead, so it needs a getter, not just the report row.
    pub(crate) fn frame_total_us(&self) -> u64 {
        self.frame_total_us
    }

    /// The part of this frame's cost that a SMALLER RASTER would actually
    /// make cheaper.
    ///
    /// INCLUDED (per-pixel work at the raster resolution):
    ///   - `effects_us`    — per-pixel effect work
    ///   - `composite_us`  — per-pixel compositing
    ///   - `grading_us`    — full-frame grading pass
    ///   - `transition_us` — per-pixel blend
    ///   - `readback_us`   — GPU→CPU copy of the composited frame (bytes scale
    ///                       with pixel count)
    ///   - `scale_us`      — the output scale
    ///
    /// EXCLUDED, and why:
    ///   - `decode_us` — the provider fetch plus the SOURCE decode. Its cost
    ///     is bound by the SOURCE resolution, not by the preview's raster
    ///     size, so shrinking the preview does not make the decoder faster.
    ///     (On the GPU path the Media node also contains the texture upload,
    ///     which IS resolution-sensitive — but that share is not separable
    ///     from the fetch with the timings available today, so the stage is
    ///     treated as NOT PROVABLY resolution-sensitive and must not drive a
    ///     resolution change. Treat it as UNKNOWN and gather attribution
    ///     rather than assuming resolution is the remedy.)
    ///   - `snapshot_us`, `eval_us`, `queue_us` — evaluation and scheduling,
    ///     not pixel work.
    ///   - the `other_us` remainder — graph construction, per-node dispatch
    ///     and loop overhead: fixed per frame.
    ///
    /// The quality governor uses this to decide whether reducing the raster
    /// can help at all. A frame that overruns purely on fixed overhead must
    /// NOT step the resolution down: there is nothing to recover.
    pub(crate) fn resolution_sensitive_us(&self) -> u64 {
        self.effects_us
            .saturating_add(self.composite_us)
            .saturating_add(self.grading_us)
            .saturating_add(self.transition_us)
            .saturating_add(self.readback_us)
            .saturating_add(self.scale_us)
    }

    pub(crate) fn dropped(&self) -> bool {
        self.dropped
    }

    /// Visibility accounting for black-frame diagnosis: how many clips the
    /// evaluator produced, marked visible, and composited.
    pub(crate) fn clip_coverage(&self) -> (u32, u32, u32) {
        (
            self.evaluated_clips,
            self.visible_clips,
            self.rendered_clips,
        )
    }

    /// One-line stage breakdown for the terminal (`[NATIVE-PREVIEW][RENDER]`
    /// summary). Milliseconds with one decimal; raster geometry included so a
    /// "tiny preview, why slow" question answers itself. `extra_us` covers
    /// stages the caller measured outside this struct (e.g. PNG encode).
    pub(crate) fn stage_summary(&self, extra_us: u64, extra_label: &'static str) -> String {
        let ms = |us: u64| format!("{:.1}", us as f64 / 1000.0);
        format!(
            "total={}ms queue={}ms snap={}ms eval={}ms decode={}ms fx={}ms trans={}ms comp={}ms grade={}ms readback={}ms scale={}ms {}={}ms raster={}x{} out={}x{} clips={}/{}/{} path={}",
            ms(self.frame_total_us),
            ms(self.queue_us),
            ms(self.snapshot_us),
            ms(self.eval_us),
            ms(self.decode_us),
            ms(self.effects_us),
            ms(self.transition_us),
            ms(self.composite_us),
            ms(self.grading_us),
            ms(self.readback_us),
            ms(self.scale_us),
            extra_label,
            ms(extra_us),
            self.internal_width,
            self.internal_height,
            self.output_width,
            self.output_height,
            self.evaluated_clips,
            self.visible_clips,
            self.rendered_clips,
            self.backend.as_str(),
        )
    }

    pub(crate) fn with_snapshot_us(mut self, snapshot_us: u64) -> Self {
        self.snapshot_us = snapshot_us;
        self
    }

    /// Attach the measured end-to-end wall time of the render pass.
    pub(crate) fn with_frame_total_us(mut self, frame_total_us: u64) -> Self {
        self.frame_total_us = frame_total_us;
        self
    }

    /// Attach the desired-publish → worker-pickup delay (queue contention,
    /// not render cost).
    pub(crate) fn with_queue_us(mut self, queue_us: u64) -> Self {
        self.queue_us = queue_us;
        self
    }

    /// Attach the delivered frame's dimensions, so a snapshot can show the
    /// rasterized size and the delivered size side by side.
    pub(crate) fn with_output_size(mut self, width: u32, height: u32) -> Self {
        self.output_width = width;
        self.output_height = height;
        self
    }

    // ── The performance-report view ───────────────────────────────────────
    //
    // ONE place names the stages, so the performance report and the terminal
    // line can never disagree about which number is "the decode time".

    /// The per-stage times, in the canonical `ner-protocol::perf` stage order.
    pub(crate) fn perf_stage_times(&self) -> [(&'static str, u64); 9] {
        [
            ("snapshot", self.snapshot_us),
            ("evaluation", self.eval_us),
            ("decode", self.decode_us),
            ("effect", self.effects_us),
            ("transition", self.transition_us),
            ("composite", self.composite_us),
            ("grade", self.grading_us),
            ("readback", self.readback_us),
            ("scale", self.scale_us),
        ]
    }

    /// Desired-publish → worker-pickup delay (scheduler contention, not render
    /// cost).
    pub(crate) fn queue_us(&self) -> u64 {
        self.queue_us
    }

    /// The raster the scene was actually rendered at.
    pub(crate) fn internal_width(&self) -> u32 {
        self.internal_width
    }

    /// The raster the scene was actually rendered at.
    pub(crate) fn internal_height(&self) -> u32 {
        self.internal_height
    }

    /// The size the frame was delivered at.
    pub(crate) fn output_width(&self) -> u32 {
        self.output_width
    }

    /// The size the frame was delivered at.
    pub(crate) fn output_height(&self) -> u32 {
        self.output_height
    }

    /// Perf-counter samples for this frame. The caller owns aggregation and
    /// presentation; this only names each render stage once.
    ///
    /// The geometry rows are gauges, not durations: they share the map because
    /// one snapshot should carry the whole frame story, and a caller comparing
    /// `render.frame.total.p95` against a budget needs the raster size that
    /// budget was spent on.
    pub(crate) fn counter_samples(&self) -> [(&'static str, u64); 20] {
        [
            ("render.scene.snapshot", self.snapshot_us),
            ("render.scene.project-to-state", self.project_to_state_us),
            ("render.scene.eval", self.eval_us),
            ("render.scene.decode", self.decode_us),
            ("render.scene.effects", self.effects_us),
            ("render.scene.transition", self.transition_us),
            ("render.scene.composite", self.composite_us),
            ("render.scene.grading", self.grading_us),
            ("render.scene.readback", self.readback_us),
        ("render.scene.alloc", self.alloc_us),
        ("render.scene.upload", self.upload_us),
        ("render.scene.fetch", self.fetch_only_us),
            ("render.scene.scale", self.scale_us),
            ("render.frame.queue", self.queue_us),
            ("render.frame.total", self.frame_total_us),
            ("render.raster.width", self.internal_width as u64),
            ("render.raster.height", self.internal_height as u64),
            (
                "render.raster.pixels",
                self.internal_width as u64 * self.internal_height as u64,
            ),
            ("render.output.width", self.output_width as u64),
            (
                "render.output.pixels",
                self.output_width as u64 * self.output_height as u64,
            ),
        ]
    }
}

/// Whether the preview worker should render or park.
///
/// This makes the run condition explicit instead of spreading
/// `enabled && playing` checks through worker code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PreviewRunState {
    Playing,
    Parked,
}

impl PreviewRunState {
    pub(crate) fn from_parts(enabled: bool, playing: bool) -> Self {
        if enabled && playing {
            Self::Playing
        } else {
            Self::Parked
        }
    }
}

// ---------------------------------------------------------------------------
// Frame key
// ---------------------------------------------------------------------------

/// Identifies a rendered preview frame uniquely enough that we can compare
/// "what the user wants" with "what we just rendered". Quantizing to the
/// (time_ms, fps, w, h) tuple matches `FrameKey::at_time` exactly so the
/// rasterized `FrameCache` can serve a hit even when the render worker has
/// skipped a duplicate frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PreviewFrameKey {
    pub frame_index: u64,
    pub width: u32,
    pub height: u32,
}

impl PreviewFrameKey {
    /// Quantize a playhead time to the project's frame grid, matching
    /// `FrameKey::at_time` so the cache stays consistent.
    pub fn at_time(time_ms: f64, fps: f64, width: u32, height: u32) -> Self {
        // Legacy callers still pass f64, but quantisation now routes through
        // the SAME exact rational path as `at_time_rate`. `from_f64` resolves
        // the supported broadcast rates to their exact numerators/denominators
        // (23.976 → 24000/1001, 29.97 → 30000/1001, …) instead of flooring
        // a floating-point product that drifts at frame boundaries.
        Self::at_time_rate(time_ms, octavius_core::time::FrameRate::from_f64(fps), width, height)
    }

    /// Exact rational quantization on the sequence's frame grid.
    ///
    /// This is the authoritative frame-index computation for the preview
    /// pipeline: `frame_index = floor(t / frame_duration)` in exact tick
    /// arithmetic, so 23.976 timelines do not drift and frame boundaries are
    /// stable at both ends of a seek.
    pub fn at_time_rate(
        time_ms: f64,
        rate: octavius_core::time::FrameRate,
        width: u32,
        height: u32,
    ) -> Self {
        Self {
            frame_index: rate.frame_at_ms(time_ms.max(0.0)),
            width,
            height,
        }
    }

    /// Same quantization but with the cache's `FrameKey` — kept as a separate
    /// helper so callers can pass both into the `FrameCache` API. The raster
    /// size travels explicitly: a Half live frame and a Full still at the
    /// same output size are different pixels and must key different entries.
    pub fn to_cache_key(self, _fps: f64, raster_width: u32, raster_height: u32) -> FrameKey {
        FrameKey::new(self.frame_index as i64, self.width, self.height)
            .with_raster(raster_width, raster_height)
    }

    /// Cache identity for the authoritative rendering profile.
    ///
    /// The key's pixel format is the profile's WORKING format. An RGBA8
    /// boundary artifact produced while the quality profile is active is
    /// deliberately tagged RGBA8 by the caller and therefore cannot satisfy
    /// this key: no RGBA8 cache hit is ever promoted to FP16.
    pub fn to_cache_key_for_profile(
        self,
        _fps: f64,
        raster_width: u32,
        raster_height: u32,
        profile: ner_protocol::rendering_profile::RenderingProfile,
    ) -> FrameKey {
        FrameKey::new(self.frame_index as i64, self.width, self.height)
            .with_raster(raster_width, raster_height)
            .with_profile(profile)
    }
}

