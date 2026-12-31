# 10 Rust types and interfaces

Declaration locations in the current source. Follow links for fields, variants, bounds and feature gates. Private and internal declarations may appear.

## [apps/desktop/src-tauri/src/commands/preview.rs](../../apps/desktop/src-tauri/src/commands/preview.rs)

- [L19](../../apps/desktop/src-tauri/src/commands/preview.rs#L19) `struct PreviewDiagnosticsView`
- [L90](../../apps/desktop/src-tauri/src/commands/preview.rs#L90) `struct EvaluatedSceneView`
- [L98](../../apps/desktop/src-tauri/src/commands/preview.rs#L98) `struct EvaluatedClipView`
- [L116](../../apps/desktop/src-tauri/src/commands/preview.rs#L116) `struct EvaluatedTransformView`
- [L131](../../apps/desktop/src-tauri/src/commands/preview.rs#L131) `struct EvaluatedCompositingView`
- [L138](../../apps/desktop/src-tauri/src/commands/preview.rs#L138) `struct EvaluatedEffectView`
- [L145](../../apps/desktop/src-tauri/src/commands/preview.rs#L145) `struct EvaluatedTransitionView`
- [L153](../../apps/desktop/src-tauri/src/commands/preview.rs#L153) `struct EvaluatedTypographyView`
- [L159](../../apps/desktop/src-tauri/src/commands/preview.rs#L159) `struct MediaRefView`
- [L282](../../apps/desktop/src-tauri/src/commands/preview.rs#L282) `struct RenderedFrameView`
- [L312](../../apps/desktop/src-tauri/src/commands/preview.rs#L312) `struct PreviewReadbackView`
- [L340](../../apps/desktop/src-tauri/src/commands/preview.rs#L340) `enum EncodePngError`
- [L378](../../apps/desktop/src-tauri/src/commands/preview.rs#L378) `struct PngEncodeOptions`
- [L407](../../apps/desktop/src-tauri/src/commands/preview.rs#L407) `struct PngEncodeTimings`
- [L442](../../apps/desktop/src-tauri/src/commands/preview.rs#L442) `struct CountingWriter`
- [L765](../../apps/desktop/src-tauri/src/commands/preview.rs#L765) `struct PreviewConfigResponse`

## [apps/desktop/src-tauri/src/media_providers/cache.rs](../../apps/desktop/src-tauri/src/media_providers/cache.rs)

- [L10](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L10) `type Provider`
- [L23](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L23) `struct MediaSnapshot`
- [L42](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L42) `struct FailedEntry`
- [L80](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L80) `struct MediaProviderCache`
- [L91](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L91) `struct Inner`

## [apps/desktop/src-tauri/src/media_providers/resolution.rs](../../apps/desktop/src-tauri/src/media_providers/resolution.rs)

- [L30](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L30) `enum AssetResolutionError`
- [L412](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L412) `enum SlotSource`
- [L427](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L427) `enum SourceSelection`

## [apps/desktop/src-tauri/src/media_providers/slots.rs](../../apps/desktop/src-tauri/src/media_providers/slots.rs)

- [L24](../../apps/desktop/src-tauri/src/media_providers/slots.rs#L24) `struct ProviderSlot`

## [apps/desktop/src-tauri/src/media_providers/tests/fixtures/projects.rs](../../apps/desktop/src-tauri/src/media_providers/tests/fixtures/projects.rs)

- [L275](../../apps/desktop/src-tauri/src/media_providers/tests/fixtures/projects.rs#L275) `struct Crc32`

## [apps/desktop/src-tauri/src/media_providers/vendor_formats.rs](../../apps/desktop/src-tauri/src/media_providers/vendor_formats.rs)

- [L37](../../apps/desktop/src-tauri/src/media_providers/vendor_formats.rs#L37) `enum VendorSdkFormat`

## [apps/desktop/src-tauri/src/monitor_presentation/deadline.rs](../../apps/desktop/src-tauri/src/monitor_presentation/deadline.rs)

- [L9](../../apps/desktop/src-tauri/src/monitor_presentation/deadline.rs#L9) `enum PresentationDecision`
- [L12](../../apps/desktop/src-tauri/src/monitor_presentation/deadline.rs#L12) `struct DeadlineCounters`

## [apps/desktop/src-tauri/src/monitor_presentation/identity.rs](../../apps/desktop/src-tauri/src/monitor_presentation/identity.rs)

- [L13](../../apps/desktop/src-tauri/src/monitor_presentation/identity.rs#L13) `struct CompositionStructureEntry`
- [L25](../../apps/desktop/src-tauri/src/monitor_presentation/identity.rs#L25) `struct DependencyPosition`
- [L32](../../apps/desktop/src-tauri/src/monitor_presentation/identity.rs#L32) `struct EvaluatedFramePosition`
- [L39](../../apps/desktop/src-tauri/src/monitor_presentation/identity.rs#L39) `struct CompositionIdentity`
- [L72](../../apps/desktop/src-tauri/src/monitor_presentation/identity.rs#L72) `struct CompositionRequestIdentity`
- [L86](../../apps/desktop/src-tauri/src/monitor_presentation/identity.rs#L86) `enum PreviewFrameRequestIdentity`

## [apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs)

- [L15](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L15) `enum AckOutcome`
- [L20](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L20) `struct PresentationDomain`
- [L33](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L33) `struct SidecarCounters`
- [L47](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L47) `struct Entry`
- [L52](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L52) `struct Inner`
- [L63](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L63) `struct PresentationSidecar`

## [apps/desktop/src-tauri/src/monitor_presentation/state.rs](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs)

- [L7](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L7) `struct DisplayedImage`
- [L18](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L18) `enum MonitorPresentation`
- [L28](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L28) `struct PresentationStateCounters`
- [L37](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L37) `struct MonitorState`

## [apps/desktop/src-tauri/src/playback_clock.rs](../../apps/desktop/src-tauri/src/playback_clock.rs)

- [L93](../../apps/desktop/src-tauri/src/playback_clock.rs#L93) `enum DriftAction`

## [apps/desktop/src-tauri/src/preview_identity.rs](../../apps/desktop/src-tauri/src/preview_identity.rs)

- [L60](../../apps/desktop/src-tauri/src/preview_identity.rs#L60) `enum PreviewContextKind`
- [L91](../../apps/desktop/src-tauri/src/preview_identity.rs#L91) `struct FramePublishIdentity`
- [L105](../../apps/desktop/src-tauri/src/preview_identity.rs#L105) `struct PreviewStreamBinding`

## [apps/desktop/src-tauri/src/preview_loop/delivery.rs](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs)

- [L162](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs#L162) `struct DeliveryHeldReset`

## [apps/desktop/src-tauri/src/preview_loop/governor.rs](../../apps/desktop/src-tauri/src/preview_loop/governor.rs)

- [L22](../../apps/desktop/src-tauri/src/preview_loop/governor.rs#L22) `enum GovernorDecision`

## [apps/desktop/src-tauri/src/preview_loop/perf.rs](../../apps/desktop/src-tauri/src/preview_loop/perf.rs)

- [L21](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L21) `struct PerfCounters`
- [L48](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L48) `struct FrameLatencyInner`
- [L86](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L86) `struct FrameLatencyAccumulator`
- [L212](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L212) `struct ThroughputWindow`
- [L266](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L266) `struct PhaseSamples`

## [apps/desktop/src-tauri/src/preview_loop/types.rs](../../apps/desktop/src-tauri/src/preview_loop/types.rs)

- [L17](../../apps/desktop/src-tauri/src/preview_loop/types.rs#L17) `struct TickLineState`
- [L79](../../apps/desktop/src-tauri/src/preview_loop/types.rs#L79) `enum StillQuality`

## [apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs)

- [L15](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L15) `enum WarmIdentityStatus`
- [L45](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L45) `enum WarmDisposition`
- [L426](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L426) `struct SnapshotBuildGuard`

## [apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs)

- [L20](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs#L20) `struct Flight`
- [L26](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs#L26) `struct PreviewGpuBudget`
- [L36](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs#L36) `struct PreviewGpuPermit`

## [apps/desktop/src-tauri/src/preview_pipeline/render.rs](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs)

- [L262](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L262) `struct FastPathCache`
- [L380](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L380) `struct FastPresented`
- [L385](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L385) `enum FastTickOutcome`

## [apps/desktop/src-tauri/src/preview_pipeline/ring.rs](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs)

- [L23](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L23) `enum PreviewPixelSource`
- [L40](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L40) `struct FrameControl`
- [L101](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L101) `struct FrameDescriptor`
- [L181](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L181) `enum PreviewRingError`
- [L211](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L211) `enum PreviewSlotState`
- [L217](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L217) `struct PreviewSlot`
- [L224](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L224) `struct RingInner`
- [L249](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L249) `struct PublishRecord`
- [L323](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L323) `enum PublishOrderClass`
- [L343](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L343) `struct PreviewRing`

## [apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs](../../apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs)

- [L16](../../apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs#L16) `struct FrameScheduler`

## [apps/desktop/src-tauri/src/preview_pipeline/settings.rs](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs)

- [L15](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L15) `enum PreviewQuality`
- [L41](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L41) `struct SequenceGeometry`
- [L79](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L79) `struct PreviewSettings`
- [L132](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L132) `struct ContainedRect`

## [apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs)

- [L30](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L30) `enum SnapshotBuildError`
- [L73](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L73) `struct RenderedFrame`
- [L118](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L118) `struct RenderSnapshot`
- [L174](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L174) `struct SnapshotCache`
- [L332](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L332) `struct SnapshotEpoch`
- [L354](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L354) `struct SnapshotReuse`

## [apps/desktop/src-tauri/src/preview_pipeline/tap.rs](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs)

- [L16](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs#L16) `struct TappedFrame`
- [L64](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs#L64) `struct LastFrameTap`

## [apps/desktop/src-tauri/src/preview_pipeline/timing.rs](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs)

- [L9](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L9) `struct PreviewTiming`
- [L334](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L334) `enum PreviewRunState`
- [L359](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L359) `struct PreviewFrameKey`

## [apps/desktop/src-tauri/src/preview_pipeline/waker.rs](../../apps/desktop/src-tauri/src/preview_pipeline/waker.rs)

- [L20](../../apps/desktop/src-tauri/src/preview_pipeline/waker.rs#L20) `struct PreviewWaker`

## [apps/desktop/src-tauri/src/preview_production_diag.rs](../../apps/desktop/src-tauri/src/preview_production_diag.rs)

- [L12](../../apps/desktop/src-tauri/src/preview_production_diag.rs#L12) `struct FrontendTiming`

## [apps/desktop/src-tauri/src/preview_render/commands.rs](../../apps/desktop/src-tauri/src/preview_render/commands.rs)

- [L142](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L142) `struct SegmentStatusWire`
- [L152](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L152) `struct PreviewRenderStatusWire`

## [apps/desktop/src-tauri/src/preview_render/isolate.rs](../../apps/desktop/src-tauri/src/preview_render/isolate.rs)

- [L127](../../apps/desktop/src-tauri/src/preview_render/isolate.rs#L127) `struct IsolatedChunk`

## [apps/desktop/src-tauri/src/preview_render/reader.rs](../../apps/desktop/src-tauri/src/preview_render/reader.rs)

- [L69](../../apps/desktop/src-tauri/src/preview_render/reader.rs#L69) `struct SegmentSlot`
- [L87](../../apps/desktop/src-tauri/src/preview_render/reader.rs#L87) `struct QueuedFrame`
- [L592](../../apps/desktop/src-tauri/src/preview_render/reader.rs#L592) `enum QueueAdmission`

## [apps/desktop/src-tauri/src/preview_render/resolver.rs](../../apps/desktop/src-tauri/src/preview_render/resolver.rs)

- [L18](../../apps/desktop/src-tauri/src/preview_render/resolver.rs#L18) `enum FrameSource`
- [L27](../../apps/desktop/src-tauri/src/preview_render/resolver.rs#L27) `struct CachedSegment`

## [apps/desktop/src-tauri/src/preview_render/service.rs](../../apps/desktop/src-tauri/src/preview_render/service.rs)

- [L45](../../apps/desktop/src-tauri/src/preview_render/service.rs#L45) `struct RenderContext`
- [L64](../../apps/desktop/src-tauri/src/preview_render/service.rs#L64) `struct Gate`
- [L88](../../apps/desktop/src-tauri/src/preview_render/service.rs#L88) `struct PreviewRenderShared`
- [L143](../../apps/desktop/src-tauri/src/preview_render/service.rs#L143) `struct PreviewRenderService`
- [L158](../../apps/desktop/src-tauri/src/preview_render/service.rs#L158) `struct PreviewRenderHolder`

## [apps/desktop/src-tauri/src/preview_render/status.rs](../../apps/desktop/src-tauri/src/preview_render/status.rs)

- [L26](../../apps/desktop/src-tauri/src/preview_render/status.rs#L26) `struct SegmentStatusDto`
- [L40](../../apps/desktop/src-tauri/src/preview_render/status.rs#L40) `struct PreviewRenderStatusDto`
- [L59](../../apps/desktop/src-tauri/src/preview_render/status.rs#L59) `struct Inner`
- [L76](../../apps/desktop/src-tauri/src/preview_render/status.rs#L76) `struct StatusBroadcaster`

## [apps/desktop/src-tauri/src/preview_render/worker.rs](../../apps/desktop/src-tauri/src/preview_render/worker.rs)

- [L208](../../apps/desktop/src-tauri/src/preview_render/worker.rs#L208) `enum BakeOutcome`
- [L221](../../apps/desktop/src-tauri/src/preview_render/worker.rs#L221) `struct Failure`
- [L542](../../apps/desktop/src-tauri/src/preview_render/worker.rs#L542) `enum LoopBreak`

## [apps/desktop/src-tauri/src/preview_surface/mod.rs](../../apps/desktop/src-tauri/src/preview_surface/mod.rs)

- [L28](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L28) `struct OcclusionRect`
- [L119](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L119) `struct PreviewSurfaceState`
- [L195](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L195) `struct PreviewSurfaceStatus`

## [apps/desktop/src-tauri/src/preview_surface/win32.rs](../../apps/desktop/src-tauri/src/preview_surface/win32.rs)

- [L279](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L279) `struct GeometryProof`

## [apps/desktop/src-tauri/src/state/render_scheduler.rs](../../apps/desktop/src-tauri/src/state/render_scheduler.rs)

- [L22](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L22) `enum RenderPriority`
- [L40](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L40) `enum CancelCheckpoint`
- [L48](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L48) `struct RenderTargetKey`
- [L56](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L56) `struct RenderCancelToken`
- [L87](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L87) `struct RenderSchedulerMetrics`
- [L113](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L113) `struct RenderJobContext`
- [L123](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L123) `type RenderWorkFn`
- [L125](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L125) `struct PendingJob`
- [L132](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L132) `struct ActiveJob`
- [L141](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L141) `struct Inner`
- [L155](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L155) `struct RenderScheduler`

## [apps/desktop/src-tauri/src/state/still_acquisition.rs](../../apps/desktop/src-tauri/src/state/still_acquisition.rs)

- [L18](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L18) `struct StillTicket`
- [L81](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L81) `enum WorkerStatus`
- [L83](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L83) `struct Queued`
- [L87](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L87) `struct State`
- [L102](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L102) `struct Inner`
- [L111](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L111) `struct StillExecutor`
- [L498](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L498) `struct IdleDecode`
- [L510](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L510) `struct UnusedProvider`

## [apps/desktop/src-tauri/src/state/still_acquisition_provider.rs](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs)

- [L45](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L45) `struct StillAcquiringProvider`

## [apps/desktop/src-tauri/src/state/still_acquisition_types.rs](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs)

- [L50](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L50) `struct StillCompletion`
- [L81](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L81) `enum StillOutcome`
- [L119](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L119) `struct StillIdentity`
- [L128](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L128) `struct StillRequest`
- [L179](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L179) `enum StillError`
- [L202](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L202) `struct CancellationTimeline`
- [L224](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L224) `trait StillDecode`
- [L261](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L261) `struct ProviderStillDecode`
- [L354](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L354) `struct StillSnapshot`
- [L369](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L369) `struct StillCounters`
- [L419](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L419) `enum StillCounter`

## [rust/engine/crates/octavius-playback/src/audio_chain.rs](../../rust/engine/crates/octavius-playback/src/audio_chain.rs)

- [L32](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L32) `struct Meter`

## [rust/engine/crates/octavius-playback/src/audio_session.rs](../../rust/engine/crates/octavius-playback/src/audio_session.rs)

- [L119](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L119) `struct SessionInfo`
- [L134](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L134) `struct RenderedClip`
- [L147](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L147) `struct SessionClipRt`
- [L155](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L155) `struct SessionState`
- [L180](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L180) `enum WindowState`
- [L191](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L191) `struct ClipWindow`
- [L229](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L229) `enum WholeClipFallback`
- [L241](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L241) `struct SessionClipPrep`
- [L283](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L283) `enum ClipPrepState`
- [L293](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L293) `struct PrepReadiness`
- [L333](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L333) `struct UnderrunDiagnostics`
- [L403](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L403) `struct SharedIo`
- [L547](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L547) `struct BlockDurationRing375`
- [L595](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L595) `struct DurationRecorder`
- [L832](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L832) `struct LiveClipSpec`
- [L844](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L844) `struct PendingReplacement`
- [L857](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L857) `struct LaneBJob`
- [L866](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L866) `struct InFlightGuard`
- [L881](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L881) `struct LaneBShared`
- [L906](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L906) `enum PrepJob`
- [L914](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L914) `struct SeekPreparation`
- [L923](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L923) `struct LiveHandoff`
- [L983](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L983) `struct PreparedSegment`
- [L991](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L991) `struct PendingFallback`
- [L1110](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1110) `struct PrepShared`
- [L2039](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2039) `struct ClipPostPlan`
- [L2053](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2053) `struct WorkerClipSpec`
- [L2092](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2092) `struct WorkerTrackSpec`
- [L2108](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2108) `struct WorkerPlanSeed`
- [L2121](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2121) `struct AudioClockObservation`
- [L2130](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2130) `struct UnderrunObservation`
- [L2149](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2149) `struct StreamStats`
- [L2263](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2263) `struct AudioSession`
- [L2304](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2304) `struct AudioClipReuseKey`
- [L2378](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2378) `struct CachedAudioClipBuffers`
- [L2385](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2385) `struct AudioClipReuseCache`
- [L2745](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2745) `struct SyncPrepared`
- [L5225](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5225) `struct SessionTap`
- [L5254](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5254) `struct TrackTap`
- [L5275](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5275) `struct ClipPreview`
- [L5701](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5701) `enum AudioOutput`
- [L5959](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5959) `struct OutputDeviceInfo`
- [L6228](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6228) `enum LocalAudio`
- [L6234](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6234) `struct SmoothParam`
- [L6247](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6247) `enum SlewClass`
- [L6288](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6288) `struct SwapState`
- [L6296](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6296) `struct LocalLive`
- [L6309](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6309) `struct LocalTrack`
- [L6343](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6343) `struct AlcDelay`
- [L6386](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6386) `struct LocalClip`
- [L6420](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6420) `struct PanSlew`
- [L6425](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6425) `struct VolumeSlew`
- [L11338](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L11338) `struct Case`
- [L12411](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12411) `struct BenchRow`
- [L12757](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12757) `struct MEMORYSTATUSEX`

## [rust/engine/crates/octavius-playback/src/audio_sink.rs](../../rust/engine/crates/octavius-playback/src/audio_sink.rs)

- [L41](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L41) `trait AudioSink`
- [L49](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L49) `struct NullSink`
- [L102](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L102) `enum AudioCmd`
- [L111](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L111) `struct SinkState`
- [L146](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L146) `struct CpalSink`
- [L699](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L699) `enum PreviewAudioSink`

## [rust/engine/crates/octavius-playback/src/audio_trace.rs](../../rust/engine/crates/octavius-playback/src/audio_trace.rs)

- [L15](../../rust/engine/crates/octavius-playback/src/audio_trace.rs#L15) `struct Event`
- [L39](../../rust/engine/crates/octavius-playback/src/audio_trace.rs#L39) `struct GateSnapshot`
- [L69](../../rust/engine/crates/octavius-playback/src/audio_trace.rs#L69) `struct Slot`
- [L73](../../rust/engine/crates/octavius-playback/src/audio_trace.rs#L73) `struct Journal`
- [L83](../../rust/engine/crates/octavius-playback/src/audio_trace.rs#L83) `struct AudioTrace`

## [rust/engine/crates/octavius-playback/src/device_clock.rs](../../rust/engine/crates/octavius-playback/src/device_clock.rs)

- [L8](../../rust/engine/crates/octavius-playback/src/device_clock.rs#L8) `struct Submission`
- [L28](../../rust/engine/crates/octavius-playback/src/device_clock.rs#L28) `struct DeviceClock`

## [rust/engine/crates/octavius-playback/src/device_resampler.rs](../../rust/engine/crates/octavius-playback/src/device_resampler.rs)

- [L9](../../rust/engine/crates/octavius-playback/src/device_resampler.rs#L9) `struct DeviceResampler`

## [rust/engine/crates/octavius-playback/src/engine.rs](../../rust/engine/crates/octavius-playback/src/engine.rs)

- [L55](../../rust/engine/crates/octavius-playback/src/engine.rs#L55) `struct TransportState`
- [L90](../../rust/engine/crates/octavius-playback/src/engine.rs#L90) `struct PlaybackEngine`

## [rust/engine/crates/octavius-playback/src/fast_path.rs](../../rust/engine/crates/octavius-playback/src/fast_path.rs)

- [L111](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L111) `struct FastPathPlan`
- [L140](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L140) `enum FastOutcome`
- [L943](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L943) `struct SolidProvider`
- [L983](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L983) `struct HighDepth`
- [L1077](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L1077) `struct Starved`
- [L1204](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L1204) `struct Recorder`

## [rust/engine/crates/octavius-playback/src/param_mailbox.rs](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs)

- [L29](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L29) `struct ParamSlot`
- [L36](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L36) `struct PendingParam`
- [L45](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L45) `struct ParamMailbox`
- [L261](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L261) `enum ParamCap`
- [L641](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L641) `struct KeyedMailbox`

## [rust/engine/crates/octavius-playback/src/pcm_ring.rs](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs)

- [L31](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L31) `struct RingStats`
- [L41](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L41) `struct PcmRing`

## [rust/engine/crates/octavius-playback/src/scene/context.rs](../../rust/engine/crates/octavius-playback/src/scene/context.rs)

- [L27](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L27) `enum PreviewBackend`
- [L50](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L50) `enum GpuBackendPolicy`
- [L111](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L111) `enum GpuRender`
- [L148](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L148) `struct PreviewRenderContext`
- [L229](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L229) `struct GpuPreviewSlot`

## [rust/engine/crates/octavius-playback/src/scene/projection.rs](../../rust/engine/crates/octavius-playback/src/scene/projection.rs)

- [L610](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L610) `struct ActiveClipContext`

## [rust/engine/crates/octavius-playback/src/scene/rendering.rs](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs)

- [L74](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs#L74) `struct SceneStageTimings`

## [rust/engine/crates/octavius-playback/src/scene/warming.rs](../../rust/engine/crates/octavius-playback/src/scene/warming.rs)

- [L56](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L56) `enum WarmPriority`
- [L91](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L91) `struct WarmIdentity`
- [L119](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L119) `struct WarmRuntime`
- [L148](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L148) `struct WarmRequest`
- [L201](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L201) `struct WarmTelemetry`
- [L229](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L229) `struct WarmStats`
- [L331](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L331) `struct WarmRequestQueue`
- [L669](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L669) `enum PlaybackDirection`
- [L921](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L921) `struct WarmPolicyInputs`
- [L946](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L946) `struct WarmDecision`
- [L969](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L969) `struct WarmPolicyState`
- [L1304](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1304) `struct StubProvider`

## [rust/export/crates/audio/src/lib.rs](../../rust/export/crates/audio/src/lib.rs)

- [L33](../../rust/export/crates/audio/src/lib.rs#L33) `struct AacProbeKey`
- [L63](../../rust/export/crates/audio/src/lib.rs#L63) `struct DecodedCacheStats`
- [L73](../../rust/export/crates/audio/src/lib.rs#L73) `struct DecodedCacheEntry`
- [L91](../../rust/export/crates/audio/src/lib.rs#L91) `struct DecodedAudioCache`
- [L341](../../rust/export/crates/audio/src/lib.rs#L341) `struct AudioClipFailure`
- [L385](../../rust/export/crates/audio/src/lib.rs#L385) `struct MixedAudio`
- [L423](../../rust/export/crates/audio/src/lib.rs#L423) `struct StreamingAudioStats`
- [L444](../../rust/export/crates/audio/src/lib.rs#L444) `enum SourceKind`
- [L463](../../rust/export/crates/audio/src/lib.rs#L463) `struct SourceReader`
- [L849](../../rust/export/crates/audio/src/lib.rs#L849) `struct DryGen`
- [L1012](../../rust/export/crates/audio/src/lib.rs#L1012) `struct RateStage`
- [L1224](../../rust/export/crates/audio/src/lib.rs#L1224) `struct DryVoice`
- [L1291](../../rust/export/crates/audio/src/lib.rs#L1291) `struct RangeVoice`
- [L1303](../../rust/export/crates/audio/src/lib.rs#L1303) `struct ClipVoice`
- [L1840](../../rust/export/crates/audio/src/lib.rs#L1840) `struct AudioMixer`
- [L2395](../../rust/export/crates/audio/src/lib.rs#L2395) `struct TrackGroup`
- [L3437](../../rust/export/crates/audio/src/lib.rs#L3437) `struct PreparedDryClip`
- [L3628](../../rust/export/crates/audio/src/lib.rs#L3628) `enum AudioDecoderPolicy`
- [L3635](../../rust/export/crates/audio/src/lib.rs#L3635) `struct AudioDecodeReport`
- [L3644](../../rust/export/crates/audio/src/lib.rs#L3644) `struct AudioRangeMetrics`
- [L3684](../../rust/export/crates/audio/src/lib.rs#L3684) `struct DecodedAudioData`

## [rust/export/crates/color/src/frame.rs](../../rust/export/crates/color/src/frame.rs)

- [L39](../../rust/export/crates/color/src/frame.rs#L39) `enum ChannelOrder`
- [L49](../../rust/export/crates/color/src/frame.rs#L49) `enum PixelFormat`
- [L102](../../rust/export/crates/color/src/frame.rs#L102) `enum AlphaMode`
- [L113](../../rust/export/crates/color/src/frame.rs#L113) `struct TimeBase`
- [L141](../../rust/export/crates/color/src/frame.rs#L141) `struct FrameTimestamp`
- [L156](../../rust/export/crates/color/src/frame.rs#L156) `struct FrameId`
- [L160](../../rust/export/crates/color/src/frame.rs#L160) `enum FrameError`
- [L197](../../rust/export/crates/color/src/frame.rs#L197) `struct FrameDescriptor`
- [L310](../../rust/export/crates/color/src/frame.rs#L310) `struct CanonicalFrame`

## [rust/export/crates/color/src/grade.rs](../../rust/export/crates/color/src/grade.rs)

- [L19](../../rust/export/crates/color/src/grade.rs#L19) `enum GradeSpace`

## [rust/export/crates/color/src/lib.rs](../../rust/export/crates/color/src/lib.rs)

- [L47](../../rust/export/crates/color/src/lib.rs#L47) `enum Matrix`
- [L90](../../rust/export/crates/color/src/lib.rs#L90) `enum Transfer`
- [L132](../../rust/export/crates/color/src/lib.rs#L132) `enum Primaries`
- [L171](../../rust/export/crates/color/src/lib.rs#L171) `enum Range`
- [L180](../../rust/export/crates/color/src/lib.rs#L180) `struct ColorInfo`
- [L191](../../rust/export/crates/color/src/lib.rs#L191) `struct HdrMetadata`

## [rust/export/crates/color/src/log.rs](../../rust/export/crates/color/src/log.rs)

- [L13](../../rust/export/crates/color/src/log.rs#L13) `enum Domain`
- [L22](../../rust/export/crates/color/src/log.rs#L22) `enum LogCurve`

## [rust/export/crates/color/src/lut/mod.rs](../../rust/export/crates/color/src/lut/mod.rs)

- [L25](../../rust/export/crates/color/src/lut/mod.rs#L25) `struct Lut1d`
- [L55](../../rust/export/crates/color/src/lut/mod.rs#L55) `struct Lut3d`
- [L148](../../rust/export/crates/color/src/lut/mod.rs#L148) `struct Lut`
- [L156](../../rust/export/crates/color/src/lut/mod.rs#L156) `enum LutFormat`

## [rust/export/crates/color/src/source.rs](../../rust/export/crates/color/src/source.rs)

- [L58](../../rust/export/crates/color/src/source.rs#L58) `enum Tagged`
- [L104](../../rust/export/crates/color/src/source.rs#L104) `struct RawColorTags`
- [L114](../../rust/export/crates/color/src/source.rs#L114) `struct SourceColorMetadata`
- [L223](../../rust/export/crates/color/src/source.rs#L223) `enum ConversionBackend`
- [L240](../../rust/export/crates/color/src/source.rs#L240) `enum ConversionChoice`
- [L266](../../rust/export/crates/color/src/source.rs#L266) `struct ConversionRecord`
- [L286](../../rust/export/crates/color/src/source.rs#L286) `struct ColorAssumptions`
- [L311](../../rust/export/crates/color/src/source.rs#L311) `struct DecodedColorMetadata`

## [rust/export/crates/color/src/spaces.rs](../../rust/export/crates/color/src/spaces.rs)

- [L14](../../rust/export/crates/color/src/spaces.rs#L14) `type Mat3`
- [L20](../../rust/export/crates/color/src/spaces.rs#L20) `enum Gamut`
- [L133](../../rust/export/crates/color/src/spaces.rs#L133) `enum Curve`
- [L147](../../rust/export/crates/color/src/spaces.rs#L147) `enum ColorSpace`
- [L300](../../rust/export/crates/color/src/spaces.rs#L300) `enum WorkingSpace`
- [L344](../../rust/export/crates/color/src/spaces.rs#L344) `struct ColorPipeline`

## [rust/export/crates/color/src/transform.rs](../../rust/export/crates/color/src/transform.rs)

- [L69](../../rust/export/crates/color/src/transform.rs#L69) `struct DecodeTable`
- [L123](../../rust/export/crates/color/src/transform.rs#L123) `struct ToneMap`
- [L179](../../rust/export/crates/color/src/transform.rs#L179) `struct InputTransform`
- [L276](../../rust/export/crates/color/src/transform.rs#L276) `struct OutputTransform`

## [rust/export/crates/decoder/src/asset_store.rs](../../rust/export/crates/decoder/src/asset_store.rs)

- [L189](../../rust/export/crates/decoder/src/asset_store.rs#L189) `struct AssetStore`

## [rust/export/crates/decoder/src/audio_provider.rs](../../rust/export/crates/decoder/src/audio_provider.rs)

- [L79](../../rust/export/crates/decoder/src/audio_provider.rs#L79) `struct AudioProvider`
- [L354](../../rust/export/crates/decoder/src/audio_provider.rs#L354) `struct AudioSourceKey`
- [L375](../../rust/export/crates/decoder/src/audio_provider.rs#L375) `type GeometryTuple`
- [L413](../../rust/export/crates/decoder/src/audio_provider.rs#L413) `struct PersistentFfmpegDecoder`
- [L432](../../rust/export/crates/decoder/src/audio_provider.rs#L432) `struct IncompleteAudioWindow`
- [L667](../../rust/export/crates/decoder/src/audio_provider.rs#L667) `struct PipeTrace`
- [L725](../../rust/export/crates/decoder/src/audio_provider.rs#L725) `trait AudioPipe`
- [L887](../../rust/export/crates/decoder/src/audio_provider.rs#L887) `struct DecoderPool`
- [L898](../../rust/export/crates/decoder/src/audio_provider.rs#L898) `struct DecoderLease`
- [L1410](../../rust/export/crates/decoder/src/audio_provider.rs#L1410) `type Pool`
- [L1411](../../rust/export/crates/decoder/src/audio_provider.rs#L1411) `struct TestDecoder`

## [rust/export/crates/decoder/src/audio_stage_trace.rs](../../rust/export/crates/decoder/src/audio_stage_trace.rs)

- [L14](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L14) `struct FileTime`
- [L42](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L42) `struct Context`
- [L59](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L59) `struct ContextGuard`
- [L96](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L96) `struct Stage`
- [L131](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L131) `enum ProducerKind`
- [L133](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L133) `struct Aggregate`
- [L134](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L134) `struct ProducerStats`
- [L138](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L138) `struct ProducerStage`
- [L183](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L183) `struct Identity`

## [rust/export/crates/decoder/src/decoder_policy.rs](../../rust/export/crates/decoder/src/decoder_policy.rs)

- [L50](../../rust/export/crates/decoder/src/decoder_policy.rs#L50) `struct DecoderPolicyError`
- [L71](../../rust/export/crates/decoder/src/decoder_policy.rs#L71) `struct FactoryFacts`
- [L84](../../rust/export/crates/decoder/src/decoder_policy.rs#L84) `struct DemotionPlan`
- [L101](../../rust/export/crates/decoder/src/decoder_policy.rs#L101) `struct DecoderPolicyResult`
- [L158](../../rust/export/crates/decoder/src/decoder_policy.rs#L158) `enum HwDecodeDecision`

## [rust/export/crates/decoder/src/ffmpeg.rs](../../rust/export/crates/decoder/src/ffmpeg.rs)

- [L54](../../rust/export/crates/decoder/src/ffmpeg.rs#L54) `struct VideoInfo`

## [rust/export/crates/decoder/src/ffmpeg/capabilities.rs](../../rust/export/crates/decoder/src/ffmpeg/capabilities.rs)

- [L19](../../rust/export/crates/decoder/src/ffmpeg/capabilities.rs#L19) `type CacheKey`
- [L23](../../rust/export/crates/decoder/src/ffmpeg/capabilities.rs#L23) `struct FfmpegCapabilities`
- [L192](../../rust/export/crates/decoder/src/ffmpeg/capabilities.rs#L192) `enum CapabilityError`

## [rust/export/crates/decoder/src/ffmpeg/diagnostics.rs](../../rust/export/crates/decoder/src/ffmpeg/diagnostics.rs)

- [L26](../../rust/export/crates/decoder/src/ffmpeg/diagnostics.rs#L26) `enum FfmpegIntegrityError`
- [L44](../../rust/export/crates/decoder/src/ffmpeg/diagnostics.rs#L44) `enum FfmpegMissing`
- [L56](../../rust/export/crates/decoder/src/ffmpeg/diagnostics.rs#L56) `enum FfmpegVersionMismatch`
- [L68](../../rust/export/crates/decoder/src/ffmpeg/diagnostics.rs#L68) `enum FfmpegTimeout`

## [rust/export/crates/decoder/src/ffmpeg/resolver.rs](../../rust/export/crates/decoder/src/ffmpeg/resolver.rs)

- [L34](../../rust/export/crates/decoder/src/ffmpeg/resolver.rs#L34) `struct PinnedBuild`
- [L136](../../rust/export/crates/decoder/src/ffmpeg/resolver.rs#L136) `enum FfmpegBuildError`

## [rust/export/crates/decoder/src/ffmpeg/version.rs](../../rust/export/crates/decoder/src/ffmpeg/version.rs)

- [L127](../../rust/export/crates/decoder/src/ffmpeg/version.rs#L127) `struct ValidatedBuild`

## [rust/export/crates/decoder/src/formats.rs](../../rust/export/crates/decoder/src/formats.rs)

- [L52](../../rust/export/crates/decoder/src/formats.rs#L52) `enum MediaClass`
- [L655](../../rust/export/crates/decoder/src/formats.rs#L655) `enum DetectionSource`

## [rust/export/crates/decoder/src/gstreamer_provider.rs](../../rust/export/crates/decoder/src/gstreamer_provider.rs)

- [L153](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L153) `struct GstFrameEnvelope`
- [L164](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L164) `struct HeldCloneDiagnostics`
- [L172](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L172) `struct HeldCloneStats`
- [L340](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L340) `enum StillPollAction`
- [L408](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L408) `enum ReaderState`
- [L454](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L454) `struct WindowQueue`
- [L977](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L977) `struct GstWindow`
- [L1106](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1106) `struct ReaderCounters`
- [L1118](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1118) `struct PipelineTeardown`
- [L1827](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1827) `struct GStreamerVideoProvider`

## [rust/export/crates/decoder/src/image_provider.rs](../../rust/export/crates/decoder/src/image_provider.rs)

- [L10](../../rust/export/crates/decoder/src/image_provider.rs#L10) `struct ImageProvider`

## [rust/export/crates/decoder/src/media_identity.rs](../../rust/export/crates/decoder/src/media_identity.rs)

- [L41](../../rust/export/crates/decoder/src/media_identity.rs#L41) `struct MediaContentId`
- [L54](../../rust/export/crates/decoder/src/media_identity.rs#L54) `struct SourceIdentity`
- [L95](../../rust/export/crates/decoder/src/media_identity.rs#L95) `struct CachedIdentity`

## [rust/export/crates/decoder/src/prefetch.rs](../../rust/export/crates/decoder/src/prefetch.rs)

- [L11](../../rust/export/crates/decoder/src/prefetch.rs#L11) `struct PrefetchBuffer`
- [L157](../../rust/export/crates/decoder/src/prefetch.rs#L157) `struct PrefetchProvider`
- [L228](../../rust/export/crates/decoder/src/prefetch.rs#L228) `struct MockProvider`

## [rust/export/crates/decoder/src/still_decode.rs](../../rust/export/crates/decoder/src/still_decode.rs)

- [L27](../../rust/export/crates/decoder/src/still_decode.rs#L27) `struct PrivateStillSpec`

## [rust/export/crates/decoder/src/still_timeline.rs](../../rust/export/crates/decoder/src/still_timeline.rs)

- [L24](../../rust/export/crates/decoder/src/still_timeline.rs#L24) `struct DecodeTimeline`
- [L34](../../rust/export/crates/decoder/src/still_timeline.rs#L34) `struct DecodeStage`
- [L83](../../rust/export/crates/decoder/src/still_timeline.rs#L83) `struct TimelineScope`

## [rust/export/crates/decoder/src/streaming/canonical.rs](../../rust/export/crates/decoder/src/streaming/canonical.rs)

- [L259](../../rust/export/crates/decoder/src/streaming/canonical.rs#L259) `struct FixtureDir`
- [L323](../../rust/export/crates/decoder/src/streaming/canonical.rs#L323) `struct Fixture`
- [L348](../../rust/export/crates/decoder/src/streaming/canonical.rs#L348) `struct Fixture`
- [L402](../../rust/export/crates/decoder/src/streaming/canonical.rs#L402) `struct Fixture`

## [rust/export/crates/decoder/src/streaming/process.rs](../../rust/export/crates/decoder/src/streaming/process.rs)

- [L26](../../rust/export/crates/decoder/src/streaming/process.rs#L26) `type ChildContainmentHook`
- [L49](../../rust/export/crates/decoder/src/streaming/process.rs#L49) `enum ContainmentOutcome`
- [L80](../../rust/export/crates/decoder/src/streaming/process.rs#L80) `enum GlobalAdmission`

## [rust/export/crates/decoder/src/streaming/pts.rs](../../rust/export/crates/decoder/src/streaming/pts.rs)

- [L6](../../rust/export/crates/decoder/src/streaming/pts.rs#L6) `struct ShowInfoClock`

## [rust/export/crates/decoder/src/streaming/types.rs](../../rust/export/crates/decoder/src/streaming/types.rs)

- [L130](../../rust/export/crates/decoder/src/streaming/types.rs#L130) `struct StreamOpRecord`
- [L194](../../rust/export/crates/decoder/src/streaming/types.rs#L194) `enum StreamPixelFormat`
- [L232](../../rust/export/crates/decoder/src/streaming/types.rs#L232) `struct Shared`
- [L305](../../rust/export/crates/decoder/src/streaming/types.rs#L305) `struct CanonicalHeld`
- [L312](../../rust/export/crates/decoder/src/streaming/types.rs#L312) `struct Stream`
- [L343](../../rust/export/crates/decoder/src/streaming/types.rs#L343) `struct StreamingVideoProvider`
- [L499](../../rust/export/crates/decoder/src/streaming/types.rs#L499) `enum StreamState`
- [L592](../../rust/export/crates/decoder/src/streaming/types.rs#L592) `struct WindowLimiter`
- [L650](../../rust/export/crates/decoder/src/streaming/types.rs#L650) `struct GlobalWindowGuard`

## [rust/export/crates/decoder/src/types.rs](../../rust/export/crates/decoder/src/types.rs)

- [L11](../../rust/export/crates/decoder/src/types.rs#L11) `struct VideoFrame`
- [L32](../../rust/export/crates/decoder/src/types.rs#L32) `enum FramePayloadProblem`
- [L96](../../rust/export/crates/decoder/src/types.rs#L96) `struct PreviewDecodeConfig`
- [L411](../../rust/export/crates/decoder/src/types.rs#L411) `enum PreviewFrameTransport`
- [L420](../../rust/export/crates/decoder/src/types.rs#L420) `struct SourceDecodeInfo`
- [L454](../../rust/export/crates/decoder/src/types.rs#L454) `struct SourceDecodePolicy`
- [L647](../../rust/export/crates/decoder/src/types.rs#L647) `struct DecodedAudio`
- [L673](../../rust/export/crates/decoder/src/types.rs#L673) `struct DecodeStallSummary`
- [L717](../../rust/export/crates/decoder/src/types.rs#L717) `struct StreamDiagnostics`
- [L808](../../rust/export/crates/decoder/src/types.rs#L808) `enum CanonicalFetch`
- [L823](../../rust/export/crates/decoder/src/types.rs#L823) `trait FrameProvider`

## [rust/export/crates/decoder/src/video_provider.rs](../../rust/export/crates/decoder/src/video_provider.rs)

- [L307](../../rust/export/crates/decoder/src/video_provider.rs#L307) `struct VideoProvider`

## [rust/export/crates/evaluation/src/clip_eval/masks.rs](../../rust/export/crates/evaluation/src/clip_eval/masks.rs)

- [L17](../../rust/export/crates/evaluation/src/clip_eval/masks.rs#L17) `struct MaskTimes`

## [rust/export/crates/evaluation/src/clip_eval/source_time.rs](../../rust/export/crates/evaluation/src/clip_eval/source_time.rs)

- [L18](../../rust/export/crates/evaluation/src/clip_eval/source_time.rs#L18) `struct SourceTime`

## [rust/export/crates/gpu/src/canonical.rs](../../rust/export/crates/gpu/src/canonical.rs)

- [L69](../../rust/export/crates/gpu/src/canonical.rs#L69) `struct GpuCanonicalFrame`
- [L76](../../rust/export/crates/gpu/src/canonical.rs#L76) `enum GpuFrameError`
- [L226](../../rust/export/crates/gpu/src/canonical.rs#L226) `enum GpuRepresentation`
- [L446](../../rust/export/crates/gpu/src/canonical.rs#L446) `struct CanonicalUploadTimings`

## [rust/export/crates/gpu/src/device.rs](../../rust/export/crates/gpu/src/device.rs)

- [L47](../../rust/export/crates/gpu/src/device.rs#L47) `struct GpuDevice`
- [L55](../../rust/export/crates/gpu/src/device.rs#L55) `struct GpuDeviceInner`
- [L84](../../rust/export/crates/gpu/src/device.rs#L84) `type Target`

## [rust/export/crates/gpu/src/executor/effects/shader.rs](../../rust/export/crates/gpu/src/executor/effects/shader.rs)

- [L48](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L48) `struct EffectParams`
- [L76](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L76) `struct VertexOutput`

## [rust/export/crates/gpu/src/executor/fp16.rs](../../rust/export/crates/gpu/src/executor/fp16.rs)

- [L17](../../rust/export/crates/gpu/src/executor/fp16.rs#L17) `struct Fp16TransitionParams`
- [L29](../../rust/export/crates/gpu/src/executor/fp16.rs#L29) `struct Fp16TemporalParams`
- [L52](../../rust/export/crates/gpu/src/executor/fp16.rs#L52) `struct VertexOutput`

## [rust/export/crates/gpu/src/executor/matte_texture.rs](../../rust/export/crates/gpu/src/executor/matte_texture.rs)

- [L16](../../rust/export/crates/gpu/src/executor/matte_texture.rs#L16) `struct MatteBinding`

## [rust/export/crates/gpu/src/executor/transform.rs](../../rust/export/crates/gpu/src/executor/transform.rs)

- [L611](../../rust/export/crates/gpu/src/executor/transform.rs#L611) `struct CropParams`
- [L614](../../rust/export/crates/gpu/src/executor/transform.rs#L614) `struct VertexOutput`

## [rust/export/crates/gpu/src/executor/types.rs](../../rust/export/crates/gpu/src/executor/types.rs)

- [L130](../../rust/export/crates/gpu/src/executor/types.rs#L130) `type PipelinePair`
- [L165](../../rust/export/crates/gpu/src/executor/types.rs#L165) `struct GpuFetchFailure`
- [L183](../../rust/export/crates/gpu/src/executor/types.rs#L183) `enum GpuFetchFailureReason`
- [L216](../../rust/export/crates/gpu/src/executor/types.rs#L216) `struct GpuNodeTimings`
- [L256](../../rust/export/crates/gpu/src/executor/types.rs#L256) `struct MatteTextureKey`
- [L265](../../rust/export/crates/gpu/src/executor/types.rs#L265) `struct RenderGraphExecutor`
- [L447](../../rust/export/crates/gpu/src/executor/types.rs#L447) `struct UniformRingState`
- [L483](../../rust/export/crates/gpu/src/executor/types.rs#L483) `struct SubmissionBatchState`
- [L517](../../rust/export/crates/gpu/src/executor/types.rs#L517) `struct SubmissionBatchGuard`
- [L562](../../rust/export/crates/gpu/src/executor/types.rs#L562) `struct TexturePoolKey`

## [rust/export/crates/gpu/src/readback_ring.rs](../../rust/export/crates/gpu/src/readback_ring.rs)

- [L44](../../rust/export/crates/gpu/src/readback_ring.rs#L44) `struct ReadbackSlot`
- [L60](../../rust/export/crates/gpu/src/readback_ring.rs#L60) `struct ReadbackRing`
- [L74](../../rust/export/crates/gpu/src/readback_ring.rs#L74) `struct ReadbackLease`

## [rust/export/crates/gpu/src/shader_cache.rs](../../rust/export/crates/gpu/src/shader_cache.rs)

- [L4](../../rust/export/crates/gpu/src/shader_cache.rs#L4) `struct ShaderCache`

## [rust/export/crates/gpu/src/shaders/common.rs](../../rust/export/crates/gpu/src/shaders/common.rs)

- [L2](../../rust/export/crates/gpu/src/shaders/common.rs#L2) `struct VertexOutput`
- [L26](../../rust/export/crates/gpu/src/shaders/common.rs#L26) `struct VertexOutput`
- [L42](../../rust/export/crates/gpu/src/shaders/common.rs#L42) `struct TransformParams`
- [L55](../../rust/export/crates/gpu/src/shaders/common.rs#L55) `struct VertexOutput`
- [L121](../../rust/export/crates/gpu/src/shaders/common.rs#L121) `struct TransformParams`

## [rust/export/crates/gpu/src/shaders/composite.rs](../../rust/export/crates/gpu/src/shaders/composite.rs)

- [L14](../../rust/export/crates/gpu/src/shaders/composite.rs#L14) `struct CompositeParams`
- [L24](../../rust/export/crates/gpu/src/shaders/composite.rs#L24) `struct VertexOutput`
- [L270](../../rust/export/crates/gpu/src/shaders/composite.rs#L270) `struct MaskParams`
- [L299](../../rust/export/crates/gpu/src/shaders/composite.rs#L299) `struct VertexOutput`
- [L548](../../rust/export/crates/gpu/src/shaders/composite.rs#L548) `struct MaskUniformParams`
- [L637](../../rust/export/crates/gpu/src/shaders/composite.rs#L637) `struct CompositeParams`

## [rust/export/crates/gpu/src/shaders/dissolve.rs](../../rust/export/crates/gpu/src/shaders/dissolve.rs)

- [L7](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L7) `struct DissolveParams`
- [L12](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L12) `struct VertexOutput`
- [L36](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L36) `struct AdditiveParams`
- [L41](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L41) `struct VertexOutput`
- [L67](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L67) `struct NonAddParams`
- [L70](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L70) `struct VertexOutput`
- [L109](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L109) `struct FilmParams`
- [L112](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L112) `struct VertexOutput`
- [L176](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L176) `struct DipParams`
- [L181](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L181) `struct VertexOutput`
- [L222](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L222) `struct DipWhiteParams`
- [L231](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L231) `struct VertexOutput`

## [rust/export/crates/gpu/src/shaders/effects.rs](../../rust/export/crates/gpu/src/shaders/effects.rs)

- [L6](../../rust/export/crates/gpu/src/shaders/effects.rs#L6) `struct OverlayParams`
- [L20](../../rust/export/crates/gpu/src/shaders/effects.rs#L20) `struct VertexOutput`
- [L103](../../rust/export/crates/gpu/src/shaders/effects.rs#L103) `struct DistortionParams`
- [L120](../../rust/export/crates/gpu/src/shaders/effects.rs#L120) `struct VertexOutput`
- [L481](../../rust/export/crates/gpu/src/shaders/effects.rs#L481) `struct PerspectiveParams`
- [L491](../../rust/export/crates/gpu/src/shaders/effects.rs#L491) `struct VertexOutput`

## [rust/export/crates/gpu/src/shaders/fp16.rs](../../rust/export/crates/gpu/src/shaders/fp16.rs)

- [L24](../../rust/export/crates/gpu/src/shaders/fp16.rs#L24) `struct CompositeParams`
- [L34](../../rust/export/crates/gpu/src/shaders/fp16.rs#L34) `struct VertexOutput`
- [L219](../../rust/export/crates/gpu/src/shaders/fp16.rs#L219) `struct TemporalParams`
- [L227](../../rust/export/crates/gpu/src/shaders/fp16.rs#L227) `struct VertexOutput`
- [L249](../../rust/export/crates/gpu/src/shaders/fp16.rs#L249) `struct Fp16TransitionParams`
- [L258](../../rust/export/crates/gpu/src/shaders/fp16.rs#L258) `struct VertexOutput`

## [rust/export/crates/gpu/src/shaders/grading.rs](../../rust/export/crates/gpu/src/shaders/grading.rs)

- [L28](../../rust/export/crates/gpu/src/shaders/grading.rs#L28) `struct GradingParams`
- [L81](../../rust/export/crates/gpu/src/shaders/grading.rs#L81) `struct VertexOutput`

## [rust/export/crates/gpu/src/shaders/iris.rs](../../rust/export/crates/gpu/src/shaders/iris.rs)

- [L7](../../rust/export/crates/gpu/src/shaders/iris.rs#L7) `struct IrisParams`
- [L15](../../rust/export/crates/gpu/src/shaders/iris.rs#L15) `struct VertexOutput`
- [L51](../../rust/export/crates/gpu/src/shaders/iris.rs#L51) `struct IrisBoxParams`
- [L56](../../rust/export/crates/gpu/src/shaders/iris.rs#L56) `struct VertexOutput`
- [L78](../../rust/export/crates/gpu/src/shaders/iris.rs#L78) `struct StarParams`
- [L83](../../rust/export/crates/gpu/src/shaders/iris.rs#L83) `struct VertexOutput`
- [L112](../../rust/export/crates/gpu/src/shaders/iris.rs#L112) `struct IrisDiamondParams`
- [L117](../../rust/export/crates/gpu/src/shaders/iris.rs#L117) `struct VertexOutput`
- [L142](../../rust/export/crates/gpu/src/shaders/iris.rs#L142) `struct IrisCrossParams`
- [L147](../../rust/export/crates/gpu/src/shaders/iris.rs#L147) `struct VertexOutput`

## [rust/export/crates/gpu/src/shaders/motion.rs](../../rust/export/crates/gpu/src/shaders/motion.rs)

- [L7](../../rust/export/crates/gpu/src/shaders/motion.rs#L7) `struct MaskWipeParams`
- [L27](../../rust/export/crates/gpu/src/shaders/motion.rs#L27) `struct VertexOutput`
- [L162](../../rust/export/crates/gpu/src/shaders/motion.rs#L162) `struct MosaicParams`
- [L165](../../rust/export/crates/gpu/src/shaders/motion.rs#L165) `struct VertexOutput`
- [L206](../../rust/export/crates/gpu/src/shaders/motion.rs#L206) `struct PushParams`
- [L212](../../rust/export/crates/gpu/src/shaders/motion.rs#L212) `struct VertexOutput`
- [L259](../../rust/export/crates/gpu/src/shaders/motion.rs#L259) `struct SlideParams`
- [L265](../../rust/export/crates/gpu/src/shaders/motion.rs#L265) `struct VertexOutput`
- [L304](../../rust/export/crates/gpu/src/shaders/motion.rs#L304) `struct PagePeelParams`
- [L309](../../rust/export/crates/gpu/src/shaders/motion.rs#L309) `struct VertexOutput`
- [L353](../../rust/export/crates/gpu/src/shaders/motion.rs#L353) `struct PageTurnParams`
- [L358](../../rust/export/crates/gpu/src/shaders/motion.rs#L358) `struct VertexOutput`

## [rust/export/crates/gpu/src/shaders/transitions.rs](../../rust/export/crates/gpu/src/shaders/transitions.rs)

- [L10](../../rust/export/crates/gpu/src/shaders/transitions.rs#L10) `struct TransformParams`
- [L22](../../rust/export/crates/gpu/src/shaders/transitions.rs#L22) `struct VertexOutput`

## [rust/export/crates/gpu/src/shaders/wipes.rs](../../rust/export/crates/gpu/src/shaders/wipes.rs)

- [L6](../../rust/export/crates/gpu/src/shaders/wipes.rs#L6) `struct WipeParams`
- [L26](../../rust/export/crates/gpu/src/shaders/wipes.rs#L26) `struct VertexOutput`
- [L157](../../rust/export/crates/gpu/src/shaders/wipes.rs#L157) `struct MaskWipeParams`
- [L177](../../rust/export/crates/gpu/src/shaders/wipes.rs#L177) `struct VertexOutput`
- [L493](../../rust/export/crates/gpu/src/shaders/wipes.rs#L493) `struct WipeParams`
- [L500](../../rust/export/crates/gpu/src/shaders/wipes.rs#L500) `struct VertexOutput`
- [L541](../../rust/export/crates/gpu/src/shaders/wipes.rs#L541) `struct ClockWipeParams`
- [L550](../../rust/export/crates/gpu/src/shaders/wipes.rs#L550) `struct VertexOutput`

## [rust/export/crates/gpu/src/surface.rs](../../rust/export/crates/gpu/src/surface.rs)

- [L34](../../rust/export/crates/gpu/src/surface.rs#L34) `enum SurfacePresentError`
- [L68](../../rust/export/crates/gpu/src/surface.rs#L68) `enum PresentResult`
- [L77](../../rust/export/crates/gpu/src/surface.rs#L77) `struct GpuPresentTrace`
- [L87](../../rust/export/crates/gpu/src/surface.rs#L87) `struct GpuPresentTraceEvent`
- [L102](../../rust/export/crates/gpu/src/surface.rs#L102) `struct TraceReadbackPermit`
- [L123](../../rust/export/crates/gpu/src/surface.rs#L123) `struct SurfacePresenter`

## [rust/export/crates/gpu/src/surface/blit.rs](../../rust/export/crates/gpu/src/surface/blit.rs)

- [L22](../../rust/export/crates/gpu/src/surface/blit.rs#L22) `struct VertexOutput`
- [L43](../../rust/export/crates/gpu/src/surface/blit.rs#L43) `struct VertexOutput`

## [rust/export/crates/gpu/src/surface/overlay.rs](../../rust/export/crates/gpu/src/surface/overlay.rs)

- [L6](../../rust/export/crates/gpu/src/surface/overlay.rs#L6) `enum OverlayShape`
- [L25](../../rust/export/crates/gpu/src/surface/overlay.rs#L25) `struct SurfaceOverlay`
- [L32](../../rust/export/crates/gpu/src/surface/overlay.rs#L32) `struct Vertex`
- [L37](../../rust/export/crates/gpu/src/surface/overlay.rs#L37) `struct OverlayRenderer`
- [L51](../../rust/export/crates/gpu/src/surface/overlay.rs#L51) `struct VertexOut`

## [rust/export/crates/protocol/src/rendering_profile.rs](../../rust/export/crates/protocol/src/rendering_profile.rs)

- [L20](../../rust/export/crates/protocol/src/rendering_profile.rs#L20) `enum RenderingProfile`
- [L76](../../rust/export/crates/protocol/src/rendering_profile.rs#L76) `type Err`

## [rust/export/crates/render-graph/src/types.rs](../../rust/export/crates/render-graph/src/types.rs)

- [L13](../../rust/export/crates/render-graph/src/types.rs#L13) `enum ColorSpace`
- [L21](../../rust/export/crates/render-graph/src/types.rs#L21) `enum WorkingFormat`
- [L77](../../rust/export/crates/render-graph/src/types.rs#L77) `struct RenderGraph`
- [L91](../../rust/export/crates/render-graph/src/types.rs#L91) `enum AlphaMode`
- [L105](../../rust/export/crates/render-graph/src/types.rs#L105) `struct Port`
- [L130](../../rust/export/crates/render-graph/src/types.rs#L130) `struct MediaTemporalBlend`
- [L140](../../rust/export/crates/render-graph/src/types.rs#L140) `enum RenderNode`
- [L338](../../rust/export/crates/render-graph/src/types.rs#L338) `struct EffectOp`
- [L368](../../rust/export/crates/render-graph/src/types.rs#L368) `enum RenderGraphBuildError`
- [L407](../../rust/export/crates/render-graph/src/types.rs#L407) `struct LayerRect`
- [L420](../../rust/export/crates/render-graph/src/types.rs#L420) `struct LayerTransform`
- [L428](../../rust/export/crates/render-graph/src/types.rs#L428) `struct CompositeLayer`
- [L512](../../rust/export/crates/render-graph/src/types.rs#L512) `struct MaskParams`
- [L563](../../rust/export/crates/render-graph/src/types.rs#L563) `enum MaskShape`

## [rust/export/crates/renderer/src/fonts.rs](../../rust/export/crates/renderer/src/fonts.rs)

- [L28](../../rust/export/crates/renderer/src/fonts.rs#L28) `enum FontStoreTimeout`

## [rust/export/crates/renderer/src/pipeline.rs](../../rust/export/crates/renderer/src/pipeline.rs)

- [L64](../../rust/export/crates/renderer/src/pipeline.rs#L64) `struct SharedGpuDevice`
- [L69](../../rust/export/crates/renderer/src/pipeline.rs#L69) `struct SharedGpuDeviceInner`
- [L278](../../rust/export/crates/renderer/src/pipeline.rs#L278) `enum Backend`
- [L473](../../rust/export/crates/renderer/src/pipeline.rs#L473) `struct RenderPipeline`
- [L1704](../../rust/export/crates/renderer/src/pipeline.rs#L1704) `struct ThreadWake`

## [rust/export/crates/renderer/src/types.rs](../../rust/export/crates/renderer/src/types.rs)

- [L20](../../rust/export/crates/renderer/src/types.rs#L20) `struct RenderedFrame`
- [L187](../../rust/export/crates/renderer/src/types.rs#L187) `enum PreviewRenderCancelled`
- [L208](../../rust/export/crates/renderer/src/types.rs#L208) `struct RasterStageTimings`
- [L269](../../rust/export/crates/renderer/src/types.rs#L269) `struct CompositeDetail`
- [L318](../../rust/export/crates/renderer/src/types.rs#L318) `struct SectionTimer`
- [L350](../../rust/export/crates/renderer/src/types.rs#L350) `struct TimelineRenderer`
- [L389](../../rust/export/crates/renderer/src/types.rs#L389) `struct FrameFetchFailure`
- [L407](../../rust/export/crates/renderer/src/types.rs#L407) `enum FrameFetchFailureReason`
- [L448](../../rust/export/crates/renderer/src/types.rs#L448) `struct TemporalFrameCache`
