# Rust source signature index

Mechanical declaration index for selected native, decoder, renderer, GPU, colour, audio and scene modules. Signatures are copied from the working tree. File and line identify the enclosing implementation. This is a navigation aid, not a call graph or proof of reachability. Inline test modules may appear. Macro-generated functions and declarations with unsupported syntax may be absent. See [the connection ledger](06-connections.md) and [scheduling](05-scheduling.md) for semantics.

## [apps/desktop/src-tauri/src/commands/playback.rs](../../apps/desktop/src-tauri/src/commands/playback.rs)

- [L8](../../apps/desktop/src-tauri/src/commands/playback.rs#L8) `pub(crate) fn live_transport_during_preview(state: &AppState) -> Option<PlaybackTransport>`
- [L35](../../apps/desktop/src-tauri/src/commands/playback.rs#L35) `pub(crate) fn gpu_warm_wanted(shared: &ner_renderer::SharedGpuDevice) -> bool`
- [L49](../../apps/desktop/src-tauri/src/commands/playback.rs#L49) `pub(crate) fn gpu_warm_plan( slot_filled: bool, policy: octavius_playback::scene::GpuBackendPolicy, ) -> bool`
- [L63](../../apps/desktop/src-tauri/src/commands/playback.rs#L63) `pub(crate) fn warm_shared_gpu_device(shared: &ner_renderer::SharedGpuDevice)`
- [L77](../../apps/desktop/src-tauri/src/commands/playback.rs#L77) `pub(crate) fn warm_shared_gpu_device_claimed(shared: &ner_renderer::SharedGpuDevice)`
- [L118](../../apps/desktop/src-tauri/src/commands/playback.rs#L118) `pub(crate) fn content_upper_ms(state: &AppState) -> f64`
- [L128](../../apps/desktop/src-tauri/src/commands/playback.rs#L128) `pub(crate) fn content_fps(state: &AppState) -> f64`
- [L134](../../apps/desktop/src-tauri/src/commands/playback.rs#L134) `pub(crate) fn content_frame_rate(state: &AppState) -> octavius_core::time::FrameRate`
- [L150](../../apps/desktop/src-tauri/src/commands/playback.rs#L150) `pub(crate) fn octavius_playback_play(state: State<'_, AppState>) -> Result<PlaybackTransport, String>`
- [L181](../../apps/desktop/src-tauri/src/commands/playback.rs#L181) `pub(crate) fn octavius_playback_pause(state: State<'_, AppState>) -> PlaybackTransport`
- [L194](../../apps/desktop/src-tauri/src/commands/playback.rs#L194) `pub(crate) fn octavius_playback_stop(state: State<'_, AppState>) -> PlaybackTransport`
- [L205](../../apps/desktop/src-tauri/src/commands/playback.rs#L205) `pub(crate) fn octavius_playback_seek( state: State<'_, AppState>, time_ms: f64, origin: Option<String>, ) -> PlaybackTransport`
- [L229](../../apps/desktop/src-tauri/src/commands/playback.rs#L229) `pub(crate) fn octavius_playback_step_frame(state: State<'_, AppState>, direction: i32) -> PlaybackTransport`
- [L236](../../apps/desktop/src-tauri/src/commands/playback.rs#L236) `pub(crate) fn octavius_playback_set_rate(state: State<'_, AppState>, rate: f64) -> PlaybackTransport`
- [L244](../../apps/desktop/src-tauri/src/commands/playback.rs#L244) `pub(crate) fn octavius_playback_set_loop( state: State<'_, AppState>, enabled: bool, in_ms: f64, out_ms: f64, ) -> PlaybackTransport`
- [L256](../../apps/desktop/src-tauri/src/commands/playback.rs#L256) `pub(crate) fn octavius_playback_get_transport(state: State<'_, AppState>) -> PlaybackTransport`
- [L270](../../apps/desktop/src-tauri/src/commands/playback.rs#L270) `pub(crate) fn octavius_playback_tick(state: State<'_, AppState>, dt_ms: f64) -> PlaybackTransport`
- [L283](../../apps/desktop/src-tauri/src/commands/playback.rs#L283) `pub(crate) fn octavius_playback_sync_from_store( state: State<'_, AppState>, playhead_ms: f64, playing: bool, rate: f64, ) -> PlaybackTransport`

## [apps/desktop/src-tauri/src/commands/preview.rs](../../apps/desktop/src-tauri/src/commands/preview.rs)

- [L42](../../apps/desktop/src-tauri/src/commands/preview.rs#L42) `pub(crate) fn octavius_preview_diagnostics(state: State<'_, AppState>) -> PreviewDiagnosticsView`
- [L50](../../apps/desktop/src-tauri/src/commands/preview.rs#L50) `pub(crate) fn preview_diagnostics_view(state: &AppState) -> PreviewDiagnosticsView`
- [L166](../../apps/desktop/src-tauri/src/commands/preview.rs#L166) `pub(crate) fn evaluated_frame_to_view(frame: &EvaluatedFrame) -> EvaluatedSceneView`
- [L246](../../apps/desktop/src-tauri/src/commands/preview.rs#L246) `pub(crate) fn octavius_evaluate_scene(state: State<'_, AppState>, time_ms: f64) -> EvaluatedSceneView`
- [L256](../../apps/desktop/src-tauri/src/commands/preview.rs#L256) `pub(crate) fn octavius_evaluate_scene_at_playhead(state: State<'_, AppState>) -> EvaluatedSceneView`
- [L349](../../apps/desktop/src-tauri/src/commands/preview.rs#L349) `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result`
- [L363](../../apps/desktop/src-tauri/src/commands/preview.rs#L363) `fn from(e: png::EncodingError) -> Self`
- [L368](../../apps/desktop/src-tauri/src/commands/preview.rs#L368) `pub(crate) fn encode_rgba_to_png(rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>, EncodePngError>`
- [L418](../../apps/desktop/src-tauri/src/commands/preview.rs#L418) `pub(crate) fn setup_us(&self) -> u64`
- [L421](../../apps/desktop/src-tauri/src/commands/preview.rs#L421) `pub(crate) fn header_us(&self) -> u64`
- [L424](../../apps/desktop/src-tauri/src/commands/preview.rs#L424) `pub(crate) fn image_data_us(&self) -> u64`
- [L427](../../apps/desktop/src-tauri/src/commands/preview.rs#L427) `pub(crate) fn writer_writes(&self) -> u64`
- [L430](../../apps/desktop/src-tauri/src/commands/preview.rs#L430) `pub(crate) fn writer_bytes(&self) -> u64`
- [L433](../../apps/desktop/src-tauri/src/commands/preview.rs#L433) `pub(crate) fn output_len(&self) -> u64`
- [L449](../../apps/desktop/src-tauri/src/commands/preview.rs#L449) `fn write(&mut self, buf: &[u8]) -> std::io::Result<usize>`
- [L462](../../apps/desktop/src-tauri/src/commands/preview.rs#L462) `fn flush(&mut self) -> std::io::Result<()>`
- [L468](../../apps/desktop/src-tauri/src/commands/preview.rs#L468) `pub(crate) fn encode_rgba_to_png_timed( rgba: &[u8], w: u32, h: u32, ) -> anyhow::Result<(Vec<u8>, PngEncodeTimings)>`
- [L480](../../apps/desktop/src-tauri/src/commands/preview.rs#L480) `pub(crate) fn encode_rgba_to_png_with_options( rgba: &[u8], w: u32, h: u32, options: PngEncodeOptions, ) -> Result<(Vec<u8>, PngEncodeTimings), EncodePngError>`
- [L549](../../apps/desktop/src-tauri/src/commands/preview.rs#L549) `pub(crate) fn octavius_cancel_export_preview(state: State<'_, AppState>, req_id: u64)`
- [L560](../../apps/desktop/src-tauri/src/commands/preview.rs#L560) `pub(crate) async fn octavius_render_frame( app: tauri::AppHandle, time_ms: f64, width: u32, height: u32, req_id: Option<u64>, reason: Option<String>, // v13 Phase 2 explicit still quality: "inspect" selects the full-canvas // InspectRaster policy; absent/any other value keeps Delivered. This is // deliberately NOT overloaded onto reason (drag/seek/manual, etc.). still_quality: Option<String>, frontend_timing: Option<crate::preview_production_diag::FrontendTiming>, ) -> Result<RenderedFrameView, String>`
- [L701](../../apps/desktop/src-tauri/src/commands/preview.rs#L701) `pub(crate) fn preview_readback_view(state: &AppState) -> Result<PreviewReadbackView, String>`
- [L737](../../apps/desktop/src-tauri/src/commands/preview.rs#L737) `pub(crate) async fn octavius_preview_readback<R: tauri::Runtime>(app: tauri::AppHandle<R>, expected_sequence: Option<u64>) -> Result<PreviewReadbackView, String>`
- [L773](../../apps/desktop/src-tauri/src/commands/preview.rs#L773) `pub(crate) fn octavius_preview_config( state: State<'_, AppState>, enabled: bool, width: u32, height: u32, rendering_profile: Option<String>, ) -> Result<PreviewConfigResponse, String>`
- [L798](../../apps/desktop/src-tauri/src/commands/preview.rs#L798) `pub(crate) fn octavius_preview_get_config(state: State<'_, AppState>) -> PreviewConfig`
- [L817](../../apps/desktop/src-tauri/src/commands/preview.rs#L817) `pub(crate) fn perf_session_id() -> String`
- [L825](../../apps/desktop/src-tauri/src/commands/preview.rs#L825) `pub(crate) async fn octavius_preview_perf_snapshot( state: State<'_, AppState>, ) -> Result<serde_json::Value, String>`
- [L846](../../apps/desktop/src-tauri/src/commands/preview.rs#L846) `pub(crate) async fn octavius_preview_perf_export( app: tauri::AppHandle, file_name: Option<String>, ) -> Result<serde_json::Value, String>`
- [L875](../../apps/desktop/src-tauri/src/commands/preview.rs#L875) `pub(crate) async fn octavius_preview_perf_reset() -> Result<serde_json::Value, String>`
- [L887](../../apps/desktop/src-tauri/src/commands/preview.rs#L887) `pub(crate) fn cached_frame_rgba(cache: &parking_lot::Mutex<FrameCache>, key: FrameKey) -> Option<RgbaFrame>`
- [L939](../../apps/desktop/src-tauri/src/commands/preview.rs#L939) `pub(crate) fn preview_frame_is_fresh(state: &AppState, cfg: PreviewConfig, key: FrameKey) -> bool`
- [L950](../../apps/desktop/src-tauri/src/commands/preview.rs#L950) `pub(crate) fn octavius_preview_diag() -> serde_json::Value`
- [L971](../../apps/desktop/src-tauri/src/commands/preview.rs#L971) `pub(crate) fn decode_stall_totals(state: &AppState) -> std::collections::HashMap<String, u64>`
- [L1027](../../apps/desktop/src-tauri/src/commands/preview.rs#L1027) `pub(crate) fn octavius_preview_decode_diagnosis(enabled: bool)`
- [L1042](../../apps/desktop/src-tauri/src/commands/preview.rs#L1042) `pub(crate) fn current_preview_key(state: &AppState, cfg: PreviewConfig) -> FrameKey`
- [L1074](../../apps/desktop/src-tauri/src/commands/preview.rs#L1074) `pub(crate) fn encode_png_for_cache( cache: &Mutex<FrameCache>, key: FrameKey, rgba: &[u8], width: u32, height: u32, ) -> anyhow::Result<Vec<u8>>`

## [apps/desktop/src-tauri/src/commands/preview_stream.rs](../../apps/desktop/src-tauri/src/commands/preview_stream.rs)

- [L29](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L29) `pub async fn octavius_preview_attach_stream( app: AppHandle, webview: Webview, channel: tauri::ipc::JavaScriptChannelId, ) -> Result<PreviewStreamBinding, String>`
- [L100](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L100) `pub fn octavius_preview_detach_stream( app: AppHandle, context_id: Option<u64>, ) -> Result<(), String>`
- [L122](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L122) `pub fn octavius_preview_stream_status(app: AppHandle) -> Result<bool, String>`
- [L132](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L132) `pub fn octavius_preview_fetched( app: AppHandle, context_id: u64, sequence: u64, ) -> Result<(), String>`
- [L147](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L147) `pub fn octavius_preview_ack( app: AppHandle, context_id: u64, sequence: u64, ) -> Result<serde_json::Value, String>`
- [L172](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L172) `pub(crate) fn acknowledge_on_state( state: &AppState, context_id: u64, sequence: u64, ) -> (crate::monitor_presentation::AckOutcome, bool, bool, &'static str)`
- [L218](../../apps/desktop/src-tauri/src/commands/preview_stream.rs#L218) `pub fn octavius_preview_presentation_status(app: AppHandle) -> Result<serde_json::Value, String>`

## [apps/desktop/src-tauri/src/media_providers/cache.rs](../../apps/desktop/src-tauri/src/media_providers/cache.rs)

- [L29](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L29) `pub(crate) fn providers(self) -> HashMap<String, Provider>`
- [L33](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L33) `pub(crate) fn timed_out_sources(&self) -> &[String]`
- [L52](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L52) `pub(crate) fn failed_retry_delay(attempts: u32) -> Duration`
- [L57](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L57) `pub(crate) fn failed_retry_due(entry: &FailedEntry, now: Instant) -> bool`
- [L75](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L75) `pub(crate) fn needs_frame_provider(clip_type: &ClipType) -> bool`
- [L124](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L124) `fn record_failure( &mut self, src: &str, reason: String, permanent: bool, failure_base_entry: Option<PathBuf>, )`
- [L148](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L148) `pub fn new(assets_dir: PathBuf) -> Self`
- [L158](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L158) `pub fn set_decode_config(&self, config: ner_decoder::PreviewDecodeConfig)`
- [L162](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L162) `pub fn decode_config(&self) -> ner_decoder::PreviewDecodeConfig`
- [L172](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L172) `pub fn set_assets_dir(&self, assets_dir: PathBuf)`
- [L177](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L177) `pub fn assets_dir(&self) -> PathBuf`
- [L193](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L193) `pub fn snapshot(&self, project: &Project) -> HashMap<String, Provider>`
- [L201](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L201) `pub fn snapshot_with_selection( &self, project: &Project, deadline: Instant, selection: SourceSelection, registry: Option<&octavius_media::AssetRegistry>, ) -> MediaSnapshot`
- [L226](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L226) `pub fn snapshot_with_deadline(&self, project: &Project, deadline: Instant) -> MediaSnapshot`
- [L230](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L230) `fn snapshot_impl( &self, project: &Project, deadline: Instant, selection: SourceSelection, registry: Option<&octavius_media::AssetRegistry>, ) -> MediaSnapshot`
- [L539](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L539) `fn build_provider_map(&self) -> HashMap<String, Provider>`
- [L550](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L550) `pub fn provider_count(&self) -> usize`
- [L555](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L555) `pub fn failed_count(&self) -> usize`
- [L560](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L560) `pub fn failure_reason(&self, src: &str) -> Option<String>`
- [L577](../../apps/desktop/src-tauri/src/media_providers/cache.rs#L577) `pub fn unresolved_sources(&self) -> Vec<String>`

## [apps/desktop/src-tauri/src/media_providers/resolution.rs](../../apps/desktop/src-tauri/src/media_providers/resolution.rs)

- [L124](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L124) `pub(crate) fn redacted_name(path: &Path) -> String`
- [L137](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L137) `fn redacted_reference(reference: &str) -> String`
- [L149](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L149) `fn clip_asset_reference(clip: &Clip) -> Option<String>`
- [L166](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L166) `fn clip_native_path(clip: &Clip) -> Option<&str>`
- [L178](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L178) `pub(crate) fn registered_asset<'a>(project: &'a Project, reference: &str) -> Option<&'a MediaAsset>`
- [L208](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L208) `pub fn resolve_clip_asset_in_project( project: &Project, clip: &Clip, assets_dir: &Path, ) -> Result<PathBuf, AssetResolutionError>`
- [L341](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L341) `pub(crate) fn repair_reported_recently(project_id: &str, clip_id: &str, asset_id: &str) -> bool`
- [L380](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L380) `fn project_owned_fallback_path(clip: &Clip, assets_dir: &Path) -> Option<PathBuf>`
- [L440](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L440) `pub(crate) fn resolve_clip_asset_for_selection( project: &Project, clip: &Clip, assets_dir: &Path, selection: SourceSelection, registry: Option<&octavius_media::AssetRegistry>, ) -> Result<PathBuf, AssetResolutionError>`
- [L502](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L502) `fn resolve_persisted_proxy( project: &Project, clip: &Clip, assets_dir: &Path, selection: SourceSelection, proxy: &MediaProxy, original: PathBuf, ) -> Result<PathBuf, AssetResolutionError>`
- [L550](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L550) `pub(crate) fn resolve_slot_source( project: &Project, slot: &ProviderSlot, assets_dir: &Path, selection: SourceSelection, registry: Option<&octavius_media::AssetRegistry>, ) -> SlotSource`
- [L609](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L609) `pub fn resolve_waveform_asset_path( project: &Project, native_path: &str, assets_dir: &Path, ) -> Result<PathBuf, AssetResolutionError>`
- [L620](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L620) `pub fn resolve_waveform_asset_path_for( project: &Project, native_path: &str, assets_dir: &Path, asset_id: Option<&str>, ) -> Result<PathBuf, AssetResolutionError>`
- [L667](../../apps/desktop/src-tauri/src/media_providers/resolution.rs#L667) `fn waveform_owners(project: &Project, native_path: &str) -> (String, String)`

## [apps/desktop/src-tauri/src/media_providers/slots.rs](../../apps/desktop/src-tauri/src/media_providers/slots.rs)

- [L11](../../apps/desktop/src-tauri/src/media_providers/slots.rs#L11) `pub(crate) fn required_sources(project: &Project) -> HashSet<String>`
- [L46](../../apps/desktop/src-tauri/src/media_providers/slots.rs#L46) `fn cursor_candidates(project: &Project) -> Vec<ner_evaluation::cursor_slots::CursorCandidate>`
- [L70](../../apps/desktop/src-tauri/src/media_providers/slots.rs#L70) `fn transition_pairs(project: &Project) -> Vec<(String, String)>`
- [L98](../../apps/desktop/src-tauri/src/media_providers/slots.rs#L98) `pub(crate) fn allocate_provider_slots(project: &Project) -> Vec<ProviderSlot>`
- [L118](../../apps/desktop/src-tauri/src/media_providers/slots.rs#L118) `pub fn required_sources_pub(project: &Project) -> Vec<String>`
- [L133](../../apps/desktop/src-tauri/src/media_providers/slots.rs#L133) `fn open_gstreamer_video(path: &Path, timeout: Duration) -> Result<Provider, String>`
- [L141](../../apps/desktop/src-tauri/src/media_providers/slots.rs#L141) `pub(crate) fn open_provider_with_timeout( path: &Path, timeout: Duration, clip_id: &str, decode_config: ner_decoder::PreviewDecodeConfig, ) -> Result<Provider, AssetResolutionError>`
- [L166](../../apps/desktop/src-tauri/src/media_providers/slots.rs#L166) `pub(crate) fn open_provider_with_timeout_with_openers<G, F>( path: &Path, timeout: Duration, clip_id: &str, decode_config: ner_decoder::PreviewDecodeConfig, open_gstreamer: G, _ffmpeg_probe: F, ) -> Result<Provider, AssetResolutionError> where G: FnOnce(&Path, Duration) -> Result<Provider, String>, F: FnOnce(&Path, Duration) -> Result<Provider, String>,`
- [L236](../../apps/desktop/src-tauri/src/media_providers/slots.rs#L236) `fn scrub_path(message: &str, path: &Path) -> String`

## [apps/desktop/src-tauri/src/media_providers/vendor_formats.rs](../../apps/desktop/src-tauri/src/media_providers/vendor_formats.rs)

- [L46](../../apps/desktop/src-tauri/src/media_providers/vendor_formats.rs#L46) `pub fn label(self) -> &'static str`
- [L57](../../apps/desktop/src-tauri/src/media_providers/vendor_formats.rs#L57) `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result`
- [L66](../../apps/desktop/src-tauri/src/media_providers/vendor_formats.rs#L66) `pub fn vendor_format_for_path(path: &Path) -> Option<VendorSdkFormat>`

## [apps/desktop/src-tauri/src/monitor_presentation/deadline.rs](../../apps/desktop/src-tauri/src/monitor_presentation/deadline.rs)

- [L25](../../apps/desktop/src-tauri/src/monitor_presentation/deadline.rs#L25) `pub fn decide( state: &MonitorPresentation, expected: Option<&CompositionRequestIdentity>, _candidate: &CompositionIdentity, age_us: i64, deadline_us: i64, grace_us: i64, audio_master: bool, drift_us: i64, newer_available: bool, coverage_us: i64, matches_expected: bool, ) -> PresentationDecision`
- [L101](../../apps/desktop/src-tauri/src/monitor_presentation/deadline.rs#L101) `pub fn apply(&mut self, decision: PresentationDecision, first_frame: bool)`

## [apps/desktop/src-tauri/src/monitor_presentation/identity.rs](../../apps/desktop/src-tauri/src/monitor_presentation/identity.rs)

- [L60](../../apps/desktop/src-tauri/src/monitor_presentation/identity.rs#L60) `pub fn same_presentation_content(&self, other: &Self) -> bool`
- [L92](../../apps/desktop/src-tauri/src/monitor_presentation/identity.rs#L92) `pub fn composition(&self) -> &CompositionRequestIdentity`
- [L102](../../apps/desktop/src-tauri/src/monitor_presentation/identity.rs#L102) `pub fn source_position_tolerance_us(fps: f64, jitter_us: i64) -> i64`
- [L113](../../apps/desktop/src-tauri/src/monitor_presentation/identity.rs#L113) `pub fn structure_matches(expected: &CompositionRequestIdentity, candidate: &CompositionIdentity) -> bool`
- [L124](../../apps/desktop/src-tauri/src/monitor_presentation/identity.rs#L124) `pub fn dependency_positions_match( expected: &CompositionRequestIdentity, candidate: &CompositionIdentity, tolerance_us: i64, ) -> bool`
- [L163](../../apps/desktop/src-tauri/src/monitor_presentation/identity.rs#L163) `pub fn composition_matches( expected: &CompositionRequestIdentity, candidate: &CompositionIdentity, tolerance_us: i64, ) -> bool`
- [L174](../../apps/desktop/src-tauri/src/monitor_presentation/identity.rs#L174) `pub fn asset_valid(displayed_structure: &[CompositionStructureEntry], expected: &CompositionRequestIdentity) -> bool`

## [apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs)

- [L27](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L27) `fn of(identity: &CompositionIdentity) -> Self`
- [L70](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L70) `pub fn fence(&self, domain: PresentationDomain)`
- [L79](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L79) `pub fn detach(&self)`
- [L88](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L88) `pub fn invalidate_kind(&self, kind: u32)`
- [L101](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L101) `pub fn is_current(&self, domain: PresentationDomain) -> bool`
- [L114](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L114) `pub fn sequence_for(&self, composition: &CompositionIdentity) -> Option<u64>`
- [L138](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L138) `pub fn register(&self, context_id: u64, sequence: u64, mut identity: CompositionIdentity) -> bool`
- [L177](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L177) `pub fn lookup(&self, context_id: u64, sequence: u64) -> Option<CompositionIdentity>`
- [L189](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L189) `pub fn acknowledge(&self, context_id: u64, sequence: u64) -> AckOutcome`
- [L228](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L228) `pub fn expire(&self, now: Instant) -> u64`
- [L237](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L237) `pub fn note_frame_rejected(&self)`
- [L238](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L238) `pub fn note_stale_ack(&self) -> AckOutcome`
- [L242](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L242) `pub fn counters(&self) -> SidecarCounters`
- [L243](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L243) `pub fn depth(&self) -> usize`
- [L246](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L246) `fn sequence_after(candidate: u64, previous: u64) -> bool`
- [L251](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L251) `fn invalidate_entries(s: &mut Inner)`
- [L257](../../apps/desktop/src-tauri/src/monitor_presentation/sidecar.rs#L257) `fn remember_invalidated(s: &mut Inner, context_id: u64, sequence: u64)`

## [apps/desktop/src-tauri/src/monitor_presentation/state.rs](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs)

- [L43](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L43) `fn default() -> Self`
- [L52](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L52) `pub fn snapshot(&self) -> MonitorPresentation`
- [L57](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L57) `pub fn on_domain_changed(&self)`
- [L86](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L86) `pub fn begin_waiting(&self, request_id: u64)`
- [L96](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L96) `pub fn is_awaiting_pixels(&self) -> bool`
- [L105](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L105) `pub fn presentation_label(&self) -> &'static str`
- [L121](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L121) `pub fn on_buffering(&self, request_id: u64)`
- [L141](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L141) `pub fn on_expected_structure(&self, expected_structure: &[CompositionStructureEntry])`
- [L176](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L176) `pub fn on_frame_accepted(&self, composition: CompositionIdentity, matches_expected: bool)`
- [L195](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L195) `pub fn on_request_advanced(&self)`
- [L206](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L206) `pub fn on_failure(&self, reason: String)`
- [L218](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L218) `pub fn counters(&self) -> PresentationStateCounters`
- [L228](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L228) `fn failed_state_is_never_reported_as_awaiting_pixels()`
- [L244](../../apps/desktop/src-tauri/src/monitor_presentation/state.rs#L244) `fn full_presentation_lifecycle_covers_pending_starvation_hold_seek_black_failure_and_upload()`

## [apps/desktop/src-tauri/src/playback_clock.rs](../../apps/desktop/src-tauri/src/playback_clock.rs)

- [L33](../../apps/desktop/src-tauri/src/playback_clock.rs#L33) `pub(crate) fn publish_desired_preview_frame( state: &AppState, effective_playhead_ms: f64, fps: octavius_core::time::FrameRate, ) -> preview_pipeline::PreviewFrameKey`
- [L119](../../apps/desktop/src-tauri/src/playback_clock.rs#L119) `pub(crate) fn drift_observation(sample_ms: Option<f64>) -> (i64, bool)`
- [L126](../../apps/desktop/src-tauri/src/playback_clock.rs#L126) `pub(crate) fn drift_action( rate: f64, looping: bool, loop_span_ms: f64, clock_drift_ms: Option<f64>, audio_active: bool, audio_playing: bool, rate_matched: bool, ) -> DriftAction`
- [L169](../../apps/desktop/src-tauri/src/playback_clock.rs#L169) `pub(crate) fn run_playback_preroll(state: &AppState, req: &PlaybackPreroll)`
- [L246](../../apps/desktop/src-tauri/src/playback_clock.rs#L246) `pub(crate) fn set_park_boundary_probe(probe: Option<Box<dyn FnMut()>>)`
- [L253](../../apps/desktop/src-tauri/src/playback_clock.rs#L253) `fn fire_park_boundary_probe()`
- [L283](../../apps/desktop/src-tauri/src/playback_clock.rs#L283) `pub(crate) fn run_parked_playback_clock(state: &AppState) -> bool`
- [L332](../../apps/desktop/src-tauri/src/playback_clock.rs#L332) `pub(crate) fn spawn_playback_clock(app: tauri::AppHandle)`
- [L356](../../apps/desktop/src-tauri/src/playback_clock.rs#L356) `fn diag_t_us() -> u64`
- [L365](../../apps/desktop/src-tauri/src/playback_clock.rs#L365) `fn playback_clock_main(app: tauri::AppHandle, stop: tokio_util::sync::CancellationToken)`

## [apps/desktop/src-tauri/src/preview_identity.rs](../../apps/desktop/src-tauri/src/preview_identity.rs)

- [L53](../../apps/desktop/src-tauri/src/preview_identity.rs#L53) `pub fn next_context_id() -> u64`
- [L72](../../apps/desktop/src-tauri/src/preview_identity.rs#L72) `pub fn as_u32(self) -> u32`
- [L77](../../apps/desktop/src-tauri/src/preview_identity.rs#L77) `pub fn from_u32(value: u32) -> Option<Self>`
- [L117](../../apps/desktop/src-tauri/src/preview_identity.rs#L117) `pub fn write_header( out: &mut Vec<u8>, width: u32, height: u32, flags: u32, identity: &FramePublishIdentity, sequence: u64, )`
- [L145](../../apps/desktop/src-tauri/src/preview_identity.rs#L145) `fn identity() -> FramePublishIdentity`
- [L157](../../apps/desktop/src-tauri/src/preview_identity.rs#L157) `fn header_layout_matches_the_v2_contract()`
- [L176](../../apps/desktop/src-tauri/src/preview_identity.rs#L176) `fn unknown_context_kind_fails_closed()`

## [apps/desktop/src-tauri/src/preview_loop/delivery.rs](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs)

- [L7](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs#L7) `fn live_composition(state: &AppState, identity: &crate::preview_identity::FramePublishIdentity) -> crate::monitor_presentation::CompositionIdentity`
- [L51](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs#L51) `fn live_presentation_decision( state: &AppState, composition: &crate::monitor_presentation::CompositionIdentity, age_us: i64, newer_available: bool, deadline_us: i64, grace_us: i64, ) -> (crate::monitor_presentation::PresentationDecision, bool)`
- [L84](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs#L84) `pub(crate) fn spawn_delivery_worker(app: tauri::AppHandle)`
- [L116](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs#L116) `fn take_latest_or_stop( ring: &preview_pipeline::PreviewRing, stop: &tokio_util::sync::CancellationToken, ) -> Option<(preview_pipeline::RenderedFrame, preview_pipeline::FrameDescriptor, u64)>`
- [L133](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs#L133) `pub(crate) fn publish_identity_is_current( frame_generation: u64, frame_revision: u64, current_generation: u64, current_revision: u64, ) -> bool`
- [L143](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs#L143) `pub(crate) fn native_present_succeeded(result: &Result<ner_gpu::PresentResult, String>) -> bool`
- [L147](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs#L147) `pub(crate) fn delivery_worker_main( app: tauri::AppHandle, stop: tokio_util::sync::CancellationToken, )`
- [L164](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs#L164) `fn drop(&mut self)`
- [L469](../../apps/desktop/src-tauri/src/preview_loop/delivery.rs#L469) `fn ring_take_exits_on_shutdown_without_a_ready_frame()`

## [apps/desktop/src-tauri/src/preview_loop/governor.rs](../../apps/desktop/src-tauri/src/preview_loop/governor.rs)

- [L57](../../apps/desktop/src-tauri/src/preview_loop/governor.rs#L57) `pub(crate) fn governor_decision( resolution_sensitive_us: u64, budget_us: u64, over_streak: u32, under_streak: u32, can_step_up: bool, ) -> GovernorDecision`
- [L81](../../apps/desktop/src-tauri/src/preview_loop/governor.rs#L81) `pub(crate) fn governor_step_down(current: f64) -> Option<f64>`
- [L89](../../apps/desktop/src-tauri/src/preview_loop/governor.rs#L89) `pub(crate) fn governor_step_up(current: f64) -> f64`
- [L102](../../apps/desktop/src-tauri/src/preview_loop/governor.rs#L102) `pub(crate) fn warn_on_issue_streak(issues: u64) -> bool`
- [L109](../../apps/desktop/src-tauri/src/preview_loop/governor.rs#L109) `pub(crate) fn info_on_hold_streak(holds: u64) -> bool`

## [apps/desktop/src-tauri/src/preview_loop/perf.rs](../../apps/desktop/src-tauri/src/preview_loop/perf.rs)

- [L60](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L60) `fn default() -> Self`
- [L73](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L73) `fn source_index(source: ner_protocol::perf::FrameSource) -> usize`
- [L90](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L90) `fn nearest_rank_us(values: &mut [u64], percentile: f64) -> u64`
- [L100](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L100) `pub(crate) fn record_frame( &self, timings: ner_protocol::perf::FrameTimings, decision: &'static str, age_us: i64, )`
- [L124](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L124) `pub(crate) fn stats(&self) -> std::collections::HashMap<String, u64>`
- [L224](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L224) `fn note_publish(&mut self)`
- [L238](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L238) `fn read_fps_milli(&mut self) -> u64`
- [L273](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L273) `fn new() -> Self`
- [L281](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L281) `fn push(&mut self, value: u64)`
- [L292](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L292) `fn percentiles(&self) -> Option<(u64, u64, u64)>`
- [L306](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L306) `pub(crate) fn record(&self, phase: &'static str, micros: u64)`
- [L318](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L318) `pub(crate) fn increment(&self, counter: &'static str)`
- [L322](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L322) `pub(crate) fn increment_by(&self, counter: &'static str, count: u64)`
- [L329](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L329) `pub(crate) fn counter(&self, counter: &str) -> u64`
- [L335](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L335) `pub(crate) fn record_timing(&self, timing: &PreviewTiming)`
- [L354](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L354) `pub(crate) fn percentile_samples(&self) -> std::collections::HashMap<String, u64>`
- [L368](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L368) `pub(crate) fn note_publish(&self)`
- [L373](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L373) `pub(crate) fn achieved_fps_milli(&self) -> u64`
- [L380](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L380) `pub(crate) fn trace_perf(state: &AppState, phase: &'static str, start: std::time::Instant)`
- [L386](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L386) `pub(crate) fn trace_counter(state: &AppState, counter: &'static str)`
- [L396](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L396) `fn timings(source: FrameSource, decode_off_ms: u64, eval_off_ms: u64) -> FrameTimings`
- [L410](../../apps/desktop/src-tauri/src/preview_loop/perf.rs#L410) `fn per_source_counts_and_distributions_are_consistent()`

## [apps/desktop/src-tauri/src/preview_loop/render.rs](../../apps/desktop/src-tauri/src/preview_loop/render.rs)

- [L31](../../apps/desktop/src-tauri/src/preview_loop/render.rs#L31) `pub(crate) fn spawn_render_worker(app: tauri::AppHandle)`
- [L58](../../apps/desktop/src-tauri/src/preview_loop/render.rs#L58) `fn note_wrap_to_first_frame( wrap_started: &mut Option<std::time::Instant>, time_ms: f64, frame_index: u64, )`
- [L81](../../apps/desktop/src-tauri/src/preview_loop/render.rs#L81) `fn wait_for_preview_change_or_stop( waker: &preview_pipeline::PreviewWaker, stop: &tokio_util::sync::CancellationToken, last_generation: u64, ) -> bool`
- [L93](../../apps/desktop/src-tauri/src/preview_loop/render.rs#L93) `pub(crate) fn render_worker_main(app: tauri::AppHandle, stop: tokio_util::sync::CancellationToken)`
- [L1669](../../apps/desktop/src-tauri/src/preview_loop/render.rs#L1669) `pub(crate) fn next_transition_frame_index(project: &octavius_core::model::Project, from_time_ms: f64, fps: f64) -> Option<u64>`
- [L1681](../../apps/desktop/src-tauri/src/preview_loop/render.rs#L1681) `fn preview_waker_blocked_worker_wakes_and_exits_on_shutdown()`

## [apps/desktop/src-tauri/src/preview_loop/types.rs](../../apps/desktop/src-tauri/src/preview_loop/types.rs)

- [L23](../../apps/desktop/src-tauri/src/preview_loop/types.rs#L23) `pub(crate) fn new() -> Self`
- [L33](../../apps/desktop/src-tauri/src/preview_loop/types.rs#L33) `pub(crate) fn report_tick_line( state: &mut TickLineState, transport_sequence: u64, frame_index: u64, time_ms: f64, playing: bool, tick_start: std::time::Instant, render_us: u64, outcome: &'static str, )`
- [L87](../../apps/desktop/src-tauri/src/preview_loop/types.rs#L87) `pub(crate) fn from_ipc(value: Option<&str>) -> Self`
- [L118](../../apps/desktop/src-tauri/src/preview_loop/types.rs#L118) `pub(crate) fn compute_time_for_frame(frame_index: u64, fps: f64) -> f64`
- [L124](../../apps/desktop/src-tauri/src/preview_loop/types.rs#L124) `pub(crate) fn compute_time_for_frame_rate( frame_index: u64, rate: octavius_core::time::FrameRate, ) -> f64`
- [L137](../../apps/desktop/src-tauri/src/preview_loop/types.rs#L137) `pub(crate) fn png_identity_hash(bytes: &[u8]) -> u64`
- [L150](../../apps/desktop/src-tauri/src/preview_loop/types.rs#L150) `pub(crate) fn select_fps_for_frame(state: &AppState, _frame_index: u64) -> f64`

## [apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs)

- [L8](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L8) `fn background_warm_estimate(priority: WarmPriority) -> Option<u64>`
- [L27](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L27) `fn warm_identity_status( request: &WarmRequest, playback_generation: u64, snapshot_revision: Option<u64>, ) -> WarmIdentityStatus`
- [L55](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L55) `fn warm_disposition( request: &WarmRequest, playback_generation: u64, snapshot_revision: Option<u64>, provider_present: bool, pressure: ner_protocol::resource_pressure::ResourcePressureTier, ) -> WarmDisposition`
- [L96](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L96) `pub(crate) fn spawn_decode_warmer(app: tauri::AppHandle)`
- [L352](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L352) `pub(crate) fn spawn_snapshot_rebuilder(app: tauri::AppHandle)`
- [L376](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L376) `pub(crate) fn snapshot_rebuilder_main( app: tauri::AppHandle, stop: tokio_util::sync::CancellationToken, )`
- [L428](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L428) `fn drop(&mut self)`
- [L437](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L437) `pub(crate) fn ensure_snapshot(state: &AppState) -> Option<Arc<preview_pipeline::RenderSnapshot>>`
- [L441](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L441) `fn publish_snapshot_for_project(state: &AppState, snapshot: preview_pipeline::RenderSnapshot) -> bool`
- [L449](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L449) `pub(crate) fn ensure_snapshot_with_budget( state: &AppState, budget: std::time::Duration, ) -> Option<Arc<preview_pipeline::RenderSnapshot>>`
- [L610](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L610) `fn owned_test_snapshot(state: &AppState) -> preview_pipeline::RenderSnapshot`
- [L626](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L626) `fn reopen_same_project(state: &AppState)`
- [L636](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L636) `fn replacement_rejects_cached_and_delayed_snapshot_even_for_same_file()`
- [L654](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L654) `fn overlapping_build_cannot_publish_after_repeated_replacements()`
- [L667](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L667) `fn same_lifetime_edits_keep_stale_snapshot_while_building()`
- [L679](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L679) `fn only_optional_render_ahead_uses_background_reservations()`
- [L688](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L688) `fn request(priority: WarmPriority, identity: WarmIdentity) -> WarmRequest`
- [L693](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L693) `fn seek_generation_rejects_old_request_even_when_provider_key_exists()`
- [L702](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L702) `fn snapshot_revision_rejects_old_request_even_with_same_provider_key()`
- [L712](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L712) `fn rapid_seeks_never_validate_an_intermediate_generation()`
- [L729](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L729) `fn generation_change_during_preparation_is_detected_after()`
- [L747](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L747) `fn missing_snapshot_is_a_snapshot_rejection()`
- [L756](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L756) `fn removed_provider_is_not_prepared()`
- [L765](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L765) `fn identity_gate_precedes_provider_presence()`
- [L775](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L775) `fn critical_pressure_suppresses_even_current_frame_disposition()`
- [L784](../../apps/desktop/src-tauri/src/preview_loop/warmer_and_rebuilder.rs#L784) `fn pressure_tiers_bound_worker_admission()`

## [apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs)

- [L14](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs#L14) `fn configured_limit(value: Option<&str>) -> usize`
- [L42](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs#L42) `pub(crate) fn new() -> Self`
- [L56](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs#L56) `pub(crate) fn try_acquire(&mut self, shared: &SharedGpuDevice) -> Option<PreviewGpuPermit>`
- [L110](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs#L110) `fn drop(&mut self)`
- [L134](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs#L134) `fn limit_is_bounded()`
- [L142](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs#L142) `fn released_work_stays_charged_until_completion()`
- [L157](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs#L157) `fn default_budget_admits_only_three_frames()`
- [L168](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs#L168) `fn lost_device_does_not_release_a_still_owned_permit()`
- [L186](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs#L186) `fn ring_releases_permits_on_consumption_and_rejection()`
- [L210](../../apps/desktop/src-tauri/src/preview_pipeline/gpu_flight.rs#L210) `fn held_permits_block_admission_until_released()`

## [apps/desktop/src-tauri/src/preview_pipeline/render.rs](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs)

- [L14](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L14) `pub(crate) fn shell_rgba8_bytes( rendered: &mut ner_renderer::RenderedFrame, ) -> anyhow::Result<Vec<u8>>`
- [L48](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L48) `pub(crate) fn scene_fps_for(snapshot: &RenderSnapshot) -> f64`
- [L58](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L58) `pub fn render_frame( snapshot: &RenderSnapshot, time_ms: f64, width: u32, height: u32, fps: f64, ) -> Result<RenderedFrame, anyhow::Error>`
- [L111](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L111) `pub fn render_frame_cancellable( render_ctx: &mut PreviewRenderContext, snapshot: &RenderSnapshot, time_ms: f64, width: u32, height: u32, fps: f64, rate: FrameRate, cancel: &Arc<AtomicBool>, raster_scale: f64, ) -> Result<Option<(RenderedFrame, PreviewTiming)>, anyhow::Error>`
- [L276](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L276) `pub(crate) fn queue_fast_path_warm_requests( plan: &octavius_playback::fast_path::FastPathPlan, target_ms: f64, fps: f64, duration_ms: f64, warm_requests: &octavius_playback::scene::WarmRequestQueue, )`
- [L294](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L294) `pub(crate) fn queue_fast_path_warm_requests_identified( plan: &octavius_playback::fast_path::FastPathPlan, target_ms: f64, fps: f64, duration_ms: f64, warm_requests: &octavius_playback::scene::WarmRequestQueue, runtime: octavius_playback::scene::WarmRuntime, decision: octavius_playback::scene::WarmDecision, )`
- [L356](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L356) `pub fn new() -> Self`
- [L370](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L370) `fn default() -> Self`
- [L397](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L397) `pub(crate) fn map_loop_range_to_source( plan: &octavius_playback::fast_path::FastPathPlan, range: Option<(f64, f64)>, ) -> Option<(f64, f64)>`
- [L428](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L428) `pub fn render_frame_fast( cache: &mut FastPathCache, snapshot: &RenderSnapshot, time_ms: f64, width: u32, height: u32, fps: f64, raster_w: u32, raster_h: u32, cancel: &Arc<AtomicBool>, snapshot_us: u64, warm_requests: Option<&octavius_playback::scene::WarmRequestQueue>, warm_runtime: octavius_playback::scene::WarmRuntime, loop_range: Option<(f64, f64)>, ) -> FastTickOutcome`
- [L601](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L601) `pub(crate) fn collect_skipped(snapshot: &RenderSnapshot, time_ms: f64) -> Vec<String>`
- [L637](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L637) `fn unrenderable_clip_type(clip_type: &ClipType) -> Option<&'static str>`
- [L657](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L657) `fn fp16_fixture(width: u32, height: u32) -> ner_renderer::RenderedFrame`
- [L681](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L681) `fn fused_delivery_conversion_matches_the_established_reference()`
- [L698](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L698) `fn measure_fused_delivery_conversion()`
- [L735](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L735) `fn plan() -> octavius_playback::fast_path::FastPathPlan`
- [L749](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L749) `fn fast_path_warm_requests_carry_both_identities()`
- [L777](../../apps/desktop/src-tauri/src/preview_pipeline/render.rs#L777) `fn critical_fast_path_emits_no_warming_requests()`

## [apps/desktop/src-tauri/src/preview_pipeline/ring.rs](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs)

- [L49](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L49) `pub fn new(sequence: u64, timestamp_us: i64, generation: u64, revision: u64) -> Self`
- [L59](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L59) `pub fn with_project_epoch(mut self, epoch: uuid::Uuid) -> Self`
- [L64](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L64) `pub fn sequence(&self) -> u64`
- [L68](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L68) `pub fn timestamp_us(&self) -> i64`
- [L72](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L72) `pub fn generation(&self) -> u64`
- [L76](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L76) `pub fn revision(&self) -> u64`
- [L121](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L121) `pub fn sequence(&self) -> u64`
- [L125](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L125) `pub fn ring_sequence(&self) -> u64`
- [L129](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L129) `pub fn frame_index(&self) -> u64`
- [L133](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L133) `pub fn timestamp_us(&self) -> i64`
- [L137](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L137) `pub fn width(&self) -> u32`
- [L141](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L141) `pub fn height(&self) -> u32`
- [L145](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L145) `pub fn stride(&self) -> u32`
- [L149](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L149) `pub fn generation(&self) -> u64`
- [L153](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L153) `pub fn revision(&self) -> u64`
- [L157](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L157) `pub fn pixel_source(&self) -> PreviewPixelSource`
- [L161](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L161) `pub fn slot(&self) -> u32`
- [L171](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L171) `pub fn received_at(&self) -> std::time::Instant`
- [L258](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L258) `fn publish_mono_ns() -> u64`
- [L275](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L275) `pub fn classify_publish_pair( prev: &PublishRecord, curr: &PublishRecord, loop_range_frames: Option<(u64, u64)>, ) -> PublishOrderClass`
- [L353](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L353) `fn texture_format_bpp(format: wgpu::TextureFormat) -> u64`
- [L357](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L357) `pub(super) fn texture_retained_bytes(texture: &wgpu::Texture) -> u64`
- [L367](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L367) `pub(crate) fn frame_retained_bytes(frame: &RenderedFrame) -> u64`
- [L378](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L378) `fn ring_retained_bytes(slots: &[PreviewSlot]) -> u64`
- [L387](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L387) `pub fn new() -> Self`
- [L391](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L391) `pub fn with_capacity(capacity: usize) -> Self`
- [L456](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L456) `pub fn capacity(&self) -> usize`
- [L463](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L463) `pub fn ready_len(&self) -> usize`
- [L468](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L468) `pub fn published_count(&self) -> u64`
- [L474](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L474) `pub fn dropped_count(&self) -> u64`
- [L484](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L484) `pub fn publish( &self, frame: RenderedFrame, control: FrameControl, ) -> Result<FrameDescriptor, PreviewRingError>`
- [L495](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L495) `pub fn publish_with_desired( &self, frame: RenderedFrame, control: FrameControl, desired_frame_index: u64, ) -> Result<FrameDescriptor, PreviewRingError>`
- [L504](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L504) `pub(crate) fn publish_with_permit( &self, frame: RenderedFrame, control: FrameControl, desired_frame_index: u64, permit: Option<super::gpu_flight::PreviewGpuPermit>, ) -> Result<FrameDescriptor, PreviewRingError>`
- [L717](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L717) `pub fn publish_records(&self) -> Vec<PublishRecord>`
- [L734](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L734) `pub fn newest_ready_descriptor(&self) -> Option<FrameDescriptor>`
- [L742](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L742) `pub fn take_latest(&self) -> Option<(RenderedFrame, FrameDescriptor, u64)>`
- [L769](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L769) `pub fn take_latest_blocking(&self) -> (RenderedFrame, FrameDescriptor, u64)`
- [L798](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L798) `pub fn take_frame(&self) -> Option<RenderedFrame>`
- [L805](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L805) `pub fn take_frame_blocking(&self) -> RenderedFrame`
- [L814](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L814) `pub fn release(&self, slot: u32) -> bool`
- [L832](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L832) `fn acquire_slot(&self, inner: &mut RingInner) -> Result<usize, PreviewRingError>`
- [L853](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L853) `fn default() -> Self`
- [L877](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L877) `pub fn preroll_frame_ready( ring: &PreviewRing, generation: u64, revision: u64, time_ms: f64, frame_window_ms: f64, ) -> bool`
- [L898](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L898) `fn texture_format_bpp_matches_actual_texture_format()`
- [L905](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L905) `fn frame_retained_bytes_counts_cpu_and_png_buffers()`
- [L921](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L921) `fn cpu_frame(index: u64) -> RenderedFrame`
- [L940](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L940) `fn rec(gen: u64, frame: u64, seq: u64, desired: u64) -> PublishRecord`
- [L951](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L951) `fn naive_monotonic_accepts(prev: &PublishRecord, curr: &PublishRecord) -> bool`
- [L956](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L956) `fn scenario_1_normal_forward_playback()`
- [L985](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L985) `fn scenario_2_reader_frame_arriving_after_live_worker_lead_frame()`
- [L1007](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L1007) `fn scenario_3_backward_seek_uses_generation_era_not_frame_monotonicity()`
- [L1035](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L1035) `fn scenario_4_still_frame_publication()`
- [L1061](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L1061) `fn scenario_5_loop_wrap_same_generation_is_allowed_and_not_stale()`
- [L1099](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L1099) `fn scenario_6_stale_earlier_generation_is_distinguished_and_rejected_by_ring()`
- [L1126](../../apps/desktop/src-tauri/src/preview_pipeline/ring.rs#L1126) `fn publish_records_buffer_is_bounded_and_does_not_change_admission()`

## [apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs](../../apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs)

- [L24](../../apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs#L24) `pub fn new() -> Self`
- [L36](../../apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs#L36) `pub fn publish(&self, key: PreviewFrameKey)`
- [L43](../../apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs#L43) `pub fn desired_index(&self) -> Option<u64>`
- [L53](../../apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs#L53) `pub fn is_current(&self, key: PreviewFrameKey) -> bool`
- [L62](../../apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs#L62) `fn default() -> Self`
- [L72](../../apps/desktop/src-tauri/src/preview_pipeline/scheduler.rs#L72) `fn resize_supersedes_same_frame()`

## [apps/desktop/src-tauri/src/preview_pipeline/settings.rs](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs)

- [L23](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L23) `pub(crate) fn scale(self) -> f64`
- [L49](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L49) `pub(crate) fn new(sequence_id: String, width: u32, height: u32, fps: f64) -> Self`
- [L58](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L58) `pub(crate) fn sequence_id(&self) -> &str`
- [L62](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L62) `pub(crate) fn width(&self) -> u32`
- [L66](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L66) `pub(crate) fn height(&self) -> u32`
- [L70](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L70) `pub(crate) fn fps(&self) -> f64`
- [L85](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L85) `pub(crate) fn new(quality: PreviewQuality, max_edge: u32) -> Self`
- [L95](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L95) `pub(crate) fn quality(&self) -> PreviewQuality`
- [L99](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L99) `pub(crate) fn max_edge(&self) -> u32`
- [L109](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L109) `pub(crate) fn preview_size(geometry: &SequenceGeometry, settings: &PreviewSettings) -> (u32, u32)`
- [L140](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L140) `pub fn x(&self) -> f64`
- [L144](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L144) `pub fn y(&self) -> f64`
- [L148](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L148) `pub fn width(&self) -> f64`
- [L152](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L152) `pub fn height(&self) -> f64`
- [L159](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L159) `pub fn contain_size( source_width: u32, source_height: u32, viewport_width: u32, viewport_height: u32, ) -> Option<ContainedRect>`
- [L183](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L183) `pub(crate) fn frame_deadline_rate(rate: octavius_core::time::FrameRate) -> Duration`
- [L190](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L190) `pub(crate) fn frame_deadline(fps: f64) -> Duration`
- [L198](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L198) `pub(crate) fn deadline_exceeded_rate(start: Instant, rate: octavius_core::time::FrameRate) -> bool`
- [L227](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L227) `pub(crate) fn lead_frames_for( lead_us: f64, rate: octavius_core::time::FrameRate, collapsed: bool, max_frames: u64, preroll_armed: bool, ) -> u64`
- [L252](../../apps/desktop/src-tauri/src/preview_pipeline/settings.rs#L252) `pub(crate) fn leaded_target_index( desired_index: u64, lead_frames: u64, rate: octavius_core::time::FrameRate, duration_ms: f64, ) -> u64`

## [apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs)

- [L97](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L97) `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result`
- [L186](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L186) `pub fn new() -> Self`
- [L195](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L195) `pub(crate) fn try_begin_build(&self) -> bool`
- [L198](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L198) `pub(crate) fn end_build(&self)`
- [L209](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L209) `pub fn invalidate(&self)`
- [L219](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L219) `pub fn current(&self) -> Option<Arc<RenderSnapshot>>`
- [L225](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L225) `pub fn is_fresh(&self) -> bool`
- [L236](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L236) `pub fn rebuild_due(&self) -> bool`
- [L255](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L255) `pub fn mark_rebuild_attempt(&self)`
- [L261](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L261) `pub fn publish(&self, snap: RenderSnapshot)`
- [L276](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L276) `pub fn publish_monotonic(&self, snap: RenderSnapshot) -> bool`
- [L290](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L290) `pub fn publish_if_current(&self, mut snap: RenderSnapshot, expected_revision: u64) -> bool`
- [L302](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L302) `pub fn revision(&self) -> u64`
- [L308](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L308) `fn default() -> Self`
- [L320](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L320) `pub fn snapshot_is_stale(snapshot: &RenderSnapshot, current_revision: u64) -> bool`
- [L360](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L360) `pub fn new() -> Self`
- [L365](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L365) `pub fn get(&self, epoch: SnapshotEpoch) -> Option<Arc<RenderSnapshot>>`
- [L377](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L377) `pub fn store(&mut self, epoch: SnapshotEpoch, snapshot: Arc<RenderSnapshot>)`
- [L389](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L389) `pub fn invalidate(&mut self)`
- [L424](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L424) `pub fn build_snapshot( project: Arc<Project>, media: &super::media_providers::MediaProviderCache, budget: Duration, fallback_font_store: Option<Arc<FontStore>>, ) -> Result<RenderSnapshot, SnapshotBuildError>`
- [L438](../../apps/desktop/src-tauri/src/preview_pipeline/snapshot.rs#L438) `pub fn build_snapshot_with_registry( project: Arc<Project>, media: &super::media_providers::MediaProviderCache, budget: Duration, fallback_font_store: Option<Arc<FontStore>>, registry: Option<&octavius_media::AssetRegistry>, ) -> Result<RenderSnapshot, SnapshotBuildError>`

## [apps/desktop/src-tauri/src/preview_pipeline/tap.rs](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs)

- [L38](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs#L38) `pub fn pixels(&self, device: Option<ner_gpu::GpuDevice>) -> Result<&[u8], String>`
- [L80](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs#L80) `fn default() -> Self`
- [L87](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs#L87) `pub fn tap_still(&self, pixels: &[u8], width: u32, height: u32, identity: &crate::preview_identity::FramePublishIdentity, sequence: u64)`
- [L111](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs#L111) `pub fn tap_native_still(&self, frame: &RenderedFrame, identity: &crate::preview_identity::FramePublishIdentity, sequence: u64)`
- [L124](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs#L124) `pub fn new() -> Self`
- [L134](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs#L134) `pub fn sync_accounting(&self)`
- [L156](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs#L156) `pub fn tap(&self, frame: &RenderedFrame, descriptor: &FrameDescriptor)`
- [L161](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs#L161) `pub fn tap_with_context( &self, frame: &RenderedFrame, descriptor: &FrameDescriptor, context_id: u64, context_kind: u32, )`
- [L267](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs#L267) `pub fn clear(&self)`
- [L273](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs#L273) `pub fn snapshot(&self) -> Option<Arc<TappedFrame>>`
- [L279](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs#L279) `pub fn frame_for_pause( &self, still: &crate::preview_identity::FramePublishIdentity, width: u32, height: u32, ) -> Option<Arc<TappedFrame>>`
- [L304](../../apps/desktop/src-tauri/src/preview_pipeline/tap.rs#L304) `fn tap_oamr_accounting_matches_retained_inner_and_spare_capacities()`

## [apps/desktop/src-tauri/src/preview_pipeline/timing.rs](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs)

- [L79](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L79) `pub(crate) fn for_render( frame_index: u64, snapshot_us: u64, stages: SceneStageTimings, dropped: bool, ) -> Self`
- [L118](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L118) `pub(crate) fn frame_index(&self) -> u64`
- [L123](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L123) `pub(crate) fn backend(&self) -> PreviewBackend`
- [L129](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L129) `pub(crate) fn frame_total_us(&self) -> u64`
- [L163](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L163) `pub(crate) fn resolution_sensitive_us(&self) -> u64`
- [L172](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L172) `pub(crate) fn dropped(&self) -> bool`
- [L178](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L178) `pub(crate) fn clip_coverage(&self) -> (u32, u32, u32)`
- [L190](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L190) `pub(crate) fn stage_summary(&self, extra_us: u64, extra_label: &'static str) -> String`
- [L218](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L218) `pub(crate) fn with_snapshot_us(mut self, snapshot_us: u64) -> Self`
- [L224](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L224) `pub(crate) fn with_frame_total_us(mut self, frame_total_us: u64) -> Self`
- [L231](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L231) `pub(crate) fn with_queue_us(mut self, queue_us: u64) -> Self`
- [L238](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L238) `pub(crate) fn with_output_size(mut self, width: u32, height: u32) -> Self`
- [L250](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L250) `pub(crate) fn perf_stage_times(&self) -> [(&'static str, u64); 9]`
- [L266](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L266) `pub(crate) fn queue_us(&self) -> u64`
- [L271](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L271) `pub(crate) fn internal_width(&self) -> u32`
- [L276](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L276) `pub(crate) fn internal_height(&self) -> u32`
- [L281](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L281) `pub(crate) fn output_width(&self) -> u32`
- [L286](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L286) `pub(crate) fn output_height(&self) -> u32`
- [L297](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L297) `pub(crate) fn counter_samples(&self) -> [(&'static str, u64); 20]`
- [L340](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L340) `pub(crate) fn from_parts(enabled: bool, playing: bool) -> Self`
- [L368](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L368) `pub fn at_time(time_ms: f64, fps: f64, width: u32, height: u32) -> Self`
- [L383](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L383) `pub fn at_time_rate( time_ms: f64, rate: octavius_core::time::FrameRate, width: u32, height: u32, ) -> Self`
- [L400](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L400) `pub fn to_cache_key(self, _fps: f64, raster_width: u32, raster_height: u32) -> FrameKey`
- [L411](../../apps/desktop/src-tauri/src/preview_pipeline/timing.rs#L411) `pub fn to_cache_key_for_profile( self, _fps: f64, raster_width: u32, raster_height: u32, profile: ner_protocol::rendering_profile::RenderingProfile, ) -> FrameKey`

## [apps/desktop/src-tauri/src/preview_pipeline/waker.rs](../../apps/desktop/src-tauri/src/preview_pipeline/waker.rs)

- [L26](../../apps/desktop/src-tauri/src/preview_pipeline/waker.rs#L26) `pub fn new() -> Self`
- [L36](../../apps/desktop/src-tauri/src/preview_pipeline/waker.rs#L36) `pub fn notify(&self)`
- [L60](../../apps/desktop/src-tauri/src/preview_pipeline/waker.rs#L60) `pub fn generation(&self) -> u64`
- [L67](../../apps/desktop/src-tauri/src/preview_pipeline/waker.rs#L67) `pub fn wait_for_change(&self, last: u64)`
- [L83](../../apps/desktop/src-tauri/src/preview_pipeline/waker.rs#L83) `pub fn wait_for_change_timeout(&self, last: u64, timeout: Duration) -> bool`
- [L102](../../apps/desktop/src-tauri/src/preview_pipeline/waker.rs#L102) `fn default() -> Self`

## [apps/desktop/src-tauri/src/preview_production_diag.rs](../../apps/desktop/src-tauri/src/preview_production_diag.rs)

- [L22](../../apps/desktop/src-tauri/src/preview_production_diag.rs#L22) `pub fn enabled() -> bool`
- [L27](../../apps/desktop/src-tauri/src/preview_production_diag.rs#L27) `pub fn now_us() -> u64`
- [L31](../../apps/desktop/src-tauri/src/preview_production_diag.rs#L31) `pub fn next_acquisition() -> u64`
- [L35](../../apps/desktop/src-tauri/src/preview_production_diag.rs#L35) `pub fn fingerprint(key: &str) -> u64`
- [L44](../../apps/desktop/src-tauri/src/preview_production_diag.rs#L44) `pub fn scene_timing(t: &crate::preview_pipeline::PreviewTiming) -> Value`
- [L67](../../apps/desktop/src-tauri/src/preview_production_diag.rs#L67) `fn sender() -> Option<&'static mpsc::SyncSender<Value>>`
- [L115](../../apps/desktop/src-tauri/src/preview_production_diag.rs#L115) `pub fn event(name: &str, fields: impl FnOnce() -> Value)`

## [apps/desktop/src-tauri/src/preview_render/commands.rs](../../apps/desktop/src-tauri/src/preview_render/commands.rs)

- [L24](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L24) `pub async fn octavius_preview_render_set_enabled( state: State<'_, AppState>, enabled: bool, ) -> Result<(), String>`
- [L42](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L42) `pub async fn octavius_preview_render_generate( state: State<'_, AppState>, from_ms: Option<f64>, to_ms: Option<f64>, tier: Option<String>, ) -> Result<String, String>`
- [L71](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L71) `pub async fn octavius_preview_render_cancel( state: State<'_, AppState>, job_id: Option<String>, ) -> Result<(), String>`
- [L83](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L83) `pub async fn octavius_preview_render_status( state: State<'_, AppState>, ) -> Result<PreviewRenderStatusWire, String>`
- [L129](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L129) `pub async fn octavius_preview_render_clear( state: State<'_, AppState>, ) -> Result<(), String>`
- [L163](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L163) `pub fn default_cache_root() -> Option<PathBuf>`
- [L176](../../apps/desktop/src-tauri/src/preview_render/commands.rs#L176) `pub fn windows_free_space_probe() -> octavius_preview_cache::store::FreeSpaceProbe`

## [apps/desktop/src-tauri/src/preview_render/isolate.rs](../../apps/desktop/src-tauri/src/preview_render/isolate.rs)

- [L34](../../apps/desktop/src-tauri/src/preview_render/isolate.rs#L34) `pub fn sequence_frame_count(state: &octavius_playback::scene::ProjectState) -> i64`
- [L45](../../apps/desktop/src-tauri/src/preview_render/isolate.rs#L45) `pub fn default_footprint() -> TemporalFootprint`
- [L55](../../apps/desktop/src-tauri/src/preview_render/isolate.rs#L55) `pub fn build_asset_index( state: &octavius_playback::scene::ProjectState, assets_base: &Path, ) -> AssetIdentityIndex`
- [L71](../../apps/desktop/src-tauri/src/preview_render/isolate.rs#L71) `fn fingerprint_asset(src: &str, assets_base: &Path) -> Option<AssetFingerprint>`
- [L110](../../apps/desktop/src-tauri/src/preview_render/isolate.rs#L110) `pub fn projection_for( state: &octavius_playback::scene::ProjectState, frames: FrameRange, fps: f64, assets_base: &Path, ) -> Result<octavius_preview_cache::deps::ChunkProjection, String>`
- [L144](../../apps/desktop/src-tauri/src/preview_render/isolate.rs#L144) `pub fn is_cancelled(&self) -> bool`
- [L150](../../apps/desktop/src-tauri/src/preview_render/isolate.rs#L150) `pub fn isolate_chunk( snapshot: &Arc<crate::preview_pipeline::RenderSnapshot>, job_cancel: &Arc<AtomicBool>, ) -> Option<IsolatedChunk>`
- [L171](../../apps/desktop/src-tauri/src/preview_render/isolate.rs#L171) `fn empty_state() -> octavius_playback::scene::ProjectState`
- [L189](../../apps/desktop/src-tauri/src/preview_render/isolate.rs#L189) `fn sequence_frame_count_is_the_snapshot_value()`
- [L197](../../apps/desktop/src-tauri/src/preview_render/isolate.rs#L197) `fn chunk_frames_are_rate_derived_not_hard_coded()`
- [L205](../../apps/desktop/src-tauri/src/preview_render/isolate.rs#L205) `fn a_project_state_with_no_assets_produces_an_empty_asset_index()`
- [L213](../../apps/desktop/src-tauri/src/preview_render/isolate.rs#L213) `fn a_non_sha_url_source_is_not_fingerprinted()`
- [L219](../../apps/desktop/src-tauri/src/preview_render/isolate.rs#L219) `fn a_content_addressed_source_is_fingerprinted_even_when_the_file_is_missing()`
- [L228](../../apps/desktop/src-tauri/src/preview_render/isolate.rs#L228) `fn projection_of_an_empty_state_succeeds_and_covers_its_range()`

## [apps/desktop/src-tauri/src/preview_render/keydiff.rs](../../apps/desktop/src-tauri/src/preview_render/keydiff.rs)

- [L16](../../apps/desktop/src-tauri/src/preview_render/keydiff.rs#L16) `fn enabled() -> bool`
- [L23](../../apps/desktop/src-tauri/src/preview_render/keydiff.rs#L23) `fn hash_of<F: FnOnce(&mut CanonicalWriter) -> Result<(), octavius_preview_cache::error::PreviewError>>( f: F, ) -> String`
- [L35](../../apps/desktop/src-tauri/src/preview_render/keydiff.rs#L35) `pub fn log_projection_digest(site: &str, p: &ChunkProjection, frames: FrameRange)`

## [apps/desktop/src-tauri/src/preview_render/reader.rs](../../apps/desktop/src-tauri/src/preview_render/reader.rs)

- [L81](../../apps/desktop/src-tauri/src/preview_render/reader.rs#L81) `fn close(&mut self)`
- [L103](../../apps/desktop/src-tauri/src/preview_render/reader.rs#L103) `fn close_slot(slot: &mut Option<SegmentSlot>)`
- [L110](../../apps/desktop/src-tauri/src/preview_render/reader.rs#L110) `fn open_slot(shared: &PreviewRenderShared, hit: &CachedSegment) -> Option<SegmentSlot>`
- [L134](../../apps/desktop/src-tauri/src/preview_render/reader.rs#L134) `pub fn run(shared: Arc<PreviewRenderShared>)`
- [L609](../../apps/desktop/src-tauri/src/preview_render/reader.rs#L609) `pub(crate) fn decide_queue_admission( frame_index: u64, desired: u64, queued_key: &PreviewSegmentKey, expected_key: Option<&PreviewSegmentKey>, queued_dims: (u32, u32), config_dims: (u32, u32), current_generation: u64, current_revision: u64, ) -> QueueAdmission`
- [L639](../../apps/desktop/src-tauri/src/preview_render/reader.rs#L639) `fn key(dependency: &str, profile: &str) -> PreviewSegmentKey`
- [L650](../../apps/desktop/src-tauri/src/preview_render/reader.rs#L650) `fn generation_change_alone_reuses_the_frame_with_current_identity()`
- [L660](../../apps/desktop/src-tauri/src/preview_render/reader.rs#L660) `fn changed_dependency_is_flushed()`
- [L670](../../apps/desktop/src-tauri/src/preview_render/reader.rs#L670) `fn changed_profile_is_flushed()`
- [L680](../../apps/desktop/src-tauri/src/preview_render/reader.rs#L680) `fn missing_expected_key_is_flushed_never_reused()`
- [L689](../../apps/desktop/src-tauri/src/preview_render/reader.rs#L689) `fn dimension_mismatch_is_flushed()`
- [L698](../../apps/desktop/src-tauri/src/preview_render/reader.rs#L698) `fn another_frame_index_waits()`

## [apps/desktop/src-tauri/src/preview_render/resolver.rs](../../apps/desktop/src-tauri/src/preview_render/resolver.rs)

- [L47](../../apps/desktop/src-tauri/src/preview_render/resolver.rs#L47) `pub fn resolve( frame_index: u64, table: &ChunkStatusTable, lookup_manifest: impl Fn(&PreviewSegmentKey) -> Option<PreviewSegmentManifest>, ) -> FrameSource`
- [L87](../../apps/desktop/src-tauri/src/preview_render/resolver.rs#L87) `fn key(frames: FrameRange) -> PreviewSegmentKey`
- [L97](../../apps/desktop/src-tauri/src/preview_render/resolver.rs#L97) `fn manifest_for(frames: FrameRange) -> PreviewSegmentManifest`
- [L118](../../apps/desktop/src-tauri/src/preview_render/resolver.rs#L118) `fn ready_table(frames: FrameRange) -> ChunkStatusTable`
- [L131](../../apps/desktop/src-tauri/src/preview_render/resolver.rs#L131) `fn lookup(frames: FrameRange) -> impl Fn(&PreviewSegmentKey) -> Option<PreviewSegmentManifest>`
- [L136](../../apps/desktop/src-tauri/src/preview_render/resolver.rs#L136) `fn a_ready_chunk_resolves_cached_with_the_correct_ordinal()`
- [L155](../../apps/desktop/src-tauri/src/preview_render/resolver.rs#L155) `fn the_first_frame_of_a_chunk_is_ordinal_zero()`
- [L165](../../apps/desktop/src-tauri/src/preview_render/resolver.rs#L165) `fn the_last_frame_of_a_half_open_chunk_is_ordinal_len_minus_one()`
- [L175](../../apps/desktop/src-tauri/src/preview_render/resolver.rs#L175) `fn a_frame_outside_every_chunk_resolves_live()`
- [L183](../../apps/desktop/src-tauri/src/preview_render/resolver.rs#L183) `fn an_empty_table_resolves_live()`
- [L191](../../apps/desktop/src-tauri/src/preview_render/resolver.rs#L191) `fn a_manifest_lookup_miss_resolves_live()`
- [L198](../../apps/desktop/src-tauri/src/preview_render/resolver.rs#L198) `fn a_quarantined_manifest_resolves_live()`
- [L209](../../apps/desktop/src-tauri/src/preview_render/resolver.rs#L209) `fn a_missing_or_stale_chunk_resolves_live()`

## [apps/desktop/src-tauri/src/preview_render/service.rs](../../apps/desktop/src-tauri/src/preview_render/service.rs)

- [L57](../../apps/desktop/src-tauri/src/preview_render/service.rs#L57) `pub fn chunk_frames(&self) -> i64`
- [L71](../../apps/desktop/src-tauri/src/preview_render/service.rs#L71) `pub fn wake(&self)`
- [L78](../../apps/desktop/src-tauri/src/preview_render/service.rs#L78) `pub fn wait_for_work(&self, timeout: std::time::Duration) -> bool`
- [L114](../../apps/desktop/src-tauri/src/preview_render/service.rs#L114) `pub fn render_context(&self) -> Option<Arc<RenderContext>>`
- [L119](../../apps/desktop/src-tauri/src/preview_render/service.rs#L119) `fn store_context(&self, ctx: Arc<RenderContext>)`
- [L132](../../apps/desktop/src-tauri/src/preview_render/service.rs#L132) `pub fn clear_skip_if(&self, frame_index: u64)`
- [L161](../../apps/desktop/src-tauri/src/preview_render/service.rs#L161) `fn default() -> Self`
- [L167](../../apps/desktop/src-tauri/src/preview_render/service.rs#L167) `pub fn new() -> Self`
- [L173](../../apps/desktop/src-tauri/src/preview_render/service.rs#L173) `pub fn bind(&self, service: PreviewRenderService) -> bool`
- [L178](../../apps/desktop/src-tauri/src/preview_render/service.rs#L178) `pub fn get(&self) -> Option<Arc<PreviewRenderService>>`
- [L184](../../apps/desktop/src-tauri/src/preview_render/service.rs#L184) `pub fn service(&self) -> Result<Arc<PreviewRenderService>, String>`
- [L192](../../apps/desktop/src-tauri/src/preview_render/service.rs#L192) `pub fn shutdown(&self) -> Vec<&'static str>`
- [L207](../../apps/desktop/src-tauri/src/preview_render/service.rs#L207) `pub fn cached_frame_published(&self, frame_index: u64) -> bool`
- [L220](../../apps/desktop/src-tauri/src/preview_render/service.rs#L220) `pub fn last_cached_published(&self) -> u64`
- [L233](../../apps/desktop/src-tauri/src/preview_render/service.rs#L233) `pub fn new( app: AppHandle, cache_root: std::path::PathBuf, free_space: Option<FreeSpaceProbe>, ) -> Result<Self, String>`
- [L317](../../apps/desktop/src-tauri/src/preview_render/service.rs#L317) `pub fn set_enabled(&self, enabled: bool)`
- [L331](../../apps/desktop/src-tauri/src/preview_render/service.rs#L331) `pub fn set_tier(&self, tier: PreviewQualityTier)`
- [L337](../../apps/desktop/src-tauri/src/preview_render/service.rs#L337) `pub fn tier(&self) -> PreviewQualityTier`
- [L342](../../apps/desktop/src-tauri/src/preview_render/service.rs#L342) `pub fn enabled(&self) -> bool`
- [L347](../../apps/desktop/src-tauri/src/preview_render/service.rs#L347) `pub fn status_snapshot(&self) -> Arc<ChunkStatusTable>`
- [L353](../../apps/desktop/src-tauri/src/preview_render/service.rs#L353) `pub fn enqueue_render( &self, state: &AppState, from_ms: Option<f64>, to_ms: Option<f64>, ) -> Result<String, String>`
- [L479](../../apps/desktop/src-tauri/src/preview_render/service.rs#L479) `pub fn cancel(&self, job_id: Option<&str>) -> usize`
- [L526](../../apps/desktop/src-tauri/src/preview_render/service.rs#L526) `pub fn resolve_cached(&self, state: &AppState, frame_index: u64) -> Option<CachedSegment>`
- [L560](../../apps/desktop/src-tauri/src/preview_render/service.rs#L560) `pub fn artifact_path(&self, relative: &str) -> std::path::PathBuf`
- [L566](../../apps/desktop/src-tauri/src/preview_render/service.rs#L566) `pub fn clear_cache(&self) -> Result<(), String>`
- [L572](../../apps/desktop/src-tauri/src/preview_render/service.rs#L572) `pub fn shutdown(&self) -> Vec<&'static str>`
- [L606](../../apps/desktop/src-tauri/src/preview_render/service.rs#L606) `pub fn chunk_covering(&self, frame_index: u64) -> Option<FrameRange>`
- [L618](../../apps/desktop/src-tauri/src/preview_render/service.rs#L618) `pub(super) fn sync_context( shared: &Arc<PreviewRenderShared>, state: &AppState, ) -> Option<Arc<RenderContext>>`
- [L699](../../apps/desktop/src-tauri/src/preview_render/service.rs#L699) `pub(crate) fn monitor_bake_size( cfg: PreviewConfig, codec: &PreviewCodecPolicy, ) -> Option<(u32, u32)>`
- [L719](../../apps/desktop/src-tauri/src/preview_render/service.rs#L719) `pub(super) fn rebuild_table( shared: &Arc<PreviewRenderShared>, state: &AppState, )`
- [L827](../../apps/desktop/src-tauri/src/preview_render/service.rs#L827) `fn tier_code(tier: PreviewQualityTier) -> u8`
- [L835](../../apps/desktop/src-tauri/src/preview_render/service.rs#L835) `fn tier_from_code(code: u8) -> PreviewQualityTier`

## [apps/desktop/src-tauri/src/preview_render/status.rs](../../apps/desktop/src-tauri/src/preview_render/status.rs)

- [L87](../../apps/desktop/src-tauri/src/preview_render/status.rs#L87) `pub fn start(app: AppHandle) -> Arc<Self>`
- [L161](../../apps/desktop/src-tauri/src/preview_render/status.rs#L161) `pub fn stop(&self)`
- [L168](../../apps/desktop/src-tauri/src/preview_render/status.rs#L168) `pub fn join(&self, timeout: std::time::Duration) -> Option<&'static str>`
- [L185](../../apps/desktop/src-tauri/src/preview_render/status.rs#L185) `pub fn context( &self, snapshot_revision: u64, profile_hash: &str, enabled: bool, width: u32, height: u32, fps_frame_budget_us: u64, )`
- [L207](../../apps/desktop/src-tauri/src/preview_render/status.rs#L207) `pub fn publish(&self, updates: impl IntoIterator<Item = (FrameRange, SegmentStatusDto)>)`
- [L231](../../apps/desktop/src-tauri/src/preview_render/status.rs#L231) `pub fn set_active_job(&self, job_id: Option<String>)`
- [L244](../../apps/desktop/src-tauri/src/preview_render/status.rs#L244) `pub fn current_state(&self, range: &FrameRange) -> Option<String>`
- [L253](../../apps/desktop/src-tauri/src/preview_render/status.rs#L253) `pub fn current_status(&self, range: &FrameRange) -> Option<SegmentStatusDto>`
- [L270](../../apps/desktop/src-tauri/src/preview_render/status.rs#L270) `fn insert_if_changed(&mut self, range: FrameRange, status: SegmentStatusDto) -> bool`
- [L283](../../apps/desktop/src-tauri/src/preview_render/status.rs#L283) `pub fn state_to_wire(state: PreviewSegmentState) -> &'static str`
- [L300](../../apps/desktop/src-tauri/src/preview_render/status.rs#L300) `pub fn cancelled_wire() -> &'static str`

## [apps/desktop/src-tauri/src/preview_render/still.rs](../../apps/desktop/src-tauri/src/preview_render/still.rs)

- [L33](../../apps/desktop/src-tauri/src/preview_render/still.rs#L33) `pub fn cached_still( shared: &Arc<PreviewRenderShared>, frame_index: u64, width: u32, height: u32, current_revision: u64, ) -> Option<octavius_preview_cache::reader::DecodedFrame>`
- [L125](../../apps/desktop/src-tauri/src/preview_render/still.rs#L125) `pub fn cached_still_for( app_state: &AppState, frame_index: u64, width: u32, height: u32, ) -> Option<octavius_preview_cache::reader::DecodedFrame>`

## [apps/desktop/src-tauri/src/preview_render/worker.rs](../../apps/desktop/src-tauri/src/preview_render/worker.rs)

- [L64](../../apps/desktop/src-tauri/src/preview_render/worker.rs#L64) `pub fn run(shared: Arc<PreviewRenderShared>)`
- [L181](../../apps/desktop/src-tauri/src/preview_render/worker.rs#L181) `fn is_interactive(app_state: &AppState) -> bool`
- [L198](../../apps/desktop/src-tauri/src/preview_render/worker.rs#L198) `fn bake_slice_exhausted( interactive: bool, frames_in_slice: u64, slice_elapsed: Duration, ) -> bool`
- [L227](../../apps/desktop/src-tauri/src/preview_render/worker.rs#L227) `fn bake_chunk( shared: &Arc<PreviewRenderShared>, app_state: &AppState, job: &PreviewJob, chunk: &octavius_preview_cache::queue::ChunkJob, ) -> BakeOutcome`
- [L551](../../apps/desktop/src-tauri/src/preview_render/worker.rs#L551) `fn render_and_encode( shared: &Arc<PreviewRenderShared>, context: &Arc<RenderContext>, isolated: &IsolatedChunk, chunk: &octavius_preview_cache::queue::ChunkJob, key: &PreviewSegmentKey, total: u64, encoder: &mut PreviewSegmentEncoder, ctx: &mut PreviewRenderContext, app_state: &AppState, ) -> Result<(), LoopBreak>`
- [L677](../../apps/desktop/src-tauri/src/preview_render/worker.rs#L677) `fn publish_ready( shared: &Arc<PreviewRenderShared>, chunk: &octavius_preview_cache::queue::ChunkJob, key: &PreviewSegmentKey, )`
- [L694](../../apps/desktop/src-tauri/src/preview_render/worker.rs#L694) `fn failure_outcome( shared: &Arc<PreviewRenderShared>, chunk: &octavius_preview_cache::queue::ChunkJob, code: &str, message: &str, total: u64, ) -> BakeOutcome`
- [L725](../../apps/desktop/src-tauri/src/preview_render/worker.rs#L725) `fn publish( shared: &Arc<PreviewRenderShared>, frames: octavius_preview_cache::time::FrameRange, key_hash: &str, state: &str, completed: u64, total: u64, failure: Option<(String, String)>, )`
- [L750](../../apps/desktop/src-tauri/src/preview_render/worker.rs#L750) `fn _state_reference()`
- [L762](../../apps/desktop/src-tauri/src/preview_render/worker.rs#L762) `fn interactive_slice_exhausts_on_frames_or_time_not_before()`
- [L780](../../apps/desktop/src-tauri/src/preview_render/worker.rs#L780) `fn slice_bounds_are_finite_and_positive()`

## [apps/desktop/src-tauri/src/preview_surface/commands.rs](../../apps/desktop/src-tauri/src/preview_surface/commands.rs)

- [L8](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L8) `pub(crate) fn octavius_preview_surface_status(state: State<'_, AppState>) -> PreviewSurfaceStatus`
- [L14](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L14) `pub(crate) fn octavius_preview_surface_attach( app: tauri::AppHandle, state: State<'_, AppState>, ) -> Result<PreviewSurfaceStatus, String>`
- [L23](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L23) `pub(crate) fn octavius_preview_surface_set_bounds( app: tauri::AppHandle, state: State<'_, AppState>, x: f64, y: f64, width: f64, height: f64, occlusions: Option<Vec<OcclusionRect>>, clip: Option<OcclusionRect>, ) -> Result<PreviewSurfaceStatus, String>`
- [L45](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L45) `pub(crate) fn octavius_preview_surface_set_visible( app: tauri::AppHandle, state: State<'_, AppState>, visible: bool, ) -> Result<PreviewSurfaceStatus, String>`
- [L55](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L55) `pub(crate) fn octavius_preview_surface_set_overlay( state: State<'_, AppState>, overlay: Option<ner_gpu::surface::SurfaceOverlay>, ) -> Result<(), String>`
- [L74](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L74) `pub(crate) fn octavius_preview_surface_detach( app: tauri::AppHandle, state: State<'_, AppState>, ) -> Result<PreviewSurfaceStatus, String>`
- [L83](../../apps/desktop/src-tauri/src/preview_surface/commands.rs#L83) `pub(crate) fn octavius_preview_surface_geometry_proof( app: tauri::AppHandle, state: State<'_, AppState>, x: f64, y: f64, width: f64, height: f64, ) -> Result<win32::GeometryProof, String>`

## [apps/desktop/src-tauri/src/preview_surface/mod.rs](../../apps/desktop/src-tauri/src/preview_surface/mod.rs)

- [L41](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L41) `fn diagnostic_pattern_enabled() -> bool`
- [L45](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L45) `fn present_diagnostic_pattern(state: &AppState)`
- [L65](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L65) `fn enabled_for(value: Option<&std::ffi::OsStr>) -> bool`
- [L80](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L80) `pub(crate) fn opted_in() -> bool`
- [L86](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L86) `pub(crate) fn active() -> bool`
- [L97](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L97) `pub(crate) fn active_for(state: &AppState) -> bool`
- [L109](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L109) `fn set_active(value: bool)`
- [L113](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L113) `pub(crate) fn deactivate()`
- [L157](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L157) `fn default() -> Self`
- [L178](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L178) `fn drop(&mut self)`
- [L201](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L201) `pub(crate) fn status(state: &AppState) -> PreviewSurfaceStatus`
- [L217](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L217) `fn emit_status(app: &tauri::AppHandle, state: &AppState)`
- [L233](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L233) `pub(crate) fn attach(app: &tauri::AppHandle, state: &AppState) -> Result<PreviewSurfaceStatus, String>`
- [L255](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L255) `pub(crate) fn set_bounds( app: &tauri::AppHandle, state: &AppState, rect: CssRect, occlusions: Vec<OcclusionRect>, clip: Option<OcclusionRect>, ) -> Result<PreviewSurfaceStatus, String>`
- [L365](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L365) `pub(crate) fn set_visible( app: &tauri::AppHandle, state: &AppState, visible: bool, ) -> Result<PreviewSurfaceStatus, String>`
- [L405](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L405) `fn transition_visibility(state: &AppState, desired: bool) -> bool`
- [L421](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L421) `fn effective_visible(guard: &PreviewSurfaceState) -> bool`
- [L429](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L429) `fn sync_child_visibility(state: &AppState)`
- [L461](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L461) `fn fail_surface(state: &AppState, error: &str, retryable: bool)`
- [L487](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L487) `pub(crate) fn recover_if_due(state: &AppState)`
- [L591](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L591) `pub(crate) fn invalidate_presented(state: &AppState)`
- [L598](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L598) `pub(crate) fn present( state: &AppState, frame: &crate::preview_pipeline::RenderedFrame, ) -> Result<PresentResult, String>`
- [L605](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L605) `fn record_gpu_present(event: ner_gpu::surface::GpuPresentTraceEvent)`
- [L615](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L615) `pub(crate) fn present_with_trace( state: &AppState, frame: &crate::preview_pipeline::RenderedFrame, identity: Option<&crate::preview_identity::FramePublishIdentity>, ) -> Result<PresentResult, String>`
- [L738](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L738) `pub(crate) fn clear_unavailable(state: &AppState)`
- [L746](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L746) `fn trace_early_skip(reason: u8, frame: &crate::preview_pipeline::RenderedFrame)`
- [L758](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L758) `pub(crate) fn detach(app: &tauri::AppHandle, state: &AppState) -> Result<PreviewSurfaceStatus, String>`
- [L789](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L789) `pub(crate) fn detach_for_shutdown(app: &tauri::AppHandle)`
- [L802](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L802) `fn native_surface_defaults_on_and_only_explicit_off_disables()`
- [L817](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L817) `fn recoverable_failure_schedules_a_retry_and_fatal_does_not()`
- [L834](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L834) `fn surface_error_classification_matches_recovery_policy()`
- [L843](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L843) `fn textureless_frame() -> crate::preview_pipeline::RenderedFrame`
- [L852](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L852) `fn textureless_frame_skips_without_sticky_failure()`
- [L867](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L867) `fn repeated_textureless_frames_stay_hidden_without_failure()`
- [L888](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L888) `fn visibility_transitions_are_idempotent()`
- [L900](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L900) `fn initial_hidden_until_first_present_then_skip_hides_again()`
- [L954](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L954) `fn collapsed_bounds_and_other_panel_ownership_hide_the_child()`
- [L969](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L969) `fn fail_surface_deactivates_idempotently()`
- [L992](../../apps/desktop/src-tauri/src/preview_surface/mod.rs#L992) `fn genuine_presenter_error_still_fails_sticky_and_hides()`

## [apps/desktop/src-tauri/src/preview_surface/ownership_trace.rs](../../apps/desktop/src-tauri/src/preview_surface/ownership_trace.rs)

- [L9](../../apps/desktop/src-tauri/src/preview_surface/ownership_trace.rs#L9) `fn trace_file() -> &'static Option<Mutex<File>>`
- [L25](../../apps/desktop/src-tauri/src/preview_surface/ownership_trace.rs#L25) `pub(super) fn record(event: &str, fields: serde_json::Value)`

## [apps/desktop/src-tauri/src/preview_surface/qualification.rs](../../apps/desktop/src-tauri/src/preview_surface/qualification.rs)

- [L10](../../apps/desktop/src-tauri/src/preview_surface/qualification.rs#L10) `fn enabled() -> bool`
- [L14](../../apps/desktop/src-tauri/src/preview_surface/qualification.rs#L14) `pub(crate) fn source_fingerprint(sources: &[String]) -> u64`
- [L26](../../apps/desktop/src-tauri/src/preview_surface/qualification.rs#L26) `pub(crate) fn trace_decode( key: &str, generation: u64, revision: u64, request: u64, source_ms: f64, stage: &str, status: &str, bytes: Option<&[u8]>, dimensions: Option<(u32, u32)>, pts_ms: Option<f64>, synthetic: Option<bool>, )`
- [L68](../../apps/desktop/src-tauri/src/preview_surface/qualification.rs#L68) `fn pixels_summary(bytes: &[u8]) -> serde_json::Value`
- [L80](../../apps/desktop/src-tauri/src/preview_surface/qualification.rs#L80) `pub(crate) fn trace_frame( state: &AppState, frame: &RenderedFrame, identity: FramePublishIdentity, source: u64, sequence: u64, outcome: &str, )`

## [apps/desktop/src-tauri/src/preview_surface/win32.rs](../../apps/desktop/src-tauri/src/preview_surface/win32.rs)

- [L23](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L23) `fn wide(value: &str) -> Vec<u16>`
- [L29](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L29) `fn on_ui_thread<T, F>(app: &tauri::AppHandle, what: &str, work: F) -> Result<T, String> where F: FnOnce() -> Result<T, String> + Send + 'static, T: Send + 'static,`
- [L48](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L48) `unsafe extern "system" fn surface_window_proc( hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, ) -> windows::Win32::Foundation::LRESULT`
- [L58](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L58) `fn create_child(parent: isize) -> Result<isize, String>`
- [L97](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L97) `pub(crate) fn create(app: &tauri::AppHandle, parent: isize) -> Result<isize, String>`
- [L101](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L101) `fn client_viewport(parent: isize) -> Result<region::Viewport, String>`
- [L113](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L113) `pub(crate) fn set_bounds( app: &tauri::AppHandle, parent: isize, hwnd: isize, rect: CssRect, scale: f64, occlusions: Vec<OcclusionRect>, clip: Option<OcclusionRect>, ) -> Result<RegionPlan, String>`
- [L152](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L152) `unsafe fn apply_occlusions( hwnd: HWND, bounds: region::PhysicalRect, scale: f64, occlusions: &[OcclusionRect], clip: Option<OcclusionRect>, ) -> Result<(), String>`
- [L211](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L211) `pub(crate) fn set_visible(app: &tauri::AppHandle, hwnd: isize, _visible: bool) -> Result<(), String>`
- [L249](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L249) `unsafe fn trace_window_composition(hwnd: HWND)`
- [L254](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L254) `fn class_name(hwnd: HWND) -> String`
- [L287](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L287) `pub(crate) fn geometry_proof( app: &tauri::AppHandle, parent: isize, hwnd: isize, rect: CssRect, scale: f64, ) -> Result<GeometryProof, String>`
- [L326](../../apps/desktop/src-tauri/src/preview_surface/win32.rs#L326) `pub(crate) fn destroy(app: &tauri::AppHandle, hwnd: isize) -> Result<(), String>`

## [apps/desktop/src-tauri/src/state/render.rs](../../apps/desktop/src-tauri/src/state/render.rs)

- [L15](../../apps/desktop/src-tauri/src/state/render.rs#L15) `pub(crate) fn hard_fetch_failure_detail(failures: &[FrameFetchFailure]) -> Option<String>`
- [L41](../../apps/desktop/src-tauri/src/state/render.rs#L41) `fn still_publish_identity( &self, generation: u64, revision: u64, frame_index: u64, time_ms: f64, ) -> preview_identity::FramePublishIdentity`
- [L64](../../apps/desktop/src-tauri/src/state/render.rs#L64) `fn build_composition_identity( &self, snapshot: &preview_pipeline::RenderSnapshot, identity: &preview_identity::FramePublishIdentity, time_ms: f64, ) -> crate::monitor_presentation::CompositionIdentity`
- [L105](../../apps/desktop/src-tauri/src/state/render.rs#L105) `fn accept_presented_still( &self, snapshot: &preview_pipeline::RenderSnapshot, published: &preview_identity::FramePublishIdentity, time_ms: f64, sequence: u64, present_ready_at: std::time::Instant, )`
- [L158](../../apps/desktop/src-tauri/src/state/render.rs#L158) `pub(crate) fn stall_snapshot( providers: &std::collections::HashMap< String, std::sync::Arc<dyn ner_decoder::FrameProvider>, >, ) -> Vec<(String, ner_decoder::DecodeStallSummary)>`
- [L182](../../apps/desktop/src-tauri/src/state/render.rs#L182) `pub(crate) fn stall_delta_detail( before: &[(String, ner_decoder::DecodeStallSummary)], after: &[(String, ner_decoder::DecodeStallSummary)], ) -> Option<String>`
- [L251](../../apps/desktop/src-tauri/src/state/render.rs#L251) `pub(crate) fn render_frame_png( &self, time_ms: f64, width: u32, height: u32, req_id: Option<u64>, reason: Option<&str>, ) -> Result<RenderedFrameView, String>`
- [L262](../../apps/desktop/src-tauri/src/state/render.rs#L262) `pub(crate) fn render_frame_with_app( &self, _app_handle: Option<&tauri::AppHandle>, time_ms: f64, width: u32, height: u32, req_id: Option<u64>, reason: Option<&str>, still_quality: Option<&str>, ) -> Result<RenderedFrameView, String>`
- [L286](../../apps/desktop/src-tauri/src/state/render.rs#L286) `pub(crate) fn render_frame_with_cancel( &self, // Kept for API compatibility with callers that hold an AppHandle; // the SharedBuffer handoff it supported is retired (no consumer in // the current UI), so the pre-attach still always goes PNG. _app_handle: Option<&tauri::AppHandle>, time_ms: f64, width: u32, height: u32, req_id: Option<u64>, reason: Option<&str>, still_quality: Option<&str>, job_cancel: Option<&crate::state::render_scheduler::RenderCancelToken>, // T1: identity allocated by begin_still_request before the scheduler // admitted this job. Some means the generation was already advanced // for this request and must NOT be bumped here (that bumped-then- // cancelled the job itself). None is the synchronous test/legacy // path, which keeps the self-contained allocation below. epoch: Option<StillEpoch>, ) -> Result<RenderedFrameView, String>`
- [L850](../../apps/desktop/src-tauri/src/state/render.rs#L850) `fn complete_raster_if_current<T>( result: T, check_cancel: impl FnOnce() -> Result<(), String>, ) -> Result<T, String>`
- [L863](../../apps/desktop/src-tauri/src/state/render.rs#L863) `fn superseded_raster_does_not_report_a_provider_error()`

## [apps/desktop/src-tauri/src/state/render_scheduler.rs](../../apps/desktop/src-tauri/src/state/render_scheduler.rs)

- [L29](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L29) `pub fn from_reason(reason: Option<&str>) -> Self`
- [L61](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L61) `pub fn new() -> Self`
- [L67](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L67) `pub fn arc(&self) -> Arc<AtomicBool>`
- [L71](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L71) `pub fn cancel(&self)`
- [L75](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L75) `pub fn is_cancelled(&self) -> bool`
- [L81](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L81) `fn default() -> Self`
- [L162](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L162) `pub fn new(max_active: usize, max_pending: usize, superseded_err: &'static str) -> Self`
- [L196](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L196) `pub fn metrics(&self) -> RenderSchedulerMetrics`
- [L205](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L205) `pub fn record_obsolete_discard(&self)`
- [L214](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L214) `pub fn record_frame_publish(&self)`
- [L225](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L225) `pub fn record_publication_age_us(&self, age_us: u64)`
- [L232](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L232) `pub fn note_checkpoint_cancel(&self, checkpoint: CancelCheckpoint)`
- [L247](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L247) `pub fn note_obsolete_discarded(&self)`
- [L255](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L255) `pub fn cancel_obsolete(&self, current_generation: u64, current_revision: u64, superseded_err: &str)`
- [L290](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L290) `pub fn cancel_generation( &self, generation: u64, revision: u64, superseded_err: &'static str, )`
- [L318](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L318) `pub fn submit( &self, priority: RenderPriority, generation: u64, revision: u64, time_ms: f64, target: RenderTargetKey, superseded_err: &'static str, work: RenderWorkFn<T>, ) -> oneshot::Receiver<Result<T, String>>`
- [L425](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L425) `fn avg_exec_us(m: &RenderSchedulerMetrics) -> u64`
- [L434](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L434) `fn worker_loop(shared: Arc<(Mutex<Inner<T>>, Condvar)>, superseded_err: &'static str)`
- [L521](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L521) `pub fn shutdown(&self, timeout: std::time::Duration) -> Vec<&'static str>`
- [L559](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L559) `fn drop(&mut self)`
- [L579](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L579) `fn target(priority: RenderPriority) -> RenderTargetKey`
- [L589](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L589) `fn bounded_active_and_pending_capacity_enforced()`
- [L644](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L644) `fn dense_interactive_updates_only_complete_latest_target()`
- [L671](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L671) `fn newest_wins_supersedes_pending_same_target_and_never_publishes_obsolete()`
- [L725](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L725) `fn playback_and_interactive_prioritized_over_background_without_starvation()`
- [L795](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L795) `fn generation_fencing_and_revision_invalidation_cancel_safely_and_clean_up()`
- [L846](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L846) `fn sustained_mixed_priority_concurrent_requests_stay_bounded()`
- [L887](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L887) `fn timing_metrics_are_independent_and_frame_age_comes_from_production_time()`
- [L931](../../apps/desktop/src-tauri/src/state/render_scheduler.rs#L931) `fn shutdown_cancels_active_and_pending_rejects_new_and_is_idempotent()`

## [apps/desktop/src-tauri/src/state/still_acquisition.rs](../../apps/desktop/src-tauri/src/state/still_acquisition.rs)

- [L24](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L24) `pub fn wait(self, executor: &StillExecutor, deadline: Instant) -> std::result::Result<ner_decoder::VideoFrame, StillError>`
- [L29](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L29) `pub fn wait_detailed( self, executor: &StillExecutor, deadline: Instant, extra_cancel: Option<Arc<std::sync::atomic::AtomicBool>>, ) -> ( std::result::Result<ner_decoder::VideoFrame, StillError>, Option<String>, )`
- [L46](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L46) `pub fn wait_canonical_detailed( self, executor: &StillExecutor, deadline: Instant, extra_cancel: Option<Arc<std::sync::atomic::AtomicBool>>, ) -> ( std::result::Result<ner_decoder::CanonicalFrame, StillError>, Option<String>, )`
- [L65](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L65) `fn classify_still_error(err: &anyhow::Error, cancelled: bool) -> StillError`
- [L117](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L117) `pub fn new(decode: Box<dyn StillDecode>) -> Self`
- [L124](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L124) `pub fn with_cancel_bound(decode: Box<dyn StillDecode>, cancel_bound: std::time::Duration) -> Self`
- [L142](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L142) `fn spawn_worker(inner: Arc<Inner>) -> JoinHandle<()>`
- [L149](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L149) `fn worker_loop(inner: Arc<Inner>)`
- [L273](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L273) `pub fn submit(&self, req: StillRequest) -> StillTicket`
- [L348](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L348) `pub fn wait_outcome( &self, request_id: u64, cancel: Arc<std::sync::atomic::AtomicBool>, completion: Arc<StillCompletion>, deadline: Instant, extra_cancel: Option<Arc<std::sync::atomic::AtomicBool>>, ) -> ( std::result::Result<StillOutcome, StillError>, Option<String>, )`
- [L400](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L400) `fn quarantine_if_overdue(&self)`
- [L415](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L415) `pub fn set_live_underrun(&self, active: bool)`
- [L422](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L422) `pub fn recover(&self) -> std::result::Result<(), StillError>`
- [L438](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L438) `pub fn counters(&self) -> StillSnapshot`
- [L439](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L439) `pub fn last_timeline(&self) -> CancellationTimeline`
- [L441](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L441) `pub fn cancelled_timelines(&self) -> Vec<CancellationTimeline>`
- [L444](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L444) `pub fn worker_status(&self) -> WorkerStatus`
- [L449](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L449) `pub fn shutdown(&self, timeout: std::time::Duration) -> Vec<&'static str>`
- [L482](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L482) `fn drop(&mut self)`
- [L501](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L501) `fn decode( &self, _req: &StillRequest, _timeline: Arc<DecodeTimeline>, ) -> anyhow::Result<ner_decoder::VideoFrame>`
- [L513](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L513) `fn dimensions(&self) -> (u32, u32)`
- [L517](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L517) `fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame>`
- [L522](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L522) `fn request() -> StillRequest`
- [L542](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L542) `fn diagnostic_identity_keeps_parent_and_still_sequences_distinct()`
- [L554](../../apps/desktop/src-tauri/src/state/still_acquisition.rs#L554) `fn shutdown_closes_admission_and_is_idempotent()`

## [apps/desktop/src-tauri/src/state/still_acquisition_provider.rs](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs)

- [L69](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L69) `pub fn new( shared: Arc<dyn FrameProvider>, executor: Arc<StillExecutor>, provider_key: String, generation: u64, revision: u64, request_id: u64, quality: StillQuality, cancel: Arc<AtomicBool>, still_config: ner_decoder::PreviewDecodeConfig, render_deadline: Option<Instant>, job_cancel: Option<Arc<AtomicBool>>, ) -> Self`
- [L102](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L102) `pub fn with_parent_render_request_id(mut self, id: Option<u64>) -> Self`
- [L109](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L109) `fn ticket_deadline(&self) -> Instant`
- [L123](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L123) `pub fn default_render_deadline() -> Instant`
- [L127](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L127) `fn build_request(&self, time_ms: f64, canonical: bool, diagnostic_id: u64) -> StillRequest`
- [L147](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L147) `fn dimensions(&self) -> (u32, u32)`
- [L148](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L148) `fn set_decode_config(&self, c: ner_decoder::PreviewDecodeConfig)`
- [L149](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L149) `fn decode_config(&self) -> ner_decoder::PreviewDecodeConfig`
- [L150](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L150) `fn set_still_decode_config(&self, c: ner_decoder::PreviewDecodeConfig)`
- [L153](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L153) `fn duration_ms(&self) -> f64`
- [L154](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L154) `fn fps(&self) -> f64`
- [L160](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L160) `fn canonical_source_bits(&self) -> Option<u8>`
- [L164](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L164) `fn decoded_color(&self) -> ner_decoder::DecodedColorMetadata`
- [L165](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L165) `fn stall_summary(&self) -> Option<ner_decoder::DecodeStallSummary>`
- [L166](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L166) `fn stream_diagnostics(&self) -> Option<ner_decoder::StreamDiagnostics>`
- [L167](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L167) `fn note_live_tick(&self, tick: u64)`
- [L168](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L168) `fn frame_context(&self) -> Option<u64>`
- [L169](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L169) `fn note_frame_index(&self, i: u64)`
- [L175](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L175) `fn set_cancel_flag(&self, _cancel: Option<Arc<AtomicBool>>)`
- [L181](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L181) `fn set_loop_range(&self, _range: Option<(f64, f64)>)`
- [L186](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L186) `fn set_sequential_fetch(&self, _enabled: bool)`
- [L189](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L189) `fn try_get_frame(&self, time_ms: f64) -> Option<VideoFrame>`
- [L192](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L192) `fn try_get_frame_for(&self, consumer: &str, time_ms: f64) -> Option<VideoFrame>`
- [L200](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L200) `fn try_get_canonical_frame_for( &self, consumer: &str, time_ms: f64, ) -> Result<ner_decoder::CanonicalFetch>`
- [L219](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L219) `fn get_frame(&self, time_ms: f64) -> Result<VideoFrame>`
- [L253](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L253) `fn get_canonical_frame( &self, time_ms: f64, ) -> Result<ner_decoder::CanonicalFrame>`
- [L313](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L313) `fn decode_still_for( &self, consumer: &str, source_ms: f64, cancel: Arc<AtomicBool>, timeline: Arc<DecodeTimeline>, timeout: Duration, ) -> Result<VideoFrame>`
- [L330](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L330) `fn prime_for(&self, time_ms: f64)`
- [L331](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L331) `fn prime_for_consumer(&self, consumer: &str, time_ms: f64)`
- [L339](../../apps/desktop/src-tauri/src/state/still_acquisition_provider.rs#L339) `fn assert_send_sync<T: Send + Sync>()`

## [apps/desktop/src-tauri/src/state/still_acquisition_types.rs](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs)

- [L22](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L22) `pub fn now_us() -> u64`
- [L35](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L35) `pub fn bounded_join(handle: std::thread::JoinHandle<()>)`
- [L58](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L58) `pub fn new() -> Self`
- [L61](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L61) `pub fn set(&self, r: std::result::Result<StillOutcome, StillError>)`
- [L64](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L64) `pub fn set_with_cause( &self, r: std::result::Result<StillOutcome, StillError>, cause: Option<String>, )`
- [L90](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L90) `pub fn validate_canonical_precision( frame: &ner_decoder::CanonicalFrame, declared_bits: Option<u8>, ) -> Result<(), StillError>`
- [L153](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L153) `pub fn diagnostic_fields(&self, detail: serde_json::Value) -> serde_json::Value`
- [L164](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L164) `pub fn diagnostic(&self, event: &str, extra: impl FnOnce() -> serde_json::Value)`
- [L167](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L167) `pub fn identity(&self) -> StillIdentity`
- [L213](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L213) `pub fn cancel_to_worker_release_us(&self) -> u64`
- [L225](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L225) `fn decode(&self, req: &StillRequest, timeline: Arc<DecodeTimeline>) -> Result<VideoFrame>`
- [L234](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L234) `fn decode_canonical( &self, req: &StillRequest, timeline: Arc<DecodeTimeline>, ) -> Result<ner_decoder::CanonicalFrame>`
- [L263](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L263) `fn decode(&self, req: &StillRequest, timeline: Arc<DecodeTimeline>) -> Result<VideoFrame>`
- [L286](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L286) `fn decode_canonical( &self, req: &StillRequest, timeline: Arc<DecodeTimeline>, ) -> Result<ner_decoder::CanonicalFrame>`
- [L341](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L341) `pub fn same_decode_target(a: &StillRequest, b: &StillRequest) -> bool`
- [L345](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L345) `pub fn is_older(a: &StillIdentity, b: &StillIdentity) -> bool`
- [L348](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L348) `pub fn is_newer(a: &StillIdentity, b: &StillIdentity) -> bool`
- [L383](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L383) `pub fn add(&self, counter: StillCounter)`
- [L400](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L400) `pub fn set_max(&self, counter: StillCounter, value: u64)`
- [L405](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L405) `pub fn snapshot(&self) -> StillSnapshot`
- [L436](../../apps/desktop/src-tauri/src/state/still_acquisition_types.rs#L436) `pub fn publish_cancel_to_perf(t: CancellationTimeline)`

## [apps/desktop/src-tauri/src/state/transport.rs](../../apps/desktop/src-tauri/src/state/transport.rs)

- [L31](../../apps/desktop/src-tauri/src/state/transport.rs#L31) `pub(crate) fn play_refusal_reason(upper_ms: f64) -> Option<&'static str>`
- [L43](../../apps/desktop/src-tauri/src/state/transport.rs#L43) `pub(crate) fn arm_audio_session_if_ready( session: &mut octavius_playback::audio_session::AudioSession, time_ms: f64, ) -> bool`
- [L71](../../apps/desktop/src-tauri/src/state/transport.rs#L71) `pub(crate) fn reseek_audio_session_to( session: &mut octavius_playback::audio_session::AudioSession, time_ms: f64, ) -> bool`
- [L93](../../apps/desktop/src-tauri/src/state/transport.rs#L93) `pub(crate) fn follow_audio_session_readiness( session: &mut octavius_playback::audio_session::AudioSession, time_ms: f64, ) -> bool`
- [L122](../../apps/desktop/src-tauri/src/state/transport.rs#L122) `pub(crate) fn bump_audio_transition_seq(&self) -> u64`
- [L132](../../apps/desktop/src-tauri/src/state/transport.rs#L132) `fn audio_armed_state(&self) -> (bool, bool)`
- [L155](../../apps/desktop/src-tauri/src/state/transport.rs#L155) `pub(crate) fn transport_play(&self) -> TransportState`
- [L168](../../apps/desktop/src-tauri/src/state/transport.rs#L168) `pub(crate) fn transport_play_checked(&self) -> Result<TransportState, &'static str>`
- [L287](../../apps/desktop/src-tauri/src/state/transport.rs#L287) `pub(crate) fn transport_play_prepared(&self, upper: f64) -> TransportState`
- [L375](../../apps/desktop/src-tauri/src/state/transport.rs#L375) `pub(crate) fn transport_pause(&self) -> TransportState`
- [L438](../../apps/desktop/src-tauri/src/state/transport.rs#L438) `pub(crate) fn transport_stop(&self) -> TransportState`
- [L478](../../apps/desktop/src-tauri/src/state/transport.rs#L478) `pub(crate) fn transport_seek(&self, time_ms: f64) -> TransportState`
- [L487](../../apps/desktop/src-tauri/src/state/transport.rs#L487) `pub(crate) fn transport_seek_with_origin(&self, time_ms: f64, origin: Option<&str>) -> TransportState`
- [L606](../../apps/desktop/src-tauri/src/state/transport.rs#L606) `pub(crate) fn transport_step_frame(&self, direction: i32) -> TransportState`
- [L664](../../apps/desktop/src-tauri/src/state/transport.rs#L664) `pub(crate) fn transport_set_rate(&self, rate: f64) -> TransportState`
- [L688](../../apps/desktop/src-tauri/src/state/transport.rs#L688) `pub(crate) fn transport_set_loop(&self, enabled: bool, in_ms: f64, out_ms: f64) -> TransportState`
- [L703](../../apps/desktop/src-tauri/src/state/transport.rs#L703) `pub(crate) fn transport_tick(&self, dt_ms: f64) -> (bool, TransportState)`
- [L723](../../apps/desktop/src-tauri/src/state/transport.rs#L723) `pub(crate) fn transport_sync_from_store( &self, playhead_ms: f64, playing: bool, rate: f64, ) -> TransportState`
- [L773](../../apps/desktop/src-tauri/src/state/transport.rs#L773) `pub(crate) fn transport_mirror_engine(&self, playhead_ms: f64, playing: bool, rate: f64)`
- [L819](../../apps/desktop/src-tauri/src/state/transport.rs#L819) `pub fn adaptive_preview_longest_edge(&self) -> u32`
- [L852](../../apps/desktop/src-tauri/src/state/transport.rs#L852) `pub(crate) fn preview_configure(&self, enabled: bool, width: u32, height: u32) -> PreviewConfig`
- [L866](../../apps/desktop/src-tauri/src/state/transport.rs#L866) `pub(crate) fn preview_configure_with_profile( &self, enabled: bool, width: u32, height: u32, rendering_profile: ner_protocol::rendering_profile::RenderingProfile, ) -> PreviewConfig`
- [L975](../../apps/desktop/src-tauri/src/state/transport.rs#L975) `fn forced_transport_size(w: u32, h: u32) -> Option<(u32, u32)>`
- [L1012](../../apps/desktop/src-tauri/src/state/transport.rs#L1012) `fn scale_to_edge(w: u32, h: u32, edge: u32) -> (u32, u32)`
- [L1034](../../apps/desktop/src-tauri/src/state/transport.rs#L1034) `fn scaling_preserves_aspect_and_lands_on_the_requested_edge()`
- [L1043](../../apps/desktop/src-tauri/src/state/transport.rs#L1043) `fn a_display_box_that_is_not_sixteen_by_nine_keeps_its_own_aspect()`
- [L1057](../../apps/desktop/src-tauri/src/state/transport.rs#L1057) `fn a_request_already_at_the_edge_is_returned_unchanged()`
- [L1063](../../apps/desktop/src-tauri/src/state/transport.rs#L1063) `fn a_degenerate_request_still_lands_inside_the_renderable_range()`
- [L1072](../../apps/desktop/src-tauri/src/state/transport.rs#L1072) `fn the_override_never_escapes_the_renderable_range()`

## [rust/engine/crates/octavius-playback/src/audio_chain.rs](../../rust/engine/crates/octavius-playback/src/audio_chain.rs)

- [L41](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L41) `pub fn meter_window(samples: &[f32]) -> Meter`
- [L78](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L78) `pub fn waveform_peaks(samples: &[f32], buckets: usize) -> Vec<f32>`
- [L106](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L106) `pub fn mono_peak(samples: &[f32]) -> f32`
- [L116](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L116) `pub fn write_wav( path: &Path, samples: &[f32], sample_rate: u32, channels: u16, ) -> std::io::Result<()>`
- [L151](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L151) `pub fn synthesize_sine( duration_ms: f64, sample_rate: u32, left_hz: f64, right_hz: f64, amp: f32, ) -> Vec<f32>`
- [L172](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L172) `pub fn project_with_audio_clip( assets_dir: &Path, src_filename: &str, duration_ms: f64, details: serde_json::Value, ) -> Project`
- [L249](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L249) `fn c_clip_name(src: &str) -> String`
- [L253](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L253) `fn void<T>(_: T)`
- [L270](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L270) `pub fn render_project_audio(project: &Project, assets_dir: &Path) -> anyhow::Result<Vec<f32>>`
- [L302](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L302) `pub fn render_project_to_wav( project: &Project, assets_dir: &Path, out_wav: &Path, ) -> anyhow::Result<Vec<f32>>`
- [L314](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L314) `pub fn temp_assets(prefix: &str) -> PathBuf`
- [L332](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L332) `fn meter_window_reads_stereo_peak_and_rms()`
- [L347](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L347) `fn waveform_peaks_yields_max_per_bucket_with_padding_buckets()`
- [L360](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L360) `fn write_wav_writes_a_valid_pcm_16_header()`
- [L375](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L375) `fn render_project_mixes_real_wav_through_runtime_audio_mixer()`
- [L405](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L405) `fn render_project_honors_mute_zero_amplitude()`
- [L426](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L426) `fn render_project_honors_volume_percent_at_unity()`
- [L468](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L468) `fn extracted_companion_with_native_path_mixes_despite_dead_asset_src()`
- [L503](../../rust/engine/crates/octavius-playback/src/audio_chain.rs#L503) `fn companion_without_native_path_and_dead_src_stays_silent()`

## [rust/engine/crates/octavius-playback/src/audio_session.rs](../../rust/engine/crates/octavius-playback/src/audio_session.rs)

- [L140](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L140) `fn frames(&self) -> usize`
- [L200](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L200) `fn pending(index: usize) -> Self`
- [L212](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L212) `fn retained_bytes(&self) -> u64`
- [L355](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L355) `fn new() -> Self`
- [L377](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L377) `fn snapshot(&self) -> Option<UnderrunObservation>`
- [L554](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L554) `const fn new() -> Self`
- [L562](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L562) `fn push(&mut self, duration_ns: u64)`
- [L570](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L570) `fn p99_us(&self) -> f64`
- [L603](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L603) `fn new() -> Self`
- [L612](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L612) `fn record(&self, ns: u64)`
- [L617](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L617) `fn recorded(&self) -> u64`
- [L621](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L621) `fn snapshot(&self) -> Vec<u64>`
- [L628](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L628) `fn new(ring_blocks: usize) -> Arc<Self>`
- [L703](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L703) `fn trace_event(&self, code: u64, mut event: crate::audio_trace::Event)`
- [L715](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L715) `fn write_traced(&self, pcm: &[f32], rate: u64, source: f64, generation: u64) -> usize`
- [L741](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L741) `fn trace_output(&self, frames: usize, ring_start: u64, ring_end: u64, source_start: u64, source_end: u64, flags: u64)`
- [L757](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L757) `fn playback_rate(&self) -> f64`
- [L761](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L761) `fn set_playback_rate(&self, rate: f64)`
- [L772](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L772) `fn consumed_source_frames(&self) -> u64`
- [L776](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L776) `fn volume_f32(&self) -> f32`
- [L780](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L780) `fn set_volume(&self, v: f32)`
- [L784](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L784) `fn claim_consumer(&self) -> bool`
- [L790](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L790) `fn release_consumer(&self)`
- [L794](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L794) `fn clock_ms(&self) -> u64`
- [L798](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L798) `fn device_clock_recent(&self) -> bool`
- [L803](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L803) `fn record_block_duration(&self, ns: u64)`
- [L813](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L813) `fn record_callback_duration(&self, ns: u64)`
- [L821](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L821) `fn record_generated(&self, frames: u64)`
- [L872](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L872) `fn drop(&mut self)`
- [L937](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L937) `fn predicted_handoff_frame(owner: &SeekPreparation, now: std::time::Instant, latency_ns: u64) -> Option<u64>`
- [L948](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L948) `fn observed_prep_latencies(shared: &SharedIo) -> Vec<u64>`
- [L954](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L954) `fn record_prep_latency(shared: &SharedIo, elapsed: std::time::Duration)`
- [L962](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L962) `fn accept(&mut self, frame: u64) -> bool`
- [L974](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L974) `fn invalidate(&mut self)`
- [L978](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L978) `fn needs_positioned_handoff(&self, cursor: u64, live: u64) -> bool`
- [L997](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L997) `fn is_current(&self, slot: &SessionClipPrep) -> bool`
- [L1003](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1003) `fn is_current(&self, owner: &SeekPreparation, slot: &SessionClipPrep, window: usize) -> bool`
- [L1010](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1010) `fn window_contains_frame(start: u64, frame: u64) -> bool`
- [L1014](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1014) `fn window_required_or_near(start: u64, anchor: Option<u64>, priority: u64) -> bool`
- [L1019](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1019) `fn window_needed_for_handoff(start: u64, handoff: Option<u64>, live: u64) -> bool`
- [L1027](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1027) `fn select_live_handoff(owner: &mut SeekPreparation, slots: &[SessionClipPrep], starts: &[u64], now: std::time::Instant, latencies_ns: &[u64]) -> Option<u64>`
- [L1120](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1120) `fn prep_job_distance(job: PrepJob, start_frames: &[u64], priority: u64) -> u64`
- [L1142](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1142) `fn prep_job_covers(job: PrepJob, starts: &[u64], frame: u64) -> bool`
- [L1153](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1153) `fn prep_job_rank(job: PrepJob, starts: &[u64], priority: u64, anchor: Option<u64>, handoff: Option<u64>) -> (u8, u64)`
- [L1161](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1161) `fn windowed_clip_contains(slot: &SessionClipPrep, start: u64, frame: u64) -> bool`
- [L1169](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1169) `fn window_near_priority(window_start: u64, priority: u64) -> bool`
- [L1176](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1176) `fn optional_prep_bytes( job: PrepJob, prep: &PrepShared, slots: &[SessionClipPrep], priority: u64, ) -> Option<u64>`
- [L1201](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1201) `fn defer_sync_for_far_clip( priority_overlap: bool, synced_any: bool, sync_spent: u64, sync_budget: u64, ) -> bool`
- [L1213](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1213) `fn effective_priority_frame(shared: &SharedIo) -> u64`
- [L1226](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1226) `fn enqueue_prep_candidates( prep_shared: &PrepShared, prep_store: &Mutex<Vec<SessionClipPrep>>, priority: u64, anchor: Option<u64>, handoff: Option<u64>, )`
- [L1286](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1286) `fn enforce_window_budget( prep_shared: &PrepShared, shared: &SharedIo, prep_store: &Mutex<Vec<SessionClipPrep>>, priority: u64, anchor: Option<u64>, handoff: Option<u64>, )`
- [L1370](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1370) `fn prep_worker_main( prep_shared: Arc<PrepShared>, shared: Arc<SharedIo>, state: Arc<Mutex<SessionState>>, prep_store: Arc<Mutex<Vec<SessionClipPrep>>>, snapshot: ExportSnapshot, assets_dir: std::path::PathBuf, )`
- [L1451](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1451) `fn prep_window_job( _job: PrepJob, slot_idx: usize, win_idx: usize, revision: u64, prep_shared: &PrepShared, shared: &Arc<SharedIo>, prep_store: &Arc<Mutex<Vec<SessionClipPrep>>>, snapshot: &ExportSnapshot, assets_dir: &Path, priority: u64, )`
- [L1709](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1709) `fn prep_clip_job( idx: usize, prep_shared: &PrepShared, shared: &Arc<SharedIo>, state: &Arc<Mutex<SessionState>>, prep_store: &Arc<Mutex<Vec<SessionClipPrep>>>, snapshot: &ExportSnapshot, assets_dir: &Path, snapshot_end: u64, )`
- [L1859](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1859) `fn snapshot_end_frame(snapshot: &ExportSnapshot) -> u64`
- [L1879](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L1879) `fn lane_b_main( lane_b: Arc<LaneBShared>, shared: Arc<SharedIo>, state: Arc<Mutex<SessionState>>, rerenders: Option<Arc<std::sync::atomic::AtomicUsize>>, )`
- [L2318](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2318) `fn resolve_asset_mtime_ns(clip: &ExportClip, assets_dir: &Path) -> u128`
- [L2349](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2349) `fn from_clip(snapshot: &ExportSnapshot, clip: &ExportClip, assets_dir: &Path) -> Option<Self>`
- [L2398](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2398) `fn audio_clip_cache() -> &'static Mutex<AudioClipReuseCache>`
- [L2442](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2442) `pub fn clear_audio_clip_reuse_cache()`
- [L2455](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2455) `fn audio_clip_cache_get(key: &AudioClipReuseKey) -> Option<CachedAudioClipBuffers>`
- [L2466](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2466) `fn audio_clip_cache_put(key: AudioClipReuseKey, val: CachedAudioClipBuffers) -> bool`
- [L2525](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2525) `pub fn create(project: &Project, assets_dir: &Path) -> Result<Self>`
- [L2545](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2545) `pub fn create_at(project: &Project, assets_dir: &Path, priority_ms: f64) -> Result<Self>`
- [L2563](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2563) `pub fn create_from_snapshot( snapshot: ExportSnapshot, assets_dir: &Path, priority_ms: f64, ) -> Result<Self>`
- [L2585](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2585) `pub fn create_with_ring_blocks( project: &Project, assets_dir: &Path, ring_blocks: usize, ) -> Result<Self>`
- [L2604](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2604) `pub fn create_with_prep_budget( project: &Project, assets_dir: &Path, ring_blocks: usize, priority_ms: f64, sync_budget_bytes: u64, ) -> Result<Self>`
- [L2623](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2623) `fn window_budget_from_env() -> u64`
- [L2633](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2633) `pub fn create_with_window_budget( project: &Project, assets_dir: &Path, ring_blocks: usize, priority_ms: f64, sync_budget_bytes: u64, window_budget_bytes: u64, ) -> Result<Self>`
- [L2654](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2654) `fn estimated_clip_pcm_bytes(clip: &ExportClip) -> u64`
- [L2663](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2663) `fn create_impl( project: &Project, assets_dir: &Path, ring_blocks: usize, priority_ms: f64, sync_budget_bytes: u64, window_budget_bytes: u64, ) -> Result<Self>`
- [L2682](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L2682) `fn create_snapshot_impl( snapshot: ExportSnapshot, assets_dir: &Path, ring_blocks: usize, priority_ms: f64, sync_budget_bytes: u64, window_budget_bytes: u64, ) -> Result<Self>`
- [L3056](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3056) `fn finish_create( snapshot: ExportSnapshot, prep: Arc<Mutex<Vec<SessionClipPrep>>>, rt: Vec<SessionClipRt>, ring_blocks: usize, window_budget_bytes: u64, start_frames: Vec<u64>, assets_dir: std::path::PathBuf, priority_frame: u64, ) -> Result<Self>`
- [L3220](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3220) `pub fn clip_count(&self) -> usize`
- [L3229](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3229) `fn prep_index(&self, clip_id: &str) -> Option<usize>`
- [L3240](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3240) `pub fn prep_readiness(&self) -> PrepReadiness`
- [L3352](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3352) `pub fn audio_ready_at_ms(&self, time_ms: f64) -> bool`
- [L3409](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3409) `fn audio_readiness_at(&self, at_frame: u64) -> (usize, bool)`
- [L3416](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3416) `fn audio_slots_ready_at(g: &[SessionClipPrep], start_frames: &[u64], at_frame: u64) -> (usize, bool)`
- [L3420](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3420) `fn audio_slots_ready_at_detail(g: &[SessionClipPrep], start_frames: &[u64], at_frame: u64, mut detail: Option<&mut crate::audio_trace::Event>) -> (usize, bool)`
- [L3488](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3488) `pub fn clip_readiness(&self, clip_id: &str) -> Option<ClipPrepState>`
- [L3497](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3497) `pub fn duration_ms(&self) -> f64`
- [L3503](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3503) `pub fn is_active(&self) -> bool`
- [L3512](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3512) `pub fn prepare_output(&mut self) -> Result<()>`
- [L3527](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3527) `pub fn play(&mut self)`
- [L3544](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3544) `fn play_inner(&mut self)`
- [L3585](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3585) `pub fn play_at(&mut self, time_ms: f64)`
- [L3663](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3663) `fn trace_rearm(&self, code: u64, target: u64, anchor: Option<u64>, reason: u64)`
- [L3679](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3679) `pub fn pause(&mut self)`
- [L3694](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3694) `pub fn request_preparation_at_ms(&self, time_ms: f64)`
- [L3712](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3712) `pub fn stop_live_handoff_prediction(&self)`
- [L3720](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3720) `pub fn accept_transport_seek(&self, sequence: u64, time_ms: f64, playing: bool, rate: f64)`
- [L3747](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3747) `pub fn seek_ms(&mut self, time_ms: f64)`
- [L3775](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3775) `pub fn playhead_ms(&self) -> f64`
- [L3782](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3782) `pub fn clock_observation(&self) -> Option<AudioClockObservation>`
- [L3803](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3803) `pub fn clock_playhead_ms(&self) -> Option<f64>`
- [L3824](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3824) `pub fn is_playing(&self) -> bool`
- [L3830](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3830) `pub fn is_buffering(&self) -> bool`
- [L3837](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3837) `pub fn set_buffering(&mut self, active: bool)`
- [L3841](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3841) `pub fn is_ended(&self) -> bool`
- [L3846](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3846) `pub fn set_volume(&mut self, volume_0_1: f32)`
- [L3854](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3854) `pub fn set_playback_rate(&self, rate: f64)`
- [L3859](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3859) `pub fn playback_rate(&self) -> f64`
- [L3867](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3867) `fn write_effect_param(effect: &mut Effect, param: &str, value: f64) -> Result<()>`
- [L3890](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3890) `fn clip_live_in_plan(&self, clip_id: &str) -> bool`
- [L3899](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3899) `fn param_is_animated(&self, clip_id: &str, effect_id: &str, param: &str) -> bool`
- [L3923](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L3923) `pub fn set_effect_param( &mut self, clip_id: &str, effect_id: &str, param: &str, value: f64, ) -> Result<()>`
- [L4012](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4012) `pub fn set_track_effect_param( &mut self, track_id: &str, effect_id: &str, param: &str, value: f64, ) -> Result<()>`
- [L4069](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4069) `pub fn set_clip_volume(&mut self, clip_id: &str, volume_pct: f64) -> Result<()>`
- [L4106](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4106) `pub fn set_clip_pan(&mut self, clip_id: &str, pan: f64) -> Result<()>`
- [L4151](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4151) `pub fn set_clip_keyframes( &mut self, clip_id: &str, tracks: &std::collections::HashMap<String, serde_json::Value>, ) -> Result<()>`
- [L4200](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4200) `pub fn set_clip_range_effects( &mut self, clip_id: &str, range_effects: &serde_json::Value, ) -> Result<()>`
- [L4254](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4254) `pub fn tap(&self, frames: usize, columns: usize, fft_size: usize) -> SessionTap`
- [L4358](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4358) `pub fn track_tap(&self, track_id: &str) -> Option<TrackTap>`
- [L4366](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4366) `pub fn clip_preview( &self, clip_id: &str, effect: Option<&Effect>, columns: usize, ) -> Result<ClipPreview>`
- [L4428](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4428) `pub fn dispose(self)`
- [L4459](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4459) `fn spawn_audio_thread(&self) -> Result<()>`
- [L4471](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4471) `fn spawn_audio_thread_with_ready( &self, ) -> Result<std::sync::mpsc::Receiver<Result<(), String>>>`
- [L4521](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4521) `pub fn restart_audio_output(&self) -> Result<()>`
- [L4549](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4549) `pub fn render_into(&self, device_channels: u16, frames: usize) -> Vec<f32>`
- [L4597](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4597) `pub fn arm_transport(&mut self, playing: bool)`
- [L4624](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4624) `fn lane_b_enqueue(&self, idx: usize, owner: &mut SeekPreparation)`
- [L4700](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4700) `fn publish_plan(&self, force_fallback: bool, position: Option<u64>)`
- [L4769](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4769) `fn clip_live_eligible(&self, prep: &SessionClipPrep) -> bool`
- [L4787](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L4787) `fn build_plan_seed(&self, generation: u64, force_fallback: bool) -> WorkerPlanSeed`
- [L5032](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5032) `pub fn stream_stats(&self) -> StreamStats`
- [L5131](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5131) `pub fn is_clip_rerendering(&self, clip_id: &str) -> bool`
- [L5146](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5146) `pub fn is_rerendering(&self) -> bool`
- [L5151](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5151) `pub fn was_underrun_autopaused(&self) -> bool`
- [L5157](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5157) `pub fn arm_perf_recording(&self, on: bool)`
- [L5164](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5164) `pub fn inject_worker_delay_ns(&self, ns: u64)`
- [L5174](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5174) `pub fn last_fallback_swap_frame(&self) -> u64`
- [L5179](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5179) `pub fn inject_lane_b_delay_ns(&self, ns: u64)`
- [L5186](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5186) `pub fn inject_lane_b_post_check_hold_ns(&self, ns: u64)`
- [L5192](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5192) `fn drop(&mut self)`
- [L5292](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5292) `fn db(linear: f32) -> f64`
- [L5300](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5300) `fn peak_db_of(channels: &[&[f32]]) -> f64`
- [L5308](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5308) `fn rms_db_of(channels: &[&[f32]]) -> f64`
- [L5337](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5337) `fn clip_automation_default(clip: &ExportClip, prop: &str) -> f64`
- [L5369](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5369) `fn clip_start_frame(start_ms: f64) -> u64`
- [L5376](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5376) `fn effective_window_frames(len_frames: usize, clip: &ExportClip, sr: f64) -> usize`
- [L5398](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5398) `fn clip_fades_ms(clip: &ExportClip) -> (f64, f64)`
- [L5416](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5416) `fn recompute_total_frames(clips: &[SessionClipRt]) -> u64`
- [L5425](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5425) `fn crossfade_stereo( new_l: &mut [f32], new_r: &mut [f32], old_l: &[f32], old_r: &[f32], offset: usize, fade_len: usize, )`
- [L5455](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5455) `fn try_copy_channel(samples: &[f32], tag: &'static str) -> Result<Vec<f32>>`
- [L5478](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5478) `fn whole_clip_fallback_reason( snapshot: &ExportSnapshot, clip: &ExportClip, estimate_bytes: u64, ) -> Option<WholeClipFallback>`
- [L5503](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5503) `fn clip_is_windowed(snapshot: &ExportSnapshot, clip: &ExportClip, estimate_bytes: u64) -> bool`
- [L5508](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5508) `fn window_count_for_clip(clip: &ExportClip) -> usize`
- [L5521](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5521) `fn prepare_audio_window( snapshot: &ExportSnapshot, clip: &ExportClip, assets_dir: &Path, window_index: usize, total_windows: usize, overlay_effects: &[Effect], ) -> Result<Option<(Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>)>>`
- [L5534](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5534) `fn prepare_audio_window_cancellable( snapshot: &ExportSnapshot, clip: &ExportClip, assets_dir: &Path, window_index: usize, total_windows: usize, overlay_effects: &[Effect], cancel: &dyn Fn() -> bool, ) -> Result<Option<(Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>)>>`
- [L5620](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5620) `fn render_clip( dry_l: &[f32], dry_r: &[f32], effects: &[Effect], snapshot: &ExportSnapshot, clip: &ExportClip, ) -> Result<(Vec<f32>, Vec<f32>)>`
- [L5706](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5706) `fn callback_gate_reason(playing: bool, expected: u64, consumer: u64, priming: bool) -> (u64, u64)`
- [L5718](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5718) `fn drain_ring( shared: &Arc<SharedIo>, frames: usize, output: AudioOutput, device_delay_frames: Option<u64>, mut resampler: Option<&mut crate::device_resampler::DeviceResampler>, mut emit: impl FnMut(usize, f32, f32), )`
- [L5908](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5908) `fn meter_stats_pair(buf: &(Vec<f32>, Vec<f32>)) -> (f32, f32, f32, f32)`
- [L5920](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5920) `fn fill_f32(shared: &Arc<SharedIo>, device_channels: u16, out: &mut [f32])`
- [L5966](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5966) `pub fn preferred_name() -> Option<String>`
- [L5973](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5973) `pub fn set_preferred_name(name: Option<String>)`
- [L5977](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L5977) `pub fn list() -> anyhow::Result<Vec<OutputDeviceInfo>>`
- [L6015](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6015) `pub fn build_output_stream(shared: &Arc<SharedIo>) -> anyhow::Result<cpal::Stream>`
- [L6124](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6124) `fn device_delay_frames(info: &cpal::OutputCallbackInfo, device_rate: u32) -> Option<u64>`
- [L6134](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6134) `fn write_device_samples<T: cpal::Sample + FromSample<f32>>( shared: &Arc<SharedIo>, channels: u16, data: &mut [T], info: &cpal::OutputCallbackInfo, rate: u32, converter: Option<&mut crate::device_resampler::DeviceResampler>, )`
- [L6154](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6154) `pub(super) fn write_samples<T: cpal::Sample + FromSample<f32>>( shared: &Arc<SharedIo>, device_channels: u16, data: &mut [T], device_delay_frames: Option<u64>, resampler: Option<&mut crate::device_resampler::DeviceResampler>, )`
- [L6255](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6255) `fn tau_ms(self) -> f64`
- [L6265](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6265) `fn slew_class_for(param: &str) -> SlewClass`
- [L6324](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6324) `fn stage_effect_ids_from_rack(rack: &ner_audio::rack::Rack) -> Vec<String>`
- [L6355](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6355) `fn new(delay: usize) -> Self`
- [L6367](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6367) `fn push(&mut self, x: f32, y: f32) -> (f32, f32)`
- [L6431](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L6431) `fn render_worker_main( shared: Arc<SharedIo>, prep_store: Arc<Mutex<Vec<SessionClipPrep>>>, stop: Arc<AtomicBool>, )`
- [L7282](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L7282) `fn blackman_harris(x: f64) -> f64`
- [L7294](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L7294) `fn sinc_sample_at( queue: &std::collections::VecDeque<f32>, queue_start: u64, x: f64, rate: f64, ch: usize, ) -> f32`
- [L7340](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L7340) `fn emit_rate_converted( shared: &Arc<SharedIo>, queue: &mut std::collections::VecDeque<f32>, queue_start: &mut u64, src_pos: &mut f64, total_frames: u64, local_gen: u64, )`
- [L7417](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L7417) `fn reseed_mailbox( shared: &SharedIo, clip_id: &str, rack: &mut ner_audio::rack::Rack, stage_effect_ids: &[String], )`
- [L7439](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L7439) `fn apply_mailbox_deliveries(clips: &mut [LocalClip], tracks: &mut [LocalTrack], shared: &SharedIo)`
- [L7602](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L7602) `fn advance_rack_smoothers( stages: &mut [(Box<dyn ner_audio::rack::Stage>, ner_audio::rack::EffectAutomation, String)], smoothers: &mut Vec<SmoothParam>, block_ms: f64, )`
- [L7639](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L7639) `fn mix_block_clip( clip: &mut LocalClip, b0: u64, n: usize, mix_l: &mut [f32], mix_r: &mut [f32], )`
- [L7825](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L7825) `fn duration_summary(samples: &[u64]) -> (f64, u64, u64, u64, u64)`
- [L7842](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L7842) `fn recorder_summarizes_recorded_values()`
- [L7857](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L7857) `fn recorder_wraps_and_stays_bounded()`
- [L7873](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L7873) `fn recorder_concurrent_producers_record_every_sample()`
- [L7901](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L7901) `fn recorder_never_blocks_behind_snapshot()`
- [L7923](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L7923) `fn callback_paths_do_not_call_blocking_or_global_admission_apis()`
- [L7939](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L7939) `fn callback_recording_is_perf_gated_and_counted()`
- [L7964](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L7964) `fn shared_with_tone(playing: bool) -> Arc<SharedIo>`
- [L7979](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L7979) `fn every_sample_format_receives_identical_f32_math()`
- [L8017](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8017) `fn seek_test_slot(id: &str, start_ms: f64) -> SessionClipPrep`
- [L8036](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8036) `fn seek_anchor_whole_clip_pending_result_rejects_later_revision()`
- [L8048](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8048) `fn seek_anchor_stationary_and_advancing_clock_keep_required_window()`
- [L8059](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8059) `fn seek_anchor_new_destination_and_pending_duplicate_have_distinct_ownership()`
- [L8079](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8079) `fn seek_anchor_rejects_late_segments_after_seek_or_revision_change()`
- [L8098](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8098) `fn seek_anchor_readiness_checks_each_overlapping_clip_at_its_own_boundary()`
- [L8111](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8111) `fn readiness_gate_reports_the_first_unready_overlapping_window()`
- [L8134](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8134) `fn callback_gate_reports_all_guards_and_first_rejection()`
- [L8142](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8142) `fn seek_anchor_does_not_activate_future_window_or_silent_tail()`
- [L8152](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8152) `fn seek_anchor_retimed_whole_clip_uses_timeline_duration_and_readiness()`
- [L8172](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8172) `fn seek_anchor_publication_fence_serializes_revision_change()`
- [L8196](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8196) `fn seek_anchor_project_sessions_do_not_share_preparation_state()`
- [L8205](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8205) `fn seek_anchor_queue_prunes_old_targets_and_keeps_live_lookahead_bounded()`
- [L8227](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8227) `fn live_handoff_test_queue(slots: &[SessionClipPrep], starts: Vec<u64>, live: u64, anchor: u64, handoff: Option<u64>) -> Vec<PrepJob>`
- [L8242](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8242) `fn live_handoff_within_window_and_across_boundaries()`
- [L8257](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8257) `fn live_handoff_seek_revision_and_project_fences()`
- [L8281](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8281) `fn live_handoff_overlapping_clips_select_independent_windows()`
- [L8293](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8293) `fn live_handoff_serial_voices_keep_one_target_until_windows_expire()`
- [L8313](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8313) `fn live_handoff_balances_early_window_wait_against_slow_tail()`
- [L8329](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8329) `fn live_handoff_resume_uses_actual_position_and_stale_samples_do_not_forecast()`
- [L8345](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8345) `fn live_handoff_does_not_skip_clips_ending_before_forecast()`
- [L8353](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8353) `fn window_scheduler_prefers_current_and_abandons_distant_work()`
- [L8366](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8366) `fn cancelled_window_preparation_does_not_open_media()`
- [L8379](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8379) `fn device_rate_conversion_uses_device_clock()`
- [L8402](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8402) `fn decode_cache_test_lock() -> std::sync::MutexGuard<'static, ()>`
- [L8411](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8411) `fn wait_for_rerender(session: &AudioSession, baseline: usize) -> usize`
- [L8433](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8433) `fn pump_until_adoption(session: &AudioSession, out: &mut Vec<f32>, extra_post_frames: usize)`
- [L8465](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8465) `fn slew_classes_are_explicit_no_silent_default_regressions()`
- [L8496](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8496) `fn project_with_gain( dir: &Path, file: &str, source_ms: f64, display_from_ms: f64, gain_db: f64, volume_pct: f64, fade_in_ms: f64, fade_out_ms: f64, ) -> Project`
- [L8538](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8538) `fn peak(samples: &[f32]) -> f32`
- [L8543](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8543) `fn session_plays_continuously_and_advances_playhead()`
- [L8564](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8564) `fn non_audio_and_muted_clips_do_not_block_the_first_audio_voice()`
- [L8596](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8596) `fn seek_repositions_without_rerender()`
- [L8624](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8624) `fn live_param_update_rerenders_one_clip_not_the_project()`
- [L8668](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8668) `fn live_param_change_matches_a_fresh_session_and_export_render()`
- [L8769](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8769) `fn automation_track( effect_id: &str, param: &str, from: f64, to: f64, end_ms: f64, ) -> serde_json::Value`
- [L8786](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8786) `fn track_map( entries: Vec<(&str, serde_json::Value)>, ) -> std::collections::HashMap<String, serde_json::Value>`
- [L8796](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8796) `fn window_peak(session: &mut AudioSession, at_ms: f64, frames: usize) -> f32`
- [L8803](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8803) `fn keyframed_gain_automation_ramps_across_the_rendered_clip()`
- [L8822](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8822) `fn seeking_re_evaluates_automation_at_the_destination()`
- [L8847](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8847) `fn automation_t_zero_is_the_clip_start_not_timeline_zero()`
- [L8869](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8869) `fn automation_beyond_the_clip_window_does_not_leak()`
- [L8891](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8891) `fn overlapping_clips_evaluate_their_own_automation_independently()`
- [L8932](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8932) `fn set_clip_keyframes_rerenders_only_that_clip()`
- [L8969](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L8969) `fn keyframed_automation_matches_export_sample_for_sample()`
- [L9002](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9002) `fn keyframed_filter_and_multiband_automation_parity_with_export()`
- [L9095](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9095) `fn clip_start_offset_and_trim_window_are_honored()`
- [L9113](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9113) `fn muted_track_is_not_mixed()`
- [L9126](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9126) `fn disabled_audio_track_is_not_mixed()`
- [L9143](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9143) `fn phase_a_installs_pending_and_prepares_in_background()`
- [L9252](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9252) `fn phase_a_sync_prep_is_limited_to_playhead_clips()`
- [L9271](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9271) `fn phase_a_failed_background_clip_is_observable()`
- [L9333](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9333) `fn poll_window_state( session: &AudioSession, clip_id: &str, win_idx: usize, want: WindowState, timeout_secs: u64, ) -> bool`
- [L9366](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9366) `fn phase_b_rate_candidate_benchmark()`
- [L9463](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9463) `fn phase_a2_long_clip_windows_bounded_and_reconstruct()`
- [L9550](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9550) `fn phase_a2_rapid_seeks_do_not_starve_windows()`
- [L9589](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9589) `fn stage4_whole_clip_fallback_accounting()`
- [L9651](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9651) `fn phase_b_source_cursor_progression_at_all_rates()`
- [L9688](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9688) `fn clock_observation_resets_output_count_on_seek()`
- [L9707](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9707) `fn phase_b_sinc_continuity_across_blocks()`
- [L9747](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9747) `fn phase_b_seek_ratechange_pause_resume()`
- [L9811](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9811) `fn phase_b_rate_across_a2_window_boundary()`
- [L9844](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9844) `fn seek_past_end_yields_silence_and_ended()`
- [L9857](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9857) `fn fades_shape_the_clip_edges()`
- [L9874](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9874) `fn unknown_clip_or_effect_param_is_a_typed_error()`
- [L9888](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9888) `fn session_is_send_sync_for_tauri_managed_state()`
- [L9889](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9889) `fn assert_send_sync<T: Send + Sync>()`
- [L9894](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9894) `fn tap_measures_the_mix_at_the_cursor()`
- [L9933](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L9933) `fn tap_tracks_lane_b_rerender_of_structural_param()`
- [L10001](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L10001) `fn tap_tracks_live_mix_ring_during_playback()`
- [L10020](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L10020) `fn clip_preview_renders_one_effect_and_measures_source_and_output()`
- [L10052](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L10052) `fn volume_scales_output_linearly()`
- [L10068](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L10068) `fn benchmark_parameter_update_durations()`
- [L10143](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L10143) `fn test_concurrent_audio_callback_non_blocking()`
- [L10242](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L10242) `fn deterministic_batch_7_preview_and_export_acceptance()`
- [L10434](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L10434) `fn calc_p50_p95_p99(mut samples: Vec<f64>) -> (f64, f64, f64)`
- [L10445](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L10445) `fn create_60s_fixture_project(dir: &Path) -> Project`
- [L10502](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L10502) `fn acceptance_1_real_playback_latencies_and_percentiles()`
- [L10649](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L10649) `fn acceptance_2_continuous_effect_dragging_60s_clip()`
- [L10753](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L10753) `fn acceptance_3_audio_output_quality_and_crossfade()`
- [L10798](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L10798) `fn acceptance_4_audio_under_simulated_video_load()`
- [L10875](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L10875) `fn acceptance_5_decoded_cache_correctness_and_concurrency()`
- [L10949](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L10949) `fn stage_b_live_clip_matches_fallback_sample_exact()`
- [L11020](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L11020) `fn stage_b_two_clips_mix_at_timeline_positions()`
- [L11125](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L11125) `fn stage_b_reverb_clip_uses_fallback_and_ends_cleanly()`
- [L11145](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L11145) `fn stage_b_seek_invalidates_queued_audio()`
- [L11174](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L11174) `fn stage_b_pause_resume_is_gapless_and_deterministic()`
- [L11211](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L11211) `fn stage_b_underrun_silence_is_filled_and_counted()`
- [L11245](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L11245) `fn stage_b_underrun_auto_pause_burst()`
- [L11286](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L11286) `fn stage_b_ring_capacity_and_stats()`
- [L11309](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L11309) `fn stage_b_full_drain_reaches_end_and_stays_finite()`
- [L11336](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L11336) `fn stage_c_mailbox_updates_never_rerender_or_republish()`
- [L11617](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L11617) `fn stage_d_live_latency_is_reported()`
- [L11673](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L11673) `fn stage_c_rapid_updates_coalesce_to_newest()`
- [L11728](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L11728) `fn stage_c_keyframed_param_falls_back_to_rebuild()`
- [L11775](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L11775) `fn lane_b_supersession_drops_stale_renders()`
- [L11853](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L11853) `fn lane_b_postrender_supersession_drops_in_flight_render()`
- [L11905](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L11905) `fn lane_b_fallback_swap_crossfade_max_delta()`
- [L12022](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12022) `fn lane_a_mailbox_survives_lane_b_adoption()`
- [L12075](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12075) `fn stage_c_structural_param_falls_back_to_rebuild()`
- [L12118](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12118) `fn stage_c_reverb_update_preserves_convolver_state()`
- [L12174](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12174) `fn stage_c_delay_update_preserves_delay_line()`
- [L12224](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12224) `fn stage_c_modulation_update_preserves_state()`
- [L12286](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12286) `fn stage_c_update_to_audible_block_latency()`
- [L12348](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12348) `fn stage_b_param_update_boundary_step_is_bounded()`
- [L12367](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12367) `fn batch_2b_stage_b_streaming_benchmark()`
- [L12753](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12753) `fn detect_hardware() -> (String, usize, f64)`
- [L12770](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12770) `fn GlobalMemoryStatusEx(lp_buffer: *mut MEMORYSTATUSEX) -> i32`
- [L12795](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12795) `fn chain_project( dir: &std::path::Path, filename: &str, effects: Vec<AppliedEffect>, keyframes: Option<serde_json::Value>, ) -> Project`
- [L12818](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12818) `fn fx(id: &str, kind: &str, params: serde_json::Value) -> AppliedEffect`
- [L12829](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12829) `fn seek_equivalence( project: &Project, dir: &std::path::Path, seek_ms: f64, tail_frames: usize, ) -> (f32, Vec<f32>, Vec<f32>)`
- [L12860](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12860) `fn stage_e_seek_to_destination_matches_continuous_playback_across_chains()`
- [L12976](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L12976) `fn stage_e_seek_reconstruction_is_deterministic_across_repeat_seeks()`
- [L13008](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L13008) `fn stage_e_rapid_consecutive_seeks_land_on_the_newest_destination()`
- [L13042](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L13042) `fn stage_e_seek_with_keyframed_automation_lands_on_lane_value()`
- [L13073](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L13073) `fn stage_e_pause_seek_pause_resume_matches_fresh_seek_play()`
- [L13101](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L13101) `fn stage_e_structural_replacement_preserves_live_mode_and_position()`
- [L13162](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L13162) `fn stage_e_alc_aligns_clips_with_different_chain_latencies()`
- [L13250](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L13250) `fn audio_clip_reuse_cache_bounds_entries_and_bytes_and_shares_arcs()`
- [L13285](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L13285) `fn master_true_peak_limiter_preview_and_export_parity()`
- [L13339](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L13339) `fn master_limiter_seek_into_active_limited_signal_matches_continuous()`
- [L13374](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L13374) `fn master_limiter_seek_across_transient_matches_continuous()`
- [L13415](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L13415) `fn master_limiter_repeated_seeks_to_same_position_are_deterministic()`
- [L13438](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L13438) `fn master_limiter_plan_rebuild_does_not_leak_stale_state()`
- [L13471](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L13471) `fn track_level_animated_chorus_seek_beyond_96k_matches_continuous()`
- [L13528](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L13528) `fn track_level_animated_phaser_seek_beyond_96k_matches_continuous()`
- [L13602](../../rust/engine/crates/octavius-playback/src/audio_session.rs#L13602) `fn stage0_audio_output_capture_27m()`

## [rust/engine/crates/octavius-playback/src/audio_sink.rs](../../rust/engine/crates/octavius-playback/src/audio_sink.rs)

- [L42](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L42) `fn play(&mut self)`
- [L43](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L43) `fn pause(&mut self)`
- [L44](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L44) `fn set_volume(&mut self, volume_0_1: f32)`
- [L59](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L59) `fn play(&mut self)`
- [L64](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L64) `fn pause(&mut self)`
- [L67](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L67) `fn set_volume(&mut self, volume_0_1: f32)`
- [L73](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L73) `pub fn seek(&mut self, playhead_ms: f64)`
- [L76](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L76) `pub fn current_playhead_ms(&self) -> f64`
- [L79](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L79) `pub fn is_active(&self) -> bool`
- [L82](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L82) `pub fn is_playing(&self) -> bool`
- [L85](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L85) `pub fn install_test_buffer(&mut self, samples: Vec<f32>)`
- [L127](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L127) `fn new() -> Self`
- [L154](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L154) `fn default() -> Self`
- [L160](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L160) `pub fn new() -> Self`
- [L172](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L172) `pub fn load(&mut self, project: &Project, assets_dir: &Path) -> anyhow::Result<()>`
- [L189](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L189) `fn spawn_audio_thread(&self) -> anyhow::Result<()>`
- [L224](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L224) `pub fn seek(&mut self, playhead_ms: f64)`
- [L233](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L233) `pub fn current_playhead_ms(&self) -> f64`
- [L238](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L238) `pub fn is_ended(&self) -> bool`
- [L244](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L244) `pub fn is_playing(&self) -> bool`
- [L248](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L248) `pub fn buffer_len(&self) -> usize`
- [L255](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L255) `pub fn render_into(&self, device_channels: u16, frames: usize) -> Vec<f32>`
- [L266](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L266) `pub fn arm_transport(&mut self, playing: bool)`
- [L276](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L276) `pub fn set_fade(&mut self, fade_in_ms: f64, fade_out_ms: f64)`
- [L285](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L285) `pub(crate) fn install_test_buffer(&mut self, samples: Vec<f32>)`
- [L295](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L295) `fn play(&mut self)`
- [L327](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L327) `fn pause(&mut self)`
- [L339](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L339) `fn set_volume(&mut self, volume_0_1: f32)`
- [L350](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L350) `fn build_output_stream(state: &Arc<Mutex<SinkState>>) -> anyhow::Result<cpal::Stream>`
- [L464](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L464) `fn fade_gain(pos_ms: f64, duration_ms: f64, fade_in_ms: f64, fade_out_ms: f64) -> f32`
- [L482](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L482) `fn fill_f32(state: &Arc<Mutex<SinkState>>, device_channels: u16, out: &mut [f32])`
- [L531](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L531) `fn write_samples<T: cpal::Sample + FromSample<f32>>( state: &Arc<Mutex<SinkState>>, device_channels: u16, data: &mut [T], )`
- [L557](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L557) `fn state_with_tone(playing: bool) -> Arc<Mutex<SinkState>>`
- [L578](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L578) `fn every_sample_format_receives_identical_f32_math()`
- [L626](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L626) `fn a_parked_transport_silences_every_format_at_its_own_zero()`
- [L667](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L667) `fn an_unsigned_format_keeps_the_sign_of_the_signal()`
- [L706](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L706) `fn default() -> Self`
- [L712](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L712) `pub fn new() -> Self`
- [L724](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L724) `pub fn load(&mut self, _project: &Project, _assets_dir: &Path) -> anyhow::Result<()>`
- [L733](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L733) `pub fn seek(&mut self, _playhead_ms: f64)`
- [L742](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L742) `pub fn current_playhead_ms(&self) -> f64`
- [L752](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L752) `pub fn is_active(&self) -> bool`
- [L765](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L765) `pub fn is_playing(&self) -> bool`
- [L779](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L779) `pub fn install_test_buffer(&mut self, _samples: Vec<f32>)`
- [L788](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L788) `pub fn set_fade(&mut self, fade_in_ms: f64, fade_out_ms: f64)`
- [L799](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L799) `pub fn is_ended(&self) -> bool`
- [L809](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L809) `fn play(&mut self)`
- [L816](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L816) `fn pause(&mut self)`
- [L823](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L823) `fn set_volume(&mut self, volume_0_1: f32)`
- [L837](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L837) `fn fixture_project(dir: &Path, duration_ms: f64) -> Project`
- [L850](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L850) `fn load_renders_full_pcm_buffer_headless()`
- [L865](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L865) `fn seek_and_pull_advance_playhead_by_real_time()`
- [L894](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L894) `fn volume_scales_output_and_end_of_buffer_silences()`
- [L924](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L924) `fn sink_is_send_sync_for_tauri_managed_state()`
- [L927](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L927) `fn assert_send_sync<T: Send + Sync>()`
- [L933](../../rust/engine/crates/octavius-playback/src/audio_sink.rs#L933) `fn fade_ramps_shape_output_linearly()`

## [rust/engine/crates/octavius-playback/src/audio_trace.rs](../../rust/engine/crates/octavius-playback/src/audio_trace.rs)

- [L94](../../rust/engine/crates/octavius-playback/src/audio_trace.rs#L94) `pub fn from_env() -> Option<Self>`
- [L201](../../rust/engine/crates/octavius-playback/src/audio_trace.rs#L201) `pub fn record(&self, code: u64, e: Event)`
- [L233](../../rust/engine/crates/octavius-playback/src/audio_trace.rs#L233) `fn drop(&mut self)`
- [L237](../../rust/engine/crates/octavius-playback/src/audio_trace.rs#L237) `pub(crate) fn clip_key(id: &str) -> u64`

## [rust/engine/crates/octavius-playback/src/device_clock.rs](../../rust/engine/crates/octavius-playback/src/device_clock.rs)

- [L17](../../rust/engine/crates/octavius-playback/src/device_clock.rs#L17) `fn new() -> Self`
- [L35](../../rust/engine/crates/octavius-playback/src/device_clock.rs#L35) `pub(crate) fn new() -> Self`
- [L43](../../rust/engine/crates/octavius-playback/src/device_clock.rs#L43) `pub(crate) fn reset(&self)`
- [L48](../../rust/engine/crates/octavius-playback/src/device_clock.rs#L48) `pub(crate) fn record( &self, source_start: u64, source_end: u64, frames: u64, callback_ns: u64, delay_frames: u64, )`
- [L75](../../rust/engine/crates/octavius-playback/src/device_clock.rs#L75) `pub(crate) fn estimate(&self, now_ns: u64, sample_rate: u32) -> Option<u64>`
- [L110](../../rust/engine/crates/octavius-playback/src/device_clock.rs#L110) `fn interpolate(slot: &Submission, offset: u64, frames: u64) -> u64`
- [L123](../../rust/engine/crates/octavius-playback/src/device_clock.rs#L123) `fn presentation_uses_submission_history_and_resets()`

## [rust/engine/crates/octavius-playback/src/device_resampler.rs](../../rust/engine/crates/octavius-playback/src/device_resampler.rs)

- [L24](../../rust/engine/crates/octavius-playback/src/device_resampler.rs#L24) `pub(crate) fn new(input_rate: u32, device_rate: u32) -> Self`
- [L72](../../rust/engine/crates/octavius-playback/src/device_resampler.rs#L72) `pub(crate) fn held_frames(&self, generation: u64) -> u64`
- [L79](../../rust/engine/crates/octavius-playback/src/device_resampler.rs#L79) `pub(crate) fn next(&mut self, ring: &PcmRing, generation: u64) -> Option<([f32; 2], u64)>`
- [L157](../../rust/engine/crates/octavius-playback/src/device_resampler.rs#L157) `fn converts_rate_and_preserves_exact_source_advance()`
- [L177](../../rust/engine/crates/octavius-playback/src/device_resampler.rs#L177) `fn generation_change_discards_held_sample_and_fraction()`
- [L189](../../rust/engine/crates/octavius-playback/src/device_resampler.rs#L189) `fn downsampling_rejects_frequencies_above_device_nyquist()`
- [L190](../../rust/engine/crates/octavius-playback/src/device_resampler.rs#L190) `fn rms(frequency: f64) -> f64`

## [rust/engine/crates/octavius-playback/src/engine.rs](../../rust/engine/crates/octavius-playback/src/engine.rs)

- [L36](../../rust/engine/crates/octavius-playback/src/engine.rs#L36) `pub fn clamp_playback_rate(rate: f64) -> f64`
- [L73](../../rust/engine/crates/octavius-playback/src/engine.rs#L73) `fn default() -> Self`
- [L95](../../rust/engine/crates/octavius-playback/src/engine.rs#L95) `pub fn new() -> Self`
- [L104](../../rust/engine/crates/octavius-playback/src/engine.rs#L104) `fn reanchor(&mut self)`
- [L109](../../rust/engine/crates/octavius-playback/src/engine.rs#L109) `fn bump_transition(&mut self)`
- [L121](../../rust/engine/crates/octavius-playback/src/engine.rs#L121) `pub fn is_looping(&self) -> bool`
- [L129](../../rust/engine/crates/octavius-playback/src/engine.rs#L129) `fn effective_loop_out(&self, upper_ms: f64) -> f64`
- [L138](../../rust/engine/crates/octavius-playback/src/engine.rs#L138) `pub fn is_looping_within(&self, upper_ms: f64) -> bool`
- [L147](../../rust/engine/crates/octavius-playback/src/engine.rs#L147) `pub fn effective_loop_span_ms(&self, upper_ms: f64) -> f64`
- [L156](../../rust/engine/crates/octavius-playback/src/engine.rs#L156) `fn loop_wrap(&self, raw: f64, upper_ms: f64) -> f64`
- [L174](../../rust/engine/crates/octavius-playback/src/engine.rs#L174) `pub fn advance(&mut self, dt_ms: f64, upper_ms: f64)`
- [L189](../../rust/engine/crates/octavius-playback/src/engine.rs#L189) `pub fn play(&mut self, upper_ms: f64)`
- [L210](../../rust/engine/crates/octavius-playback/src/engine.rs#L210) `pub fn pause(&mut self, upper_ms: f64)`
- [L229](../../rust/engine/crates/octavius-playback/src/engine.rs#L229) `pub fn stop(&mut self)`
- [L238](../../rust/engine/crates/octavius-playback/src/engine.rs#L238) `pub fn seek(&mut self, time_ms: f64, upper_ms: f64)`
- [L250](../../rust/engine/crates/octavius-playback/src/engine.rs#L250) `pub fn step_frame(&mut self, direction: i32, fps: f64, upper_ms: f64)`
- [L261](../../rust/engine/crates/octavius-playback/src/engine.rs#L261) `pub fn pause_at_end(&mut self, upper_ms: f64)`
- [L272](../../rust/engine/crates/octavius-playback/src/engine.rs#L272) `pub fn set_rate(&mut self, rate: f64)`
- [L279](../../rust/engine/crates/octavius-playback/src/engine.rs#L279) `pub fn set_loop(&mut self, enabled: bool, in_ms: f64, out_ms: f64)`
- [L293](../../rust/engine/crates/octavius-playback/src/engine.rs#L293) `pub fn tick(&mut self, dt_ms: f64, upper_ms: f64) -> bool`
- [L308](../../rust/engine/crates/octavius-playback/src/engine.rs#L308) `pub fn sync_from_store(&mut self, playhead_ms: f64, playing: bool, rate: f64)`
- [L336](../../rust/engine/crates/octavius-playback/src/engine.rs#L336) `pub fn current_playhead_ms(&self, upper_ms: f64) -> f64`
- [L354](../../rust/engine/crates/octavius-playback/src/engine.rs#L354) `pub fn hold_playhead_at(&mut self, time_ms: f64)`
- [L367](../../rust/engine/crates/octavius-playback/src/engine.rs#L367) `pub fn trim_audio_drift(&mut self, drift_ms: f64)`
- [L373](../../rust/engine/crates/octavius-playback/src/engine.rs#L373) `fn current_raw_playhead_ms(&self) -> f64`
- [L389](../../rust/engine/crates/octavius-playback/src/engine.rs#L389) `fn audio_clock_trim_is_bounded_and_keeps_the_running_transition()`
- [L405](../../rust/engine/crates/octavius-playback/src/engine.rs#L405) `fn a_held_transport_stays_playing_at_the_pinned_position()`
- [L424](../../rust/engine/crates/octavius-playback/src/engine.rs#L424) `fn transport_stop_seek_step_and_pause_at_end()`
- [L477](../../rust/engine/crates/octavius-playback/src/engine.rs#L477) `fn pause_commits_wall_clock_position_before_freezing()`
- [L493](../../rust/engine/crates/octavius-playback/src/engine.rs#L493) `fn transport_transitions_carry_monotonic_sequences()`
- [L516](../../rust/engine/crates/octavius-playback/src/engine.rs#L516) `fn loop_clamps_like_ts_mark_in_out()`
- [L528](../../rust/engine/crates/octavius-playback/src/engine.rs#L528) `fn loop_wrap_preserves_overshoot_like_advance()`
- [L559](../../rust/engine/crates/octavius-playback/src/engine.rs#L559) `fn anchor_sample_wraps_into_the_armed_loop()`
- [L581](../../rust/engine/crates/octavius-playback/src/engine.rs#L581) `fn anchor_sample_does_not_wrap_without_a_usable_loop()`
- [L600](../../rust/engine/crates/octavius-playback/src/engine.rs#L600) `fn play_snaps_into_armed_loop_when_outside_range()`
- [L619](../../rust/engine/crates/octavius-playback/src/engine.rs#L619) `fn pause_freezes_the_wrapped_loop_position()`
- [L643](../../rust/engine/crates/octavius-playback/src/engine.rs#L643) `fn is_looping_requires_a_non_empty_range()`
- [L655](../../rust/engine/crates/octavius-playback/src/engine.rs#L655) `fn loop_out_beyond_content_wraps_at_content_end()`
- [L684](../../rust/engine/crates/octavius-playback/src/engine.rs#L684) `fn loop_in_at_or_past_content_end_parks_at_content_end()`
- [L709](../../rust/engine/crates/octavius-playback/src/engine.rs#L709) `fn advance_without_a_loop_clamps_to_content_upper()`
- [L722](../../rust/engine/crates/octavius-playback/src/engine.rs#L722) `fn redundant_pause_does_not_move_a_frozen_position()`
- [L759](../../rust/engine/crates/octavius-playback/src/engine.rs#L759) `fn play_anchors_at_current_playhead()`
- [L769](../../rust/engine/crates/octavius-playback/src/engine.rs#L769) `fn current_playhead_advances_with_wall_time_while_playing()`
- [L794](../../rust/engine/crates/octavius-playback/src/engine.rs#L794) `fn current_playhead_scales_with_playback_rate()`
- [L821](../../rust/engine/crates/octavius-playback/src/engine.rs#L821) `fn current_playhead_clamps_to_upper_when_overshooting()`
- [L835](../../rust/engine/crates/octavius-playback/src/engine.rs#L835) `fn stop_clears_anchor_and_returns_to_zero()`
- [L849](../../rust/engine/crates/octavius-playback/src/engine.rs#L849) `fn tick_re_anchors_so_current_playhead_stays_consistent()`
- [L866](../../rust/engine/crates/octavius-playback/src/engine.rs#L866) `fn seek_then_play_rebases_clock_at_new_position()`
- [L896](../../rust/engine/crates/octavius-playback/src/engine.rs#L896) `fn sync_from_store_with_playing_true_anchors_immediately()`

## [rust/engine/crates/octavius-playback/src/fast_path.rs](../../rust/engine/crates/octavius-playback/src/fast_path.rs)

- [L64](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L64) `fn note_decode_request( plan: &FastPathPlan, timeline_ms: f64, source_ms: f64, frame: Option<&ner_decoder::VideoFrame>, reason: &str, )`
- [L161](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L161) `fn is_identity_fullscreen( t: &ner_protocol::snapshot::Transform, canvas_w: u32, canvas_h: u32, details: &HashMap<String, serde_json::Value>, ) -> bool`
- [L191](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L191) `fn static_rate_factor(details: &HashMap<String, serde_json::Value>) -> Option<f64>`
- [L214](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L214) `fn has_live_clip_masks(details: &std::collections::HashMap<String, serde_json::Value>) -> bool`
- [L226](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L226) `fn has_mask_assets(details: &std::collections::HashMap<String, serde_json::Value>) -> bool`
- [L232](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L232) `fn has_nonzero_crop(details: &std::collections::HashMap<String, serde_json::Value>) -> bool`
- [L249](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L249) `fn has_non_normal_blend(details: &std::collections::HashMap<String, serde_json::Value>) -> bool`
- [L262](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L262) `pub fn compile_fast_plan( state: &ProjectState, raster_w: u32, raster_h: u32, ) -> Option<FastPathPlan>`
- [L377](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L377) `pub fn loop_source_range( display: (f64, f64), trim: (f64, f64), factor: f64, reversed: bool, keyframed: bool, range: Option<(f64, f64)>, ) -> Option<(f64, f64)>`
- [L425](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L425) `fn static_source_factor(details: &std::collections::HashMap<String, serde_json::Value>) -> f64`
- [L448](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L448) `pub fn arm_loop_retention( state: &ProjectState, providers: &HashMap<String, Arc<dyn FrameProvider>>, range: Option<(f64, f64)>, )`
- [L489](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L489) `pub fn render_fast( plan: &FastPathPlan, providers: &HashMap<String, Arc<dyn FrameProvider>>, target_ms: f64, cancel: &Arc<AtomicBool>, ) -> FastOutcome`
- [L600](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L600) `fn track(id: &str, hidden: bool) -> Track`
- [L613](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L613) `fn video_clip(id: &str, track_id: &str) -> Clip`
- [L657](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L657) `fn audio_clip(id: &str, track_id: &str) -> Clip`
- [L663](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L663) `fn state_with(clips: Vec<Clip>, tracks: Vec<Track>) -> ProjectState`
- [L686](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L686) `fn single_plain_video_compiles()`
- [L694](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L694) `fn centre_anchor_identity_is_eligible_but_non_identity_is_not()`
- [L724](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L724) `fn non_black_backgrounds_refuse_the_fast_path_f08()`
- [L748](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L748) `fn ineligible_projects_keep_the_generic_fallback()`
- [L759](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L759) `fn audio_companions_do_not_disqualify()`
- [L768](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L768) `fn adjustment_clip_companions_refuse()`
- [L781](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L781) `fn static_clip_masks_refuse()`
- [L801](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L801) `fn matte_backed_masks_refuse()`
- [L812](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L812) `fn nonzero_crop_refuses_and_zero_crop_stays_eligible()`
- [L826](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L826) `fn non_normal_blend_mode_refuses()`
- [L845](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L845) `fn composition_refuses()`
- [L921](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L921) `fn outside_the_window_falls_back()`
- [L953](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L953) `fn dimensions(&self) -> (u32, u32)`
- [L957](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L957) `fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame>`
- [L967](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L967) `fn try_get_frame(&self, _time_ms: f64) -> Option<ner_decoder::VideoFrame>`
- [L972](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L972) `fn providers_with(provider: SolidProvider) -> HashMap<String, Arc<dyn FrameProvider>>`
- [L982](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L982) `fn high_depth_peek_is_converted_before_sdr_presentation()`
- [L985](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L985) `fn dimensions(&self) -> (u32, u32)`
- [L986](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L986) `fn canonical_source_bits(&self) -> Option<u8>`
- [L987](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L987) `fn get_frame(&self, _: f64) -> anyhow::Result<ner_decoder::VideoFrame>`
- [L990](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L990) `fn try_get_canonical_frame_for(&self, _: &str, _: f64) -> anyhow::Result<ner_decoder::CanonicalFetch>`
- [L1013](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L1013) `fn presented_frame_is_raster_sized_and_pixel_exact()`
- [L1052](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L1052) `fn aspect_mismatch_dissolves_the_plan()`
- [L1071](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L1071) `fn decoder_miss_holds_without_touching_the_plan()`
- [L1079](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L1079) `fn dimensions(&self) -> (u32, u32)`
- [L1083](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L1083) `fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame>`
- [L1096](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L1096) `fn synthetic_fallback_frame_holds_without_presenting()`
- [L1139](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L1139) `fn loop_source_range_is_the_static_display_to_trim_map()`
- [L1167](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L1167) `fn loop_source_range_handles_reverse_and_keyframed_clips()`
- [L1183](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L1183) `fn loop_source_range_retains_nothing_without_a_real_span()`
- [L1200](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L1200) `fn arm_loop_retention_uses_each_clips_own_source_span()`
- [L1209](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L1209) `fn dimensions(&self) -> (u32, u32)`
- [L1212](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L1212) `fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame>`
- [L1215](../../rust/engine/crates/octavius-playback/src/fast_path.rs#L1215) `fn set_loop_range(&self, range: Option<(f64, f64)>)`

## [rust/engine/crates/octavius-playback/src/param_mailbox.rs](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs)

- [L68](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L68) `pub fn new(capacity: usize) -> Self`
- [L86](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L86) `pub fn set(&self, slot: ParamSlot, value: f64) -> u64`
- [L132](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L132) `fn record_latest(&self, slot: &ParamSlot, value: f64)`
- [L150](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L150) `pub fn latest_for_clip(&self, clip_id: &str) -> Vec<(ParamSlot, f64)>`
- [L162](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L162) `pub fn drain(&self) -> Vec<(ParamSlot, PendingParam)>`
- [L174](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L174) `pub(crate) fn set_with_forced_revision(&self, slot: &ParamSlot, value: f64, rev: u64)`
- [L205](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L205) `pub fn drain_capped(&self, limit: usize) -> Vec<(ParamSlot, PendingParam)>`
- [L223](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L223) `pub fn pending_len(&self) -> usize`
- [L228](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L228) `pub fn revision(&self) -> u64`
- [L271](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L271) `pub fn param_capability(effect_kind: &str, param: &str) -> ParamCap`
- [L424](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L424) `fn is_band_key(param: &str) -> bool`
- [L439](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L439) `fn set_drain_roundtrip_preserves_values_and_revision_order()`
- [L459](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L459) `fn overflow_evicts_lowest_revision()`
- [L476](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L476) `fn nonfinite_values_are_rejected_and_counted()`
- [L489](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L489) `fn out_of_order_publish_cannot_overwrite_newer_entry()`
- [L505](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L505) `fn drain_capped_leaves_remainder_pending()`
- [L522](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L522) `fn freshness_marker_monotonically_increases()`
- [L544](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L544) `fn capability_table_holds()`
- [L613](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L613) `fn keyed_mailbox_coalesces_bounds_capacity_and_clears_on_epoch_advance()`
- [L658](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L658) `pub fn new(capacity: usize) -> Self`
- [L670](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L670) `pub fn epoch(&self) -> u64`
- [L674](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L674) `pub fn advance_epoch(&self) -> u64`
- [L682](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L682) `pub fn len(&self) -> usize`
- [L686](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L686) `pub fn is_empty(&self) -> bool`
- [L690](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L690) `pub fn set(&self, key: K, value: V, expected_epoch: u64) -> bool`
- [L723](../../rust/engine/crates/octavius-playback/src/param_mailbox.rs#L723) `pub fn drain_capped(&self, limit: usize) -> Vec<(K, V)>`

## [rust/engine/crates/octavius-playback/src/pcm_ring.rs](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs)

- [L62](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L62) `pub fn new(capacity_frames: usize) -> Self`
- [L78](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L78) `pub fn capacity_frames(&self) -> usize`
- [L82](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L82) `pub fn allocated_bytes(&self) -> u64`
- [L89](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L89) `pub fn occupancy_frames(&self) -> u64`
- [L96](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L96) `pub fn available_write_frames(&self) -> u64`
- [L101](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L101) `pub fn high_water_frames(&self) -> u64`
- [L106](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L106) `pub fn underrun_frames(&self) -> u64`
- [L111](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L111) `pub fn add_underrun(&self, frames: u64)`
- [L120](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L120) `pub fn write_block(&self, pcm: &[f32]) -> usize`
- [L124](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L124) `pub fn write_block_at_rate(&self, pcm: &[f32], rate_x256: u64) -> usize`
- [L151](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L151) `pub fn read_frame(&self) -> Option<[f32; 2]>`
- [L155](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L155) `pub fn read_frame_with_rate(&self) -> Option<([f32; 2], u64)>`
- [L170](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L170) `pub(crate) fn peek_frame_at(&self, offset: usize) -> Option<[f32; 2]>`
- [L186](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L186) `pub fn peek_recent(&self, count: usize, out_l: &mut [f32], out_r: &mut [f32]) -> usize`
- [L213](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L213) `pub fn flush(&self)`
- [L218](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L218) `fn update_high_water(&self, occ: u64)`
- [L233](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L233) `pub fn stats(&self) -> RingStats`
- [L251](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L251) `fn rate_stamps_survive_a_change_and_wrap()`
- [L261](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L261) `fn frame(n: u32) -> [f32; 2]`
- [L266](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L266) `fn wraparound_and_partial_reads_are_correct()`
- [L285](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L285) `fn full_ring_never_overwrites_unread_frames()`
- [L299](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L299) `fn empty_ring_returns_none_and_underruns_account()`
- [L308](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L308) `fn peek_recent_reads_latest_frames_without_consuming()`
- [L335](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L335) `fn stats_track_occupancy_and_high_water()`
- [L349](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L349) `fn flush_drops_queued_frames_without_touching_producer()`
- [L363](../../rust/engine/crates/octavius-playback/src/pcm_ring.rs#L363) `fn block_sized_writes_at_capacity_boundary()`

## [rust/engine/crates/octavius-playback/src/scene/context.rs](../../rust/engine/crates/octavius-playback/src/scene/context.rs)

- [L37](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L37) `pub fn as_str(&self) -> &'static str`
- [L80](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L80) `pub fn from_env(fallback: GpuBackendPolicy) -> GpuBackendPolicy`
- [L90](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L90) `pub(crate) fn parse(value: &str, fallback: GpuBackendPolicy) -> GpuBackendPolicy`
- [L100](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L100) `pub fn as_str(&self) -> &'static str`
- [L243](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L243) `pub fn new() -> Self`
- [L248](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L248) `pub fn new_with_gpu_policy(gpu_policy: GpuBackendPolicy) -> Self`
- [L261](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L261) `pub fn new_live_preview() -> Self`
- [L269](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L269) `pub fn new_live_preview_shared(shared: SharedGpuDevice) -> Self`
- [L280](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L280) `pub fn new_paused_preview(shared: SharedGpuDevice) -> Self`
- [L293](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L293) `pub fn gpu_policy(&self) -> GpuBackendPolicy`
- [L299](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L299) `pub fn gpu_initialization_attempted(&self) -> bool`
- [L304](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L304) `pub fn gpu_pipeline_ready(&self) -> bool`
- [L309](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L309) `pub fn gpu_init_elapsed_us(&self) -> Option<u64>`
- [L315](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L315) `pub fn gpu_recovery_attempts(&self) -> u64`
- [L319](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L319) `pub fn set_readback_enabled(&mut self, enabled: bool)`
- [L326](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L326) `pub fn is_readback_enabled(&self) -> bool`
- [L331](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L331) `pub fn rendering_profile(&self) -> RenderingProfile`
- [L341](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L341) `pub fn set_rendering_profile(&mut self, profile: RenderingProfile)`
- [L355](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L355) `fn gpu_recovery_cooldown_active(&self) -> bool`
- [L363](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L363) `pub fn backend_changed(&mut self, backend: PreviewBackend) -> bool`
- [L379](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L379) `fn render_on_gpu( &mut self, frame: &EvaluatedFrame, providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>, font_store: &Arc<FontStore>, cancel: &Arc<AtomicBool>, raster_w: u32, raster_h: u32, stages: &mut SceneStageTimings, ) -> anyhow::Result<GpuRender>`
- [L639](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L639) `pub fn render_preview_cancellable_with_state( &mut self, state: &ProjectState, fps: f64, time_ms: f64, width: u32, height: u32, providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>, font_store: &Arc<FontStore>, cancel: &Arc<AtomicBool>, raster_scale: f64, ) -> anyhow::Result<Option<(RenderedFrame, SceneStageTimings)>>`
- [L664](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L664) `pub fn render_preview_cancellable_with_state_and_revision( &mut self, state: &ProjectState, revision: u64, fps: f64, time_ms: f64, width: u32, height: u32, providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>, font_store: &Arc<FontStore>, cancel: &Arc<AtomicBool>, raster_scale: f64, ) -> anyhow::Result<Option<(RenderedFrame, SceneStageTimings)>>`
- [L693](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L693) `pub fn index_build_count(&self) -> u64`
- [L700](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L700) `fn render_preview_with_state_impl( &mut self, state: &ProjectState, fps: f64, time_ms: f64, width: u32, height: u32, providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>, font_store: &Arc<FontStore>, cancel: &Arc<AtomicBool>, raster_scale: f64, revision: Option<u64>, ) -> anyhow::Result<Option<(RenderedFrame, SceneStageTimings)>>`
- [L913](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L913) `pub fn take_fetch_failures(&mut self) -> Vec<FrameFetchFailure>`
- [L928](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L928) `pub fn set_live_nonblocking(&mut self, live: bool)`
- [L940](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L940) `pub fn set_matte_provider( &mut self, provider: Option<Arc<dyn ner_mask_intel::MatteFrameProvider>>, )`
- [L956](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L956) `pub fn set_live_tick(&mut self, tick: u64)`
- [L967](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L967) `pub fn set_frame_index(&mut self, frame_index: u64)`
- [L974](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L974) `pub fn set_warm_sink(&mut self, sink: Arc<WarmRequestQueue>)`
- [L983](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L983) `pub fn set_warm_runtime(&mut self, runtime: WarmRuntime)`
- [L991](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L991) `pub fn take_live_underruns(&mut self) -> u64`
- [L1017](../../rust/engine/crates/octavius-playback/src/scene/context.rs#L1017) `fn critical_pressure_suppresses_all_warming_and_render_still_completes()`

## [rust/engine/crates/octavius-playback/src/scene/projection.rs](../../rust/engine/crates/octavius-playback/src/scene/projection.rs)

- [L40](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L40) `pub fn root_sequence(project: &Project) -> Option<&Sequence>`
- [L46](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L46) `pub fn scene_fps(project: &Project) -> f64`
- [L64](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L64) `pub fn scene_canvas(project: &Project) -> (u32, u32)`
- [L85](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L85) `pub fn select_duration_ms(project: &Project) -> f64`
- [L90](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L90) `pub fn natural_end_ms(project: &Project) -> f64`
- [L97](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L97) `pub fn computed_duration_ms(project: &Project) -> f64`
- [L103](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L103) `pub fn frame_index_at(time_ms: f64, fps: f64) -> u64`
- [L107](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L107) `pub fn time_at_frame(frame: u64, fps: f64) -> f64`
- [L119](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L119) `pub fn monitor_frame_context( width: u32, height: u32, fps: f64, time_ms: f64, font_store: &Arc<FontStore>, ) -> FrameContext`
- [L142](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L142) `fn snapshot_clip_type(t: &ClipType) -> Option<SnapshotClipType>`
- [L159](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L159) `fn track_type_str(t: &TrackType) -> &'static str`
- [L174](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L174) `fn alignment_str(a: &TransitionAlignment) -> &'static str`
- [L182](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L182) `fn easing_str(e: &TransitionEasing) -> &'static str`
- [L192](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L192) `pub fn details_map(clip: &octavius_core::model::Clip) -> HashMap<String, serde_json::Value>`
- [L204](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L204) `fn canonical_details( clip: &octavius_core::model::Clip, canvas_w: u32, canvas_h: u32, ) -> HashMap<String, serde_json::Value>`
- [L271](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L271) `fn snapshot_effects( clip: &octavius_core::model::Clip, canvas_w: f64, canvas_h: f64, ) -> Vec<Effect>`
- [L305](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L305) `fn snapshot_track_effect(e: &octavius_core::model::AppliedEffect) -> Effect`
- [L322](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L322) `pub fn project_to_state(project: &Project) -> ProjectState`
- [L624](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L624) `pub fn effective_playback_rate(clip: &octavius_core::model::Clip) -> f64`
- [L644](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L644) `pub fn clip_time_context(clip: &octavius_core::model::Clip, time_ms: f64) -> ActiveClipContext`
- [L664](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L664) `pub fn active_clips_at(project: &Project, time_ms: f64) -> Vec<ActiveClipContext>`
- [L694](../../rust/engine/crates/octavius-playback/src/scene/projection.rs#L694) `pub fn evaluate_scene(project: &Project, time_ms: f64) -> EvaluatedFrame`

## [rust/engine/crates/octavius-playback/src/scene/rendering.rs](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs)

- [L20](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs#L20) `pub fn font_cache_dir() -> std::path::PathBuf`
- [L31](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs#L31) `pub fn render_monitor( project: &Project, time_ms: f64, width: u32, height: u32, ) -> anyhow::Result<RenderedFrame>`
- [L44](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs#L44) `pub fn render_monitor_with_providers( project: &Project, time_ms: f64, width: u32, height: u32, providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>, ) -> anyhow::Result<RenderedFrame>`
- [L110](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs#L110) `pub fn render_monitor_with_cached_resources( project: &Project, time_ms: f64, width: u32, height: u32, providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>, font_store: &Arc<FontStore>, ) -> anyhow::Result<RenderedFrame>`
- [L132](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs#L132) `pub fn render_preview_cancellable( project: &Project, time_ms: f64, width: u32, height: u32, providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>, font_store: &Arc<FontStore>, cancel: &Arc<AtomicBool>, ) -> anyhow::Result<Option<(RenderedFrame, SceneStageTimings)>>`
- [L167](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs#L167) `pub fn raster_size(full_w: u32, full_h: u32, scale: f64) -> (u32, u32)`
- [L208](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs#L208) `pub fn render_preview_cancellable_with_state( state: &ProjectState, fps: f64, time_ms: f64, width: u32, height: u32, providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>, font_store: &Arc<FontStore>, cancel: &Arc<AtomicBool>, raster_scale: f64, ) -> anyhow::Result<Option<(RenderedFrame, SceneStageTimings)>>`
- [L247](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs#L247) `pub fn render_monitor_with_cached_resources_timed( project: &Project, time_ms: f64, width: u32, height: u32, providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>, font_store: &Arc<FontStore>, ) -> anyhow::Result<(RenderedFrame, SceneStageTimings)>`
- [L262](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs#L262) `pub(crate) fn scale_rgba(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> RenderedFrame`
- [L302](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs#L302) `pub(crate) fn scale_rgba_cancellable( src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32, cancel: &Arc<AtomicBool>, ) -> anyhow::Result<Option<RenderedFrame>>`
- [L351](../../rust/engine/crates/octavius-playback/src/scene/rendering.rs#L351) `pub(crate) fn scale_rgba_to( src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32, cancel: &Arc<AtomicBool>, ) -> Option<Vec<u8>>`

## [rust/engine/crates/octavius-playback/src/scene/warming.rs](../../rust/engine/crates/octavius-playback/src/scene/warming.rs)

- [L70](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L70) `pub fn warm_priority_admitted( priority: WarmPriority, pressure: ner_protocol::resource_pressure::ResourcePressureTier, ) -> bool`
- [L97](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L97) `pub fn new(playback_generation: u64, snapshot_revision: u64) -> Self`
- [L107](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L107) `pub fn is_at_least(self, floor: WarmIdentity) -> bool`
- [L129](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L129) `fn default() -> Self`
- [L160](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L160) `pub fn new( provider_key: impl Into<String>, source_ms: f64, priority: WarmPriority, generation: u64, ) -> Self`
- [L175](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L175) `pub fn identified( provider_key: impl Into<String>, source_ms: f64, priority: WarmPriority, identity: WarmIdentity, ) -> Self`
- [L256](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L256) `fn snapshot(&self) -> WarmStats`
- [L284](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L284) `fn note_admitted(&self, priority: WarmPriority)`
- [L294](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L294) `fn note_prepare( &self, duration: std::time::Duration, queue_wait: Option<std::time::Duration>, stale_after: bool, )`
- [L342](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L342) `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result`
- [L351](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L351) `fn default() -> Self`
- [L362](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L362) `pub fn new() -> Self`
- [L367](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L367) `pub fn capacity(&self) -> usize`
- [L376](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L376) `pub fn push(&self, provider_key: &str, time_ms: f64)`
- [L392](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L392) `pub fn push_request(&self, mut request: WarmRequest) -> bool`
- [L512](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L512) `pub fn invalidate_before(&self, identity: WarmIdentity) -> usize`
- [L543](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L543) `pub fn invalidate_generation_before(&self, generation: u64) -> usize`
- [L547](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L547) `pub fn stats(&self) -> WarmStats`
- [L553](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L553) `pub fn prep_latency_ms(&self) -> f64`
- [L557](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L557) `pub fn note_prepare( &self, duration: std::time::Duration, queue_wait: Option<std::time::Duration>, stale_after: bool, )`
- [L567](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L567) `pub fn note_prepare_attempt(&self)`
- [L573](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L573) `pub fn note_rejected_playback(&self)`
- [L579](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L579) `pub fn note_rejected_snapshot(&self)`
- [L585](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L585) `pub fn note_missing_provider(&self)`
- [L591](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L591) `pub fn note_pressure_suppressed(&self)`
- [L600](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L600) `pub fn drain_into(&self, out: &mut Vec<(String, f64)>)`
- [L613](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L613) `pub fn drain_requests_into(&self, out: &mut Vec<WarmRequest>)`
- [L626](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L626) `pub fn pending_len(&self) -> usize`
- [L678](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L678) `pub fn decode_warm_targets( frame: &ner_evaluation::types::EvaluatedFrame, state: &ProjectState, providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>, time_ms: f64, fps: f64, ) -> Vec<(String, f64)>`
- [L708](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L708) `pub fn decode_warm_targets_with( frame: &ner_evaluation::types::EvaluatedFrame, state: &ProjectState, providers: &HashMap<String, Arc<dyn ner_decoder::FrameProvider>>, time_ms: f64, fps: f64, direction: PlaybackDirection, decision: WarmDecision, identity: WarmIdentity, ) -> Vec<WarmRequest>`
- [L867](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L867) `pub fn transitions_due_soon(state: &ProjectState, time_ms: f64, fps: f64) -> usize`
- [L956](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L956) `pub fn legacy() -> Self`
- [L978](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L978) `pub fn new() -> Self`
- [L986](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L986) `pub fn note_discontinuity(&mut self)`
- [L1002](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1002) `pub fn observe(&mut self, inputs: &WarmPolicyInputs) -> WarmDecision`
- [L1109](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1109) `pub fn representative_warm_times(project: &Project, fps: f64) -> Vec<f64>`
- [L1182](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1182) `fn clip(id: &str, from: f64, to: f64, reverse: bool, rate: f64) -> ner_snapshot::Clip`
- [L1207](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1207) `fn project(clips: Vec<ner_snapshot::Clip>, transitions: Vec<Transition>) -> ProjectState`
- [L1239](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1239) `fn evaluated(clip_id: &str, local_ms: f64) -> ner_evaluation::types::EvaluatedFrame`
- [L1309](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1309) `fn dimensions(&self) -> (u32, u32)`
- [L1313](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1313) `fn duration_ms(&self) -> f64`
- [L1317](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1317) `fn get_frame(&self, _time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame>`
- [L1322](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1322) `fn providers() -> HashMap<String, Arc<dyn ner_decoder::FrameProvider>>`
- [L1333](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1333) `fn decision(frames: u32) -> WarmDecision`
- [L1343](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1343) `fn ahead_targets(requests: &[WarmRequest]) -> Vec<f64>`
- [L1354](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1354) `fn direction_combinations_follow_the_evaluator_mapping()`
- [L1393](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1393) `fn production_warm_targets_carry_both_identities()`
- [L1413](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1413) `fn speed_scales_the_step()`
- [L1440](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1440) `fn non_integer_frame_rate_uses_the_exact_frame_duration()`
- [L1460](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1460) `fn trim_boundary_clamps_the_mapping()`
- [L1478](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1478) `fn lookahead_is_clamped_between_bounds()`
- [L1506](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1506) `fn first_observation_and_new_continuity_domain_adopt_the_target()`
- [L1531](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1531) `fn pressure_response_is_fast_and_recovery_needs_hysteresis()`
- [L1566](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1566) `fn pressure_round_trip_recovers_without_oscillation()`
- [L1610](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1610) `fn queue_occupancy_limits_the_decision()`
- [L1628](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1628) `fn drain_is_priority_ordered_and_fifo_within_a_priority()`
- [L1641](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1641) `fn dedupe_is_scoped_to_one_generation()`
- [L1651](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1651) `fn generation_invalidation_drops_old_requests()`
- [L1664](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1664) `fn queue_full_evicts_the_oldest_lowest_priority_and_rejects_less_important()`
- [L1714](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1714) `fn critical_pressure_emits_no_warming_requests()`
- [L1783](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1783) `fn legacy_targets_are_unchanged()`
- [L1796](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1796) `fn seek_generation_invalidates_queued_requests_without_a_project_edit()`
- [L1817](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1817) `fn snapshot_revision_invalidates_queued_requests()`
- [L1831](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1831) `fn rapid_consecutive_seeks_cannot_revive_stale_requests()`
- [L1868](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1868) `fn pressure_admission_matches_the_policy_tiers()`
- [L1905](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1905) `fn critical_policy_disables_even_current_frame_warming()`
- [L1926](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1926) `fn dedup_metadata_stays_hard_bounded_under_a_unique_burst()`
- [L1948](../../rust/engine/crates/octavius-playback/src/scene/warming.rs#L1948) `fn prepare_telemetry_is_bounded_and_smoothed()`

## [rust/export/crates/audio/src/lib.rs](../../rust/export/crates/audio/src/lib.rs)

- [L39](../../rust/export/crates/audio/src/lib.rs#L39) `fn aac_probe_key(path: &Path, stream: Option<usize>) -> Option<AacProbeKey>`
- [L44](../../rust/export/crates/audio/src/lib.rs#L44) `fn aac_probe_cache() -> &'static Mutex<std::collections::VecDeque<(AacProbeKey, usize)>>`
- [L49](../../rust/export/crates/audio/src/lib.rs#L49) `fn cached_aac_stream(key: &AacProbeKey) -> Option<usize>`
- [L53](../../rust/export/crates/audio/src/lib.rs#L53) `fn remember_aac_stream(key: AacProbeKey, stream: usize)`
- [L97](../../rust/export/crates/audio/src/lib.rs#L97) `fn new() -> Self`
- [L106](../../rust/export/crates/audio/src/lib.rs#L106) `fn retained_bytes(&self) -> usize`
- [L110](../../rust/export/crates/audio/src/lib.rs#L110) `fn sync_accounting(&self)`
- [L117](../../rust/export/crates/audio/src/lib.rs#L117) `fn lookup(&mut self, path: &Path, fingerprint: (SystemTime, u64)) -> Option<DecodedAudioData>`
- [L130](../../rust/export/crates/audio/src/lib.rs#L130) `fn insert_decoded( &mut self, path: PathBuf, fingerprint: (SystemTime, u64), decoded: &DecodedAudioData, ) -> bool`
- [L143](../../rust/export/crates/audio/src/lib.rs#L143) `fn insert_data( &mut self, path: PathBuf, fingerprint: (SystemTime, u64), data: Arc<DecodedAudioData>, ) -> bool`
- [L171](../../rust/export/crates/audio/src/lib.rs#L171) `fn evict_lru_to(&mut self, target_bytes: usize) -> usize`
- [L189](../../rust/export/crates/audio/src/lib.rs#L189) `fn clear(&mut self)`
- [L211](../../rust/export/crates/audio/src/lib.rs#L211) `fn reclaim_target_bytes(tier: ner_protocol::resource_pressure::ResourcePressureTier) -> usize`
- [L223](../../rust/export/crates/audio/src/lib.rs#L223) `fn reclaim_decoded_audio(tier: ner_protocol::resource_pressure::ResourcePressureTier) -> u64`
- [L232](../../rust/export/crates/audio/src/lib.rs#L232) `fn cache_decoded_into( cache: &Mutex<DecodedAudioCache>, path: PathBuf, fingerprint: (SystemTime, u64), decoded: &DecodedAudioData, ) -> bool`
- [L259](../../rust/export/crates/audio/src/lib.rs#L259) `fn cache_decoded(path: PathBuf, fingerprint: (SystemTime, u64), decoded: &DecodedAudioData)`
- [L269](../../rust/export/crates/audio/src/lib.rs#L269) `fn is_audio_track(track: &symphonia::core::formats::Track) -> bool`
- [L276](../../rust/export/crates/audio/src/lib.rs#L276) `fn select_audio_track( tracks: &[symphonia::core::formats::Track], default_id: Option<u32>, ) -> Option<&symphonia::core::formats::Track>`
- [L295](../../rust/export/crates/audio/src/lib.rs#L295) `fn reserve_pcm(out: &mut Vec<f32>, frames: usize, channels: usize) -> Result<()>`
- [L312](../../rust/export/crates/audio/src/lib.rs#L312) `pub fn decoded_cache_stats() -> DecodedCacheStats`
- [L328](../../rust/export/crates/audio/src/lib.rs#L328) `pub fn clear_decoded_cache()`
- [L348](../../rust/export/crates/audio/src/lib.rs#L348) `pub fn describe(&self) -> String`
- [L353](../../rust/export/crates/audio/src/lib.rs#L353) `fn record_audio_clip_issue( failures: &mut Vec<AudioClipFailure>, warnings: &mut Vec<AudioClipFailure>, is_video: bool, clip_id: &str, src: &str, reason: String, )`
- [L375](../../rust/export/crates/audio/src/lib.rs#L375) `pub fn confirmed_video_without_audio(path: &Path) -> bool`
- [L407](../../rust/export/crates/audio/src/lib.rs#L407) `pub fn adaptive_audio_window_frames( tier: ner_protocol::resource_pressure::ResourcePressureTier, ) -> usize`
- [L470](../../rust/export/crates/audio/src/lib.rs#L470) `fn open(_mixer: &AudioMixer, path: &Path) -> Result<Self>`
- [L474](../../rust/export/crates/audio/src/lib.rs#L474) `fn open_on_stream(path: &Path, stream: Option<usize>) -> Result<Self>`
- [L499](../../rust/export/crates/audio/src/lib.rs#L499) `fn open_ffmpeg_pipe(path: &Path) -> Result<Self>`
- [L503](../../rust/export/crates/audio/src/lib.rs#L503) `fn open_ffmpeg_pipe_on_stream(path: &Path, stream: usize) -> Result<Self>`
- [L611](../../rust/export/crates/audio/src/lib.rs#L611) `fn probe_ffmpeg_params(path: &Path, stream: usize) -> Result<(u32, u16)>`
- [L653](../../rust/export/crates/audio/src/lib.rs#L653) `fn fill_pipe( stdout: &mut std::process::ChildStdout, buffer: &mut std::collections::VecDeque<f32>, eof: &mut bool, channels: usize, max_frames: usize, ) -> Result<()>`
- [L689](../../rust/export/crates/audio/src/lib.rs#L689) `fn kill_pipe_and_collect_stderr(&mut self) -> Vec<u8>`
- [L704](../../rust/export/crates/audio/src/lib.rs#L704) `fn open_symphonia( path: &Path, stream: Option<usize>, selected_stream: &std::cell::Cell<Option<usize>>, ) -> Result<Self>`
- [L754](../../rust/export/crates/audio/src/lib.rs#L754) `fn next_frames(&mut self, mixer: &AudioMixer, max_frames: usize) -> Result<Vec<f32>>`
- [L827](../../rust/export/crates/audio/src/lib.rs#L827) `fn drop(&mut self)`
- [L861](../../rust/export/crates/audio/src/lib.rs#L861) `fn new(mixer: &AudioMixer, path: &Path, trim_offset_secs: f64, stream: Option<usize>) -> Result<Self>`
- [L905](../../rust/export/crates/audio/src/lib.rs#L905) `fn append_target(&mut self, interleaved: &[f32])`
- [L911](../../rust/export/crates/audio/src/lib.rs#L911) `fn append_resampled(&mut self, channels: &[Vec<f32>])`
- [L925](../../rust/export/crates/audio/src/lib.rs#L925) `fn step(&mut self, mixer: &AudioMixer) -> Result<bool>`
- [L996](../../rust/export/crates/audio/src/lib.rs#L996) `fn next_interleaved(&mut self, mixer: &AudioMixer, max_frames: usize) -> Result<Vec<f32>>`
- [L1031](../../rust/export/crates/audio/src/lib.rs#L1031) `fn new( mixer: &AudioMixer, path: &Path, trim_offset_secs: f64, stream: Option<usize>, static_pr: f64, static_tr_pct: f64, rate_auto: Option<crate::automation::ParamAutomation>, tr_auto: Option<crate::automation::ParamAutomation>, ) -> Result<Self>`
- [L1067](../../rust/export/crates/audio/src/lib.rs#L1067) `fn ensure_frame(&mut self, mixer: &AudioMixer, idx: u64) -> Result<bool>`
- [L1081](../../rust/export/crates/audio/src/lib.rs#L1081) `fn frame_at(&self, idx: u64) -> Option<Vec<f32>>`
- [L1097](../../rust/export/crates/audio/src/lib.rs#L1097) `fn drop_before(&mut self, frame: u64)`
- [L1116](../../rust/export/crates/audio/src/lib.rs#L1116) `fn next_frame(&mut self, mixer: &AudioMixer) -> Result<Option<Vec<f32>>>`
- [L1233](../../rust/export/crates/audio/src/lib.rs#L1233) `fn new( mixer: &AudioMixer, path: &Path, trim_offset_secs: f64, stream: Option<usize>, static_pr: f64, static_tr_pct: f64, rate_auto: Option<crate::automation::ParamAutomation>, tr_auto: Option<crate::automation::ParamAutomation>, ) -> Result<Self>`
- [L1262](../../rust/export/crates/audio/src/lib.rs#L1262) `fn next_pair(&mut self, mixer: &AudioMixer) -> Result<Option<(f32, f32)>>`
- [L1326](../../rust/export/crates/audio/src/lib.rs#L1326) `fn audio_track_state(snapshot: &ExportSnapshot, track_id: &str) -> (bool, bool)`
- [L1337](../../rust/export/crates/audio/src/lib.rs#L1337) `pub fn clip_may_contribute_audio(snapshot: &ExportSnapshot, clip: &ExportClip) -> bool`
- [L1363](../../rust/export/crates/audio/src/lib.rs#L1363) `fn clip_audio_stream_ordinal(clip: &ExportClip) -> Option<usize>`
- [L1370](../../rust/export/crates/audio/src/lib.rs#L1370) `fn new( mixer: &AudioMixer, snapshot: &ExportSnapshot, clip: &ner_protocol::snapshot::ExportClip, assets_dir: &Path, failures: &mut Vec<AudioClipFailure>, warnings: &mut Vec<AudioClipFailure>, range_end_virtual: Option<u64>, skipped_floor: &mut u64, ) -> Result<Option<Self>>`
- [L1664](../../rust/export/crates/audio/src/lib.rs#L1664) `fn gen_chunk( &mut self, mixer: &AudioMixer, snapshot: &ExportSnapshot, max_frames: usize, ) -> Result<(Vec<f32>, Vec<f32>)>`
- [L1792](../../rust/export/crates/audio/src/lib.rs#L1792) `fn fill_window( &mut self, mixer: &AudioMixer, snapshot: &ExportSnapshot, tl: &mut [f32], tr: &mut [f32], win_start: u64, win_end: u64, cancel: &dyn Fn() -> bool, ) -> Result<()>`
- [L1848](../../rust/export/crates/audio/src/lib.rs#L1848) `pub fn probe_decode_geometry(path: &Path) -> Result<(u32, u16)>`
- [L1871](../../rust/export/crates/audio/src/lib.rs#L1871) `pub fn new(target_sample_rate: u32, target_channels: u16) -> Self`
- [L1879](../../rust/export/crates/audio/src/lib.rs#L1879) `pub fn render_audio(&self, snapshot: &ExportSnapshot, assets_dir: &Path) -> Result<MixedAudio>`
- [L2367](../../rust/export/crates/audio/src/lib.rs#L2367) `pub fn render_audio_streaming( &self, snapshot: &ExportSnapshot, assets_dir: &Path, export_range: Option<(u64, u64, u32, u32)>, window_frames: usize, cancel: &dyn Fn() -> bool, on_window: &mut dyn FnMut(&[f32]) -> Result<()>, ) -> Result<StreamingAudioStats>`
- [L2709](../../rust/export/crates/audio/src/lib.rs#L2709) `pub fn decode_audio_file(&self, path: &Path) -> Result<DecodedAudioData>`
- [L2735](../../rust/export/crates/audio/src/lib.rs#L2735) `fn decode_audio_file_uncached(&self, path: &Path) -> Result<DecodedAudioData>`
- [L2767](../../rust/export/crates/audio/src/lib.rs#L2767) `fn decode_audio_file_symphonia( &self, path: &Path, selected_stream: &std::cell::Cell<Option<usize>>, require_qualified_origin: bool, ) -> Result<DecodedAudioData>`
- [L2881](../../rust/export/crates/audio/src/lib.rs#L2881) `pub fn decode_audio_range( &self, path: &Path, start_ms: f64, end_ms: Option<f64>, ) -> Result<(DecodedAudioData, f64)>`
- [L2895](../../rust/export/crates/audio/src/lib.rs#L2895) `pub fn decode_audio_range_with_policy( &self, path: &Path, start_ms: f64, end_ms: Option<f64>, policy: AudioDecoderPolicy, ) -> Result<(DecodedAudioData, f64, AudioDecodeReport)>`
- [L2906](../../rust/export/crates/audio/src/lib.rs#L2906) `pub fn decode_audio_range_on_stream_with_policy( &self, path: &Path, start_ms: f64, end_ms: Option<f64>, policy: AudioDecoderPolicy, audio_stream: usize, ) -> Result<(DecodedAudioData, f64, AudioDecodeReport)>`
- [L2918](../../rust/export/crates/audio/src/lib.rs#L2918) `pub fn decode_audio_range_cancellable( &self, path: &Path, start_ms: f64, end_ms: f64, cancel: &dyn Fn() -> bool, ) -> Result<(DecodedAudioData, f64)>`
- [L2927](../../rust/export/crates/audio/src/lib.rs#L2927) `pub fn decode_audio_range_selected( &self, path: &Path, start_ms: f64, end_ms: Option<f64>, policy: AudioDecoderPolicy, audio_stream: Option<usize>, cancel: &dyn Fn() -> bool, ) -> Result<(DecodedAudioData, f64, AudioDecodeReport)>`
- [L2990](../../rust/export/crates/audio/src/lib.rs#L2990) `fn decode_audio_range_ffmpeg( path: &Path, start_ms: f64, end_ms: Option<f64>, ) -> Result<(DecodedAudioData, f64)>`
- [L2998](../../rust/export/crates/audio/src/lib.rs#L2998) `fn decode_audio_range_ffmpeg_selected( path: &Path, start_ms: f64, end_ms: Option<f64>, audio_stream: usize, cancel: &dyn Fn() -> bool, ) -> Result<(DecodedAudioData, f64)>`
- [L3052](../../rust/export/crates/audio/src/lib.rs#L3052) `fn decode_audio_range_symphonia( &self, path: &Path, start_ms: f64, end_ms: Option<f64>, audio_stream: Option<usize>, cancel: &dyn Fn() -> bool, selected_stream: &std::cell::Cell<Option<usize>>, require_qualified_origin: bool, aac_rejected: &std::cell::Cell<bool>, ) -> Result<(DecodedAudioData, f64)>`
- [L3228](../../rust/export/crates/audio/src/lib.rs#L3228) `fn extract_samples(&self, audio_buf: &AudioBufferRef, out: &mut Vec<f32>) -> Result<()>`
- [L3277](../../rust/export/crates/audio/src/lib.rs#L3277) `fn resample(&self, samples: &[f32], src_rate: u32, channels: u16) -> Result<Vec<f32>>`
- [L3363](../../rust/export/crates/audio/src/lib.rs#L3363) `fn mix_stereo( &self, out_l: &mut Vec<f32>, out_r: &mut Vec<f32>, l: &[f32], r: &[f32], start_secs: f64, )`
- [L3388](../../rust/export/crates/audio/src/lib.rs#L3388) `fn inject_measurements( effects: &mut [ner_protocol::snapshot::Effect], stereo: &(Vec<f32>, Vec<f32>), sample_rate: u32, )`
- [L3453](../../rust/export/crates/audio/src/lib.rs#L3453) `pub fn prepare_dry_clip( &self, snapshot: &ExportSnapshot, clip: &ner_protocol::snapshot::ExportClip, assets_dir: &Path, ) -> Result<Option<PreparedDryClip>>`
- [L3464](../../rust/export/crates/audio/src/lib.rs#L3464) `pub fn prepare_dry_clip_cancellable( &self, snapshot: &ExportSnapshot, clip: &ner_protocol::snapshot::ExportClip, assets_dir: &Path, cancel: &dyn Fn() -> bool, ) -> Result<Option<PreparedDryClip>>`
- [L3656](../../rust/export/crates/audio/src/lib.rs#L3656) `pub fn range_metrics(&self, start_ms: f64) -> AudioRangeMetrics`
- [L3698](../../rust/export/crates/audio/src/lib.rs#L3698) `fn write_sine_wav(path: &Path)`
- [L3723](../../rust/export/crates/audio/src/lib.rs#L3723) `fn mix_snapshot_with_src(src: &str) -> ExportSnapshot`
- [L3792](../../rust/export/crates/audio/src/lib.rs#L3792) `fn decode_cache_test_lock() -> std::sync::MutexGuard<'static, ()>`
- [L3800](../../rust/export/crates/audio/src/lib.rs#L3800) `fn absolute_wav_mixes_to_audible_pcm()`
- [L3827](../../rust/export/crates/audio/src/lib.rs#L3827) `fn asset_url_with_native_path_mixes_the_stored_file()`
- [L3850](../../rust/export/crates/audio/src/lib.rs#L3850) `fn test_decoded_audio_cache_hit_and_eviction()`
- [L3896](../../rust/export/crates/audio/src/lib.rs#L3896) `fn decoder_policy_reports_backend_and_preserves_pcm()`
- [L3934](../../rust/export/crates/audio/src/lib.rs#L3934) `fn selected_audio_stream_matches_across_decoders()`
- [L4037](../../rust/export/crates/audio/src/lib.rs#L4037) `fn silent_zero_volume_clip_is_excluded_unless_automated_or_effected()`
- [L4058](../../rust/export/crates/audio/src/lib.rs#L4058) `fn test_decode_audio_range_bounds_and_alignment()`
- [L4090](../../rust/export/crates/audio/src/lib.rs#L4090) `fn symphonia_track(id: u32, audio: bool) -> symphonia::core::formats::Track`
- [L4102](../../rust/export/crates/audio/src/lib.rs#L4102) `fn audio_track_selection_skips_a_default_video_track()`
- [L4111](../../rust/export/crates/audio/src/lib.rs#L4111) `fn audio_track_selection_prefers_the_default_audio_track()`
- [L4118](../../rust/export/crates/audio/src/lib.rs#L4118) `fn audio_track_selection_reports_video_only_containers()`
- [L4124](../../rust/export/crates/audio/src/lib.rs#L4124) `fn silent_video_probe_distinguishes_missing_and_audio_files()`
- [L4144](../../rust/export/crates/audio/src/lib.rs#L4144) `fn write_wav_stereo(path: &Path, rate: u32, frames: usize, freq: f64, amp: i16)`
- [L4167](../../rust/export/crates/audio/src/lib.rs#L4167) `fn collect_streaming( mixer: &AudioMixer, snapshot: &ExportSnapshot, dir: &Path, window_frames: usize, ) -> (Vec<f32>, StreamingAudioStats, usize)`
- [L4192](../../rust/export/crates/audio/src/lib.rs#L4192) `fn assert_streaming_close(label: &str, streamed: &[f32], reference: &[f32])`
- [L4220](../../rust/export/crates/audio/src/lib.rs#L4220) `fn streaming_matches_reference_on_resampled_tone()`
- [L4239](../../rust/export/crates/audio/src/lib.rs#L4239) `fn ffmpeg_pipe_decodes_wav_bounded_with_continuity()`
- [L4277](../../rust/export/crates/audio/src/lib.rs#L4277) `fn streaming_fallback_decodes_wma_without_whole_file()`
- [L4328](../../rust/export/crates/audio/src/lib.rs#L4328) `fn ffmpeg_range_fallback_is_seeked_and_matches_the_full_decode_slice()`
- [L4357](../../rust/export/crates/audio/src/lib.rs#L4357) `fn wma_range_fallback_decodes_the_requested_window()`
- [L4411](../../rust/export/crates/audio/src/lib.rs#L4411) `fn ac3_range_fallback_is_seeked_and_audible()`
- [L4463](../../rust/export/crates/audio/src/lib.rs#L4463) `fn adaptive_audio_window_shrinks_under_pressure()`
- [L4480](../../rust/export/crates/audio/src/lib.rs#L4480) `fn unsupported_audio_source_fails_explicitly()`
- [L4497](../../rust/export/crates/audio/src/lib.rs#L4497) `fn streaming_long_tone_stays_continuous_across_windows()`
- [L4520](../../rust/export/crates/audio/src/lib.rs#L4520) `fn custom_clip( id: &str, track: &str, src: &Path, from: f64, to: f64, trim_from: f64, extra_details: &[(&str, serde_json::Value)], ) -> ner_protocol::snapshot::ExportClip`
- [L4559](../../rust/export/crates/audio/src/lib.rs#L4559) `fn track(id: &str, order: u32) -> ner_protocol::snapshot::ExportTrack`
- [L4578](../../rust/export/crates/audio/src/lib.rs#L4578) `fn streaming_matches_reference_multitrack_fades_trim_and_rate()`
- [L4625](../../rust/export/crates/audio/src/lib.rs#L4625) `fn streaming_long_timeline_stays_bounded()`
- [L4656](../../rust/export/crates/audio/src/lib.rs#L4656) `fn write_wav_stereo_distinct(path: &Path, rate: u32, frames: usize)`
- [L4681](../../rust/export/crates/audio/src/lib.rs#L4681) `fn mono_export_downmixes_stereo_without_corrupting_duration()`
- [L4724](../../rust/export/crates/audio/src/lib.rs#L4724) `fn au3_missing_audio_asset_is_failure_naming_the_clip()`
- [L4745](../../rust/export/crates/audio/src/lib.rs#L4745) `fn au3_undecodable_audio_asset_is_failure_naming_the_clip()`
- [L4771](../../rust/export/crates/audio/src/lib.rs#L4771) `fn au3_missing_video_embedded_audio_is_named_warning_not_failure()`
- [L4793](../../rust/export/crates/audio/src/lib.rs#L4793) `fn streaming_cancellation_between_windows()`
- [L4821](../../rust/export/crates/audio/src/lib.rs#L4821) `fn streaming_export_range_matches_reference_slice()`
- [L4863](../../rust/export/crates/audio/src/lib.rs#L4863) `fn export_applies_clip_pan_like_preview_f08()`
- [L4934](../../rust/export/crates/audio/src/lib.rs#L4934) `fn write_stereo_pcm16_wav(path: &Path, rate: u32, interleaved: &[f32])`
- [L4957](../../rust/export/crates/audio/src/lib.rs#L4957) `fn streaming_export_matches_offline_master_limiter_across_chunk_sizes()`
- [L5051](../../rust/export/crates/audio/src/lib.rs#L5051) `fn streaming_export_channel_linking_and_short_tail_flush()`
- [L5141](../../rust/export/crates/audio/src/lib.rs#L5141) `fn streaming_export_range_beyond_audio_clips_pads_silence_to_video_duration()`
- [L5176](../../rust/export/crates/audio/src/lib.rs#L5176) `fn streaming_export_range_boundary_matrix()`
- [L5272](../../rust/export/crates/audio/src/lib.rs#L5272) `pub(crate) fn global_audio_cache_test_lock() -> std::sync::MutexGuard<'static, ()>`
- [L5288](../../rust/export/crates/audio/src/lib.rs#L5288) `fn serial_lock() -> MutexGuard<'static, ()>`
- [L5292](../../rust/export/crates/audio/src/lib.rs#L5292) `fn fingerprint() -> (SystemTime, u64)`
- [L5296](../../rust/export/crates/audio/src/lib.rs#L5296) `fn path(name: &str) -> PathBuf`
- [L5302](../../rust/export/crates/audio/src/lib.rs#L5302) `fn decoded(len: usize, capacity: usize) -> DecodedAudioData`
- [L5317](../../rust/export/crates/audio/src/lib.rs#L5317) `fn retained_of(d: &DecodedAudioData) -> usize`
- [L5321](../../rust/export/crates/audio/src/lib.rs#L5321) `fn sum_entries(cache: &DecodedAudioCache) -> usize`
- [L5330](../../rust/export/crates/audio/src/lib.rs#L5330) `fn empty_cache_accounts_zero()`
- [L5338](../../rust/export/crates/audio/src/lib.rs#L5338) `fn single_allocation_accounts_stored_allocation()`
- [L5355](../../rust/export/crates/audio/src/lib.rs#L5355) `fn multiple_sizes_sum_exactly()`
- [L5373](../../rust/export/crates/audio/src/lib.rs#L5373) `fn same_key_replacement_counts_latest_once()`
- [L5386](../../rust/export/crates/audio/src/lib.rs#L5386) `fn smaller_replacement_shrinks()`
- [L5397](../../rust/export/crates/audio/src/lib.rs#L5397) `fn larger_replacement_grows()`
- [L5408](../../rust/export/crates/audio/src/lib.rs#L5408) `fn rejected_admission_preserves_existing()`
- [L5431](../../rust/export/crates/audio/src/lib.rs#L5431) `fn lru_eviction_respects_byte_budget()`
- [L5455](../../rust/export/crates/audio/src/lib.rs#L5455) `fn explicit_invalidation_clears_accounting()`
- [L5471](../../rust/export/crates/audio/src/lib.rs#L5471) `fn clear_and_drop_return_accounting_to_zero()`
- [L5489](../../rust/export/crates/audio/src/lib.rs#L5489) `fn consumers_receive_deep_clones_not_shared_allocations()`
- [L5511](../../rust/export/crates/audio/src/lib.rs#L5511) `fn concurrent_insert_lookup_and_eviction_reconcile()`
- [L5538](../../rust/export/crates/audio/src/lib.rs#L5538) `fn global_accounting_reconciles_with_entries()`
- [L5552](../../rust/export/crates/audio/src/lib.rs#L5552) `fn write_27m_marker_wav(path: &Path)`
- [L5593](../../rust/export/crates/audio/src/lib.rs#L5593) `fn stage3_cold_waveform_timing_27m()`
- [L5649](../../rust/export/crates/audio/src/lib.rs#L5649) `fn pressure_tier_targets_scale_and_reclaim_reconciles()`

## [rust/export/crates/color/src/builtin.rs](../../rust/export/crates/color/src/builtin.rs)

- [L41](../../rust/export/crates/color/src/builtin.rs#L41) `pub fn input_lut_index(wire: &str) -> u32`
- [L50](../../rust/export/crates/color/src/builtin.rs#L50) `pub fn input_lut_color_space(index: u32) -> Option<ColorSpace>`
- [L59](../../rust/export/crates/color/src/builtin.rs#L59) `fn wire_values_have_stable_indices()`
- [L68](../../rust/export/crates/color/src/builtin.rs#L68) `fn unsupported_and_unknown_values_fail_closed()`
- [L84](../../rust/export/crates/color/src/builtin.rs#L84) `fn every_active_option_maps_to_a_real_donor_curve()`

## [rust/export/crates/color/src/curve.rs](../../rust/export/crates/color/src/curve.rs)

- [L9](../../rust/export/crates/color/src/curve.rs#L9) `pub fn curve_lut(points: &[[f32; 2]], n: usize) -> Vec<f32>`
- [L75](../../rust/export/crates/color/src/curve.rs#L75) `pub fn hue_lut(points: &[[f32; 2]], n: usize) -> Option<Vec<f32>>`
- [L91](../../rust/export/crates/color/src/curve.rs#L91) `pub fn sample_lut(lut: &[f32], x: f32) -> f32`
- [L106](../../rust/export/crates/color/src/curve.rs#L106) `fn identity_and_monotone()`

## [rust/export/crates/color/src/frame.rs](../../rust/export/crates/color/src/frame.rs)

- [L66](../../rust/export/crates/color/src/frame.rs#L66) `pub const fn channel_order(self) -> ChannelOrder`
- [L75](../../rust/export/crates/color/src/frame.rs#L75) `pub const fn bytes_per_component(self) -> u32`
- [L83](../../rust/export/crates/color/src/frame.rs#L83) `pub const fn bits_per_component(self) -> u32`
- [L87](../../rust/export/crates/color/src/frame.rs#L87) `pub const fn bytes_per_pixel(self) -> u32`
- [L91](../../rust/export/crates/color/src/frame.rs#L91) `pub const fn is_float(self) -> bool`
- [L95](../../rust/export/crates/color/src/frame.rs#L95) `pub const fn is_integer(self) -> bool`
- [L124](../../rust/export/crates/color/src/frame.rs#L124) `pub fn new(num: u32, den: u32) -> Result<Self, FrameError>`
- [L133](../../rust/export/crates/color/src/frame.rs#L133) `pub fn ticks_to_ms(self, pts: i64) -> Option<f64>`
- [L148](../../rust/export/crates/color/src/frame.rs#L148) `pub fn to_ms(&self) -> Option<f64>`
- [L172](../../rust/export/crates/color/src/frame.rs#L172) `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result`
- [L223](../../rust/export/crates/color/src/frame.rs#L223) `pub fn tight( width: u32, height: u32, format: PixelFormat, alpha: AlphaMode, color: ColorInfo, ) -> Result<Self, FrameError>`
- [L255](../../rust/export/crates/color/src/frame.rs#L255) `pub fn row_bytes(&self) -> usize`
- [L260](../../rust/export/crates/color/src/frame.rs#L260) `pub fn expected_len(&self) -> Result<usize, FrameError>`
- [L267](../../rust/export/crates/color/src/frame.rs#L267) `pub fn validate(&self) -> Result<(), FrameError>`
- [L289](../../rust/export/crates/color/src/frame.rs#L289) `pub fn is_canonical_working(&self) -> bool`
- [L299](../../rust/export/crates/color/src/frame.rs#L299) `pub fn is_renderer_rgba8(&self) -> bool`
- [L317](../../rust/export/crates/color/src/frame.rs#L317) `fn opaque_half_table(transfer: Transfer) -> &'static [i32; 256]`
- [L334](../../rust/export/crates/color/src/frame.rs#L334) `fn opaque_pixels_to_half( src: &[u8], dst: &mut [std::mem::MaybeUninit<u8>], table: &[i32; 256], bgra: bool, )`
- [L353](../../rust/export/crates/color/src/frame.rs#L353) `fn opaque_pixels_to_half_scalar( src: &[u8], dst: &mut [std::mem::MaybeUninit<u8>], table: &[i32; 256], bgra: bool, )`
- [L370](../../rust/export/crates/color/src/frame.rs#L370) `unsafe fn opaque_pixels_to_half_avx2( src: &[u8], dst: &mut [std::mem::MaybeUninit<u8>], table: &[i32; 256], bgra: bool, ) -> usize`
- [L402](../../rust/export/crates/color/src/frame.rs#L402) `pub fn new(descriptor: FrameDescriptor, data: Vec<u8>) -> Result<Self, FrameError>`
- [L414](../../rust/export/crates/color/src/frame.rs#L414) `pub fn width(&self) -> u32`
- [L418](../../rust/export/crates/color/src/frame.rs#L418) `pub fn height(&self) -> u32`
- [L422](../../rust/export/crates/color/src/frame.rs#L422) `pub fn format(&self) -> PixelFormat`
- [L428](../../rust/export/crates/color/src/frame.rs#L428) `pub fn row(&self, y: usize) -> Option<&[u8]>`
- [L444](../../rust/export/crates/color/src/frame.rs#L444) `pub fn to_working(&self) -> Result<CanonicalFrame, FrameError>`
- [L639](../../rust/export/crates/color/src/frame.rs#L639) `pub fn to_rgba8_srgb_straight(&self) -> Result<CanonicalFrame, FrameError>`
- [L681](../../rust/export/crates/color/src/frame.rs#L681) `fn quantize8(v: f32) -> u8`
- [L685](../../rust/export/crates/color/src/frame.rs#L685) `fn finite_half(v: f32) -> f32`
- [L693](../../rust/export/crates/color/src/frame.rs#L693) `fn push_half(out: &mut Vec<u8>, v: f32)`
- [L698](../../rust/export/crates/color/src/frame.rs#L698) `fn read_encoded_pixel( data: &[u8], row_start: usize, x: usize, d: &FrameDescriptor, ) -> Result<[f32; 4], FrameError>`
- [L793](../../rust/export/crates/color/src/frame.rs#L793) `fn read_half_pixel(data: &[u8], row_start: usize, x: usize) -> [f32; 4]`
- [L805](../../rust/export/crates/color/src/frame.rs#L805) `pub fn f32_to_f16(v: f32) -> u16`
- [L856](../../rust/export/crates/color/src/frame.rs#L856) `pub fn f16_to_f32(h: u16) -> f32`
- [L887](../../rust/export/crates/color/src/frame.rs#L887) `fn dispatched_opaque_conversion_matches_scalar_for_all_tails()`

## [rust/export/crates/color/src/grade.rs](../../rust/export/crates/color/src/grade.rs)

- [L30](../../rust/export/crates/color/src/grade.rs#L30) `pub fn new(working: WorkingSpace, white_nits: f32) -> Self`
- [L39](../../rust/export/crates/color/src/grade.rs#L39) `pub fn is_hdr(&self) -> bool`
- [L44](../../rust/export/crates/color/src/grade.rs#L44) `pub fn white_nits(&self) -> Option<f32>`
- [L53](../../rust/export/crates/color/src/grade.rs#L53) `pub fn encode(&self, c: [f32; 3]) -> [f32; 3]`
- [L73](../../rust/export/crates/color/src/grade.rs#L73) `pub fn decode(&self, v: [f32; 3]) -> [f32; 3]`
- [L92](../../rust/export/crates/color/src/grade.rs#L92) `pub fn signal_of_nits(&self, nits: f32) -> f32`
- [L98](../../rust/export/crates/color/src/grade.rs#L98) `pub fn nits_of_signal(&self, s: f32) -> f32`
- [L103](../../rust/export/crates/color/src/grade.rs#L103) `fn luma2020() -> [f32; 3]`
- [L112](../../rust/export/crates/color/src/grade.rs#L112) `fn grey(nits: f32) -> [f32; 3]`
- [L117](../../rust/export/crates/color/src/grade.rs#L117) `fn sdr_is_the_srgb_signal()`
- [L126](../../rust/export/crates/color/src/grade.rs#L126) `fn pq_known_nit_values()`
- [L144](../../rust/export/crates/color/src/grade.rs#L144) `fn hlg_known_nit_values()`

## [rust/export/crates/color/src/lib.rs](../../rust/export/crates/color/src/lib.rs)

- [L56](../../rust/export/crates/color/src/lib.rs#L56) `pub fn kr_kb(self) -> (f32, f32)`
- [L64](../../rust/export/crates/color/src/lib.rs#L64) `pub fn from_code(c: u8) -> Option<Matrix>`
- [L75](../../rust/export/crates/color/src/lib.rs#L75) `pub fn from_name(name: &str) -> Option<Matrix>`
- [L103](../../rust/export/crates/color/src/lib.rs#L103) `pub fn from_code(c: u8) -> Option<Transfer>`
- [L115](../../rust/export/crates/color/src/lib.rs#L115) `pub fn from_name(name: &str) -> Option<Transfer>`
- [L143](../../rust/export/crates/color/src/lib.rs#L143) `pub fn from_code(c: u8) -> Option<Primaries>`
- [L157](../../rust/export/crates/color/src/lib.rs#L157) `pub fn from_name(name: &str) -> Option<Primaries>`
- [L201](../../rust/export/crates/color/src/lib.rs#L201) `pub fn peak_nits(&self) -> Option<f32>`
- [L223](../../rust/export/crates/color/src/lib.rs#L223) `pub fn ycbcr_to_rgb(y: f32, cb: f32, cr: f32, m: Matrix) -> [f32; 3]`
- [L234](../../rust/export/crates/color/src/lib.rs#L234) `pub fn rgb_to_ycbcr(r: f32, g: f32, b: f32, m: Matrix) -> [f32; 3]`
- [L243](../../rust/export/crates/color/src/lib.rs#L243) `pub fn normalize_y(v: u32, bits: u32, range: Range) -> f32`
- [L251](../../rust/export/crates/color/src/lib.rs#L251) `pub fn normalize_c(v: u32, bits: u32, range: Range) -> f32`
- [L261](../../rust/export/crates/color/src/lib.rs#L261) `pub fn srgb_to_linear(v: f32) -> f32`
- [L265](../../rust/export/crates/color/src/lib.rs#L265) `pub fn linear_to_srgb(v: f32) -> f32`
- [L270](../../rust/export/crates/color/src/lib.rs#L270) `pub fn to_linear(v: f32, t: Transfer) -> f32`
- [L281](../../rust/export/crates/color/src/lib.rs#L281) `pub fn from_linear(v: f32, t: Transfer) -> f32`
- [L292](../../rust/export/crates/color/src/lib.rs#L292) `pub fn pq_eotf(e: f32) -> f32`
- [L298](../../rust/export/crates/color/src/lib.rs#L298) `pub fn pq_inverse_eotf(y: f32) -> f32`
- [L304](../../rust/export/crates/color/src/lib.rs#L304) `pub fn hlg_oetf(l: f32) -> f32`
- [L308](../../rust/export/crates/color/src/lib.rs#L308) `pub fn hlg_inverse_oetf(e: f32) -> f32`
- [L314](../../rust/export/crates/color/src/lib.rs#L314) `pub fn srgb_u8_to_linear_table() -> &'static [f32; 256]`
- [L320](../../rust/export/crates/color/src/lib.rs#L320) `pub fn linear_to_srgb_u8_table() -> &'static [u8; 4096]`
- [L326](../../rust/export/crates/color/src/lib.rs#L326) `pub fn linear_to_srgb_u8(v: f32) -> u8`
- [L333](../../rust/export/crates/color/src/lib.rs#L333) `pub fn luma709(r: f32, g: f32, b: f32) -> f32`
- [L338](../../rust/export/crates/color/src/lib.rs#L338) `pub fn rgb_to_hsl(r: f32, g: f32, b: f32) -> [f32; 3]`
- [L357](../../rust/export/crates/color/src/lib.rs#L357) `pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3]`
- [L379](../../rust/export/crates/color/src/lib.rs#L379) `pub fn parse_hex(s: &str) -> Option<[f32; 4]>`
- [L389](../../rust/export/crates/color/src/lib.rs#L389) `pub fn to_hex(c: [f32; 4]) -> String`
- [L401](../../rust/export/crates/color/src/lib.rs#L401) `fn rec709_display_transfer_is_distinct_from_srgb()`
- [L410](../../rust/export/crates/color/src/lib.rs#L410) `fn ycbcr_roundtrip()`
- [L422](../../rust/export/crates/color/src/lib.rs#L422) `fn limited_range_levels()`
- [L430](../../rust/export/crates/color/src/lib.rs#L430) `fn transfer_roundtrips()`
- [L443](../../rust/export/crates/color/src/lib.rs#L443) `fn hsl_roundtrip()`
- [L453](../../rust/export/crates/color/src/lib.rs#L453) `fn hex()`

## [rust/export/crates/color/src/log.rs](../../rust/export/crates/color/src/log.rs)

- [L45](../../rust/export/crates/color/src/log.rs#L45) `pub fn domain(self) -> Domain`
- [L52](../../rust/export/crates/color/src/log.rs#L52) `pub fn label(self) -> &'static str`
- [L66](../../rust/export/crates/color/src/log.rs#L66) `pub fn encode(self, x: f64) -> f64`
- [L80](../../rust/export/crates/color/src/log.rs#L80) `pub fn decode(self, y: f64) -> f64`
- [L94](../../rust/export/crates/color/src/log.rs#L94) `pub fn peak_linear(self) -> f64`
- [L104](../../rust/export/crates/color/src/log.rs#L104) `pub fn signal_from_normalized(v: f64, range: Range, d: Domain) -> f64`
- [L113](../../rust/export/crates/color/src/log.rs#L113) `pub fn normalized_from_signal(s: f64, range: Range, d: Domain) -> f64`
- [L122](../../rust/export/crates/color/src/log.rs#L122) `pub fn slog3_encode(x: f64) -> f64`
- [L125](../../rust/export/crates/color/src/log.rs#L125) `pub fn slog3_decode(y: f64) -> f64`
- [L138](../../rust/export/crates/color/src/log.rs#L138) `pub fn vlog_encode(x: f64) -> f64`
- [L141](../../rust/export/crates/color/src/log.rs#L141) `pub fn vlog_decode(y: f64) -> f64`
- [L146](../../rust/export/crates/color/src/log.rs#L146) `pub fn clog2_encode(r: f64) -> f64`
- [L150](../../rust/export/crates/color/src/log.rs#L150) `pub fn clog2_decode(y: f64) -> f64`
- [L159](../../rust/export/crates/color/src/log.rs#L159) `pub fn clog3_encode(r: f64) -> f64`
- [L169](../../rust/export/crates/color/src/log.rs#L169) `pub fn clog3_decode(y: f64) -> f64`
- [L183](../../rust/export/crates/color/src/log.rs#L183) `pub fn logc3_encode(x: f64) -> f64`
- [L187](../../rust/export/crates/color/src/log.rs#L187) `pub fn logc3_decode(t: f64) -> f64`
- [L193](../../rust/export/crates/color/src/log.rs#L193) `fn logc4_consts() -> (f64, f64, f64, f64, f64)`
- [L201](../../rust/export/crates/color/src/log.rs#L201) `pub fn logc4_encode(x: f64) -> f64`
- [L205](../../rust/export/crates/color/src/log.rs#L205) `pub fn logc4_decode(y: f64) -> f64`
- [L213](../../rust/export/crates/color/src/log.rs#L213) `pub fn apple_log_encode(r: f64) -> f64`
- [L223](../../rust/export/crates/color/src/log.rs#L223) `pub fn apple_log_decode(p: f64) -> f64`
- [L236](../../rust/export/crates/color/src/log.rs#L236) `pub fn dlog_encode(x: f64) -> f64`
- [L239](../../rust/export/crates/color/src/log.rs#L239) `pub fn dlog_decode(y: f64) -> f64`
- [L248](../../rust/export/crates/color/src/log.rs#L248) `fn roundtrip_every_curve()`
- [L268](../../rust/export/crates/color/src/log.rs#L268) `fn published_reference_values()`
- [L293](../../rust/export/crates/color/src/log.rs#L293) `fn domain_conversion_roundtrip()`

## [rust/export/crates/color/src/look.rs](../../rust/export/crates/color/src/look.rs)

- [L27](../../rust/export/crates/color/src/look.rs#L27) `pub fn code(id: &str) -> u8`
- [L39](../../rust/export/crates/color/src/look.rs#L39) `fn clamp01(v: f32) -> f32`
- [L47](../../rust/export/crates/color/src/look.rs#L47) `fn clamp_rgb(c: [f32; 3]) -> [f32; 3]`
- [L52](../../rust/export/crates/color/src/look.rs#L52) `fn brightness(k: f32, c: [f32; 3]) -> [f32; 3]`
- [L57](../../rust/export/crates/color/src/look.rs#L57) `fn contrast(k: f32, c: [f32; 3]) -> [f32; 3]`
- [L66](../../rust/export/crates/color/src/look.rs#L66) `fn saturate(k: f32, c: [f32; 3]) -> [f32; 3]`
- [L76](../../rust/export/crates/color/src/look.rs#L76) `fn sepia(k: f32, c: [f32; 3]) -> [f32; 3]`
- [L94](../../rust/export/crates/color/src/look.rs#L94) `fn full(code: u8, c: [f32; 3]) -> [f32; 3]`
- [L113](../../rust/export/crates/color/src/look.rs#L113) `pub fn apply_code(look_code: u8, intensity: f32, c: [f32; 3]) -> [f32; 3]`
- [L130](../../rust/export/crates/color/src/look.rs#L130) `pub fn apply(id: &str, intensity: f32, c: [f32; 3]) -> [f32; 3]`
- [L147](../../rust/export/crates/color/src/look.rs#L147) `fn near(a: f32, b: f32) -> bool`
- [L152](../../rust/export/crates/color/src/look.rs#L152) `fn semantic_ids_resolve_to_stable_distinct_selectors()`
- [L162](../../rust/export/crates/color/src/look.rs#L162) `fn intensity_zero_and_unknown_are_identity()`
- [L182](../../rust/export/crates/color/src/look.rs#L182) `fn intensity_fifty_is_the_display_encoded_midpoint()`
- [L196](../../rust/export/crates/color/src/look.rs#L196) `fn full_looks_match_the_audited_css_values()`
- [L214](../../rust/export/crates/color/src/look.rs#L214) `fn all_looks_are_finite_and_bounded_on_every_sample()`

## [rust/export/crates/color/src/lut/cube.rs](../../rust/export/crates/color/src/lut/cube.rs)

- [L11](../../rust/export/crates/color/src/lut/cube.rs#L11) `pub fn parse_cube(text: &str) -> Result<Lut3d, String>`
- [L20](../../rust/export/crates/color/src/lut/cube.rs#L20) `pub fn to_cube(&self) -> String`
- [L26](../../rust/export/crates/color/src/lut/cube.rs#L26) `pub fn parse_cube(text: &str) -> Result<Lut, String>`
- [L118](../../rust/export/crates/color/src/lut/cube.rs#L118) `pub fn to_cube(&self) -> String`

## [rust/export/crates/color/src/lut/mod.rs](../../rust/export/crates/color/src/lut/mod.rs)

- [L32](../../rust/export/crates/color/src/lut/mod.rs#L32) `pub fn identity(size: usize) -> Self`
- [L36](../../rust/export/crates/color/src/lut/mod.rs#L36) `pub fn size(&self) -> usize`
- [L40](../../rust/export/crates/color/src/lut/mod.rs#L40) `pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3]`
- [L64](../../rust/export/crates/color/src/lut/mod.rs#L64) `pub fn identity(size: usize) -> Self`
- [L69](../../rust/export/crates/color/src/lut/mod.rs#L69) `pub fn from_fn(size: usize, f: impl Fn([f32; 3]) -> [f32; 3]) -> Self`
- [L83](../../rust/export/crates/color/src/lut/mod.rs#L83) `pub fn at(&self, r: usize, g: usize, b: usize) -> [f32; 3]`
- [L89](../../rust/export/crates/color/src/lut/mod.rs#L89) `fn coord(&self, v: f32, c: usize) -> f32`
- [L94](../../rust/export/crates/color/src/lut/mod.rs#L94) `pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3]`
- [L126](../../rust/export/crates/color/src/lut/mod.rs#L126) `pub fn apply_trilinear(&self, rgb: [f32; 3]) -> [f32; 3]`
- [L162](../../rust/export/crates/color/src/lut/mod.rs#L162) `pub fn from_path(path: &str) -> Option<LutFormat>`
- [L170](../../rust/export/crates/color/src/lut/mod.rs#L170) `pub fn extension(self) -> &'static str`
- [L178](../../rust/export/crates/color/src/lut/mod.rs#L178) `pub(crate) fn floats(line: &str) -> Result<Vec<f32>, String>`
- [L183](../../rust/export/crates/color/src/lut/mod.rs#L183) `pub fn from_cube(cube: Lut3d) -> Self`
- [L188](../../rust/export/crates/color/src/lut/mod.rs#L188) `pub fn parse(text: &str, format: Option<LutFormat>) -> Result<Lut, String>`
- [L198](../../rust/export/crates/color/src/lut/mod.rs#L198) `pub fn baked_cube(&self, size: usize) -> Result<Lut3d, String>`
- [L207](../../rust/export/crates/color/src/lut/mod.rs#L207) `pub fn apply(&self, rgb: [f32; 3]) -> [f32; 3]`
- [L219](../../rust/export/crates/color/src/lut/mod.rs#L219) `pub(crate) fn write_domain(s: &mut String, lo: [f32; 3], hi: [f32; 3])`
- [L226](../../rust/export/crates/color/src/lut/mod.rs#L226) `pub(crate) fn fmt6(v: f32) -> String`
- [L232](../../rust/export/crates/color/src/lut/mod.rs#L232) `pub(crate) fn bit_max(v: f32) -> f32`

## [rust/export/crates/color/src/lut/threedl.rs](../../rust/export/crates/color/src/lut/threedl.rs)

- [L10](../../rust/export/crates/color/src/lut/threedl.rs#L10) `pub fn parse_3dl(text: &str) -> Result<Lut, String>`
- [L85](../../rust/export/crates/color/src/lut/threedl.rs#L85) `pub fn to_3dl(&self) -> Result<String, String>`

## [rust/export/crates/color/src/source.rs](../../rust/export/crates/color/src/source.rs)

- [L70](../../rust/export/crates/color/src/source.rs#L70) `fn default() -> Self`
- [L77](../../rust/export/crates/color/src/source.rs#L77) `pub fn known(&self) -> Option<T> where T: Copy,`
- [L87](../../rust/export/crates/color/src/source.rs#L87) `pub fn is_known(&self) -> bool`
- [L92](../../rust/export/crates/color/src/source.rs#L92) `pub fn unsupported_name(&self) -> Option<&str>`
- [L122](../../rust/export/crates/color/src/source.rs#L122) `fn trimmed(value: Option<&str>) -> Option<String>`
- [L128](../../rust/export/crates/color/src/source.rs#L128) `fn is_unspecified_token(token: &str) -> bool`
- [L135](../../rust/export/crates/color/src/source.rs#L135) `fn parse_range_token(token: &str) -> Tagged<Range>`
- [L143](../../rust/export/crates/color/src/source.rs#L143) `fn parse_matrix_token(token: &str) -> Tagged<Matrix>`
- [L150](../../rust/export/crates/color/src/source.rs#L150) `fn parse_transfer_token(token: &str) -> Tagged<Transfer>`
- [L157](../../rust/export/crates/color/src/source.rs#L157) `fn parse_primaries_token(token: &str) -> Tagged<Primaries>`
- [L164](../../rust/export/crates/color/src/source.rs#L164) `fn tag_from_raw<T>(raw: &Option<String>, parse: impl Fn(&str) -> Tagged<T>) -> Tagged<T>`
- [L185](../../rust/export/crates/color/src/source.rs#L185) `pub fn from_raw_tags( range: Option<&str>, matrix: Option<&str>, transfer: Option<&str>, primaries: Option<&str>, ) -> Self`
- [L208](../../rust/export/crates/color/src/source.rs#L208) `pub fn missing() -> Self`
- [L213](../../rust/export/crates/color/src/source.rs#L213) `pub fn all_missing(&self) -> bool`
- [L255](../../rust/export/crates/color/src/source.rs#L255) `pub fn value(&self) -> Option<T>`
- [L300](../../rust/export/crates/color/src/source.rs#L300) `pub fn none(&self) -> bool`
- [L328](../../rust/export/crates/color/src/source.rs#L328) `pub fn transport_default() -> Self`
- [L364](../../rust/export/crates/color/src/source.rs#L364) `pub fn backend_converted(source: SourceColorMetadata, backend: ConversionBackend) -> Self`
- [L418](../../rust/export/crates/color/src/source.rs#L418) `pub fn still_image() -> Self`
- [L440](../../rust/export/crates/color/src/source.rs#L440) `fn default() -> Self`

## [rust/export/crates/color/src/spaces.rs](../../rust/export/crates/color/src/spaces.rs)

- [L43](../../rust/export/crates/color/src/spaces.rs#L43) `pub fn primaries(self) -> [[f64; 2]; 3]`
- [L58](../../rust/export/crates/color/src/spaces.rs#L58) `pub fn from_primaries(p: Primaries) -> Gamut`
- [L68](../../rust/export/crates/color/src/spaces.rs#L68) `pub fn to_xyz(self) -> Mat3`
- [L73](../../rust/export/crates/color/src/spaces.rs#L73) `pub fn luma(self) -> [f64; 3]`
- [L79](../../rust/export/crates/color/src/spaces.rs#L79) `pub fn npm(p: [[f64; 2]; 3], w: [f64; 2]) -> Mat3`
- [L87](../../rust/export/crates/color/src/spaces.rs#L87) `pub fn mul(a: &Mat3, b: &Mat3) -> Mat3`
- [L97](../../rust/export/crates/color/src/spaces.rs#L97) `pub fn mul_vec(m: &Mat3, v: [f64; 3]) -> [f64; 3]`
- [L101](../../rust/export/crates/color/src/spaces.rs#L101) `pub fn inverse(m: &Mat3) -> Mat3`
- [L115](../../rust/export/crates/color/src/spaces.rs#L115) `pub fn gamut_matrix(src: Gamut, dst: Gamut) -> Mat3`
- [L122](../../rust/export/crates/color/src/spaces.rs#L122) `pub fn to_f32(m: &Mat3) -> [[f32; 3]; 3]`
- [L127](../../rust/export/crates/color/src/spaces.rs#L127) `pub fn apply3(m: &[[f32; 3]; 3], c: [f32; 3]) -> [f32; 3]`
- [L193](../../rust/export/crates/color/src/spaces.rs#L193) `pub fn id(self) -> &'static str`
- [L214](../../rust/export/crates/color/src/spaces.rs#L214) `pub fn label(self) -> &'static str`
- [L236](../../rust/export/crates/color/src/spaces.rs#L236) `pub fn parse(s: &str) -> Option<ColorSpace>`
- [L242](../../rust/export/crates/color/src/spaces.rs#L242) `pub fn gamut(self) -> Gamut`
- [L257](../../rust/export/crates/color/src/spaces.rs#L257) `pub fn curve(self) -> Curve`
- [L276](../../rust/export/crates/color/src/spaces.rs#L276) `pub fn is_hdr(self) -> bool`
- [L279](../../rust/export/crates/color/src/spaces.rs#L279) `pub fn is_log(self) -> bool`
- [L284](../../rust/export/crates/color/src/spaces.rs#L284) `pub fn from_info(c: &ColorInfo) -> ColorSpace`
- [L310](../../rust/export/crates/color/src/spaces.rs#L310) `pub fn id(self) -> &'static str`
- [L317](../../rust/export/crates/color/src/spaces.rs#L317) `pub fn label(self) -> &'static str`
- [L324](../../rust/export/crates/color/src/spaces.rs#L324) `pub fn parse(s: &str) -> Option<WorkingSpace>`
- [L329](../../rust/export/crates/color/src/spaces.rs#L329) `pub fn is_hdr(self) -> bool`
- [L333](../../rust/export/crates/color/src/spaces.rs#L333) `pub fn output_space(self) -> ColorSpace`
- [L356](../../rust/export/crates/color/src/spaces.rs#L356) `pub fn working_gamut(&self) -> Gamut`
- [L360](../../rust/export/crates/color/src/spaces.rs#L360) `pub fn is_plain(&self) -> bool`

## [rust/export/crates/color/src/transform.rs](../../rust/export/crates/color/src/transform.rs)

- [L33](../../rust/export/crates/color/src/transform.rs#L33) `pub fn decode_channel(v: f64, curve: Curve, range: Range) -> f64`
- [L51](../../rust/export/crates/color/src/transform.rs#L51) `pub fn encode_channel(l: f64, curve: Curve, range: Range) -> f64`
- [L76](../../rust/export/crates/color/src/transform.rs#L76) `pub fn new(lo: f32, hi: f32, n: usize, f: impl Fn(f64) -> f64) -> Self`
- [L84](../../rust/export/crates/color/src/transform.rs#L84) `pub fn for_curve(curve: Curve, range: Range) -> Self`
- [L91](../../rust/export/crates/color/src/transform.rs#L91) `pub fn lookup(&self, v: f32) -> f32`
- [L102](../../rust/export/crates/color/src/transform.rs#L102) `pub fn bt2390_eetf(nits: f64, src_peak: f64, dst_peak: f64) -> f64`
- [L131](../../rust/export/crates/color/src/transform.rs#L131) `pub fn new(src_peak_nits: f64, dst_peak_nits: f64) -> Self`
- [L140](../../rust/export/crates/color/src/transform.rs#L140) `pub fn apply(&self, c: [f32; 3]) -> [f32; 3]`
- [L157](../../rust/export/crates/color/src/transform.rs#L157) `pub fn gamut_compress(c: [f32; 3]) -> [f32; 3]`
- [L194](../../rust/export/crates/color/src/transform.rs#L194) `pub fn new(src: ColorSpace, range: Range, pipe: &ColorPipeline, src_peak_nits: Option<f64>) -> Self`
- [L220](../../rust/export/crates/color/src/transform.rs#L220) `pub fn has_pixel_stage(&self) -> bool`
- [L226](../../rust/export/crates/color/src/transform.rs#L226) `pub fn apply(&self, mut c: [f32; 3]) -> [f32; 3]`
- [L248](../../rust/export/crates/color/src/transform.rs#L248) `pub fn convert(&self, rgb: [f32; 3]) -> [f32; 3]`
- [L254](../../rust/export/crates/color/src/transform.rs#L254) `fn gamut_within(a: Gamut, b: Gamut) -> bool`
- [L261](../../rust/export/crates/color/src/transform.rs#L261) `pub fn desaturate_into_gamut(c: [f32; 3], luma: [f32; 3]) -> [f32; 3]`
- [L287](../../rust/export/crates/color/src/transform.rs#L287) `pub fn display(pipe: &ColorPipeline) -> Self`
- [L291](../../rust/export/crates/color/src/transform.rs#L291) `pub fn new(pipe: &ColorPipeline, target: ColorSpace) -> Self`
- [L299](../../rust/export/crates/color/src/transform.rs#L299) `pub fn is_identity(&self) -> bool`
- [L304](../../rust/export/crates/color/src/transform.rs#L304) `pub fn apply(&self, mut c: [f32; 3]) -> [f32; 3]`
- [L317](../../rust/export/crates/color/src/transform.rs#L317) `pub fn encode(&self, c: [f32; 3]) -> [f32; 3]`
- [L335](../../rust/export/crates/color/src/transform.rs#L335) `pub fn log_to_rec709(src: ColorSpace, rgb_signal: [f32; 3], range: Range) -> [f32; 3]`
- [L342](../../rust/export/crates/color/src/transform.rs#L342) `pub fn domain_value(v: f64, range: Range, d: Domain) -> f64`

## [rust/export/crates/decoder/src/asset_store.rs](../../rust/export/crates/decoder/src/asset_store.rs)

- [L32](../../rust/export/crates/decoder/src/asset_store.rs#L32) `pub(crate) fn decode_asset_url(src: &str) -> Option<PathBuf>`
- [L51](../../rust/export/crates/decoder/src/asset_store.rs#L51) `pub(crate) fn percent_decode(input: &str) -> String`
- [L74](../../rust/export/crates/decoder/src/asset_store.rs#L74) `pub(crate) fn normalize_decoded_path(decoded: &str) -> PathBuf`
- [L87](../../rust/export/crates/decoder/src/asset_store.rs#L87) `pub(crate) fn reference_file_name(src: &str) -> Option<String>`
- [L100](../../rust/export/crates/decoder/src/asset_store.rs#L100) `pub(crate) fn probe_runtime_path(assets_dir: &Path, hash: &str) -> Option<PathBuf>`
- [L120](../../rust/export/crates/decoder/src/asset_store.rs#L120) `pub fn resolve_media_path( src: &str, native_path: Option<&str>, assets_dir: &Path, ) -> Option<PathBuf>`
- [L196](../../rust/export/crates/decoder/src/asset_store.rs#L196) `pub fn new(assets_dir: PathBuf) -> Self`
- [L204](../../rust/export/crates/decoder/src/asset_store.rs#L204) `pub fn resolve_path(&self, src: &str) -> Option<PathBuf>`
- [L216](../../rust/export/crates/decoder/src/asset_store.rs#L216) `pub async fn get_provider(&mut self, src: &str) -> Result<Arc<dyn FrameProvider>>`
- [L238](../../rust/export/crates/decoder/src/asset_store.rs#L238) `pub async fn open_provider(&mut self, src: &str) -> Result<Arc<dyn FrameProvider>>`
- [L302](../../rust/export/crates/decoder/src/asset_store.rs#L302) `pub fn get_audio_provider(&self, src: &str) -> Result<AudioProvider>`
- [L309](../../rust/export/crates/decoder/src/asset_store.rs#L309) `pub fn has_asset(&self, src: &str) -> bool`
- [L313](../../rust/export/crates/decoder/src/asset_store.rs#L313) `pub fn preload_paths(&mut self, snapshot: &ExportSnapshot)`
- [L334](../../rust/export/crates/decoder/src/asset_store.rs#L334) `fn default() -> Self`

## [rust/export/crates/decoder/src/audio_provider.rs](../../rust/export/crates/decoder/src/audio_provider.rs)

- [L20](../../rust/export/crates/decoder/src/audio_provider.rs#L20) `pub fn append_timed_audio_packet( samples: &mut Vec<f32>, origin_frame: u64, packet_frame: Option<u64>, rate: u32, channels: usize, tolerance_frames: u64, append: impl FnOnce(&mut Vec<f32>) -> Result<()>, ) -> Result<()>`
- [L54](../../rust/export/crates/decoder/src/audio_provider.rs#L54) `pub fn audio_timestamp_tolerance(time_base: Option<symphonia::core::units::TimeBase>, rate: u32) -> u64`
- [L64](../../rust/export/crates/decoder/src/audio_provider.rs#L64) `pub fn observe_decoded_audio_geometry( buffer: &AudioBufferRef<'_>, geometry: &mut Option<SignalSpec>, ) -> Result<()>`
- [L84](../../rust/export/crates/decoder/src/audio_provider.rs#L84) `pub fn open(path: &Path) -> Result<Self>`
- [L111](../../rust/export/crates/decoder/src/audio_provider.rs#L111) `fn open_symphonia(path: &Path) -> Result<Self>`
- [L199](../../rust/export/crates/decoder/src/audio_provider.rs#L199) `pub fn decoded(&self) -> &DecodedAudio`
- [L222](../../rust/export/crates/decoder/src/audio_provider.rs#L222) `pub fn decode_audio_via_ffmpeg(path: &Path) -> Result<DecodedAudio>`
- [L302](../../rust/export/crates/decoder/src/audio_provider.rs#L302) `pub fn decode_audio_range_via_ffmpeg( path: &Path, start_sec: f64, duration_sec: Option<f64>, ) -> Result<DecodedAudio>`
- [L312](../../rust/export/crates/decoder/src/audio_provider.rs#L312) `pub fn decode_audio_range_via_ffmpeg_on_stream( path: &Path, start_sec: f64, duration_sec: Option<f64>, audio_stream: usize, ) -> Result<DecodedAudio>`
- [L321](../../rust/export/crates/decoder/src/audio_provider.rs#L321) `pub fn decode_audio_range_via_ffmpeg_cancellable( path: &Path, start_sec: f64, duration_sec: Option<f64>, audio_stream: usize, cancel: &dyn Fn() -> bool, ) -> Result<DecodedAudio>`
- [L362](../../rust/export/crates/decoder/src/audio_provider.rs#L362) `fn from_path(path: &Path, audio_stream: usize) -> Option<Self>`
- [L388](../../rust/export/crates/decoder/src/audio_provider.rs#L388) `fn probe_audio_geometry_cached(path: &Path, audio_stream: usize) -> Result<GeometryTuple>`
- [L437](../../rust/export/crates/decoder/src/audio_provider.rs#L437) `fn ensure_complete_audio_window(expected: usize, channels: usize, samples: usize) -> Result<()>`
- [L446](../../rust/export/crates/decoder/src/audio_provider.rs#L446) `fn spawn( path: &Path, audio_stream: usize, sample_rate: u32, channels: u16, codec: Option<&str>, target_start_sec: f64, ) -> Result<Self>`
- [L530](../../rust/export/crates/decoder/src/audio_provider.rs#L530) `fn covers_start(&self, want_frame: u64) -> bool`
- [L535](../../rust/export/crates/decoder/src/audio_provider.rs#L535) `fn read_frames( &mut self, want_start: u64, want_frames: usize, cancel: &dyn Fn() -> bool, ) -> Result<Vec<f32>>`
- [L653](../../rust/export/crates/decoder/src/audio_provider.rs#L653) `fn trim_history(&mut self, ch: usize)`
- [L690](../../rust/export/crates/decoder/src/audio_provider.rs#L690) `fn new(want_start: u64, want_frames: usize, pid: u32) -> Option<Self>`
- [L702](../../rust/export/crates/decoder/src/audio_provider.rs#L702) `fn drop(&mut self)`
- [L727](../../rust/export/crates/decoder/src/audio_provider.rs#L727) `fn available(&self) -> std::io::Result<Option<usize>>`
- [L731](../../rust/export/crates/decoder/src/audio_provider.rs#L731) `fn available(&self) -> std::io::Result<Option<usize>>`
- [L740](../../rust/export/crates/decoder/src/audio_provider.rs#L740) `fn pipe_available(pipe: &std::process::ChildStdout) -> std::io::Result<Option<usize>>`
- [L745](../../rust/export/crates/decoder/src/audio_provider.rs#L745) `fn PeekNamedPipe(handle: *mut c_void, buffer: *mut c_void, size: u32, read: *mut u32, available: *mut u32, remaining: *mut u32) -> i32`
- [L767](../../rust/export/crates/decoder/src/audio_provider.rs#L767) `fn pipe_available(pipe: &std::process::ChildStdout) -> std::io::Result<Option<usize>>`
- [L785](../../rust/export/crates/decoder/src/audio_provider.rs#L785) `fn pipe_available(_: &std::process::ChildStdout) -> std::io::Result<Option<usize>>`
- [L789](../../rust/export/crates/decoder/src/audio_provider.rs#L789) `fn read_cancellable<R: AudioPipe>( reader: &mut R, buf: &mut [u8], cancel: &dyn Fn() -> bool, ) -> std::io::Result<usize>`
- [L815](../../rust/export/crates/decoder/src/audio_provider.rs#L815) `fn read_audio_chunk<R: AudioPipe>( reader: &mut R, buf: &mut [u8], trace: &mut Option<PipeTrace>, cancel: &dyn Fn() -> bool, ) -> std::io::Result<usize>`
- [L852](../../rust/export/crates/decoder/src/audio_provider.rs#L852) `fn drop(&mut self)`
- [L893](../../rust/export/crates/decoder/src/audio_provider.rs#L893) `fn default() -> Self`
- [L905](../../rust/export/crates/decoder/src/audio_provider.rs#L905) `fn checkout( pool: &std::sync::Arc<std::sync::Mutex<DecoderPool<T>>>, key: AudioSourceKey, ) -> (Self, Option<T>)`
- [L922](../../rust/export/crates/decoder/src/audio_provider.rs#L922) `fn publish(&self, item: T, last_used: impl Fn(&T) -> std::time::Instant) -> Vec<T>`
- [L956](../../rust/export/crates/decoder/src/audio_provider.rs#L956) `fn drop(&mut self)`
- [L970](../../rust/export/crates/decoder/src/audio_provider.rs#L970) `fn try_decode_range_persistent( path: &Path, audio_stream: usize, sample_rate: u32, channels: u16, codec: Option<&str>, start_sec: f64, duration_sec: f64, cancel: &dyn Fn() -> bool, ) -> Result<Option<DecodedAudio>>`
- [L1039](../../rust/export/crates/decoder/src/audio_provider.rs#L1039) `fn decode_audio_range_oneshot_ffmpeg( path: &Path, audio_stream: usize, sample_rate: u32, channels: u16, codec: Option<&str>, start_sec: f64, duration_sec: Option<f64>, cancel: &dyn Fn() -> bool, ) -> Result<DecodedAudio>`
- [L1154](../../rust/export/crates/decoder/src/audio_provider.rs#L1154) `fn probe_audio_geometry(path: &Path, audio_stream: usize) -> Result<(u32, u16, Option<String>)>`
- [L1207](../../rust/export/crates/decoder/src/audio_provider.rs#L1207) `fn extract_samples(audio_buf: &AudioBufferRef, out: &mut Vec<f32>) -> Result<()>`
- [L1258](../../rust/export/crates/decoder/src/audio_provider.rs#L1258) `fn preserves_gap_and_trims_overlapping_packet_frames()`
- [L1283](../../rust/export/crates/decoder/src/audio_provider.rs#L1283) `fn fixture(bytes: &[u8], keep_open: bool) -> PersistentFfmpegDecoder`
- [L1313](../../rust/export/crates/decoder/src/audio_provider.rs#L1313) `fn wait_for_data(decoder: &PersistentFfmpegDecoder)`
- [L1326](../../rust/export/crates/decoder/src/audio_provider.rs#L1326) `fn cancel_stalled(mut decoder: PersistentFfmpegDecoder, start: u64)`
- [L1343](../../rust/export/crates/decoder/src/audio_provider.rs#L1343) `fn cancellation_without_incoming_bytes()`
- [L1348](../../rust/export/crates/decoder/src/audio_provider.rs#L1348) `fn cancellation_after_partial_pcm()`
- [L1355](../../rust/export/crates/decoder/src/audio_provider.rs#L1355) `fn cancellation_during_preroll()`
- [L1362](../../rust/export/crates/decoder/src/audio_provider.rs#L1362) `fn complete_pcm_is_bit_exact_and_short_eof_is_rejected()`
- [L1375](../../rust/export/crates/decoder/src/audio_provider.rs#L1375) `fn cancellation_cannot_replace_a_newer_decoder()`
- [L1417](../../rust/export/crates/decoder/src/audio_provider.rs#L1417) `fn drop(&mut self)`
- [L1421](../../rust/export/crates/decoder/src/audio_provider.rs#L1421) `fn key(n: usize) -> AudioSourceKey`
- [L1427](../../rust/export/crates/decoder/src/audio_provider.rs#L1427) `fn decoder(id: usize) -> TestDecoder`
- [L1430](../../rust/export/crates/decoder/src/audio_provider.rs#L1430) `fn publish(lease: &DecoderLease<TestDecoder>, d: TestDecoder) -> Vec<TestDecoder>`
- [L1435](../../rust/export/crates/decoder/src/audio_provider.rs#L1435) `fn newer_checkout_revokes_older_publication_even_after_newer_finishes()`
- [L1450](../../rust/export/crates/decoder/src/audio_provider.rs#L1450) `fn cancelled_checkout_cannot_publish_or_remove_a_newer_owner()`
- [L1463](../../rust/export/crates/decoder/src/audio_provider.rs#L1463) `fn eviction_and_rejected_items_are_destroyed_outside_the_mutex()`
- [L1492](../../rust/export/crates/decoder/src/audio_provider.rs#L1492) `fn slow_retirement_does_not_block_unrelated_checkout()`
- [L1517](../../rust/export/crates/decoder/src/audio_provider.rs#L1517) `fn project_replacement_during_spawn_rejects_old_owner()`
- [L1548](../../rust/export/crates/decoder/src/audio_provider.rs#L1548) `fn newer_request_wins_when_older_spawn_finishes_last()`
- [L1561](../../rust/export/crates/decoder/src/audio_provider.rs#L1561) `fn simultaneous_same_source_publication_is_owned_by_latest_checkout()`
- [L1574](../../rust/export/crates/decoder/src/audio_provider.rs#L1574) `fn sustained_concurrent_checkout_eviction_stays_bounded()`
- [L1594](../../rust/export/crates/decoder/src/audio_provider.rs#L1594) `fn cancelled_spawn_and_rejected_publication_retire_outside_lock()`
- [L1611](../../rust/export/crates/decoder/src/audio_provider.rs#L1611) `fn lifecycle_trace_real_ffmpeg_smoke()`

## [rust/export/crates/decoder/src/audio_stage_trace.rs](../../rust/export/crates/decoder/src/audio_stage_trace.rs)

- [L17](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L17) `fn GetCurrentThread() -> *mut c_void`
- [L18](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L18) `fn GetThreadTimes(h: *mut c_void, c: *mut FileTime, e: *mut FileTime, k: *mut FileTime, u: *mut FileTime) -> i32`
- [L20](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L20) `fn GetProcessTimes(h: *mut c_void, c: *mut FileTime, e: *mut FileTime, k: *mut FileTime, u: *mut FileTime) -> i32`
- [L23](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L23) `fn ticks(t: &FileTime) -> u64`
- [L24](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L24) `fn times(h: *mut c_void, process: bool) -> Option<u64>`
- [L32](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L32) `pub fn thread() -> Option<u64>`
- [L33](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L33) `pub fn child(child: &Child) -> Option<u64>`
- [L38](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L38) `pub fn thread() -> Option<u64>`
- [L39](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L39) `pub fn child(_: &Child) -> Option<u64>`
- [L54](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L54) `fn enabled() -> bool`
- [L63](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L63) `pub fn begin(clip: &str, window: usize, revision: u64, serial: u64) -> Option<ContextGuard>`
- [L73](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L73) `fn drop(&mut self)`
- [L85](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L85) `pub fn active() -> bool`
- [L88](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L88) `pub fn detail(make: impl FnOnce() -> serde_json::Value)`
- [L104](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L104) `pub fn stage(name: &'static str) -> Option<Stage>`
- [L109](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L109) `pub fn start_child(&mut self, child: &Child)`
- [L110](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L110) `pub fn finish_child(&mut self, child: &Child)`
- [L113](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L113) `fn drop(&mut self)`
- [L139](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L139) `pub fn producer_stage(kind: ProducerKind) -> Option<ProducerStage>`
- [L151](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L151) `fn drop(&mut self)`
- [L163](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L163) `pub fn flush_producer()`
- [L191](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L191) `pub(crate) fn capture() -> Option<Identity>`
- [L203](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L203) `pub(crate) fn event(id: &Identity, pid: Option<u32>, name: &str, data: serde_json::Value)`
- [L217](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L217) `pub(crate) fn marker(line: &str) -> Option<&'static str>`
- [L229](../../rust/export/crates/decoder/src/audio_stage_trace.rs#L229) `pub(crate) fn drain_stderr(stderr: std::process::ChildStderr, id: Identity, pid: u32)`

## [rust/export/crates/decoder/src/decoder_policy.rs](../../rust/export/crates/decoder/src/decoder_policy.rs)

- [L55](../../rust/export/crates/decoder/src/decoder_policy.rs#L55) `pub fn message(&self) -> &str`
- [L61](../../rust/export/crates/decoder/src/decoder_policy.rs#L61) `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result`
- [L107](../../rust/export/crates/decoder/src/decoder_policy.rs#L107) `pub fn klass_is_hardware(klass: &str) -> bool`
- [L114](../../rust/export/crates/decoder/src/decoder_policy.rs#L114) `pub fn is_trusted_software_decoder(name: &str) -> bool`
- [L121](../../rust/export/crates/decoder/src/decoder_policy.rs#L121) `pub fn plan_demotions(factories: &[FactoryFacts]) -> DemotionPlan`
- [L143](../../rust/export/crates/decoder/src/decoder_policy.rs#L143) `pub fn require_software_decoder(plan: &DemotionPlan) -> Result<(), DecoderPolicyError>`
- [L166](../../rust/export/crates/decoder/src/decoder_policy.rs#L166) `pub fn hardware_eligible(&self) -> bool`
- [L170](../../rust/export/crates/decoder/src/decoder_policy.rs#L170) `pub fn reason(&self) -> &str`
- [L177](../../rust/export/crates/decoder/src/decoder_policy.rs#L177) `pub fn summary(&self) -> String`
- [L188](../../rust/export/crates/decoder/src/decoder_policy.rs#L188) `pub fn resolve(env_value: Option<&str>, marker_present: bool) -> HwDecodeDecision`
- [L204](../../rust/export/crates/decoder/src/decoder_policy.rs#L204) `fn auto(mode: &str, marker_present: bool) -> HwDecodeDecision`
- [L220](../../rust/export/crates/decoder/src/decoder_policy.rs#L220) `pub fn marker_path(app_data_dir: &Path) -> PathBuf`
- [L225](../../rust/export/crates/decoder/src/decoder_policy.rs#L225) `pub fn parse_marker_pid(path: &Path) -> Option<u32>`
- [L238](../../rust/export/crates/decoder/src/decoder_policy.rs#L238) `pub fn marker_present(path: &Path) -> bool`
- [L243](../../rust/export/crates/decoder/src/decoder_policy.rs#L243) `pub fn resolve_for_session(app_data_dir: &Path) -> (HwDecodeDecision, PathBuf)`
- [L251](../../rust/export/crates/decoder/src/decoder_policy.rs#L251) `pub fn arm_marker(path: &Path) -> bool`
- [L274](../../rust/export/crates/decoder/src/decoder_policy.rs#L274) `pub fn arm_if_eligible(decision: &HwDecodeDecision, path: &Path) -> bool`
- [L281](../../rust/export/crates/decoder/src/decoder_policy.rs#L281) `pub fn clear_marker(path: &Path)`
- [L298](../../rust/export/crates/decoder/src/decoder_policy.rs#L298) `fn factory_decodes_h264(factory: &gstreamer::ElementFactory) -> bool`
- [L316](../../rust/export/crates/decoder/src/decoder_policy.rs#L316) `fn registered_factory_facts() -> Vec<FactoryFacts>`
- [L341](../../rust/export/crates/decoder/src/decoder_policy.rs#L341) `pub fn apply( decision: &HwDecodeDecision, ) -> Result<DecoderPolicyResult, DecoderPolicyError>`
- [L379](../../rust/export/crates/decoder/src/decoder_policy.rs#L379) `fn auto_without_marker_allows_hardware()`
- [L386](../../rust/export/crates/decoder/src/decoder_policy.rs#L386) `fn auto_with_marker_falls_back_to_software()`
- [L394](../../rust/export/crates/decoder/src/decoder_policy.rs#L394) `fn force_sw_overrides_everything()`
- [L401](../../rust/export/crates/decoder/src/decoder_policy.rs#L401) `fn force_hw_requalifies_despite_the_marker()`
- [L408](../../rust/export/crates/decoder/src/decoder_policy.rs#L408) `fn unrecognised_values_behave_like_auto()`
- [L415](../../rust/export/crates/decoder/src/decoder_policy.rs#L415) `fn facts(name: &str, klass: &str, decodes_h264: bool, rank_none: bool) -> FactoryFacts`
- [L428](../../rust/export/crates/decoder/src/decoder_policy.rs#L428) `fn every_hardware_variant_is_demoted_including_device1_and_nvdec()`
- [L466](../../rust/export/crates/decoder/src/decoder_policy.rs#L466) `fn unknown_h264_decoder_is_demoted_even_without_hardware_metadata()`
- [L477](../../rust/export/crates/decoder/src/decoder_policy.rs#L477) `fn fallback_without_software_decoder_is_an_explicit_error()`
- [L490](../../rust/export/crates/decoder/src/decoder_policy.rs#L490) `fn software_decoder_at_rank_none_does_not_count_as_usable()`
- [L498](../../rust/export/crates/decoder/src/decoder_policy.rs#L498) `fn klass_hardware_detection_is_segment_aware()`
- [L505](../../rust/export/crates/decoder/src/decoder_policy.rs#L505) `fn marker_lifecycle_and_corrupt_marker_fails_closed()`

## [rust/export/crates/decoder/src/ffmpeg.rs](../../rust/export/crates/decoder/src/ffmpeg.rs)

- [L83](../../rust/export/crates/decoder/src/ffmpeg.rs#L83) `pub(crate) fn kill_child_tree(child: &mut std::process::Child)`
- [L104](../../rust/export/crates/decoder/src/ffmpeg.rs#L104) `pub(crate) fn run_ffmpeg_bounded( command: &mut StdCommand, timeout: Duration, op: &'static str, path: &Path, cancel: &dyn Fn() -> bool, ) -> Result<std::process::Output>`
- [L200](../../rust/export/crates/decoder/src/ffmpeg.rs#L200) `pub(crate) fn collect_piped_child_output( child: &mut std::process::Child, mut stdout_buf: Vec<u8>, cap: u64, timeout: Duration, cancel: &dyn Fn() -> bool, op: &'static str, path: &Path, ) -> Result<(Vec<u8>, std::process::ExitStatus, String)>`
- [L272](../../rust/export/crates/decoder/src/ffmpeg.rs#L272) `pub fn split_path_entries(raw: &std::ffi::OsStr) -> Vec<PathBuf>`
- [L287](../../rust/export/crates/decoder/src/ffmpeg.rs#L287) `pub fn resolve_tool(env_var: &str, names: &[&str], unix_paths: &[&str]) -> Option<String>`
- [L297](../../rust/export/crates/decoder/src/ffmpeg.rs#L297) `pub fn find_ffmpeg() -> Result<String>`
- [L305](../../rust/export/crates/decoder/src/ffmpeg.rs#L305) `pub fn find_ffprobe() -> Result<String>`
- [L318](../../rust/export/crates/decoder/src/ffmpeg.rs#L318) `fn binary_identity(path: &Path) -> Option<(u64, u128)>`
- [L338](../../rust/export/crates/decoder/src/ffmpeg.rs#L338) `fn cache_entry_matches( line: &str, build: &resolver::PinnedBuild, ffmpeg_identity: (u64, u128), ffprobe_identity: (u64, u128), ) -> bool`
- [L367](../../rust/export/crates/decoder/src/ffmpeg.rs#L367) `fn cached_validation(build: &resolver::PinnedBuild) -> Option<crate::ffmpeg::version::ValidatedBuild>`
- [L389](../../rust/export/crates/decoder/src/ffmpeg.rs#L389) `fn remember_validation( build: &resolver::PinnedBuild, validated: &crate::ffmpeg::version::ValidatedBuild, )`
- [L428](../../rust/export/crates/decoder/src/ffmpeg.rs#L428) `fn validated_runtime() -> Result<&'static crate::ffmpeg::version::ValidatedBuild, FfmpegBuildError>`
- [L452](../../rust/export/crates/decoder/src/ffmpeg.rs#L452) `pub fn capabilities() -> anyhow::Result<std::sync::Arc<FfmpegCapabilities>>`
- [L458](../../rust/export/crates/decoder/src/ffmpeg.rs#L458) `pub(crate) async fn probe_video(path: &Path) -> Result<VideoInfo>`
- [L491](../../rust/export/crates/decoder/src/ffmpeg.rs#L491) `async fn probe_color_metadata_async(path: &Path) -> SourceColorMetadata`
- [L525](../../rust/export/crates/decoder/src/ffmpeg.rs#L525) `fn probe_color_metadata_sync(path: &Path, timeout: Duration) -> SourceColorMetadata`
- [L562](../../rust/export/crates/decoder/src/ffmpeg.rs#L562) `pub(crate) fn parse_ffprobe_color_output(stdout: &str) -> SourceColorMetadata`
- [L604](../../rust/export/crates/decoder/src/ffmpeg.rs#L604) `fn probe_cache() -> &'static std::sync::Mutex<std::collections::HashMap<(std::path::PathBuf, u64, u64), VideoInfo>>`
- [L608](../../rust/export/crates/decoder/src/ffmpeg.rs#L608) `fn probe_cache_key(path: &Path) -> Option<(std::path::PathBuf, u64, u64)>`
- [L622](../../rust/export/crates/decoder/src/ffmpeg.rs#L622) `pub(crate) fn probe_video_sync_with_timeout(path: &Path, timeout: Duration) -> Result<VideoInfo>`
- [L672](../../rust/export/crates/decoder/src/ffmpeg.rs#L672) `pub(crate) fn probe_video_timing( path: &Path, duration_ms: f64, timeout: Duration, ) -> Option<(f64, f64, Option<f64>)>`
- [L718](../../rust/export/crates/decoder/src/ffmpeg.rs#L718) `pub(crate) fn parse_video_info(output: &str) -> Result<VideoInfo>`
- [L809](../../rust/export/crates/decoder/src/ffmpeg.rs#L809) `pub(crate) fn parse_video_codec_fields( line: &str, ) -> (Option<String>, Option<String>, Option<String>)`
- [L877](../../rust/export/crates/decoder/src/ffmpeg.rs#L877) `fn video_info_recognizes_alpha_pixel_formats()`
- [L887](../../rust/export/crates/decoder/src/ffmpeg.rs#L887) `fn parses_h264_high_yuv420p_from_a_real_probe_line()`
- [L900](../../rust/export/crates/decoder/src/ffmpeg.rs#L900) `fn parses_10_bit_hevc_and_leaves_unknown_fields_empty()`
- [L913](../../rust/export/crates/decoder/src/ffmpeg.rs#L913) `fn color_assert( meta: &SourceColorMetadata, range: ner_color::source::Tagged<ner_color::Range>, matrix: ner_color::source::Tagged<ner_color::Matrix>, transfer: ner_color::source::Tagged<ner_color::Transfer>, primaries: ner_color::source::Tagged<ner_color::Primaries>, )`
- [L927](../../rust/export/crates/decoder/src/ffmpeg.rs#L927) `fn parses_rec709_limited_and_full_probe_output()`
- [L954](../../rust/export/crates/decoder/src/ffmpeg.rs#L954) `fn parses_bt601_and_bt2020_hdr_probe_output()`
- [L987](../../rust/export/crates/decoder/src/ffmpeg.rs#L987) `fn parses_unknown_and_partial_probe_output_without_guessing()`
- [L1020](../../rust/export/crates/decoder/src/ffmpeg.rs#L1020) `fn parses_unsupported_colour_names_verbatim()`
- [L1059](../../rust/export/crates/decoder/src/ffmpeg.rs#L1059) `pub(crate) fn decode_info(&self) -> crate::SourceDecodeInfo`
- [L1076](../../rust/export/crates/decoder/src/ffmpeg.rs#L1076) `pub(crate) fn decoded_color(&self, backend: ConversionBackend) -> DecodedColorMetadata`
- [L1102](../../rust/export/crates/decoder/src/ffmpeg.rs#L1102) `fn explicit_hardware_override() -> Option<String>`
- [L1122](../../rust/export/crates/decoder/src/ffmpeg.rs#L1122) `pub(crate) fn decode_policy_for(info: &VideoInfo) -> crate::SourceDecodePolicy`
- [L1135](../../rust/export/crates/decoder/src/ffmpeg.rs#L1135) `pub(crate) fn parse_duration_ms(dur: &str) -> f64`
- [L1151](../../rust/export/crates/decoder/src/ffmpeg.rs#L1151) `pub(crate) fn is_diagnostic_enabled() -> bool`
- [L1155](../../rust/export/crates/decoder/src/ffmpeg.rs#L1155) `pub(crate) fn diag_capture_rgba(data: &[u8], width: u32, height: u32, label: &str, frame_id: &str)`
- [L1207](../../rust/export/crates/decoder/src/ffmpeg.rs#L1207) `fn build() -> resolver::PinnedBuild`
- [L1217](../../rust/export/crates/decoder/src/ffmpeg.rs#L1217) `fn cache_line() -> String`
- [L1233](../../rust/export/crates/decoder/src/ffmpeg.rs#L1233) `fn matches_only_when_paths_sizes_and_mtimes_are_identical()`
- [L1296](../../rust/export/crates/decoder/src/ffmpeg.rs#L1296) `fn wrong_pinned_identity_never_matches()`
- [L1322](../../rust/export/crates/decoder/src/ffmpeg.rs#L1322) `fn info(format: &str, range: &str) -> VideoInfo`
- [L1332](../../rust/export/crates/decoder/src/ffmpeg.rs#L1332) `fn identity_requires_rgb_layout_and_full_range()`

## [rust/export/crates/decoder/src/ffmpeg/capabilities.rs](../../rust/export/crates/decoder/src/ffmpeg/capabilities.rs)

- [L48](../../rust/export/crates/decoder/src/ffmpeg/capabilities.rs#L48) `fn capability_cache() -> &'static RwLock<HashMap<CacheKey, Arc<FfmpegCapabilities>>>`
- [L56](../../rust/export/crates/decoder/src/ffmpeg/capabilities.rs#L56) `pub fn probe_capabilities( build: &ValidatedBuild, ) -> Result<Arc<FfmpegCapabilities>, CapabilityError>`
- [L89](../../rust/export/crates/decoder/src/ffmpeg/capabilities.rs#L89) `pub fn probe_fresh(build: &ValidatedBuild) -> Result<FfmpegCapabilities, CapabilityError>`
- [L94](../../rust/export/crates/decoder/src/ffmpeg/capabilities.rs#L94) `fn probe_inner(build: &ValidatedBuild) -> Result<FfmpegCapabilities, CapabilityError>`
- [L128](../../rust/export/crates/decoder/src/ffmpeg/capabilities.rs#L128) `fn run_list_tool( ffmpeg: &std::path::Path, arg: &[&str], ) -> Result<std::collections::HashSet<String>, CapabilityError>`
- [L174](../../rust/export/crates/decoder/src/ffmpeg/capabilities.rs#L174) `fn default() -> Self`
- [L206](../../rust/export/crates/decoder/src/ffmpeg/capabilities.rs#L206) `fn empty_default_has_no_capabilities()`

## [rust/export/crates/decoder/src/ffmpeg/diagnostics.rs](../../rust/export/crates/decoder/src/ffmpeg/diagnostics.rs)

- [L80](../../rust/export/crates/decoder/src/ffmpeg/diagnostics.rs#L80) `pub fn for_path(op: &'static str, timeout: Duration, path: &Path) -> Self`

## [rust/export/crates/decoder/src/ffmpeg/no_window.rs](../../rust/export/crates/decoder/src/ffmpeg/no_window.rs)

- [L17](../../rust/export/crates/decoder/src/ffmpeg/no_window.rs#L17) `pub(crate) fn no_window(cmd: &mut Command)`
- [L24](../../rust/export/crates/decoder/src/ffmpeg/no_window.rs#L24) `pub(crate) fn no_window(_cmd: &mut Command)`

## [rust/export/crates/decoder/src/ffmpeg/resolver.rs](../../rust/export/crates/decoder/src/ffmpeg/resolver.rs)

- [L48](../../rust/export/crates/decoder/src/ffmpeg/resolver.rs#L48) `pub fn default_pinned_build() -> PinnedBuild`
- [L81](../../rust/export/crates/decoder/src/ffmpeg/resolver.rs#L81) `pub fn pinned_build_dirs(build_dir: &str) -> Vec<PathBuf>`
- [L104](../../rust/export/crates/decoder/src/ffmpeg/resolver.rs#L104) `pub fn validate_pinned_build(build: &PinnedBuild) -> Result<ValidatedBuild, FfmpegBuildError>`
- [L147](../../rust/export/crates/decoder/src/ffmpeg/resolver.rs#L147) `pub fn split_path_entries(raw: &std::ffi::OsStr) -> Vec<PathBuf>`
- [L162](../../rust/export/crates/decoder/src/ffmpeg/resolver.rs#L162) `pub(crate) fn well_known_dirs() -> Vec<PathBuf>`
- [L205](../../rust/export/crates/decoder/src/ffmpeg/resolver.rs#L205) `pub fn resolve_tool( env_var: &str, names: &[&str], unix_paths: &[&str], build_dir: Option<&str>, ) -> Option<String>`
- [L305](../../rust/export/crates/decoder/src/ffmpeg/resolver.rs#L305) `pub fn find_ffmpeg(build_dir: Option<&str>) -> Result<String, std::io::Error>`
- [L316](../../rust/export/crates/decoder/src/ffmpeg/resolver.rs#L316) `pub fn find_ffprobe(build_dir: Option<&str>) -> Result<String, std::io::Error>`
- [L332](../../rust/export/crates/decoder/src/ffmpeg/resolver.rs#L332) `fn default_pinned_build_resolves_real_paths()`
- [L351](../../rust/export/crates/decoder/src/ffmpeg/resolver.rs#L351) `fn default_pinned_build_wrong_dir_is_empty()`
- [L367](../../rust/export/crates/decoder/src/ffmpeg/resolver.rs#L367) `fn pinned_build_dirs_returns_candidates()`

## [rust/export/crates/decoder/src/ffmpeg/version.rs](../../rust/export/crates/decoder/src/ffmpeg/version.rs)

- [L29](../../rust/export/crates/decoder/src/ffmpeg/version.rs#L29) `pub fn parse_version(output: &str) -> Option<String>`
- [L45](../../rust/export/crates/decoder/src/ffmpeg/version.rs#L45) `pub fn run_version(path: &Path) -> Result<String, FfmpegMissing>`
- [L70](../../rust/export/crates/decoder/src/ffmpeg/version.rs#L70) `pub fn validate_build_pair( ffmpeg_path: &Path, ffprobe_path: &Path, ) -> Result<(), FfmpegVersionMismatch>`
- [L92](../../rust/export/crates/decoder/src/ffmpeg/version.rs#L92) `pub fn validate_integrity(path: &Path, expected: &str) -> Result<String, FfmpegIntegrityError>`
- [L109](../../rust/export/crates/decoder/src/ffmpeg/version.rs#L109) `fn sha256_file(path: &Path) -> Result<String, std::io::Error>`

## [rust/export/crates/decoder/src/formats.rs](../../rust/export/crates/decoder/src/formats.rs)

- [L69](../../rust/export/crates/decoder/src/formats.rs#L69) `pub fn as_str(self) -> &'static str`
- [L232](../../rust/export/crates/decoder/src/formats.rs#L232) `pub fn all_extensions() -> Vec<&'static str>`
- [L252](../../rust/export/crates/decoder/src/formats.rs#L252) `pub fn class_for_extension(ext: &str) -> MediaClass`
- [L276](../../rust/export/crates/decoder/src/formats.rs#L276) `pub fn class_for_path(path: &Path) -> MediaClass`
- [L286](../../rust/export/crates/decoder/src/formats.rs#L286) `pub fn is_animated_image_format(ext: &str) -> bool`
- [L297](../../rust/export/crates/decoder/src/formats.rs#L297) `pub fn mime_for_extension(ext: &str) -> &'static str`
- [L407](../../rust/export/crates/decoder/src/formats.rs#L407) `fn normalize_extension(raw: &str) -> String`
- [L426](../../rust/export/crates/decoder/src/formats.rs#L426) `pub fn class_from_magic(header: &[u8]) -> Option<MediaClass>`
- [L442](../../rust/export/crates/decoder/src/formats.rs#L442) `fn ascii_at(bytes: &[u8], offset: usize, len: usize) -> Option<&[u8]>`
- [L451](../../rust/export/crates/decoder/src/formats.rs#L451) `fn starts_with(bytes: &[u8], sig: &[u8]) -> bool`
- [L457](../../rust/export/crates/decoder/src/formats.rs#L457) `fn looks_like_mpeg_ts(bytes: &[u8]) -> bool`
- [L466](../../rust/export/crates/decoder/src/formats.rs#L466) `fn image_from_magic(bytes: &[u8]) -> Option<MediaClass>`
- [L507](../../rust/export/crates/decoder/src/formats.rs#L507) `fn video_from_magic(bytes: &[u8]) -> Option<MediaClass>`
- [L562](../../rust/export/crates/decoder/src/formats.rs#L562) `fn audio_from_magic(bytes: &[u8]) -> Option<MediaClass>`
- [L618](../../rust/export/crates/decoder/src/formats.rs#L618) `fn looks_like_text(bytes: &[u8]) -> bool`
- [L636](../../rust/export/crates/decoder/src/formats.rs#L636) `pub fn class_for_path_or_content(path: &Path) -> (MediaClass, DetectionSource)`
- [L662](../../rust/export/crates/decoder/src/formats.rs#L662) `pub fn as_str(self) -> &'static str`
- [L671](../../rust/export/crates/decoder/src/formats.rs#L671) `fn read_header(path: &Path) -> Option<Vec<u8>>`
- [L689](../../rust/export/crates/decoder/src/formats.rs#L689) `pub fn opens_frame_provider(class: MediaClass) -> bool`
- [L698](../../rust/export/crates/decoder/src/formats.rs#L698) `fn every_extension_in_the_requirement_is_recognised()`
- [L727](../../rust/export/crates/decoder/src/formats.rs#L727) `fn classification_is_case_and_dot_insensitive()`
- [L735](../../rust/export/crates/decoder/src/formats.rs#L735) `fn unknown_extension_is_unknown_not_video()`
- [L742](../../rust/export/crates/decoder/src/formats.rs#L742) `fn magic_bytes_cover_the_hard_containers()`
- [L775](../../rust/export/crates/decoder/src/formats.rs#L775) `fn mpeg_ts_sync_is_detected_at_both_packet_sizes()`
- [L798](../../rust/export/crates/decoder/src/formats.rs#L798) `fn riff_without_a_form_type_still_classifies()`
- [L807](../../rust/export/crates/decoder/src/formats.rs#L807) `fn plain_text_is_text()`
- [L813](../../rust/export/crates/decoder/src/formats.rs#L813) `fn mime_never_invents_a_media_type()`
- [L822](../../rust/export/crates/decoder/src/formats.rs#L822) `fn every_extension_has_a_distinct_slot_in_all_extensions()`

## [rust/export/crates/decoder/src/frame.rs](../../rust/export/crates/decoder/src/frame.rs)

- [L48](../../rust/export/crates/decoder/src/frame.rs#L48) `pub fn video_frame_to_canonical(frame: &VideoFrame) -> Result<CanonicalFrame, FrameError>`
- [L61](../../rust/export/crates/decoder/src/frame.rs#L61) `pub fn video_frame_to_canonical_with_color( frame: &VideoFrame, color: &DecodedColorMetadata, ) -> Result<CanonicalFrame, FrameError>`
- [L69](../../rust/export/crates/decoder/src/frame.rs#L69) `pub fn video_frame_into_canonical_with_color( frame: VideoFrame, color: &DecodedColorMetadata, ) -> Result<CanonicalFrame, FrameError>`
- [L97](../../rust/export/crates/decoder/src/frame.rs#L97) `pub(crate) fn source_rgba8_alpha(pixel_format: Option<&str>) -> AlphaMode`
- [L110](../../rust/export/crates/decoder/src/frame.rs#L110) `pub(crate) fn video_frame_to_canonical_with_alpha( frame: &VideoFrame, color: &DecodedColorMetadata, alpha: AlphaMode, ) -> Result<CanonicalFrame, FrameError>`
- [L119](../../rust/export/crates/decoder/src/frame.rs#L119) `pub(crate) fn video_frame_into_canonical_with_alpha( frame: VideoFrame, color: &DecodedColorMetadata, alpha: AlphaMode, ) -> Result<CanonicalFrame, FrameError>`
- [L134](../../rust/export/crates/decoder/src/frame.rs#L134) `pub fn video_frame_into_canonical_rgba16_with_color( frame: VideoFrame, color: &DecodedColorMetadata, ) -> Result<CanonicalFrame, FrameError>`
- [L161](../../rust/export/crates/decoder/src/frame.rs#L161) `pub(crate) fn unsupported_source_matrix(color: &DecodedColorMetadata) -> Option<&str>`
- [L179](../../rust/export/crates/decoder/src/frame.rs#L179) `pub fn video_frame_for_renderer( frame: VideoFrame, color: &DecodedColorMetadata, ) -> anyhow::Result<VideoFrame>`
- [L220](../../rust/export/crates/decoder/src/frame.rs#L220) `fn bt709_transport_is_converted_to_srgb_for_legacy_renderer()`
- [L233](../../rust/export/crates/decoder/src/frame.rs#L233) `fn video_frame(width: u32, height: u32, data: Vec<u8>, pts_ms: f64) -> VideoFrame`
- [L244](../../rust/export/crates/decoder/src/frame.rs#L244) `fn owned_canonical_bridge_preserves_pixels_metadata_and_allocation()`
- [L257](../../rust/export/crates/decoder/src/frame.rs#L257) `fn renderer_bridge_preserves_compatible_bytes_without_copy()`
- [L269](../../rust/export/crates/decoder/src/frame.rs#L269) `fn renderer_bridge_converts_tagged_primaries_once()`
- [L286](../../rust/export/crates/decoder/src/frame.rs#L286) `fn renderer_bridge_rejects_unsupported_tag_and_bad_layout()`
- [L301](../../rust/export/crates/decoder/src/frame.rs#L301) `fn alpha_mode_uses_source_layout_without_guessing_unknown_formats()`
- [L311](../../rust/export/crates/decoder/src/frame.rs#L311) `fn transport_frame_becomes_canonical_rgba8()`
- [L325](../../rust/export/crates/decoder/src/frame.rs#L325) `fn transport_conversion_rejects_bad_payload()`
- [L336](../../rust/export/crates/decoder/src/frame.rs#L336) `fn release_0_2_integer_16bit_requires_explicit_decoder_boundary()`
- [L369](../../rust/export/crates/decoder/src/frame.rs#L369) `fn transport_frame_converts_to_working_linear()`
- [L377](../../rust/export/crates/decoder/src/frame.rs#L377) `fn canonical_descriptor_carries_propagated_source_colour()`
- [L417](../../rust/export/crates/decoder/src/frame.rs#L417) `fn each_frame_keeps_its_own_colour_record_through_conversions()`
- [L466](../../rust/export/crates/decoder/src/frame.rs#L466) `fn default_bridge_keeps_explicit_srgb_fallback()`

## [rust/export/crates/decoder/src/gstreamer_provider.rs](../../rust/export/crates/decoder/src/gstreamer_provider.rs)

- [L54](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L54) `fn window_queue_capacity(frame_bytes: usize, format: StreamPixelFormat) -> usize`
- [L76](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L76) `pub fn gstreamer_last_diagnostics() -> Option<StreamDiagnostics>`
- [L81](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L81) `fn publish_diagnostics(&self)`
- [L90](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L90) `pub fn gstreamer_init() -> Result<()>`
- [L126](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L126) `pub fn gstreamer_plugins_ready() -> Result<()>`
- [L188](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L188) `fn record_clone(&self, frame: &GstFrameEnvelope, selection: bool, elapsed: Duration)`
- [L202](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L202) `fn record_check(&self, accepted: bool, rejected_clone_bytes: usize)`
- [L213](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L213) `fn report(&self, age: Duration)`
- [L248](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L248) `fn observed_interval_ms(previous_ms: f64, current_ms: f64) -> Option<u64>`
- [L260](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L260) `fn in_loop_range(range: Option<(f64, f64)>, time_ms: f64) -> bool`
- [L276](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L276) `fn is_replay_jump(previous_ms: f64, current_ms: f64) -> bool`
- [L297](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L297) `fn recycle_rank(ended: bool, dead: bool, served: u64, idle: bool) -> Option<u8>`
- [L314](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L314) `fn choose_window_victim(windows: &[(bool, bool, u64, bool)]) -> Option<usize>`
- [L333](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L333) `fn window_covers_request(ended: bool, buffer_empty: bool, covers: bool) -> bool`
- [L356](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L356) `fn still_decide_after_miss( target_ms: f64, frame_duration_ms: f64, first_ms: f64, oldest_ms: Option<f64>, covers: bool, buffered: usize, ended: bool, ) -> StillPollAction`
- [L422](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L422) `fn load(slot: &AtomicU8) -> Self`
- [L432](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L432) `fn store(slot: &AtomicU8, state: Self)`
- [L437](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L437) `fn transition(slot: &AtomicU8, current: Self, next: Self) -> bool`
- [L449](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L449) `fn try_claim_handover(slot: &AtomicU8) -> bool`
- [L503](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L503) `fn clone_held_frame(&self, frame: &GstFrameEnvelope, selection: bool) -> GstFrameEnvelope`
- [L513](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L513) `fn record_held_check(&self, accepted: bool, rejected_clone_bytes: usize)`
- [L519](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L519) `fn new(frame_bytes: usize, first_ms: f64, epoch: u64, pixel_format: StreamPixelFormat, capacity: usize) -> Self`
- [L559](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L559) `fn push(&self, envelope: GstFrameEnvelope) -> bool`
- [L568](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L568) `fn push_tracked(&self, envelope: GstFrameEnvelope, state: Option<&AtomicU8>) -> bool`
- [L610](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L610) `fn take_buffer(&self) -> Vec<u8>`
- [L629](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L629) `fn recycle(&self, data: Vec<u8>)`
- [L647](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L647) `fn stale_age_bound(&self, frame_duration_ms: f64) -> f64`
- [L657](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L657) `fn take_for( &self, consumer: &str, window_epoch: u64, target_ms: f64, frame_duration_ms: f64, // Only non-blocking peeks may repeat the held frame; exact callers // (blocking still/decode) must wait for the frame that is due. allow_reuse: bool, ) -> Option<VideoFrame>`
- [L683](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L683) `fn take_for_leased( &self, consumer: &str, window_epoch: u64, target_ms: f64, frame_duration_ms: f64, allow_reuse: bool, lease: u64, ) -> Option<VideoFrame>`
- [L702](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L702) `fn take_for_inner( &self, consumer: &str, window_epoch: u64, target_ms: f64, frame_duration_ms: f64, allow_reuse: bool, lease: Option<u64>, ) -> Option<VideoFrame>`
- [L839](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L839) `fn oldest_buffered_ms(&self) -> Option<f64>`
- [L849](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L849) `fn take_oldest_owned(&self, window_epoch: u64) -> Option<VideoFrame>`
- [L864](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L864) `fn take_newest_owned(&self, window_epoch: u64) -> Option<VideoFrame>`
- [L879](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L879) `fn covers(&self, target_ms: f64, frame_duration_ms: f64, first_ms: f64) -> bool`
- [L920](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L920) `fn shutdown(&self)`
- [L926](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L926) `fn reset_for_seek(&self, target_ms: f64, epoch: u64)`
- [L966](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L966) `fn output_is_insufficient(have_w: u32, have_h: u32, want_w: u32, want_h: u32) -> bool`
- [L970](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L970) `fn now_unix_ms() -> u64`
- [L1020](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1020) `fn touch_last_served(&self)`
- [L1026](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1026) `fn idle_for_eviction(&self, now_ms: u64) -> bool`
- [L1035](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1035) `fn output_is_insufficient(&self, requested: (u32, u32)) -> bool`
- [L1042](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1042) `fn seek(&self, target_ms: f64, epoch: u64) -> Result<()>`
- [L1066](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1066) `fn close(&self)`
- [L1123](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1123) `fn new(pipeline: &Pipeline) -> Self`
- [L1127](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1127) `fn disarm(mut self)`
- [L1133](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1133) `fn drop(&mut self)`
- [L1148](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1148) `fn wait_for_state(pipeline: &Pipeline, target: State, timeout: Duration) -> Result<()>`
- [L1152](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1152) `fn wait_for_state_cancel(pipeline: &Pipeline, target: State, timeout: Duration, cancel: Option<&AtomicBool>) -> Result<()>`
- [L1176](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1176) `fn acquire_gst_window_guard(essential: bool) -> Result<crate::streaming::types::GlobalWindowGuard>`
- [L1204](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1204) `fn check_still_cancel(cancel: Option<&AtomicBool>) -> Result<()>`
- [L1211](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1211) `fn build_window( path: &Path, width: u32, height: u32, start_ms: f64, consumer: &str, epoch: u64, fps: f64, format: StreamPixelFormat, essential: bool, diagnostics: Option<&crate::DecodeTimeline>, cancel: Option<&AtomicBool>, ) -> Result<GstWindow>`
- [L1256](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1256) `fn build_window_path( path: &Path, width: u32, height: u32, start_ms: f64, consumer: &str, epoch: u64, use_gpu: bool, fps: f64, format: StreamPixelFormat, window_guard: crate::streaming::types::GlobalWindowGuard, diagnostics: Option<&crate::DecodeTimeline>, cancel: Option<&AtomicBool>, ) -> Result<GstWindow>`
- [L1542](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1542) `fn preview_reader_loop( pipeline: Pipeline, sink: AppSink, queue: Arc<WindowQueue>, shutdown: Arc<AtomicBool>, dead: Arc<AtomicBool>, ended: Arc<AtomicBool>, error: Arc<Mutex<String>>, window_epoch: Arc<AtomicU64>, consumer: Arc<Mutex<String>>, reader_state: Arc<AtomicU8>, counters: ReaderCounters, resume: Arc<(Mutex<()>, Condvar)>, requested: (u32, u32), fps: f64, )`
- [L1910](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1910) `pub fn open_blocking_with_timeout(path: &Path, timeout: Duration) -> Result<Self>`
- [L1963](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1963) `fn frame_duration_ms(&self) -> f64`
- [L1971](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1971) `fn preview_dims(&self) -> (u32, u32)`
- [L1979](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1979) `fn preview_format(&self) -> StreamPixelFormat`
- [L1990](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L1990) `fn preview_dims_still(&self) -> (u32, u32)`
- [L2001](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2001) `fn current_source_identity(&self) -> crate::media_identity::MediaContentId`
- [L2013](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2013) `fn memo_key(&self, time_ms: f64) -> (crate::media_identity::MediaContentId, i64)`
- [L2017](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2017) `fn still_memo_get(&self, time_ms: f64) -> Option<VideoFrame>`
- [L2024](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2024) `fn still_memo_retained_bytes(&self) -> usize`
- [L2033](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2033) `fn still_memoize(&self, time_ms: f64, frame: &VideoFrame)`
- [L2056](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2056) `fn clear_still_memo(&self)`
- [L2064](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2064) `fn frame_index_ms(&self, time_ms: f64) -> i64`
- [L2073](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2073) `fn live_memo_key(&self, time_ms: f64) -> (crate::media_identity::MediaContentId, i64)`
- [L2077](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2077) `fn memo_get(&self, time_ms: f64) -> Option<VideoFrame>`
- [L2088](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2088) `fn clear_memo(&self)`
- [L2106](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2106) `fn peek_should_memoize(&self, time_ms: f64) -> bool`
- [L2125](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2125) `fn memoize(&self, time_ms: f64, frame: &VideoFrame)`
- [L2150](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2150) `fn cancel_requested(&self) -> bool`
- [L2162](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2162) `fn window_for(&self, consumer: &str) -> Option<(Arc<GstWindow>, u64)>`
- [L2182](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2182) `fn reposition(&self, consumer: &str, target_ms: f64) -> Result<()>`
- [L2440](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2440) `fn ensure_window(&self, consumer: &str, target_ms: f64) -> Result<()>`
- [L2505](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2505) `fn canonical_frame_with_cancel( &self, time_ms: f64, cancel: Arc<AtomicBool>, ) -> Result<ner_color::frame::CanonicalFrame>`
- [L2548](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2548) `fn ensure_still_window( &self, target_ms: f64, force_reposition: bool, timeline: &crate::DecodeTimeline, cancel: &AtomicBool, ) -> Result<(Arc<GstWindow>, u64)>`
- [L2678](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2678) `fn dimensions(&self) -> (u32, u32)`
- [L2684](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2684) `fn set_decode_config(&self, config: PreviewDecodeConfig)`
- [L2704](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2704) `fn decode_config(&self) -> PreviewDecodeConfig`
- [L2708](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2708) `fn set_loop_range(&self, range: Option<(f64, f64)>)`
- [L2725](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2725) `fn duration_ms(&self) -> f64`
- [L2729](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2729) `fn fps(&self) -> f64`
- [L2733](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2733) `fn rgba8_alpha_mode(&self) -> ner_color::frame::AlphaMode`
- [L2735](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2735) `fn decoded_color(&self) -> DecodedColorMetadata`
- [L2743](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2743) `fn canonical_source_bits(&self) -> Option<u8>`
- [L2756](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2756) `fn get_canonical_frame( &self, time_ms: f64, ) -> Result<ner_color::frame::CanonicalFrame>`
- [L2765](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2765) `fn get_canonical_frame_cancellable( &self, time_ms: f64, cancel: Arc<AtomicBool>, ) -> Result<ner_color::frame::CanonicalFrame>`
- [L2773](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2773) `fn get_frame(&self, time_ms: f64) -> Result<VideoFrame>`
- [L2813](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2813) `fn try_get_frame(&self, time_ms: f64) -> Option<VideoFrame>`
- [L2817](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2817) `fn try_get_frame_for(&self, consumer: &str, time_ms: f64) -> Option<VideoFrame>`
- [L2866](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2866) `fn prime_for(&self, time_ms: f64)`
- [L2870](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2870) `fn prime_for_consumer(&self, consumer: &str, time_ms: f64)`
- [L2884](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2884) `fn frame_context(&self) -> Option<u64>`
- [L2888](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2888) `fn note_frame_index(&self, frame_index: u64)`
- [L2892](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2892) `fn note_live_tick(&self, tick: u64)`
- [L2896](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2896) `fn set_cancel_flag(&self, cancel: Option<Arc<AtomicBool>>)`
- [L2900](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2900) `fn stall_summary(&self) -> Option<DecodeStallSummary>`
- [L2907](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2907) `fn stream_diagnostics(&self) -> Option<StreamDiagnostics>`
- [L2999](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L2999) `fn decode_still_for( &self, _consumer: &str, source_ms: f64, cancel: Arc<AtomicBool>, timeline: Arc<crate::DecodeTimeline>, timeout: Duration, ) -> Result<VideoFrame>`
- [L3128](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3128) `fn set_still_decode_config(&self, config: PreviewDecodeConfig)`
- [L3140](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3140) `fn try_get_canonical_frame_for( &self, consumer: &str, time_ms: f64, ) -> Result<crate::CanonicalFetch>`
- [L3172](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3172) `fn drop(&mut self)`
- [L3189](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3189) `fn repeated_still_cancellation_then_success()`
- [L3215](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3215) `fn still_cancellation_checkpoint_preserves_typed_error()`
- [L3226](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3226) `fn envelope(consumer: &str, window_epoch: u64, segment: u64, source_ms: f64) -> GstFrameEnvelope`
- [L3243](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3243) `fn held_clone_diagnostics_skip_rejected_payloads()`
- [L3264](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3264) `fn held_reuse_preserves_owned_pixels_and_rejects_wrong_epochs()`
- [L3281](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3281) `fn held_replacement_cannot_swap_payload_after_eligibility_check()`
- [L3303](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3303) `fn window_queue_capacity_is_byte_bounded_for_16bit_only()`
- [L3315](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3315) `fn still_decide_covers_all_timestamp_cases()`
- [L3376](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3376) `fn still_queue_take_oldest_and_newest_are_epoch_scoped()`
- [L3395](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3395) `fn a_fitted_non_sixteen_by_nine_output_does_not_rebuild_forever()`
- [L3426](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3426) `fn an_upscale_of_fitted_output_triggers_one_reconfiguration()`
- [L3441](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3441) `fn a_placeholder_geometry_is_replaced_by_the_real_transport_size()`
- [L3452](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3452) `fn a_governor_step_never_rebuilds_the_pipeline()`
- [L3465](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3465) `fn an_upscale_request_rebuilds_even_when_it_is_less_than_two_times()`
- [L3477](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3477) `fn a_downscale_or_equal_request_keeps_the_larger_window()`
- [L3485](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3485) `fn a_mixed_request_is_judged_per_axis()`
- [L3494](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3494) `fn observed_interval_is_milliseconds_and_ignores_seek_gaps()`
- [L3504](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3504) `fn stale_age_bound_is_a_full_frame_interval()`
- [L3516](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3516) `fn replay_jump_detects_replays_not_consumer_jitter()`
- [L3526](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3526) `fn loop_range_retention_is_half_open_and_ignores_unarmed_ranges()`
- [L3554](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3554) `fn take_for_serves_the_covering_frame_just_before_a_boundary()`
- [L3567](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3567) `fn take_for_serves_the_newest_due_frame_and_never_a_future_one()`
- [L3587](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3587) `fn take_for_serves_the_newest_frame_when_the_producer_runs_late()`
- [L3608](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3608) `fn take_for_still_holds_when_only_future_frames_are_queued()`
- [L3616](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3616) `fn held_frame_is_reused_only_for_peeks_and_cleared_on_seek()`
- [L3637](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3637) `fn take_for_rejects_frames_from_a_stale_segment_epoch()`
- [L3653](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3653) `fn covers_rejects_a_backwards_jump_beyond_one_frame()`
- [L3664](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3664) `fn covers_rejects_when_the_buffered_window_is_ahead_of_the_target()`
- [L3686](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3686) `fn covers_keeps_a_decoding_ahead_window_after_a_serve()`
- [L3714](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3714) `fn covers_rejects_a_request_far_ahead_of_the_window()`
- [L3724](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3724) `fn covers_keeps_an_empty_or_just_seeked_window_covered()`
- [L3740](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3740) `fn capacity_recycles_an_ended_window_before_a_never_served_one()`
- [L3748](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3748) `fn capacity_recycles_a_never_served_window_before_a_serving_one()`
- [L3754](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3754) `fn capacity_defers_when_every_window_is_live_and_has_served()`
- [L3764](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3764) `fn capacity_recycles_an_idle_served_window_before_deferring()`
- [L3778](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3778) `fn capacity_recycles_a_dead_window_first_and_is_deterministic()`
- [L3792](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3792) `fn an_ended_empty_window_is_never_covering()`
- [L3815](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3815) `fn handover_is_claimed_only_from_a_parked_reader()`
- [L3836](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3836) `fn a_full_queue_publishes_blocked_not_parked()`
- [L3867](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3867) `fn a_stale_lease_cannot_take_or_purge_after_a_handover()`
- [L3900](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3900) `fn take_for_serves_frames_to_every_alias_key_of_the_cursor()`
- [L3924](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3924) `fn diagnostic_plugin_registry_init_timing()`
- [L3969](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L3969) `fn diagnostic_sustained_preview_throughput()`
- [L4045](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4045) `fn unopened_provider(path: PathBuf) -> GStreamerVideoProvider`
- [L4093](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4093) `fn frame(capacity: usize) -> VideoFrame`
- [L4106](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4106) `fn stored_sum(p: &GStreamerVideoProvider) -> usize`
- [L4115](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4115) `fn serial_lock() -> std::sync::MutexGuard<'static, ()>`
- [L4123](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4123) `fn empty_still_memo_accounts_zero()`
- [L4130](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4130) `fn single_still_memoize_accounts_stored_allocation()`
- [L4139](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4139) `fn multiple_entries_sum_exactly()`
- [L4149](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4149) `fn replacement_is_counted_once()`
- [L4164](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4164) `fn budget_refusal_leaves_accounting_intact()`
- [L4175](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4175) `fn clear_releases_accounting()`
- [L4186](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4186) `fn source_identity_change_invalidates_and_releases()`
- [L4206](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4206) `fn still_geometry_change_invalidates_and_releases()`
- [L4216](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4216) `fn accounting_drops_with_the_provider()`
- [L4229](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4229) `fn lookup_returns_a_deep_clone_not_a_shared_allocation()`
- [L4240](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4240) `fn admission_rejection_preserves_existing()`
- [L4253](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4253) `fn concurrent_memoize_and_lookup_reconcile()`
- [L4274](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4274) `fn late_live_frame_cannot_poison_exact_request_memo()`
- [L4292](../../rust/export/crates/decoder/src/gstreamer_provider.rs#L4292) `fn live_and_still_memos_do_not_double_count()`

## [rust/export/crates/decoder/src/image_provider.rs](../../rust/export/crates/decoder/src/image_provider.rs)

- [L22](../../rust/export/crates/decoder/src/image_provider.rs#L22) `pub fn open(path: &Path) -> Result<Self>`
- [L95](../../rust/export/crates/decoder/src/image_provider.rs#L95) `fn canonical_image_samples( image: &image::DynamicImage, depth: u8, ) -> Result<Option<ner_color::frame::CanonicalFrame>>`
- [L114](../../rust/export/crates/decoder/src/image_provider.rs#L114) `fn load_with_image_crate(path: &Path) -> Result<image::DynamicImage>`
- [L132](../../rust/export/crates/decoder/src/image_provider.rs#L132) `fn load_with_ffmpeg(path: &Path) -> Result<image::DynamicImage>`
- [L216](../../rust/export/crates/decoder/src/image_provider.rs#L216) `fn probe_image_dimensions(path: &Path) -> Result<(u32, u32)>`
- [L273](../../rust/export/crates/decoder/src/image_provider.rs#L273) `fn detect_image_format(path: &Path) -> Option<image::ImageFormat>`
- [L298](../../rust/export/crates/decoder/src/image_provider.rs#L298) `fn dimensions(&self) -> (u32, u32)`
- [L301](../../rust/export/crates/decoder/src/image_provider.rs#L301) `fn get_frame(&self, _time_ms: f64) -> Result<VideoFrame>`
- [L304](../../rust/export/crates/decoder/src/image_provider.rs#L304) `fn canonical_source_bits(&self) -> Option<u8>`
- [L307](../../rust/export/crates/decoder/src/image_provider.rs#L307) `fn get_canonical_frame(&self, _time_ms: f64) -> Result<ner_color::frame::CanonicalFrame>`
- [L315](../../rust/export/crates/decoder/src/image_provider.rs#L315) `fn try_get_canonical_frame_for(&self, _consumer: &str, time_ms: f64) -> Result<CanonicalFetch>`
- [L323](../../rust/export/crates/decoder/src/image_provider.rs#L323) `fn decoded_color(&self) -> DecodedColorMetadata`
- [L330](../../rust/export/crates/decoder/src/image_provider.rs#L330) `fn try_get_frame(&self, _time_ms: f64) -> Option<VideoFrame>`
- [L335](../../rust/export/crates/decoder/src/image_provider.rs#L335) `fn prime_for(&self, _time_ms: f64)`
- [L343](../../rust/export/crates/decoder/src/image_provider.rs#L343) `fn png8_preserves_straight_alpha_in_working_frame()`
- [L365](../../rust/export/crates/decoder/src/image_provider.rs#L365) `fn png16_preserves_integer_samples_and_alpha()`
- [L383](../../rust/export/crates/decoder/src/image_provider.rs#L383) `fn float_samples_retain_extended_values()`

## [rust/export/crates/decoder/src/media_identity.rs](../../rust/export/crates/decoder/src/media_identity.rs)

- [L47](../../rust/export/crates/decoder/src/media_identity.rs#L47) `pub fn short_hex(&self) -> String`
- [L61](../../rust/export/crates/decoder/src/media_identity.rs#L61) `pub fn open(path: &Path) -> Self`
- [L68](../../rust/export/crates/decoder/src/media_identity.rs#L68) `pub fn refresh(&mut self, path: &Path) -> bool`
- [L81](../../rust/export/crates/decoder/src/media_identity.rs#L81) `pub fn file_stat(path: &Path) -> (u64, u64)`
- [L100](../../rust/export/crates/decoder/src/media_identity.rs#L100) `fn identity_cache() -> &'static Mutex<HashMap<PathBuf, CachedIdentity>>`
- [L106](../../rust/export/crates/decoder/src/media_identity.rs#L106) `fn content_id_for(path: &Path, stat: (u64, u64)) -> MediaContentId`
- [L127](../../rust/export/crates/decoder/src/media_identity.rs#L127) `fn hash_file(path: &Path) -> Option<MediaContentId>`
- [L152](../../rust/export/crates/decoder/src/media_identity.rs#L152) `fn unverified_id(stat: (u64, u64)) -> MediaContentId`
- [L165](../../rust/export/crates/decoder/src/media_identity.rs#L165) `fn temp_file(name: &str, bytes: &[u8]) -> PathBuf`
- [L180](../../rust/export/crates/decoder/src/media_identity.rs#L180) `fn bytes(len: usize, seed: u8) -> Vec<u8>`
- [L186](../../rust/export/crates/decoder/src/media_identity.rs#L186) `fn id_of(path: &Path) -> MediaContentId`
- [L191](../../rust/export/crates/decoder/src/media_identity.rs#L191) `fn identical_content_at_different_paths_has_one_identity()`
- [L201](../../rust/export/crates/decoder/src/media_identity.rs#L201) `fn same_size_modification_anywhere_changes_the_identity()`
- [L221](../../rust/export/crates/decoder/src/media_identity.rs#L221) `fn unchanged_content_keeps_a_stable_identity()`
- [L232](../../rust/export/crates/decoder/src/media_identity.rs#L232) `fn a_stat_change_refreshes_the_identity()`

## [rust/export/crates/decoder/src/prefetch.rs](../../rust/export/crates/decoder/src/prefetch.rs)

- [L28](../../rust/export/crates/decoder/src/prefetch.rs#L28) `pub fn new(provider: Arc<dyn FrameProvider>, prefetch_size: usize) -> Self`
- [L43](../../rust/export/crates/decoder/src/prefetch.rs#L43) `pub fn start_prefetch(&self, start_time_ms: f64)`
- [L98](../../rust/export/crates/decoder/src/prefetch.rs#L98) `pub fn get_prefetched(&self, time_ms: f64) -> Option<VideoFrame>`
- [L114](../../rust/export/crates/decoder/src/prefetch.rs#L114) `pub fn get_frame(&self, time_ms: f64) -> Result<VideoFrame>`
- [L125](../../rust/export/crates/decoder/src/prefetch.rs#L125) `pub fn clear(&self)`
- [L131](../../rust/export/crates/decoder/src/prefetch.rs#L131) `pub fn len(&self) -> usize`
- [L137](../../rust/export/crates/decoder/src/prefetch.rs#L137) `pub fn is_empty(&self) -> bool`
- [L143](../../rust/export/crates/decoder/src/prefetch.rs#L143) `pub fn set_enabled(&mut self, enabled: bool)`
- [L151](../../rust/export/crates/decoder/src/prefetch.rs#L151) `pub fn is_enabled(&self) -> bool`
- [L162](../../rust/export/crates/decoder/src/prefetch.rs#L162) `pub fn new(provider: Arc<dyn FrameProvider>, prefetch_size: usize) -> Self`
- [L168](../../rust/export/crates/decoder/src/prefetch.rs#L168) `pub fn start_prefetch(&self, start_time_ms: f64)`
- [L174](../../rust/export/crates/decoder/src/prefetch.rs#L174) `fn dimensions(&self) -> (u32, u32)`
- [L178](../../rust/export/crates/decoder/src/prefetch.rs#L178) `fn get_frame(&self, time_ms: f64) -> Result<VideoFrame>`
- [L182](../../rust/export/crates/decoder/src/prefetch.rs#L182) `fn duration_ms(&self) -> f64`
- [L186](../../rust/export/crates/decoder/src/prefetch.rs#L186) `fn fps(&self) -> f64`
- [L190](../../rust/export/crates/decoder/src/prefetch.rs#L190) `fn decoded_color(&self) -> DecodedColorMetadata`
- [L199](../../rust/export/crates/decoder/src/prefetch.rs#L199) `fn canonical_source_bits(&self) -> Option<u8>`
- [L203](../../rust/export/crates/decoder/src/prefetch.rs#L203) `fn get_canonical_frame( &self, time_ms: f64, ) -> Result<ner_color::frame::CanonicalFrame>`
- [L210](../../rust/export/crates/decoder/src/prefetch.rs#L210) `fn try_get_canonical_frame_for( &self, consumer: &str, time_ms: f64, ) -> Result<crate::CanonicalFetch>`
- [L218](../../rust/export/crates/decoder/src/prefetch.rs#L218) `fn set_still_decode_config(&self, config: crate::PreviewDecodeConfig)`
- [L235](../../rust/export/crates/decoder/src/prefetch.rs#L235) `fn new() -> Self`
- [L245](../../rust/export/crates/decoder/src/prefetch.rs#L245) `fn dimensions(&self) -> (u32, u32)`
- [L249](../../rust/export/crates/decoder/src/prefetch.rs#L249) `fn get_frame(&self, time_ms: f64) -> Result<VideoFrame>`
- [L259](../../rust/export/crates/decoder/src/prefetch.rs#L259) `fn duration_ms(&self) -> f64`
- [L263](../../rust/export/crates/decoder/src/prefetch.rs#L263) `fn fps(&self) -> f64`
- [L269](../../rust/export/crates/decoder/src/prefetch.rs#L269) `fn test_prefetch_buffer_creation()`
- [L277](../../rust/export/crates/decoder/src/prefetch.rs#L277) `fn test_prefetch_provider_creation()`

## [rust/export/crates/decoder/src/still_decode.rs](../../rust/export/crates/decoder/src/still_decode.rs)

- [L48](../../rust/export/crates/decoder/src/still_decode.rs#L48) `pub fn decode_still_once(spec: PrivateStillSpec) -> Result<crate::VideoFrame>`
- [L75](../../rust/export/crates/decoder/src/still_decode.rs#L75) `pub fn probe_and_decode_still_once( path: &Path, source_ms: f64, cancel: Arc<AtomicBool>, timeline: Arc<DecodeTimeline>, timeout: Duration, ) -> Result<crate::VideoFrame>`

## [rust/export/crates/decoder/src/still_timeline.rs](../../rust/export/crates/decoder/src/still_timeline.rs)

- [L14](../../rust/export/crates/decoder/src/still_timeline.rs#L14) `fn now_us() -> u64`
- [L41](../../rust/export/crates/decoder/src/still_timeline.rs#L41) `pub fn diagnostics_enabled(&self) -> bool`
- [L45](../../rust/export/crates/decoder/src/still_timeline.rs#L45) `pub fn with_diagnostics() -> Self`
- [L49](../../rust/export/crates/decoder/src/still_timeline.rs#L49) `pub fn mark(&self, stage: &'static str, detail: impl FnOnce() -> Option<String>)`
- [L62](../../rust/export/crates/decoder/src/still_timeline.rs#L62) `pub fn diagnostic_stages(&self) -> Vec<DecodeStage>`
- [L66](../../rust/export/crates/decoder/src/still_timeline.rs#L66) `pub fn cancel_observed_us(&self) -> u64`
- [L69](../../rust/export/crates/decoder/src/still_timeline.rs#L69) `pub fn child_terminated_us(&self) -> u64`
- [L72](../../rust/export/crates/decoder/src/still_timeline.rs#L72) `pub fn child_reaped_us(&self) -> u64`
- [L88](../../rust/export/crates/decoder/src/still_timeline.rs#L88) `fn drop(&mut self)`
- [L97](../../rust/export/crates/decoder/src/still_timeline.rs#L97) `pub fn install_timeline(timeline: Arc<DecodeTimeline>) -> TimelineScope`
- [L109](../../rust/export/crates/decoder/src/still_timeline.rs#L109) `pub(crate) fn note_cancel_observed()`
- [L118](../../rust/export/crates/decoder/src/still_timeline.rs#L118) `pub(crate) fn note_child_killed_and_reaped()`
- [L133](../../rust/export/crates/decoder/src/still_timeline.rs#L133) `fn diagnostic_stages_are_opt_in_and_bounded()`
- [L146](../../rust/export/crates/decoder/src/still_timeline.rs#L146) `fn timeline_scope_records_cancel_and_reap_without_leaking()`

## [rust/export/crates/decoder/src/streaming/canonical.rs](../../rust/export/crates/decoder/src/streaming/canonical.rs)

- [L27](../../rust/export/crates/decoder/src/streaming/canonical.rs#L27) `pub(crate) fn canonical_stream_frame(&self, target_ms: f64) -> Result<VideoFrame>`
- [L31](../../rust/export/crates/decoder/src/streaming/canonical.rs#L31) `pub(crate) fn canonical_stream_frame_with_format( &self, target_ms: f64, format: StreamPixelFormat, ) -> Result<VideoFrame>`
- [L108](../../rust/export/crates/decoder/src/streaming/canonical.rs#L108) `fn await_timed_canonical_frame( &self, shared: &Shared, target_ms: f64, deadline: std::time::Instant, mut candidate: Option<VideoFrame>, ) -> Result<VideoFrame>`
- [L145](../../rust/export/crates/decoder/src/streaming/canonical.rs#L145) `fn hold_canonical_frame(target_ms: f64, frame: &VideoFrame) -> Option<CanonicalHeld>`
- [L164](../../rust/export/crates/decoder/src/streaming/canonical.rs#L164) `pub(crate) fn await_canonical_frame( shared: &std::sync::Arc<Shared>, target_ms: f64, fd: f64, deadline: std::time::Instant, cancelled: &dyn Fn() -> bool, on_park: &dyn Fn(), ) -> Result<VideoFrame>`
- [L205](../../rust/export/crates/decoder/src/streaming/canonical.rs#L205) `fn take_canonical_frame( shared: &std::sync::Arc<Shared>, target_ms: f64, fd: f64, ) -> Option<VideoFrame>`
- [L245](../../rust/export/crates/decoder/src/streaming/canonical.rs#L245) `pub fn canonical_stream_capacity_bytes(&self) -> usize`
- [L258](../../rust/export/crates/decoder/src/streaming/canonical.rs#L258) `fn tagged_yuv_depth_range_and_hdr_match_matrix_reference()`
- [L261](../../rust/export/crates/decoder/src/streaming/canonical.rs#L261) `fn drop(&mut self)`
- [L317](../../rust/export/crates/decoder/src/streaming/canonical.rs#L317) `fn nonzero_container_start_uses_relative_presentation_clock()`
- [L325](../../rust/export/crates/decoder/src/streaming/canonical.rs#L325) `fn drop(&mut self)`
- [L344](../../rust/export/crates/decoder/src/streaming/canonical.rs#L344) `fn variable_intervals_select_source_pts_on_seeks_and_repeated_requests()`
- [L350](../../rust/export/crates/decoder/src/streaming/canonical.rs#L350) `fn drop(&mut self)`
- [L396](../../rust/export/crates/decoder/src/streaming/canonical.rs#L396) `fn canonical_repeated_and_backward_requests_match_fresh_decode()`
- [L404](../../rust/export/crates/decoder/src/streaming/canonical.rs#L404) `fn drop(&mut self)`
- [L439](../../rust/export/crates/decoder/src/streaming/canonical.rs#L439) `fn held_canonical_response_preserves_request_and_accounts_bytes()`

## [rust/export/crates/decoder/src/streaming/lag.rs](../../rust/export/crates/decoder/src/streaming/lag.rs)

- [L26](../../rust/export/crates/decoder/src/streaming/lag.rs#L26) `pub(crate) fn reanchor_cooldown_ok(&self) -> bool`
- [L33](../../rust/export/crates/decoder/src/streaming/lag.rs#L33) `pub(crate) fn note_reanchor(&self)`
- [L40](../../rust/export/crates/decoder/src/streaming/lag.rs#L40) `pub(crate) fn reanchor_lagging_window( &self, time_ms: f64, frame_duration_ms: f64, consumer: &str, tick: u64, ) -> bool`
- [L100](../../rust/export/crates/decoder/src/streaming/lag.rs#L100) `pub(crate) fn note_lag(&self, target_ms: f64, frame_duration_ms: f64)`
- [L110](../../rust/export/crates/decoder/src/streaming/lag.rs#L110) `pub(crate) fn take_reanchor(&self) -> Option<f64>`

## [rust/export/crates/decoder/src/streaming/process.rs](../../rust/export/crates/decoder/src/streaming/process.rs)

- [L33](../../rust/export/crates/decoder/src/streaming/process.rs#L33) `pub fn register_child_containment_hook(hook: Option<ChildContainmentHook>)`
- [L40](../../rust/export/crates/decoder/src/streaming/process.rs#L40) `pub fn child_containment_registered() -> bool`
- [L60](../../rust/export/crates/decoder/src/streaming/process.rs#L60) `pub fn contain_child_process(pid: u32) -> ContainmentOutcome`
- [L90](../../rust/export/crates/decoder/src/streaming/process.rs#L90) `pub(crate) fn cancel_requested(&self) -> bool`
- [L103](../../rust/export/crates/decoder/src/streaming/process.rs#L103) `pub(crate) fn park_stream(&self)`
- [L136](../../rust/export/crates/decoder/src/streaming/process.rs#L136) `pub(crate) fn spawn_stream( &self, seek_ms: f64, consumer: &str, cause: ner_protocol::perf::RespawnCause, ) -> Result<Stream>`
- [L159](../../rust/export/crates/decoder/src/streaming/process.rs#L159) `pub(crate) fn spawn_canonical_stream(&self, seek_ms: f64) -> Result<Stream>`
- [L163](../../rust/export/crates/decoder/src/streaming/process.rs#L163) `pub(crate) fn spawn_timed_canonical_stream( &self, seek_ms: f64, format: StreamPixelFormat, ) -> Result<Stream>`
- [L183](../../rust/export/crates/decoder/src/streaming/process.rs#L183) `pub(crate) fn canonical_dimensions(&self, format: StreamPixelFormat) -> (u32, u32)`
- [L192](../../rust/export/crates/decoder/src/streaming/process.rs#L192) `fn spawn_stream_inner( &self, seek_ms: f64, consumer: &str, cause: ner_protocol::perf::RespawnCause, format: StreamPixelFormat, (stream_w, stream_h): (u32, u32), max_buffered_frames: usize, global_admission: GlobalAdmission, ) -> Result<Stream>`
- [L448](../../rust/export/crates/decoder/src/streaming/process.rs#L448) `pub(crate) fn kill_stream(stream: &mut Stream)`
- [L479](../../rust/export/crates/decoder/src/streaming/process.rs#L479) `pub(crate) fn single_frame_fallback(&self, target_ms: f64) -> Result<VideoFrame>`
- [L548](../../rust/export/crates/decoder/src/streaming/process.rs#L548) `pub(crate) fn reader_loop( mut stdout: ChildStdout, shared: Arc<Shared>, frame_bytes: usize, max_buffered_frames: usize, pts_receiver: Option<std::sync::mpsc::Receiver<f64>>, )`
- [L650](../../rust/export/crates/decoder/src/streaming/process.rs#L650) `fn streaming_policy_cpu_threads_are_bounded()`

## [rust/export/crates/decoder/src/streaming/provider.rs](../../rust/export/crates/decoder/src/streaming/provider.rs)

- [L24](../../rust/export/crates/decoder/src/streaming/provider.rs#L24) `pub fn open_blocking(path: &Path) -> Result<Self>`
- [L36](../../rust/export/crates/decoder/src/streaming/provider.rs#L36) `pub fn open_blocking_with_timeout(path: &Path, timeout: Duration) -> Result<Self>`
- [L98](../../rust/export/crates/decoder/src/streaming/provider.rs#L98) `pub fn take_stream_op_records(&self) -> Vec<StreamOpRecord>`
- [L105](../../rust/export/crates/decoder/src/streaming/provider.rs#L105) `pub(crate) fn remember_frame(&self, frame_idx: i64, frame: &VideoFrame)`
- [L113](../../rust/export/crates/decoder/src/streaming/provider.rs#L113) `pub fn stall_summary(&self) -> crate::DecodeStallSummary`
- [L119](../../rust/export/crates/decoder/src/streaming/provider.rs#L119) `pub(crate) fn push_op_record(&self, rec: StreamOpRecord)`
- [L160](../../rust/export/crates/decoder/src/streaming/provider.rs#L160) `pub(crate) fn still_decode_config_or_live(&self) -> crate::PreviewDecodeConfig`
- [L169](../../rust/export/crates/decoder/src/streaming/provider.rs#L169) `pub fn stream_restarts(&self) -> u64`
- [L175](../../rust/export/crates/decoder/src/streaming/provider.rs#L175) `pub fn hw_demoted(&self) -> bool`
- [L180](../../rust/export/crates/decoder/src/streaming/provider.rs#L180) `pub fn hw_demotions(&self) -> u64`
- [L185](../../rust/export/crates/decoder/src/streaming/provider.rs#L185) `pub fn last_miss_reason(&self) -> String`
- [L193](../../rust/export/crates/decoder/src/streaming/provider.rs#L193) `pub(crate) fn note_miss_reason(&self, reason: &str)`
- [L205](../../rust/export/crates/decoder/src/streaming/provider.rs#L205) `fn dimensions(&self) -> (u32, u32)`
- [L209](../../rust/export/crates/decoder/src/streaming/provider.rs#L209) `fn set_decode_config(&self, config: crate::PreviewDecodeConfig)`
- [L213](../../rust/export/crates/decoder/src/streaming/provider.rs#L213) `fn decode_config(&self) -> crate::PreviewDecodeConfig`
- [L217](../../rust/export/crates/decoder/src/streaming/provider.rs#L217) `fn set_still_decode_config(&self, config: crate::PreviewDecodeConfig)`
- [L221](../../rust/export/crates/decoder/src/streaming/provider.rs#L221) `fn set_sequential_fetch(&self, enabled: bool)`
- [L225](../../rust/export/crates/decoder/src/streaming/provider.rs#L225) `fn duration_ms(&self) -> f64`
- [L229](../../rust/export/crates/decoder/src/streaming/provider.rs#L229) `fn fps(&self) -> f64`
- [L233](../../rust/export/crates/decoder/src/streaming/provider.rs#L233) `fn rgba8_alpha_mode(&self) -> ner_color::frame::AlphaMode`
- [L235](../../rust/export/crates/decoder/src/streaming/provider.rs#L235) `fn decoded_color(&self) -> ner_color::source::DecodedColorMetadata`
- [L239](../../rust/export/crates/decoder/src/streaming/provider.rs#L239) `fn canonical_source_bits(&self) -> Option<u8>`
- [L247](../../rust/export/crates/decoder/src/streaming/provider.rs#L247) `fn get_canonical_frame(&self, time_ms: f64) -> Result<ner_color::frame::CanonicalFrame>`
- [L264](../../rust/export/crates/decoder/src/streaming/provider.rs#L264) `fn stall_summary(&self) -> Option<crate::DecodeStallSummary>`
- [L271](../../rust/export/crates/decoder/src/streaming/provider.rs#L271) `fn try_get_frame(&self, time_ms: f64) -> Option<VideoFrame>`
- [L281](../../rust/export/crates/decoder/src/streaming/provider.rs#L281) `fn try_get_frame_for(&self, consumer: &str, time_ms: f64) -> Option<VideoFrame>`
- [L288](../../rust/export/crates/decoder/src/streaming/provider.rs#L288) `fn prime_for(&self, time_ms: f64)`
- [L295](../../rust/export/crates/decoder/src/streaming/provider.rs#L295) `fn prime_for_consumer(&self, consumer: &str, time_ms: f64)`
- [L302](../../rust/export/crates/decoder/src/streaming/provider.rs#L302) `fn stream_diagnostics(&self) -> Option<crate::StreamDiagnostics>`
- [L401](../../rust/export/crates/decoder/src/streaming/provider.rs#L401) `fn note_live_tick(&self, tick: u64)`
- [L406](../../rust/export/crates/decoder/src/streaming/provider.rs#L406) `fn frame_context(&self) -> Option<u64>`
- [L411](../../rust/export/crates/decoder/src/streaming/provider.rs#L411) `fn note_frame_index(&self, frame_index: u64)`
- [L417](../../rust/export/crates/decoder/src/streaming/provider.rs#L417) `fn set_cancel_flag(&self, cancel: Option<Arc<AtomicBool>>)`
- [L425](../../rust/export/crates/decoder/src/streaming/provider.rs#L425) `fn get_frame(&self, time_ms: f64) -> Result<VideoFrame>`
- [L790](../../rust/export/crates/decoder/src/streaming/provider.rs#L790) `fn decode_still_for( &self, _consumer: &str, source_ms: f64, cancel: Arc<AtomicBool>, timeline: Arc<crate::DecodeTimeline>, timeout: std::time::Duration, ) -> Result<VideoFrame>`
- [L817](../../rust/export/crates/decoder/src/streaming/provider.rs#L817) `fn drop(&mut self)`

## [rust/export/crates/decoder/src/streaming/pts.rs](../../rust/export/crates/decoder/src/streaming/pts.rs)

- [L12](../../rust/export/crates/decoder/src/streaming/pts.rs#L12) `fn parse(&mut self, line: &str) -> Option<f64>`
- [L43](../../rust/export/crates/decoder/src/streaming/pts.rs#L43) `pub(super) fn drain_timestamps(stderr: impl Read, sender: SyncSender<f64>)`
- [L59](../../rust/export/crates/decoder/src/streaming/pts.rs#L59) `fn uses_integer_pts_and_rational_time_base()`

## [rust/export/crates/decoder/src/streaming/tail.rs](../../rust/export/crates/decoder/src/streaming/tail.rs)

- [L19](../../rust/export/crates/decoder/src/streaming/tail.rs#L19) `pub fn last_frame_pts_ms(&self) -> Option<f64>`
- [L30](../../rust/export/crates/decoder/src/streaming/tail.rs#L30) `pub fn fallback_tail_attempts(&self) -> u64`
- [L55](../../rust/export/crates/decoder/src/streaming/tail.rs#L55) `pub(crate) fn prime_for_stream(&self, time_ms: f64, consumer: &str)`
- [L167](../../rust/export/crates/decoder/src/streaming/tail.rs#L167) `pub(crate) fn note_fallback_eos(&self, rescued_pts_ms: f64)`
- [L183](../../rust/export/crates/decoder/src/streaming/tail.rs#L183) `pub(crate) fn resolve_tail_frame( &self, requested_ms: f64, target_ms: f64, frame_idx: i64, tick: u64, ) -> Result<crate::VideoFrame>`
- [L248](../../rust/export/crates/decoder/src/streaming/tail.rs#L248) `pub(crate) fn prime_tail_frame( &self, requested_ms: f64, target_ms: f64, frame_idx: i64, consumer: &str, tick: u64, )`
- [L298](../../rust/export/crates/decoder/src/streaming/tail.rs#L298) `pub(crate) fn dead_tail_from(&self) -> Option<f64>`
- [L309](../../rust/export/crates/decoder/src/streaming/tail.rs#L309) `pub(crate) fn note_dead_tail(&self, rescued_pts_ms: f64)`
- [L321](../../rust/export/crates/decoder/src/streaming/tail.rs#L321) `pub(crate) fn dead_tail_step_back(&self, target_ms: f64) -> f64`
- [L328](../../rust/export/crates/decoder/src/streaming/tail.rs#L328) `pub(crate) fn tail_wait_skippable(&self, target_ms: f64) -> bool`

## [rust/export/crates/decoder/src/streaming/types.rs](../../rust/export/crates/decoder/src/streaming/types.rs)

- [L62](../../rust/export/crates/decoder/src/streaming/types.rs#L62) `pub(crate) fn should_demote_hw( hwaccel: Option<&str>, pushed: u64, child_dead: bool, consecutive_stalls: u32, ) -> bool`
- [L76](../../rust/export/crates/decoder/src/streaming/types.rs#L76) `pub(crate) fn effective_hwaccel<'a>( policy: &'a SourceDecodePolicy, demoted: bool, ) -> Option<&'a str>`
- [L113](../../rust/export/crates/decoder/src/streaming/types.rs#L113) `pub fn set_stream_diagnosis(on: bool)`
- [L122](../../rust/export/crates/decoder/src/streaming/types.rs#L122) `pub fn streaming_diagnosis_enabled() -> bool`
- [L200](../../rust/export/crates/decoder/src/streaming/types.rs#L200) `pub(crate) const fn bytes_per_pixel(self) -> usize`
- [L207](../../rust/export/crates/decoder/src/streaming/types.rs#L207) `pub(crate) const fn ffmpeg_pix_fmt(self) -> &'static str`
- [L224](../../rust/export/crates/decoder/src/streaming/types.rs#L224) `pub(crate) fn canonical_stream_capacity(frame_bytes: usize) -> usize`
- [L517](../../rust/export/crates/decoder/src/streaming/types.rs#L517) `pub(crate) fn adaptive_live_stream_limit( width: u32, height: u32, bit_depth: u8, threads: u32, hwaccel: Option<&str>, pressure: ner_protocol::resource_pressure::ResourcePressureTier, ) -> usize`
- [L561](../../rust/export/crates/decoder/src/streaming/types.rs#L561) `pub(crate) fn global_live_stream_ceiling( pressure: ner_protocol::resource_pressure::ResourcePressureTier, ) -> usize`
- [L581](../../rust/export/crates/decoder/src/streaming/types.rs#L581) `pub(crate) fn codec_window_cap(codec: &str) -> usize`
- [L597](../../rust/export/crates/decoder/src/streaming/types.rs#L597) `pub(crate) const fn new() -> Self`
- [L603](../../rust/export/crates/decoder/src/streaming/types.rs#L603) `pub(crate) fn live(&self) -> usize`
- [L608](../../rust/export/crates/decoder/src/streaming/types.rs#L608) `fn try_acquire_count(&self, ceiling: usize) -> bool`
- [L626](../../rust/export/crates/decoder/src/streaming/types.rs#L626) `fn acquire_count(&self)`
- [L631](../../rust/export/crates/decoder/src/streaming/types.rs#L631) `fn release_count(&self)`
- [L657](../../rust/export/crates/decoder/src/streaming/types.rs#L657) `pub(crate) fn try_acquire(limiter: &'static WindowLimiter, ceiling: usize) -> Option<Self>`
- [L669](../../rust/export/crates/decoder/src/streaming/types.rs#L669) `pub(crate) fn counted(limiter: &'static WindowLimiter) -> Self`
- [L678](../../rust/export/crates/decoder/src/streaming/types.rs#L678) `pub(crate) fn release(&self)`
- [L686](../../rust/export/crates/decoder/src/streaming/types.rs#L686) `fn drop(&mut self)`
- [L716](../../rust/export/crates/decoder/src/streaming/types.rs#L716) `pub(crate) fn lock_state<'a>( lock: &'a std::sync::Mutex<StreamState>, at: &str, ) -> std::sync::MutexGuard<'a, StreamState>`

## [rust/export/crates/decoder/src/streaming/windows.rs](../../rust/export/crates/decoder/src/streaming/windows.rs)

- [L15](../../rust/export/crates/decoder/src/streaming/windows.rs#L15) `pub(crate) fn discard_is_lag( old_pts_ms: f64, target_ms: f64, frame_duration_ms: f64, ) -> bool`
- [L27](../../rust/export/crates/decoder/src/streaming/windows.rs#L27) `fn note_decode_peek( shared: Option<&Arc<Shared>>, consumer: &str, requested_ms: f64, hit: bool, frame: Option<&VideoFrame>, reason: &str, )`
- [L88](../../rust/export/crates/decoder/src/streaming/windows.rs#L88) `pub(crate) fn select_presented_frame( shared: &Shared, buf: &mut std::collections::VecDeque<VideoFrame>, target_ms: f64, last_pts_ms: Option<f64>, ) -> Option<VideoFrame>`
- [L118](../../rust/export/crates/decoder/src/streaming/windows.rs#L118) `pub fn try_peek_stats(&self) -> (u64, u64)`
- [L130](../../rust/export/crates/decoder/src/streaming/windows.rs#L130) `pub fn live_window_count(&self) -> usize`
- [L138](../../rust/export/crates/decoder/src/streaming/windows.rs#L138) `fn adaptive_window_limit(&self) -> usize`
- [L155](../../rust/export/crates/decoder/src/streaming/windows.rs#L155) `pub fn capacity_deferrals(&self) -> u64`
- [L163](../../rust/export/crates/decoder/src/streaming/windows.rs#L163) `pub fn recycled_windows(&self) -> u64`
- [L177](../../rust/export/crates/decoder/src/streaming/windows.rs#L177) `pub fn ensure_source_window(&self, time_ms: f64) -> Result<()>`
- [L200](../../rust/export/crates/decoder/src/streaming/windows.rs#L200) `pub fn ensure_source_window_for(&self, consumer: &str, time_ms: f64) -> Result<()>`
- [L221](../../rust/export/crates/decoder/src/streaming/windows.rs#L221) `pub(crate) fn maybe_demote_hw( &self, pushed: u64, child_dead: bool, consecutive_stalls: u32, ) -> bool`
- [L249](../../rust/export/crates/decoder/src/streaming/windows.rs#L249) `pub(crate) fn detect_stream_stall( shared: &Shared, consecutive_stalls: u32, ) -> Option<&'static str>`
- [L298](../../rust/export/crates/decoder/src/streaming/windows.rs#L298) `pub(crate) fn try_peek_frame(&self, time_ms: f64, consumer: &str) -> Option<VideoFrame>`
- [L365](../../rust/export/crates/decoder/src/streaming/windows.rs#L365) `pub(crate) fn ensure_live_shared( &self, target_ms: f64, frame_duration_ms: f64, replace_dead: bool, allow_concurrent_windows: bool, consumer: &str, cause: ner_protocol::perf::RespawnCause, ) -> Result<(Arc<Shared>, bool, u64, u64)>`
- [L389](../../rust/export/crates/decoder/src/streaming/windows.rs#L389) `pub(crate) fn reposition_live_shared( &self, target_ms: f64, frame_duration_ms: f64, consumer: &str, ) -> Result<(Arc<Shared>, bool, u64, u64)>`
- [L410](../../rust/export/crates/decoder/src/streaming/windows.rs#L410) `fn ensure_live_shared_inner( &self, target_ms: f64, frame_duration_ms: f64, replace_dead: bool, allow_concurrent_windows: bool, consumer: &str, cause: ner_protocol::perf::RespawnCause, force_reposition: bool, ) -> Result<(Arc<Shared>, bool, u64, u64)>`
- [L670](../../rust/export/crates/decoder/src/streaming/windows.rs#L670) `pub(crate) fn window_is_quiet(stream: &Stream) -> bool`
- [L676](../../rust/export/crates/decoder/src/streaming/windows.rs#L676) `pub(crate) fn streams_len(state: &StreamState) -> u64`
- [L689](../../rust/export/crates/decoder/src/streaming/windows.rs#L689) `pub(crate) fn has_covering_window(&self, target_ms: f64) -> bool`
- [L701](../../rust/export/crates/decoder/src/streaming/windows.rs#L701) `pub(crate) fn frame_index(&self, time_ms: f64) -> i64`
- [L705](../../rust/export/crates/decoder/src/streaming/windows.rs#L705) `pub(crate) fn frame_duration_ms(&self) -> f64`
- [L718](../../rust/export/crates/decoder/src/streaming/windows.rs#L718) `pub(crate) fn clamp_target(&self, target_ms: f64) -> f64`
- [L731](../../rust/export/crates/decoder/src/streaming/windows.rs#L731) `pub(crate) fn effective_duration_ms(&self) -> f64`
- [L738](../../rust/export/crates/decoder/src/streaming/windows.rs#L738) `pub(crate) fn memoize(&self, frame_idx: i64, frame: VideoFrame)`
- [L783](../../rust/export/crates/decoder/src/streaming/windows.rs#L783) `pub(crate) fn shared_covers(shared: &Shared, target_ms: f64, frame_duration_ms: f64) -> bool`
- [L807](../../rust/export/crates/decoder/src/streaming/windows.rs#L807) `pub(crate) fn arrival_stalled( last_progress: std::time::Instant, now: std::time::Instant, ) -> bool`

## [rust/export/crates/decoder/src/types.rs](../../rust/export/crates/decoder/src/types.rs)

- [L44](../../rust/export/crates/decoder/src/types.rs#L44) `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result`
- [L58](../../rust/export/crates/decoder/src/types.rs#L58) `pub fn expected_rgba_bytes(width: u32, height: u32) -> usize`
- [L66](../../rust/export/crates/decoder/src/types.rs#L66) `pub fn frame_payload_problem(frame: &VideoFrame) -> Option<FramePayloadProblem>`
- [L85](../../rust/export/crates/decoder/src/types.rs#L85) `pub fn is_valid_frame(frame: &VideoFrame) -> bool`
- [L108](../../rust/export/crates/decoder/src/types.rs#L108) `fn default() -> Self`
- [L117](../../rust/export/crates/decoder/src/types.rs#L117) `pub fn from_env() -> Self`
- [L128](../../rust/export/crates/decoder/src/types.rs#L128) `pub fn with_edge(max_edge: u32) -> Self`
- [L141](../../rust/export/crates/decoder/src/types.rs#L141) `pub fn with_output_box(width: u32, height: u32) -> Self`
- [L154](../../rust/export/crates/decoder/src/types.rs#L154) `pub fn with_output_box_limited(width: u32, height: u32, max_edge: u32) -> Self`
- [L169](../../rust/export/crates/decoder/src/types.rs#L169) `pub fn preview_decode_config() -> PreviewDecodeConfig`
- [L189](../../rust/export/crates/decoder/src/types.rs#L189) `pub fn preview_stream_dimensions_with( orig_w: u32, orig_h: u32, config: PreviewDecodeConfig, ) -> (u32, u32)`
- [L214](../../rust/export/crates/decoder/src/types.rs#L214) `pub fn preview_stream_dimensions(orig_w: u32, orig_h: u32) -> (u32, u32)`
- [L224](../../rust/export/crates/decoder/src/types.rs#L224) `fn an_exact_box_preserves_source_aspect_instead_of_stretching()`
- [L249](../../rust/export/crates/decoder/src/types.rs#L249) `fn a_smaller_source_is_not_upscaled_into_the_box()`
- [L258](../../rust/export/crates/decoder/src/types.rs#L258) `fn edge_only_configuration_keeps_the_historical_contract()`
- [L265](../../rust/export/crates/decoder/src/types.rs#L265) `fn typed_decode_config_is_immutable_and_scoped()`
- [L291](../../rust/export/crates/decoder/src/types.rs#L291) `pub fn optimal_hwaccel() -> Option<&'static str>`
- [L436](../../rust/export/crates/decoder/src/types.rs#L436) `pub fn bit_depth_from_pixel_format(pixel_format: &str) -> u8`
- [L462](../../rust/export/crates/decoder/src/types.rs#L462) `fn default() -> Self`
- [L486](../../rust/export/crates/decoder/src/types.rs#L486) `fn hw_backend_supports_codec(backend: &str, codec: &str) -> bool`
- [L514](../../rust/export/crates/decoder/src/types.rs#L514) `pub fn choose_source_decode_policy( info: &SourceDecodeInfo, hwaccels: &HashSet<String>, explicit_hw: Option<&str>, ) -> SourceDecodePolicy`
- [L557](../../rust/export/crates/decoder/src/types.rs#L557) `fn info(codec: &str, bit_depth: u8, edge: u32) -> SourceDecodeInfo`
- [L571](../../rust/export/crates/decoder/src/types.rs#L571) `fn hardware_is_never_selected_without_an_explicit_override()`
- [L580](../../rust/export/crates/decoder/src/types.rs#L580) `fn explicit_hw_is_honoured_only_when_capability_and_codec_match()`
- [L594](../../rust/export/crates/decoder/src/types.rs#L594) `fn high_depth_or_small_sources_stay_software_even_when_overridden()`
- [L612](../../rust/export/crates/decoder/src/types.rs#L612) `fn av1_never_selects_hardware_on_advertisement_alone()`
- [L621](../../rust/export/crates/decoder/src/types.rs#L621) `fn bit_depth_is_derived_from_the_pixel_format()`
- [L634](../../rust/export/crates/decoder/src/types.rs#L634) `pub fn is_usable_frame(frame: &VideoFrame) -> bool`
- [L642](../../rust/export/crates/decoder/src/types.rs#L642) `pub fn is_synthetic_fallback(frame: &VideoFrame) -> bool`
- [L791](../../rust/export/crates/decoder/src/types.rs#L791) `pub fn preview_cancel_error() -> anyhow::Error`
- [L798](../../rust/export/crates/decoder/src/types.rs#L798) `pub fn is_preview_cancel_error(e: &anyhow::Error) -> bool`
- [L824](../../rust/export/crates/decoder/src/types.rs#L824) `fn dimensions(&self) -> (u32, u32)`
- [L830](../../rust/export/crates/decoder/src/types.rs#L830) `fn set_decode_config(&self, _config: PreviewDecodeConfig)`
- [L831](../../rust/export/crates/decoder/src/types.rs#L831) `fn decode_config(&self) -> PreviewDecodeConfig`
- [L839](../../rust/export/crates/decoder/src/types.rs#L839) `fn set_sequential_fetch(&self, _enabled: bool)`
- [L849](../../rust/export/crates/decoder/src/types.rs#L849) `fn set_loop_range(&self, _range: Option<(f64, f64)>)`
- [L851](../../rust/export/crates/decoder/src/types.rs#L851) `fn get_frame(&self, time_ms: f64) -> Result<VideoFrame>`
- [L854](../../rust/export/crates/decoder/src/types.rs#L854) `fn rgba8_alpha_mode(&self) -> ner_color::frame::AlphaMode`
- [L863](../../rust/export/crates/decoder/src/types.rs#L863) `fn get_canonical_frame(&self, time_ms: f64) -> Result<ner_color::frame::CanonicalFrame>`
- [L879](../../rust/export/crates/decoder/src/types.rs#L879) `fn get_canonical_frame_cancellable( &self, time_ms: f64, _cancel: Arc<AtomicBool>, ) -> Result<ner_color::frame::CanonicalFrame>`
- [L890](../../rust/export/crates/decoder/src/types.rs#L890) `fn canonical_source_bits(&self) -> Option<u8>`
- [L906](../../rust/export/crates/decoder/src/types.rs#L906) `fn try_get_canonical_frame(&self, time_ms: f64) -> Result<CanonicalFetch>`
- [L913](../../rust/export/crates/decoder/src/types.rs#L913) `fn try_get_canonical_frame_for(&self, consumer: &str, time_ms: f64) -> Result<CanonicalFetch>`
- [L942](../../rust/export/crates/decoder/src/types.rs#L942) `fn set_still_decode_config(&self, _config: PreviewDecodeConfig)`
- [L943](../../rust/export/crates/decoder/src/types.rs#L943) `fn duration_ms(&self) -> f64`
- [L946](../../rust/export/crates/decoder/src/types.rs#L946) `fn fps(&self) -> f64`
- [L958](../../rust/export/crates/decoder/src/types.rs#L958) `fn decoded_color(&self) -> DecodedColorMetadata`
- [L968](../../rust/export/crates/decoder/src/types.rs#L968) `fn stall_summary(&self) -> Option<DecodeStallSummary>`
- [L989](../../rust/export/crates/decoder/src/types.rs#L989) `fn try_get_frame(&self, _time_ms: f64) -> Option<VideoFrame>`
- [L1002](../../rust/export/crates/decoder/src/types.rs#L1002) `fn try_get_frame_for(&self, _consumer: &str, time_ms: f64) -> Option<VideoFrame>`
- [L1021](../../rust/export/crates/decoder/src/types.rs#L1021) `fn prime_for(&self, time_ms: f64)`
- [L1033](../../rust/export/crates/decoder/src/types.rs#L1033) `fn prime_for_consumer(&self, _consumer: &str, time_ms: f64)`
- [L1047](../../rust/export/crates/decoder/src/types.rs#L1047) `fn frame_context(&self) -> Option<u64>`
- [L1054](../../rust/export/crates/decoder/src/types.rs#L1054) `fn note_frame_index(&self, _frame_index: u64)`
- [L1065](../../rust/export/crates/decoder/src/types.rs#L1065) `fn stream_diagnostics(&self) -> Option<StreamDiagnostics>`
- [L1074](../../rust/export/crates/decoder/src/types.rs#L1074) `fn note_live_tick(&self, _tick: u64)`
- [L1084](../../rust/export/crates/decoder/src/types.rs#L1084) `fn set_cancel_flag(&self, _cancel: Option<Arc<AtomicBool>>)`
- [L1090](../../rust/export/crates/decoder/src/types.rs#L1090) `fn decode_still_for( &self, _consumer: &str, _source_ms: f64, _cancel: Arc<AtomicBool>, _timeline: Arc<crate::DecodeTimeline>, _timeout: Duration, ) -> Result<VideoFrame>`
- [L1114](../../rust/export/crates/decoder/src/types.rs#L1114) `pub fn is_tail_zone(target_ms: f64, duration_ms: f64, fps: f64) -> bool`

## [rust/export/crates/decoder/src/video_provider.rs](../../rust/export/crates/decoder/src/video_provider.rs)

- [L34](../../rust/export/crates/decoder/src/video_provider.rs#L34) `pub(crate) fn default_cpu_decode_threads(cores: usize, total_ram_bytes: u64) -> u32`
- [L49](../../rust/export/crates/decoder/src/video_provider.rs#L49) `pub(crate) fn resolve_cpu_decode_threads( env_override: Option<&str>, cores: usize, total_ram_bytes: Option<u64>, ) -> (u32, bool)`
- [L66](../../rust/export/crates/decoder/src/video_provider.rs#L66) `pub(crate) fn cpu_decode_threads() -> u32`
- [L92](../../rust/export/crates/decoder/src/video_provider.rs#L92) `fn cpu_decode_threads_is_bounded()`
- [L102](../../rust/export/crates/decoder/src/video_provider.rs#L102) `fn default_decode_threads_adapt_to_cores_and_memory_class()`
- [L118](../../rust/export/crates/decoder/src/video_provider.rs#L118) `fn unknown_headroom_does_not_latch_decode_threads()`
- [L144](../../rust/export/crates/decoder/src/video_provider.rs#L144) `fn served_frames_carry_stream_dimensions_not_source_dimensions()`
- [L156](../../rust/export/crates/decoder/src/video_provider.rs#L156) `fn fallback_scale_filter_matches_stream_geometry()`
- [L190](../../rust/export/crates/decoder/src/video_provider.rs#L190) `fn stream_video_frame(data: Vec<u8>, stream_w: u32, stream_h: u32, pts_ms: f64) -> VideoFrame`
- [L205](../../rust/export/crates/decoder/src/video_provider.rs#L205) `fn add_stream_scale_filter( cmd: &mut StdCommand, stream_w: u32, stream_h: u32, width: u32, height: u32, )`
- [L222](../../rust/export/crates/decoder/src/video_provider.rs#L222) `pub(crate) fn ensure_supported_high_precision_color( color: &DecodedColorMetadata, ) -> Result<()>`
- [L247](../../rust/export/crates/decoder/src/video_provider.rs#L247) `pub(crate) fn decode_high_precision_canonical( path: &Path, width: u32, height: u32, time_ms: f64, threads: u32, color: &DecodedColorMetadata, cancel_requested: &dyn Fn() -> bool, ) -> Result<ner_color::frame::CanonicalFrame>`
- [L393](../../rust/export/crates/decoder/src/video_provider.rs#L393) `pub fn tail_attempts(&self) -> u64`
- [L404](../../rust/export/crates/decoder/src/video_provider.rs#L404) `pub fn note_eos_floor(&self, rescued_pts_ms: f64)`
- [L411](../../rust/export/crates/decoder/src/video_provider.rs#L411) `pub(crate) fn from_parts( width: u32, height: u32, duration_ms: f64, fps: f64, path: PathBuf, ) -> Self`
- [L428](../../rust/export/crates/decoder/src/video_provider.rs#L428) `pub(crate) fn still_decode_config_or_live(&self) -> PreviewDecodeConfig`
- [L435](../../rust/export/crates/decoder/src/video_provider.rs#L435) `pub(crate) fn from_parts_with_last_pts( width: u32, height: u32, duration_ms: f64, fps: f64, path: PathBuf, last_pts_ms: Option<f64>, ) -> Self`
- [L487](../../rust/export/crates/decoder/src/video_provider.rs#L487) `pub(crate) fn with_color(mut self, color: DecodedColorMetadata) -> Self`
- [L492](../../rust/export/crates/decoder/src/video_provider.rs#L492) `pub async fn open(path: &Path) -> Result<Self>`
- [L525](../../rust/export/crates/decoder/src/video_provider.rs#L525) `pub fn open_blocking(path: &Path) -> Result<Self>`
- [L534](../../rust/export/crates/decoder/src/video_provider.rs#L534) `pub fn open_blocking_with_timeout(path: &Path, timeout: Duration) -> Result<Self>`
- [L557](../../rust/export/crates/decoder/src/video_provider.rs#L557) `pub fn with_cache_size(mut self, size: usize) -> Self`
- [L564](../../rust/export/crates/decoder/src/video_provider.rs#L564) `pub(crate) fn memo_retained_bytes(&self) -> usize`
- [L571](../../rust/export/crates/decoder/src/video_provider.rs#L571) `pub(crate) fn memo_get( &self, key: &(crate::media_identity::MediaContentId, i64), ) -> Option<VideoFrame>`
- [L580](../../rust/export/crates/decoder/src/video_provider.rs#L580) `pub(crate) fn clear_memo(&self)`
- [L593](../../rust/export/crates/decoder/src/video_provider.rs#L593) `pub(crate) fn memo_insert( &self, key: (crate::media_identity::MediaContentId, i64), frame: VideoFrame, ) -> bool`
- [L636](../../rust/export/crates/decoder/src/video_provider.rs#L636) `pub(crate) fn current_source_identity(&self) -> crate::media_identity::MediaContentId`
- [L649](../../rust/export/crates/decoder/src/video_provider.rs#L649) `pub(crate) fn decode_frame_sync(&self, target_ms: f64) -> Result<VideoFrame>`
- [L656](../../rust/export/crates/decoder/src/video_provider.rs#L656) `pub(crate) fn cancel_requested(&self) -> bool`
- [L665](../../rust/export/crates/decoder/src/video_provider.rs#L665) `pub(crate) fn frame_duration_ms(&self) -> f64`
- [L679](../../rust/export/crates/decoder/src/video_provider.rs#L679) `pub(crate) fn last_decodable_ms(&self) -> f64`
- [L692](../../rust/export/crates/decoder/src/video_provider.rs#L692) `pub(crate) fn effective_duration_ms(&self) -> f64`
- [L702](../../rust/export/crates/decoder/src/video_provider.rs#L702) `pub(crate) fn in_eos_dead_zone(&self, requested_ms: f64) -> bool`
- [L710](../../rust/export/crates/decoder/src/video_provider.rs#L710) `pub(crate) fn eos_cached(&self, target_ms: f64) -> Option<VideoFrame>`
- [L728](../../rust/export/crates/decoder/src/video_provider.rs#L728) `pub(crate) fn note_eos(&self, rescued_pts_ms: f64)`
- [L741](../../rust/export/crates/decoder/src/video_provider.rs#L741) `pub(crate) fn note_success(&self, frame: &VideoFrame, requested_ms: f64)`
- [L756](../../rust/export/crates/decoder/src/video_provider.rs#L756) `pub(crate) fn cache_probe_at_or_before(&self, retry_ms: f64) -> Option<VideoFrame>`
- [L774](../../rust/export/crates/decoder/src/video_provider.rs#L774) `pub(crate) fn decode_frame_sync_with_timeout( &self, target_ms: f64, timeout: Duration, ) -> Result<VideoFrame>`
- [L1272](../../rust/export/crates/decoder/src/video_provider.rs#L1272) `fn canonical_source_bits(&self) -> Option<u8>`
- [L1273](../../rust/export/crates/decoder/src/video_provider.rs#L1273) `fn dimensions(&self) -> (u32, u32)`
- [L1276](../../rust/export/crates/decoder/src/video_provider.rs#L1276) `fn set_decode_config(&self, config: PreviewDecodeConfig)`
- [L1279](../../rust/export/crates/decoder/src/video_provider.rs#L1279) `fn decode_config(&self) -> PreviewDecodeConfig`
- [L1283](../../rust/export/crates/decoder/src/video_provider.rs#L1283) `fn set_still_decode_config(&self, config: PreviewDecodeConfig)`
- [L1286](../../rust/export/crates/decoder/src/video_provider.rs#L1286) `fn duration_ms(&self) -> f64`
- [L1289](../../rust/export/crates/decoder/src/video_provider.rs#L1289) `fn fps(&self) -> f64`
- [L1293](../../rust/export/crates/decoder/src/video_provider.rs#L1293) `fn rgba8_alpha_mode(&self) -> ner_color::frame::AlphaMode`
- [L1295](../../rust/export/crates/decoder/src/video_provider.rs#L1295) `fn decoded_color(&self) -> DecodedColorMetadata`
- [L1299](../../rust/export/crates/decoder/src/video_provider.rs#L1299) `fn get_canonical_frame(&self, time_ms: f64) -> Result<ner_color::frame::CanonicalFrame>`
- [L1325](../../rust/export/crates/decoder/src/video_provider.rs#L1325) `fn stall_summary(&self) -> Option<DecodeStallSummary>`
- [L1341](../../rust/export/crates/decoder/src/video_provider.rs#L1341) `fn set_cancel_flag(&self, cancel: Option<Arc<AtomicBool>>)`
- [L1349](../../rust/export/crates/decoder/src/video_provider.rs#L1349) `fn get_frame(&self, time_ms: f64) -> Result<VideoFrame>`
- [L1390](../../rust/export/crates/decoder/src/video_provider.rs#L1390) `fn decode_still_for( &self, _consumer: &str, source_ms: f64, cancel: Arc<AtomicBool>, timeline: Arc<crate::DecodeTimeline>, timeout: std::time::Duration, ) -> Result<VideoFrame>`
- [L1419](../../rust/export/crates/decoder/src/video_provider.rs#L1419) `fn in_place_change_refreshes_identity_and_clears_the_memo()`
- [L1464](../../rust/export/crates/decoder/src/video_provider.rs#L1464) `fn provider(cache_size: usize) -> VideoProvider`
- [L1469](../../rust/export/crates/decoder/src/video_provider.rs#L1469) `fn frame(capacity: usize) -> VideoFrame`
- [L1481](../../rust/export/crates/decoder/src/video_provider.rs#L1481) `fn key(i: i64) -> (crate::media_identity::MediaContentId, i64)`
- [L1486](../../rust/export/crates/decoder/src/video_provider.rs#L1486) `fn serial_lock() -> std::sync::MutexGuard<'static, ()>`
- [L1493](../../rust/export/crates/decoder/src/video_provider.rs#L1493) `fn publish_system_tier(tier: ResourcePressureTier)`
- [L1511](../../rust/export/crates/decoder/src/video_provider.rs#L1511) `fn empty_memo_accounts_zero()`
- [L1518](../../rust/export/crates/decoder/src/video_provider.rs#L1518) `fn single_insertion_accounts_capacity()`
- [L1526](../../rust/export/crates/decoder/src/video_provider.rs#L1526) `fn multiple_frames_sum_exactly()`
- [L1536](../../rust/export/crates/decoder/src/video_provider.rs#L1536) `fn replacement_counts_latest_once()`
- [L1546](../../rust/export/crates/decoder/src/video_provider.rs#L1546) `fn eviction_keeps_min_key_policy_and_bytes()`
- [L1558](../../rust/export/crates/decoder/src/video_provider.rs#L1558) `fn rejected_admission_preserves_existing()`
- [L1575](../../rust/export/crates/decoder/src/video_provider.rs#L1575) `fn consumer_clone_is_not_counted()`
- [L1588](../../rust/export/crates/decoder/src/video_provider.rs#L1588) `fn active_consumer_survives_clear()`
- [L1598](../../rust/export/crates/decoder/src/video_provider.rs#L1598) `fn clear_and_drop_return_accounting_to_zero()`
- [L1616](../../rust/export/crates/decoder/src/video_provider.rs#L1616) `fn concurrent_insert_lookup_reconciles()`
- [L1637](../../rust/export/crates/decoder/src/video_provider.rs#L1637) `fn critical_pressure_halves_cap()`

## [rust/export/crates/evaluation/src/clip_eval/compositing.rs](../../rust/export/crates/evaluation/src/clip_eval/compositing.rs)

- [L8](../../rust/export/crates/evaluation/src/clip_eval/compositing.rs#L8) `pub fn compute_z_index(project: &ProjectState, clip: &Clip) -> i32`
- [L18](../../rust/export/crates/evaluation/src/clip_eval/compositing.rs#L18) `pub(crate) fn compute_z_index_for_order(clip: &Clip, track_order: u32) -> i32`
- [L28](../../rust/export/crates/evaluation/src/clip_eval/compositing.rs#L28) `pub fn evaluate_compositing( _project: &ProjectState, clip: &Clip, _ctx: &FrameContext, keyframe_data: Option<&HashMap<String, KeyframeTrack>>, frame_idx: u64, is_representative: bool, clip_time_ms: f64, ) -> EvaluatedCompositing`

## [rust/export/crates/evaluation/src/clip_eval/geometry.rs](../../rust/export/crates/evaluation/src/clip_eval/geometry.rs)

- [L11](../../rust/export/crates/evaluation/src/clip_eval/geometry.rs#L11) `pub fn clip_duration_ms(clip: &Clip) -> f64`
- [L23](../../rust/export/crates/evaluation/src/clip_eval/geometry.rs#L23) `pub fn evaluate_shape(project: &ProjectState, clip: &Clip) -> Option<ShapeStyle>`
- [L66](../../rust/export/crates/evaluation/src/clip_eval/geometry.rs#L66) `pub fn evaluate_crop( _project: &ProjectState, clip: &Clip, _ctx: &FrameContext, keyframe_data: Option<&HashMap<String, KeyframeTrack>>, frame_idx: u64, is_representative: bool, clip_time_ms: f64, ) -> Option<Crop>`

## [rust/export/crates/evaluation/src/clip_eval/mask_anim.rs](../../rust/export/crates/evaluation/src/clip_eval/mask_anim.rs)

- [L21](../../rust/export/crates/evaluation/src/clip_eval/mask_anim.rs#L21) `pub fn apply_mask_keyframes( mask: &mut Mask, mask_id: Option<&str>, asset_id: Option<&str>, keyframes: Option<&HashMap<String, KeyframeTrack>>, time_ms: f64, )`
- [L105](../../rust/export/crates/evaluation/src/clip_eval/mask_anim.rs#L105) `pub fn apply_tracked_affine( mask: &mut Mask, mask_id: &str, keyframes: Option<&HashMap<String, KeyframeTrack>>, time_ms: f64, ) -> bool`
- [L164](../../rust/export/crates/evaluation/src/clip_eval/mask_anim.rs#L164) `pub fn apply_path_keyframes(mask: &mut Mask, time_ms: f64)`
- [L214](../../rust/export/crates/evaluation/src/clip_eval/mask_anim.rs#L214) `fn test_mask_path_keyframe_evaluation()`
- [L268](../../rust/export/crates/evaluation/src/clip_eval/mask_anim.rs#L268) `fn test_mask_property_keyframe_sampling()`

## [rust/export/crates/evaluation/src/clip_eval/masks.rs](../../rust/export/crates/evaluation/src/clip_eval/masks.rs)

- [L24](../../rust/export/crates/evaluation/src/clip_eval/masks.rs#L24) `pub fn at_clip(ms: f64) -> Self`
- [L28](../../rust/export/crates/evaluation/src/clip_eval/masks.rs#L28) `pub fn for_domain(&self, domain: MatteTimeDomain) -> f64`
- [L37](../../rust/export/crates/evaluation/src/clip_eval/masks.rs#L37) `pub fn evaluate_masks( clip: &Clip, keyframes: Option<&HashMap<String, KeyframeTrack>>, time_ms: f64, ) -> Vec<Mask>`
- [L45](../../rust/export/crates/evaluation/src/clip_eval/masks.rs#L45) `pub fn evaluate_masks_timed( clip: &Clip, keyframes: Option<&HashMap<String, KeyframeTrack>>, times: MaskTimes, ) -> Vec<Mask>`
- [L58](../../rust/export/crates/evaluation/src/clip_eval/masks.rs#L58) `fn find_asset<'a>(v: &'a serde_json::Value, id: &str) -> Option<&'a serde_json::Value>`
- [L75](../../rust/export/crates/evaluation/src/clip_eval/masks.rs#L75) `pub fn parse_mask_bag( value: Option<&serde_json::Value>, keyframes: Option<&HashMap<String, KeyframeTrack>>, time_ms: f64, ) -> Vec<Mask>`
- [L86](../../rust/export/crates/evaluation/src/clip_eval/masks.rs#L86) `pub fn parse_mask_bag_timed( value: Option<&serde_json::Value>, keyframes: Option<&HashMap<String, KeyframeTrack>>, times: MaskTimes, ) -> Vec<Mask>`
- [L95](../../rust/export/crates/evaluation/src/clip_eval/masks.rs#L95) `pub fn parse_mask_bag_timed_with_assets( value: Option<&serde_json::Value>, assets_val: Option<&serde_json::Value>, keyframes: Option<&HashMap<String, KeyframeTrack>>, times: MaskTimes, ) -> Vec<Mask>`
- [L275](../../rust/export/crates/evaluation/src/clip_eval/masks.rs#L275) `fn parse_matte_input(m: &serde_json::Value, times: MaskTimes) -> Option<MatteInput>`

## [rust/export/crates/evaluation/src/clip_eval/source_time.rs](../../rust/export/crates/evaluation/src/clip_eval/source_time.rs)

- [L31](../../rust/export/crates/evaluation/src/clip_eval/source_time.rs#L31) `pub(crate) fn speed_is_changed( clip: &Clip, keyframe_data: Option<&HashMap<String, KeyframeTrack>>, ) -> bool`
- [L58](../../rust/export/crates/evaluation/src/clip_eval/source_time.rs#L58) `pub fn resolve_source_time( clip: &Clip, keyframe_data: Option<&HashMap<String, KeyframeTrack>>, ctx_time_ms: f64, in_transition_window: bool, effective_display_from: f64, effective_trim_from: f64, ) -> SourceTime`

## [rust/export/crates/evaluation/src/clip_eval/transform.rs](../../rust/export/crates/evaluation/src/clip_eval/transform.rs)

- [L9](../../rust/export/crates/evaluation/src/clip_eval/transform.rs#L9) `pub fn get_keyframe_value( keyframe_data: Option<&HashMap<String, KeyframeTrack>>, property: &str, time_ms: f64, default: f64, clip_id: &str, frame_idx: u64, is_representative: bool, ) -> f64`
- [L66](../../rust/export/crates/evaluation/src/clip_eval/transform.rs#L66) `pub fn evaluate_transform( _project: &ProjectState, clip: &Clip, _ctx: &FrameContext, keyframe_data: Option<&HashMap<String, KeyframeTrack>>, frame_idx: u64, is_representative: bool, clip_time_ms: f64, ) -> EvaluatedTransform`

## [rust/export/crates/evaluation/src/clip_eval/typography.rs](../../rust/export/crates/evaluation/src/clip_eval/typography.rs)

- [L5](../../rust/export/crates/evaluation/src/clip_eval/typography.rs#L5) `pub fn evaluate_typography( project: &ProjectState, clip: &Clip, ctx: &FrameContext, transform: &EvaluatedTransform, ) -> Option<EvaluatedTypography>`

## [rust/export/crates/gpu/src/canonical.rs](../../rust/export/crates/gpu/src/canonical.rs)

- [L92](../../rust/export/crates/gpu/src/canonical.rs#L92) `pub fn validate_consumer_generation(&self, consumer: u64) -> Result<(), GpuFrameError>`
- [L100](../../rust/export/crates/gpu/src/canonical.rs#L100) `pub fn for_preview( texture: Arc<wgpu::Texture>, device_generation: Option<u64>, time_ms: f64, frame_index: u64, ) -> Result<Self, GpuFrameError>`
- [L138](../../rust/export/crates/gpu/src/canonical.rs#L138) `pub fn for_working( texture: Arc<wgpu::Texture>, device_generation: Option<u64>, time_ms: f64, frame_index: u64, ) -> Result<Self, GpuFrameError>`
- [L169](../../rust/export/crates/gpu/src/canonical.rs#L169) `pub fn new( descriptor: FrameDescriptor, texture: Arc<wgpu::Texture>, device_generation: Option<u64>, ) -> Result<Self, GpuFrameError>`
- [L241](../../rust/export/crates/gpu/src/canonical.rs#L241) `pub const fn texture_format(self) -> wgpu::TextureFormat`
- [L249](../../rust/export/crates/gpu/src/canonical.rs#L249) `pub const fn bytes_per_pixel(self) -> u32`
- [L257](../../rust/export/crates/gpu/src/canonical.rs#L257) `pub const fn alpha(self) -> AlphaMode`
- [L265](../../rust/export/crates/gpu/src/canonical.rs#L265) `pub const fn color(self) -> ColorInfo`
- [L273](../../rust/export/crates/gpu/src/canonical.rs#L273) `pub const fn is_production(self) -> bool`
- [L292](../../rust/export/crates/gpu/src/canonical.rs#L292) `pub fn canonical_to_gpu_bytes(frame: &CanonicalFrame) -> Result<Vec<u8>, FrameError>`
- [L301](../../rust/export/crates/gpu/src/canonical.rs#L301) `pub fn canonical_working_f16_bytes(frame: &CanonicalFrame) -> Result<Vec<u8>, FrameError>`
- [L312](../../rust/export/crates/gpu/src/canonical.rs#L312) `pub fn gpu_readback_to_canonical( bytes: &[u8], width: u32, height: u32, ) -> Result<CanonicalFrame, FrameError>`
- [L327](../../rust/export/crates/gpu/src/canonical.rs#L327) `fn create_texture( device: &GpuDevice, width: u32, height: u32, format: wgpu::TextureFormat, label: &str, ) -> wgpu::Texture`
- [L355](../../rust/export/crates/gpu/src/canonical.rs#L355) `fn align_up(value: u32, align: u32) -> u32`
- [L361](../../rust/export/crates/gpu/src/canonical.rs#L361) `fn write_texture_rows( device: &GpuDevice, texture: &wgpu::Texture, data: &[u8], width: u32, height: u32, bytes_per_pixel: u32, label: &str, ) -> Result<()>`
- [L411](../../rust/export/crates/gpu/src/canonical.rs#L411) `pub fn upload_canonical_texture( device: &GpuDevice, frame: &CanonicalFrame, label: &str, ) -> Result<wgpu::Texture>`
- [L436](../../rust/export/crates/gpu/src/canonical.rs#L436) `pub fn upload_canonical_working_texture( device: &GpuDevice, frame: &CanonicalFrame, label: &str, ) -> Result<wgpu::Texture>`
- [L452](../../rust/export/crates/gpu/src/canonical.rs#L452) `pub(crate) fn upload_canonical_working_texture_timed( device: &GpuDevice, frame: &CanonicalFrame, label: &str, ) -> Result<(wgpu::Texture, CanonicalUploadTimings)>`
- [L512](../../rust/export/crates/gpu/src/canonical.rs#L512) `pub fn readback_canonical( device: &GpuDevice, texture: &wgpu::Texture, ) -> Result<CanonicalFrame>`

## [rust/export/crates/gpu/src/device.rs](../../rust/export/crates/gpu/src/device.rs)

- [L27](../../rust/export/crates/gpu/src/device.rs#L27) `pub fn mark_shutdown()`
- [L33](../../rust/export/crates/gpu/src/device.rs#L33) `pub fn device_loss_event_count() -> u64`
- [L85](../../rust/export/crates/gpu/src/device.rs#L85) `fn deref(&self) -> &Self::Target`
- [L93](../../rust/export/crates/gpu/src/device.rs#L93) `pub async fn new() -> Result<Option<Self>>`
- [L222](../../rust/export/crates/gpu/src/device.rs#L222) `pub fn mark_lost(&self)`
- [L229](../../rust/export/crates/gpu/src/device.rs#L229) `pub fn mark_expected_drop(&self)`
- [L234](../../rust/export/crates/gpu/src/device.rs#L234) `pub fn is_lost(&self) -> bool`
- [L242](../../rust/export/crates/gpu/src/device.rs#L242) `pub fn generation(&self) -> u64`
- [L248](../../rust/export/crates/gpu/src/device.rs#L248) `pub fn adapter(&self) -> &wgpu::Adapter`
- [L253](../../rust/export/crates/gpu/src/device.rs#L253) `pub fn can_support_texture(&self, width: u32, height: u32) -> bool`

## [rust/export/crates/gpu/src/executor/composite.rs](../../rust/export/crates/gpu/src/executor/composite.rs)

- [L6](../../rust/export/crates/gpu/src/executor/composite.rs#L6) `pub(crate) fn render_mask( &mut self, node_id: &str, input: &Port, masks: &[MaskParams], // F-04: false = straight-alpha output for the clip-mask -> // fs_composite consumer; true = premultiplied output for the // effect-mask -> hardware over-blend consumer. premultiply: bool, previous: &HashMap<String, Arc<wgpu::Texture>>, frame_width: u32, frame_height: u32, ) -> Result<Arc<wgpu::Texture>>`
- [L193](../../rust/export/crates/gpu/src/executor/composite.rs#L193) `pub(crate) fn render_composite( &mut self, node_id: &str, layers: &[CompositeLayer], previous: &HashMap<String, Arc<wgpu::Texture>>, frame_width: u32, frame_height: u32, frame_idx: u64, background_color: [f32; 4], ) -> Result<Arc<wgpu::Texture>>`
- [L608](../../rust/export/crates/gpu/src/executor/composite.rs#L608) `pub(crate) fn render_adjustment( &mut self, node_id: &str, input: &Port, effects: &[EffectOp], _opacity: f64, previous: &HashMap<String, Arc<wgpu::Texture>>, frame_width: u32, frame_height: u32, ) -> Result<Arc<wgpu::Texture>>`
- [L721](../../rust/export/crates/gpu/src/executor/composite.rs#L721) `pub(crate) fn render_global_grading( &mut self, node_id: &str, input: &Port, params: &GlobalGradingParams, previous: &HashMap<String, Arc<wgpu::Texture>>, ) -> Result<Arc<wgpu::Texture>>`

## [rust/export/crates/gpu/src/executor/core.rs](../../rust/export/crates/gpu/src/executor/core.rs)

- [L6](../../rust/export/crates/gpu/src/executor/core.rs#L6) `pub fn new(device: GpuDevice) -> Self`
- [L112](../../rust/export/crates/gpu/src/executor/core.rs#L112) `pub fn set_cold_first_frame_wait(&mut self, budget: std::time::Duration)`
- [L117](../../rust/export/crates/gpu/src/executor/core.rs#L117) `pub fn set_cancel_token(&mut self, cancel: tokio_util::sync::CancellationToken)`
- [L124](../../rust/export/crates/gpu/src/executor/core.rs#L124) `pub fn set_font_store( &mut self, store: std::sync::Arc<ner_evaluation::text_renderer::FontStore>, )`
- [L133](../../rust/export/crates/gpu/src/executor/core.rs#L133) `pub fn set_matte_provider( &mut self, provider: Option<Arc<dyn ner_mask_intel::MatteFrameProvider>>, )`
- [L142](../../rust/export/crates/gpu/src/executor/core.rs#L142) `pub(crate) fn is_cancelled(&self) -> bool`
- [L152](../../rust/export/crates/gpu/src/executor/core.rs#L152) `pub fn is_device_lost(&self) -> bool`
- [L157](../../rust/export/crates/gpu/src/executor/core.rs#L157) `pub fn set_live_tick(&mut self, tick: u64)`
- [L169](../../rust/export/crates/gpu/src/executor/core.rs#L169) `pub(crate) fn record_fetch_failure( &mut self, node_id: &str, src: &str, local_time_ms: f64, reason: GpuFetchFailureReason, )`
- [L188](../../rust/export/crates/gpu/src/executor/core.rs#L188) `pub fn take_fetch_failures(&mut self) -> Vec<GpuFetchFailure>`
- [L193](../../rust/export/crates/gpu/src/executor/core.rs#L193) `pub fn take_live_underruns(&mut self) -> u64`
- [L199](../../rust/export/crates/gpu/src/executor/core.rs#L199) `pub fn last_node_timings(&self) -> GpuNodeTimings`
- [L211](../../rust/export/crates/gpu/src/executor/core.rs#L211) `pub fn execute_to_textures( &mut self, graph: &RenderGraph, frame_providers: &HashMap<String, Arc<dyn FrameProvider>>, frame_idx: u64, exec_idx: usize, ) -> Result<(Arc<wgpu::Texture>, Option<Arc<wgpu::Texture>>)>`
- [L235](../../rust/export/crates/gpu/src/executor/core.rs#L235) `fn estimated_frame_vram_bytes(&self, graph: &RenderGraph, include_readback: bool) -> u64`
- [L257](../../rust/export/crates/gpu/src/executor/core.rs#L257) `fn admit_frame_vram( &mut self, graph: &RenderGraph, include_readback: bool, ) -> Result<ner_protocol::vram::VramReservation>`
- [L293](../../rust/export/crates/gpu/src/executor/core.rs#L293) `fn execute_to_textures_with_lease( &mut self, graph: &RenderGraph, frame_providers: &HashMap<String, Arc<dyn FrameProvider>>, frame_idx: u64, _exec_idx: usize, include_readback: bool, ) -> Result<( Arc<wgpu::Texture>, Option<Arc<wgpu::Texture>>, ner_protocol::vram::VramReservation, )>`
- [L498](../../rust/export/crates/gpu/src/executor/core.rs#L498) `pub(crate) fn pool_reuse_ready(&self) -> bool`
- [L508](../../rust/export/crates/gpu/src/executor/core.rs#L508) `pub(crate) fn seal_pool_fence(&self)`
- [L519](../../rust/export/crates/gpu/src/executor/core.rs#L519) `fn pool_budget(&self, tier: ner_protocol::resource_pressure::ResourcePressureTier) -> usize`
- [L530](../../rust/export/crates/gpu/src/executor/core.rs#L530) `fn pool_try_insert( &self, pool: &mut HashMap<TexturePoolKey, Vec<Arc<wgpu::Texture>>>, total: &mut usize, pool_bytes: &mut usize, max_pool_bytes: usize, texture: Arc<wgpu::Texture>, ) -> bool`
- [L585](../../rust/export/crates/gpu/src/executor/core.rs#L585) `pub(crate) fn recycle_texture_if_unused(&self, texture: Arc<wgpu::Texture>)`
- [L621](../../rust/export/crates/gpu/src/executor/core.rs#L621) `fn inject_adjustment_accumulator( &mut self, adj_node_id: &str, graph: &RenderGraph, node_map: &HashMap<&str, &RenderNode>, outputs: &mut HashMap<String, Arc<wgpu::Texture>>, frame_providers: &HashMap<String, Arc<dyn FrameProvider>>, frame_idx: u64, exec_idx: usize, ) -> Result<()>`
- [L673](../../rust/export/crates/gpu/src/executor/core.rs#L673) `fn ensure_node_executed( &mut self, node_id: &str, graph: &RenderGraph, node_map: &HashMap<&str, &RenderNode>, outputs: &mut HashMap<String, Arc<wgpu::Texture>>, frame_providers: &HashMap<String, Arc<dyn FrameProvider>>, frame_idx: u64, exec_idx: usize, ) -> Result<()>`
- [L743](../../rust/export/crates/gpu/src/executor/core.rs#L743) `pub fn execute_to_texture( &mut self, graph: &RenderGraph, frame_providers: &HashMap<String, Arc<dyn FrameProvider>>, frame_idx: u64, exec_idx: usize, ) -> Result<Arc<wgpu::Texture>>`
- [L759](../../rust/export/crates/gpu/src/executor/core.rs#L759) `pub fn check_working_format_support(&self, format: wgpu::TextureFormat) -> Result<()>`
- [L783](../../rust/export/crates/gpu/src/executor/core.rs#L783) `fn readback_output_rgba8( &self, texture: &wgpu::Texture, graph: &RenderGraph, frame_idx: u64, ) -> Result<Vec<u8>>`
- [L807](../../rust/export/crates/gpu/src/executor/core.rs#L807) `fn readback_output_working( &self, texture: &wgpu::Texture, graph: &RenderGraph, frame_idx: u64, ) -> Result<Vec<u8>>`
- [L823](../../rust/export/crates/gpu/src/executor/core.rs#L823) `pub fn execute_with_textures( &mut self, graph: &RenderGraph, frame_providers: &HashMap<String, Arc<dyn FrameProvider>>, frame_idx: u64, exec_idx: usize, readback: bool, ) -> Result<(Option<Vec<u8>>, Arc<wgpu::Texture>, Option<Arc<wgpu::Texture>>)>`
- [L853](../../rust/export/crates/gpu/src/executor/core.rs#L853) `pub fn execute( &mut self, graph: &RenderGraph, frame_providers: &HashMap<String, Arc<dyn FrameProvider>>, frame_idx: u64, exec_idx: usize, ) -> Result<Vec<u8>>`
- [L1028](../../rust/export/crates/gpu/src/executor/core.rs#L1028) `pub(crate) fn execute_node( &mut self, node: &RenderNode, previous: &HashMap<String, Arc<wgpu::Texture>>, graph: &RenderGraph, frame_providers: &HashMap<String, Arc<dyn FrameProvider>>, frame_idx: u64, exec_idx: usize, ) -> Result<Arc<wgpu::Texture>>`
- [L1198](../../rust/export/crates/gpu/src/executor/core.rs#L1198) `pub(crate) fn execute_node_inner( &mut self, node: &RenderNode, previous: &HashMap<String, Arc<wgpu::Texture>>, graph: &RenderGraph, frame_providers: &HashMap<String, Arc<dyn FrameProvider>>, frame_idx: u64, _exec_idx: usize, ) -> Result<Arc<wgpu::Texture>>`

## [rust/export/crates/gpu/src/executor/effects/coverage.rs](../../rust/export/crates/gpu/src/executor/effects/coverage.rs)

- [L52](../../rust/export/crates/gpu/src/executor/effects/coverage.rs#L52) `pub fn supports_shader_kind(kind: &str) -> bool`
- [L56](../../rust/export/crates/gpu/src/executor/effects/coverage.rs#L56) `fn family(kind: &str) -> Option<&'static str>`
- [L79](../../rust/export/crates/gpu/src/executor/effects/coverage.rs#L79) `pub(crate) fn extra_shader_body(kind: &str) -> Option<&'static str>`
- [L89](../../rust/export/crates/gpu/src/executor/effects/coverage.rs#L89) `pub(crate) fn pack_extra_params(kind: &str, p: &EffectParams, out: &mut [f32]) -> bool`
- [L283](../../rust/export/crates/gpu/src/executor/effects/coverage.rs#L283) `fn every_extra_kind_has_a_body_and_a_packer()`
- [L296](../../rust/export/crates/gpu/src/executor/effects/coverage.rs#L296) `fn unknown_kind_is_not_claimed()`

## [rust/export/crates/gpu/src/executor/effects/mod.rs](../../rust/export/crates/gpu/src/executor/effects/mod.rs)

- [L14](../../rust/export/crates/gpu/src/executor/effects/mod.rs#L14) `pub fn has_shader_for(kind: &str) -> bool`
- [L25](../../rust/export/crates/gpu/src/executor/effects/mod.rs#L25) `pub(crate) fn effect_axis_passes(effect: &EffectOp) -> Vec<f32>`
- [L41](../../rust/export/crates/gpu/src/executor/effects/mod.rs#L41) `pub(crate) fn run_effect_passes( &mut self, effect: &EffectOp, pipeline: &wgpu::RenderPipeline, layout: &wgpu::BindGroupLayout, mut input: Arc<wgpu::Texture>, width: u32, height: u32, label: &str, format: wgpu::TextureFormat, ) -> Result<Arc<wgpu::Texture>>`
- [L98](../../rust/export/crates/gpu/src/executor/effects/mod.rs#L98) `pub(crate) fn render_effect_stack( &mut self, node_id: &str, input: &Port, effects: &[EffectOp], previous: &HashMap<String, Arc<wgpu::Texture>>, ) -> Result<Arc<wgpu::Texture>>`
- [L256](../../rust/export/crates/gpu/src/executor/effects/mod.rs#L256) `fn effect(kind: &str, radius: f32, dims: f32) -> EffectOp`
- [L271](../../rust/export/crates/gpu/src/executor/effects/mod.rs#L271) `fn both_axes_blur_is_split_into_horizontal_then_vertical()`
- [L280](../../rust/export/crates/gpu/src/executor/effects/mod.rs#L280) `fn single_axis_blur_and_other_effects_stay_one_pass()`

## [rust/export/crates/gpu/src/executor/effects/params.rs](../../rust/export/crates/gpu/src/executor/effects/params.rs)

- [L9](../../rust/export/crates/gpu/src/executor/effects/params.rs#L9) `pub(crate) fn build_effect_params_with_dims( &self, effect: &EffectOp, gaussian_dimensions: f32, ) -> Vec<u8>`

## [rust/export/crates/gpu/src/executor/effects/shader.rs](../../rust/export/crates/gpu/src/executor/effects/shader.rs)

- [L26](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L26) `pub(crate) fn fp16_effect_fragment_shader(effect: &EffectOp) -> Result<String>`
- [L43](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L43) `pub(crate) fn effect_fragment_shader(effect: &EffectOp) -> Result<String>`
- [L81](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L81) `fn srgb_to_linear(c: f32) -> f32`
- [L88](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L88) `fn linear_to_srgb(c: f32) -> f32`
- [L98](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L98) `fn sample_byte(uv: vec2<f32>) -> vec4<f32>`
- [L105](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L105) `fn emit_byte(rgb: vec3<f32>, a: f32) -> vec4<f32>`
- [L110](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L110) `fn fs_effect(input: VertexOutput) -> @location(0) vec4<f32>`
- [L1034](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1034) `fn lc_clamp3(c: vec3<f32>) -> vec3<f32>`
- [L1035](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1035) `fn lc_brightness(k: f32, c: vec3<f32>) -> vec3<f32>`
- [L1036](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1036) `fn lc_contrast(k: f32, c: vec3<f32>) -> vec3<f32>`
- [L1037](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1037) `fn lc_mat3(r0: vec3<f32>, r1: vec3<f32>, r2: vec3<f32>, c: vec3<f32>) -> vec3<f32>`
- [L1040](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1040) `fn lc_saturate(k: f32, c: vec3<f32>) -> vec3<f32>`
- [L1046](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1046) `fn lc_sepia(k: f32, c: vec3<f32>) -> vec3<f32>`
- [L1053](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1053) `fn lc_look_full(code: f32, c: vec3<f32>) -> vec3<f32>`
- [L1060](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1060) `fn lc_apply_look(code: f32, intensity: f32, c: vec3<f32>) -> vec3<f32>`
- [L1067](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1067) `fn lc_hue2rgb(tIn: f32, p: f32, q: f32) -> f32`
- [L1077](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1077) `fn lc_hsl2rgb(c: vec3<f32>) -> vec3<f32>`
- [L1088](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1088) `fn lc_rgb2hsl(cIn: vec3<f32>) -> vec3<f32>`
- [L1115](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1115) `fn lc_rgb_curve(c0: vec4<f32>, c1: vec4<f32>, c2: vec4<f32>, c3: vec4<f32>, count: f32, x: f32) -> f32`
- [L1190](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1190) `fn lc_hs_linear(v0: vec4<f32>, v1: vec4<f32>, v2: vec4<f32>, v3: vec4<f32>, v4: vec4<f32>, count: f32, inputX: f32) -> f32`
- [L1218](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1218) `fn lc_hs_hue(v0: vec4<f32>, v1: vec4<f32>, v2: vec4<f32>, v3: vec4<f32>, v4: vec4<f32>, count: f32, inputX: f32) -> f32`
- [L1254](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1254) `fn lc_hue_weight(v0: vec4<f32>, v1: vec4<f32>, v2: vec4<f32>, v3: vec4<f32>, v4: vec4<f32>, count: f32, pixelHue: f32) -> f32`
- [L1282](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1282) `fn lc_hsl_key_mask(uv: vec2<f32>, hueMin: f32, hueMax: f32, satMin: f32, satMax: f32, lumMin: f32, lumMax: f32, feather: f32) -> f32`
- [L1325](../../rust/export/crates/gpu/src/executor/effects/shader.rs#L1325) `fn lc_hsl_cleaned_mask(uv: vec2<f32>, radius: f32, hueMin: f32, hueMax: f32, satMin: f32, satMax: f32, lumMin: f32, lumMax: f32, feather: f32) -> f32`

## [rust/export/crates/gpu/src/executor/fp16.rs](../../rust/export/crates/gpu/src/executor/fp16.rs)

- [L37](../../rust/export/crates/gpu/src/executor/fp16.rs#L37) `fn fp16_transition_entry(kind: &str) -> Option<&'static str>`
- [L57](../../rust/export/crates/gpu/src/executor/fp16.rs#L57) `fn fs_fp16_preview(input: VertexOutput) -> @location(0) vec4<f32>`
- [L65](../../rust/export/crates/gpu/src/executor/fp16.rs#L65) `fn linear_premultiplied(color: [f32; 4]) -> wgpu::Color`
- [L75](../../rust/export/crates/gpu/src/executor/fp16.rs#L75) `fn f16_bytes_for_linear_premultiplied(color: [f32; 4], out: &mut Vec<u8>)`
- [L91](../../rust/export/crates/gpu/src/executor/fp16.rs#L91) `pub fn convert_fp16_for_preview( &mut self, source: &wgpu::Texture, ) -> Result<Arc<wgpu::Texture>>`
- [L185](../../rust/export/crates/gpu/src/executor/fp16.rs#L185) `fn check_fp16_effects(node_id: &str, effects: &[EffectOp]) -> Result<()>`
- [L199](../../rust/export/crates/gpu/src/executor/fp16.rs#L199) `fn check_fp16_graph( graph: &RenderGraph, providers: &HashMap<String, Arc<dyn FrameProvider>>, ) -> Result<()>`
- [L278](../../rust/export/crates/gpu/src/executor/fp16.rs#L278) `fn clear_fp16_target( &self, width: u32, height: u32, label: &str, color: wgpu::Color, ) -> Arc<wgpu::Texture>`
- [L306](../../rust/export/crates/gpu/src/executor/fp16.rs#L306) `fn copy_fp16_target(&self, src: &wgpu::Texture, label: &str) -> Arc<wgpu::Texture>`
- [L330](../../rust/export/crates/gpu/src/executor/fp16.rs#L330) `fn fp16_composite_pipeline(&mut self) -> Result<Arc<PipelinePair>>`
- [L393](../../rust/export/crates/gpu/src/executor/fp16.rs#L393) `fn composite_fp16_layer( &mut self, dst: &wgpu::Texture, src: &wgpu::Texture, layer: &CompositeLayer, frame_width: u32, frame_height: u32, ) -> Result<Arc<wgpu::Texture>>`
- [L498](../../rust/export/crates/gpu/src/executor/fp16.rs#L498) `fn render_composite_fp16( &mut self, node_id: &str, layers: &[CompositeLayer], previous: &HashMap<String, Arc<wgpu::Texture>>, frame_width: u32, frame_height: u32, background_color: [f32; 4], ) -> Result<Arc<wgpu::Texture>>`
- [L528](../../rust/export/crates/gpu/src/executor/fp16.rs#L528) `fn create_shape_fp16( &self, node_id: &str, color: [f32; 4], width: f32, height: f32, border_radius_norm: f32, ) -> Result<Arc<wgpu::Texture>>`
- [L566](../../rust/export/crates/gpu/src/executor/fp16.rs#L566) `fn render_effect_stack_fp16( &mut self, node_id: &str, input: &Port, effects: &[EffectOp], previous: &HashMap<String, Arc<wgpu::Texture>>, ) -> Result<Arc<wgpu::Texture>>`
- [L631](../../rust/export/crates/gpu/src/executor/fp16.rs#L631) `fn render_adjustment_fp16( &mut self, node_id: &str, input: &Port, effects: &[EffectOp], previous: &HashMap<String, Arc<wgpu::Texture>>, frame_width: u32, frame_height: u32, ) -> Result<Arc<wgpu::Texture>>`
- [L699](../../rust/export/crates/gpu/src/executor/fp16.rs#L699) `fn render_global_grading_fp16( &mut self, node_id: &str, input: &Port, params: &GlobalGradingParams, previous: &HashMap<String, Arc<wgpu::Texture>>, ) -> Result<Arc<wgpu::Texture>>`
- [L760](../../rust/export/crates/gpu/src/executor/fp16.rs#L760) `fn create_fp16_mask_pipeline(&mut self) -> Result<()>`
- [L851](../../rust/export/crates/gpu/src/executor/fp16.rs#L851) `fn render_mask_fp16( &mut self, node_id: &str, input: &Port, masks: &[MaskParams], previous: &HashMap<String, Arc<wgpu::Texture>>, frame_width: u32, frame_height: u32, ) -> Result<Arc<wgpu::Texture>>`
- [L999](../../rust/export/crates/gpu/src/executor/fp16.rs#L999) `fn render_text_node_fp16( &mut self, node_id: &str, typography: &ner_evaluation::types::EvaluatedTypography, opacity: f64, bounds: (f64, f64, f64, f64), frame_idx: u64, ) -> Result<Arc<wgpu::Texture>>`
- [L1079](../../rust/export/crates/gpu/src/executor/fp16.rs#L1079) `fn fp16_transition_pipeline(&mut self, entry: &str) -> Result<Arc<PipelinePair>>`
- [L1111](../../rust/export/crates/gpu/src/executor/fp16.rs#L1111) `fn render_transition_fp16( &mut self, node_id: &str, input_a: &Port, input_b: &Port, progress: f64, kind: &str, params: &HashMap<String, f64>, dest_rect_a: Option<LayerRect>, dest_rect_b: Option<LayerRect>, canvas_w: u32, canvas_h: u32, previous: &HashMap<String, Arc<wgpu::Texture>>, ) -> Result<Arc<wgpu::Texture>>`
- [L1252](../../rust/export/crates/gpu/src/executor/fp16.rs#L1252) `fn fp16_temporal_pipeline(&mut self) -> Result<Arc<PipelinePair>>`
- [L1285](../../rust/export/crates/gpu/src/executor/fp16.rs#L1285) `fn blend_fp16_temporal( &mut self, primary: &wgpu::Texture, neighbour: &wgpu::Texture, weight: f32, label: &str, ) -> Result<wgpu::Texture>`
- [L1348](../../rust/export/crates/gpu/src/executor/fp16.rs#L1348) `fn upload_profiled_fp16_media( &mut self, frame: &ner_color::frame::CanonicalFrame, label: &str, ) -> Result<wgpu::Texture>`
- [L1362](../../rust/export/crates/gpu/src/executor/fp16.rs#L1362) `pub(crate) fn execute_fp16_to_textures( &mut self, graph: &RenderGraph, providers: &HashMap<String, Arc<dyn FrameProvider>>, frame_idx: u64, ) -> Result<(Arc<wgpu::Texture>, Option<Arc<wgpu::Texture>>)>`

## [rust/export/crates/gpu/src/executor/matte_texture.rs](../../rust/export/crates/gpu/src/executor/matte_texture.rs)

- [L25](../../rust/export/crates/gpu/src/executor/matte_texture.rs#L25) `pub(crate) fn resolve_matte_bindings( &mut self, masks: &[MaskParams], ) -> Result<Vec<MatteBinding>>`
- [L90](../../rust/export/crates/gpu/src/executor/matte_texture.rs#L90) `fn upload_matte(&self, frame: &MatteFrame) -> Result<wgpu::Texture>`

## [rust/export/crates/gpu/src/executor/media.rs](../../rust/export/crates/gpu/src/executor/media.rs)

- [L6](../../rust/export/crates/gpu/src/executor/media.rs#L6) `pub(crate) fn decode_and_upload( &mut self, node_id: &str, src: &str, provider_key: &str, local_time_ms: f64, width: f32, height: f32, providers: &HashMap<String, Arc<dyn FrameProvider>>, frame_idx: u64, ) -> Result<Arc<wgpu::Texture>>`
- [L645](../../rust/export/crates/gpu/src/executor/media.rs#L645) `pub(crate) fn hold_last_good_media(&mut self, hold_key: String, texture: Arc<wgpu::Texture>)`
- [L707](../../rust/export/crates/gpu/src/executor/media.rs#L707) `pub(crate) fn texture_bytes(texture: &wgpu::Texture) -> usize`
- [L720](../../rust/export/crates/gpu/src/executor/media.rs#L720) `pub(crate) fn last_good_media_for(&mut self, hold_key: &str) -> Option<Arc<wgpu::Texture>>`
- [L747](../../rust/export/crates/gpu/src/executor/media.rs#L747) `pub fn invalidate_held_media(&mut self)`
- [L764](../../rust/export/crates/gpu/src/executor/media.rs#L764) `pub fn cold_warm_window_count(&self) -> usize`
- [L769](../../rust/export/crates/gpu/src/executor/media.rs#L769) `pub fn held_media_count(&self) -> usize`
- [L774](../../rust/export/crates/gpu/src/executor/media.rs#L774) `pub fn held_media_bytes(&self) -> usize`

## [rust/export/crates/gpu/src/executor/passes.rs](../../rust/export/crates/gpu/src/executor/passes.rs)

- [L7](../../rust/export/crates/gpu/src/executor/passes.rs#L7) `fn upload_scratch_limit() -> usize`
- [L17](../../rust/export/crates/gpu/src/executor/passes.rs#L17) `pub(crate) fn shader(&self, name: &str) -> Result<&wgpu::ShaderModule>`
- [L26](../../rust/export/crates/gpu/src/executor/passes.rs#L26) `pub(crate) fn create_render_target( &self, width: u32, height: u32, label: &str, ) -> (wgpu::Texture, wgpu::TextureView)`
- [L36](../../rust/export/crates/gpu/src/executor/passes.rs#L36) `pub(crate) fn create_render_target_for_format( &self, width: u32, height: u32, label: &str, format: TextureFormat, ) -> (wgpu::Texture, wgpu::TextureView)`
- [L108](../../rust/export/crates/gpu/src/executor/passes.rs#L108) `pub(crate) fn write_texture_aligned( &self, texture: &wgpu::Texture, data: &[u8], width: u32, height: u32, label: &str, )`
- [L235](../../rust/export/crates/gpu/src/executor/passes.rs#L235) `pub(crate) fn write_texture_fp16_aligned( &self, texture: &wgpu::Texture, data: &[u8], width: u32, height: u32, label: &str, )`
- [L331](../../rust/export/crates/gpu/src/executor/passes.rs#L331) `pub(crate) fn dump_png_diag(label: &str, rgba: &[u8], width: u32, height: u32)`
- [L358](../../rust/export/crates/gpu/src/executor/passes.rs#L358) `pub fn submission_count(&self) -> u64`
- [L362](../../rust/export/crates/gpu/src/executor/passes.rs#L362) `fn new_batch_encoder(&self) -> wgpu::CommandEncoder`
- [L374](../../rust/export/crates/gpu/src/executor/passes.rs#L374) `pub(crate) fn flush_submission_batch(&self)`
- [L391](../../rust/export/crates/gpu/src/executor/passes.rs#L391) `pub(crate) fn with_batch_encoder<R>( &self, record: impl FnOnce(&mut wgpu::CommandEncoder) -> R, ) -> R`
- [L415](../../rust/export/crates/gpu/src/executor/passes.rs#L415) `pub(crate) fn next_uniform_slot( &self, size: usize, ) -> (Arc<wgpu::Buffer>, u64, std::num::NonZeroU64)`
- [L487](../../rust/export/crates/gpu/src/executor/passes.rs#L487) `pub(crate) fn run_fullscreen_pass( &self, pipeline: &wgpu::RenderPipeline, target_view: &wgpu::TextureView, bind_group: &wgpu::BindGroup, _width: u32, _height: u32, )`
- [L523](../../rust/export/crates/gpu/src/executor/passes.rs#L523) `pub(crate) fn build_fullscreen_pipeline( &self, label: &str, vert_module: &wgpu::ShaderModule, frag_module: &wgpu::ShaderModule, entry_point: &str, layout: &wgpu::BindGroupLayout, ) -> wgpu::RenderPipeline`
- [L537](../../rust/export/crates/gpu/src/executor/passes.rs#L537) `pub(crate) fn build_fullscreen_pipeline_for_format( &self, label: &str, vert_module: &wgpu::ShaderModule, frag_module: &wgpu::ShaderModule, entry_point: &str, layout: &wgpu::BindGroupLayout, target_format: TextureFormat, ) -> wgpu::RenderPipeline`
- [L635](../../rust/export/crates/gpu/src/executor/passes.rs#L635) `pub(crate) fn create_over_blend_pipeline(&mut self) -> Result<()>`
- [L721](../../rust/export/crates/gpu/src/executor/passes.rs#L721) `pub(crate) fn over_blend_composite( &mut self, node_id: &str, i: usize, pre: &wgpu::Texture, effected_masked: &Arc<wgpu::Texture>, w: u32, h: u32, ) -> Result<wgpu::Texture>`
- [L789](../../rust/export/crates/gpu/src/executor/passes.rs#L789) `pub(crate) fn run_blended_load_pass( &self, pipeline: &wgpu::RenderPipeline, target_view: &wgpu::TextureView, bind_group: &wgpu::BindGroup, _width: u32, _height: u32, )`
- [L818](../../rust/export/crates/gpu/src/executor/passes.rs#L818) `pub(crate) fn copy_pipeline(&mut self) -> Result<Arc<PipelinePair>>`
- [L866](../../rust/export/crates/gpu/src/executor/passes.rs#L866) `pub(crate) fn create_blank_texture( &self, width: u32, height: u32, ) -> Result<Arc<wgpu::Texture>>`
- [L908](../../rust/export/crates/gpu/src/executor/passes.rs#L908) `pub fn readback_rgba8_delivery( &self, texture: &wgpu::Texture, width: u32, height: u32, ) -> Result<Vec<u8>>`
- [L920](../../rust/export/crates/gpu/src/executor/passes.rs#L920) `pub(crate) fn readback_texture( &self, texture: &wgpu::Texture, width: u32, height: u32, frame_idx: u64, ) -> Result<Vec<u8>>`

## [rust/export/crates/gpu/src/executor/pipelines/effects.rs](../../rust/export/crates/gpu/src/executor/pipelines/effects.rs)

- [L6](../../rust/export/crates/gpu/src/executor/pipelines/effects.rs#L6) `pub(crate) fn get_or_create_perspective_pipeline( &mut self, kind: &str, ) -> Result<Arc<PipelinePair>>`
- [L83](../../rust/export/crates/gpu/src/executor/pipelines/effects.rs#L83) `pub(crate) fn get_or_create_distortion_pipeline( &mut self, kind: &str, ) -> Result<Arc<PipelinePair>>`
- [L160](../../rust/export/crates/gpu/src/executor/pipelines/effects.rs#L160) `pub(crate) fn get_or_create_overlay_pipeline( &mut self, kind: &str, ) -> Result<Arc<PipelinePair>>`
- [L237](../../rust/export/crates/gpu/src/executor/pipelines/effects.rs#L237) `pub(crate) fn get_or_create_wipe_pipeline(&mut self, kind: &str) -> Result<Arc<PipelinePair>>`
- [L310](../../rust/export/crates/gpu/src/executor/pipelines/effects.rs#L310) `pub(crate) fn get_or_create_transform_pipeline( &mut self, kind: &str, ) -> Result<Arc<PipelinePair>>`
- [L387](../../rust/export/crates/gpu/src/executor/pipelines/effects.rs#L387) `pub(crate) fn grading_pipeline(&mut self) -> Result<Arc<PipelinePair>>`
- [L394](../../rust/export/crates/gpu/src/executor/pipelines/effects.rs#L394) `pub(crate) fn grading_pipeline_for_format( &mut self, target_format: wgpu::TextureFormat, ) -> Result<Arc<PipelinePair>>`
- [L475](../../rust/export/crates/gpu/src/executor/pipelines/effects.rs#L475) `pub(crate) fn effect_pipeline(&mut self, effect: &EffectOp) -> Result<Arc<PipelinePair>>`
- [L482](../../rust/export/crates/gpu/src/executor/pipelines/effects.rs#L482) `pub(crate) fn effect_pipeline_for_format( &mut self, effect: &EffectOp, target_format: wgpu::TextureFormat, ) -> Result<Arc<PipelinePair>>`

## [rust/export/crates/gpu/src/executor/pipelines/transitions.rs](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs)

- [L6](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L6) `pub(crate) fn create_dissolve_pipeline(&mut self, additive: bool) -> Result<()>`
- [L93](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L93) `pub(crate) fn blend_layout(&self, label: &str) -> wgpu::BindGroupLayout`
- [L139](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L139) `pub(crate) fn create_non_additive_pipeline(&mut self) -> Result<()>`
- [L165](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L165) `pub(crate) fn create_film_dissolve_pipeline(&mut self) -> Result<()>`
- [L191](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L191) `pub(crate) fn create_fi_mosaic_impact_pipeline(&mut self) -> Result<()>`
- [L217](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L217) `pub(crate) fn create_push_pipeline(&mut self) -> Result<()>`
- [L277](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L277) `pub(crate) fn create_wipe_pipeline(&mut self) -> Result<()>`
- [L337](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L337) `pub(crate) fn create_iris_circle_pipeline(&mut self) -> Result<()>`
- [L405](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L405) `pub(crate) fn create_iris_box_pipeline(&mut self) -> Result<()>`
- [L468](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L468) `pub(crate) fn create_clock_wipe_pipeline(&mut self) -> Result<()>`
- [L536](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L536) `pub(crate) fn create_dip_to_black_pipeline(&mut self) -> Result<()>`
- [L604](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L604) `pub(crate) fn create_dip_to_white_pipeline(&mut self) -> Result<()>`
- [L672](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L672) `pub(crate) fn create_star_pipeline(&mut self) -> Result<()>`
- [L732](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L732) `pub(crate) fn create_page_peel_pipeline(&mut self) -> Result<()>`
- [L800](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L800) `pub(crate) fn create_page_turn_pipeline(&mut self) -> Result<()>`
- [L863](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L863) `pub(crate) fn create_iris_diamond_pipeline(&mut self) -> Result<()>`
- [L931](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L931) `pub(crate) fn create_iris_cross_pipeline(&mut self) -> Result<()>`
- [L999](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L999) `pub(crate) fn create_mask_wipe_pipeline(&mut self) -> Result<()>`
- [L1067](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L1067) `pub(crate) fn create_transform_core_pipeline(&mut self) -> Result<()>`
- [L1135](../../rust/export/crates/gpu/src/executor/pipelines/transitions.rs#L1135) `pub(crate) fn create_mask_pipeline(&mut self) -> Result<()>`

## [rust/export/crates/gpu/src/executor/text.rs](../../rust/export/crates/gpu/src/executor/text.rs)

- [L6](../../rust/export/crates/gpu/src/executor/text.rs#L6) `pub(crate) fn create_solid_color( &self, node_id: &str, color: [f32; 4], width: f32, height: f32, border_radius_norm: f32, ) -> Result<Arc<wgpu::Texture>>`
- [L68](../../rust/export/crates/gpu/src/executor/text.rs#L68) `pub(crate) fn render_copy( &mut self, node_id: &str, input: &Port, previous: &HashMap<String, Arc<wgpu::Texture>>, ) -> Result<Arc<wgpu::Texture>>`
- [L135](../../rust/export/crates/gpu/src/executor/text.rs#L135) `pub(crate) fn render_text_node( &mut self, node_id: &str, typography: &ner_evaluation::types::EvaluatedTypography, _position_x: f64, _position_y: f64, opacity: f64, bounds: (f64, f64, f64, f64), graph: &RenderGraph, frame_idx: u64, ) -> Result<Arc<wgpu::Texture>>`
- [L409](../../rust/export/crates/gpu/src/executor/text.rs#L409) `pub(crate) fn downscale_text_raster( &mut self, node_id: &str, src: Arc<wgpu::Texture>, src_w: u32, src_h: u32, rs: f64, frame_idx: u64, ) -> Result<Arc<wgpu::Texture>>`

## [rust/export/crates/gpu/src/executor/transform.rs](../../rust/export/crates/gpu/src/executor/transform.rs)

- [L7](../../rust/export/crates/gpu/src/executor/transform.rs#L7) `pub(crate) fn render_transform( &mut self, node_id: &str, input: &Port, x: f64, y: f64, scale_x: f64, scale_y: f64, rotate: f64, anchor_x: f64, anchor_y: f64, flip_x: bool, flip_y: bool, source_width: f32, source_height: f32, previous: &HashMap<String, Arc<wgpu::Texture>>, frame_idx: u64, ) -> Result<Arc<wgpu::Texture>>`
- [L498](../../rust/export/crates/gpu/src/executor/transform.rs#L498) `pub(crate) fn create_test_texture(&self, label: &str) -> wgpu::Texture`
- [L545](../../rust/export/crates/gpu/src/executor/transform.rs#L545) `pub(crate) fn render_crop( &mut self, node_id: &str, input: &Port, top: f64, right: f64, bottom: f64, left: f64, previous: &HashMap<String, Arc<wgpu::Texture>>, ) -> Result<Arc<wgpu::Texture>>`
- [L620](../../rust/export/crates/gpu/src/executor/transform.rs#L620) `fn fs_crop(input: VertexOutput) -> @location(0) vec4<f32>`

## [rust/export/crates/gpu/src/executor/transitions.rs](../../rust/export/crates/gpu/src/executor/transitions.rs)

- [L10](../../rust/export/crates/gpu/src/executor/transitions.rs#L10) `fn place_on_canvas( &mut self, input: &Port, rect: LayerRect, canvas_w: u32, canvas_h: u32, previous: &HashMap<String, Arc<wgpu::Texture>>, frame_idx: u64, label: &str, ) -> Result<Arc<wgpu::Texture>>`
- [L44](../../rust/export/crates/gpu/src/executor/transitions.rs#L44) `pub(crate) fn render_transition( &mut self, node_id: &str, input_a: &Port, input_b: &Port, progress: f64, kind: &str, params: &HashMap<String, f64>, dest_rect_a: Option<LayerRect>, dest_rect_b: Option<LayerRect>, canvas_w: u32, canvas_h: u32, frame_idx: u64, previous: &HashMap<String, Arc<wgpu::Texture>>, ) -> Result<Arc<wgpu::Texture>>`
- [L1813](../../rust/export/crates/gpu/src/executor/transitions.rs#L1813) `pub fn render_transition_probe( &mut self, kind: &str, progress: f64, params: &HashMap<String, f64>, width: u32, height: u32, ) -> Result<Vec<u8>>`

## [rust/export/crates/gpu/src/executor/types.rs](../../rust/export/crates/gpu/src/executor/types.rs)

- [L8](../../rust/export/crates/gpu/src/executor/types.rs#L8) `pub(crate) fn scale_box_geometry(b: &mut ner_evaluation::types::WordBox, rs: f64)`
- [L26](../../rust/export/crates/gpu/src/executor/types.rs#L26) `pub(crate) fn diag_enabled() -> bool`
- [L35](../../rust/export/crates/gpu/src/executor/types.rs#L35) `pub(crate) fn rounded_rect_hit(px: f64, py: f64, w: f64, h: f64, radius_px: f64) -> bool`
- [L55](../../rust/export/crates/gpu/src/executor/types.rs#L55) `pub(crate) fn should_log_frame(frame_idx: u64) -> bool`
- [L71](../../rust/export/crates/gpu/src/executor/types.rs#L71) `pub(crate) fn media_hold_key(provider_key: &str, node_id: &str) -> String`
- [L79](../../rust/export/crates/gpu/src/executor/types.rs#L79) `pub(crate) fn full_checksum(data: &[u8]) -> u32`
- [L88](../../rust/export/crates/gpu/src/executor/types.rs#L88) `pub(crate) fn average_rgba(data: &[u8]) -> (u8, u8, u8, u8)`
- [L111](../../rust/export/crates/gpu/src/executor/types.rs#L111) `pub(crate) fn log_texture_diag( frame_idx: u64, label: &str, node_id: &str, rgba: &[u8], width: u32, height: u32, )`
- [L133](../../rust/export/crates/gpu/src/executor/types.rs#L133) `pub(crate) fn min_max_rgba(pixels: &[u8]) -> (u8, u8, u8, u8, u8, u8, u8, u8)`
- [L463](../../rust/export/crates/gpu/src/executor/types.rs#L463) `pub(crate) fn pool_max_bytes( tier: ner_protocol::resource_pressure::ResourcePressureTier, integrated_gpu: bool, ) -> usize`
- [L501](../../rust/export/crates/gpu/src/executor/types.rs#L501) `pub(crate) fn lock_batch( state: &Arc<std::sync::Mutex<SubmissionBatchState>>, ) -> std::sync::MutexGuard<'_, SubmissionBatchState>`
- [L527](../../rust/export/crates/gpu/src/executor/types.rs#L527) `pub(crate) fn begin(executor: &RenderGraphExecutor) -> Self`
- [L536](../../rust/export/crates/gpu/src/executor/types.rs#L536) `pub(crate) fn commit(mut self)`
- [L551](../../rust/export/crates/gpu/src/executor/types.rs#L551) `fn drop(&mut self)`
- [L570](../../rust/export/crates/gpu/src/executor/types.rs#L570) `pub fn from_texture(texture: &wgpu::Texture) -> Self`
- [L574](../../rust/export/crates/gpu/src/executor/types.rs#L574) `pub fn bytes(self) -> Option<usize>`
- [L594](../../rust/export/crates/gpu/src/executor/types.rs#L594) `fn pool_keys_isolate_format_and_usage_and_count_bytes()`
- [L619](../../rust/export/crates/gpu/src/executor/types.rs#L619) `pub(crate) fn mask_wipe_variant(kind: &str) -> (u32, f32, f32, f32, f32, f32, f32, f32, f32)`
- [L685](../../rust/export/crates/gpu/src/executor/types.rs#L685) `pub(crate) fn perspective_entry_point(kind: &str) -> &'static str`
- [L699](../../rust/export/crates/gpu/src/executor/types.rs#L699) `pub(crate) fn distortion_entry_point(kind: &str) -> &'static str`
- [L717](../../rust/export/crates/gpu/src/executor/types.rs#L717) `pub(crate) fn overlay_entry_point(kind: &str) -> &'static str`
- [L738](../../rust/export/crates/gpu/src/executor/types.rs#L738) `pub(crate) fn wipe_entry_point(kind: &str) -> &'static str`
- [L752](../../rust/export/crates/gpu/src/executor/types.rs#L752) `pub(crate) fn transform_variant(kind: &str) -> (u32, f32, f32, f32, f32)`
- [L766](../../rust/export/crates/gpu/src/executor/types.rs#L766) `pub(crate) fn transform_entry_point(kind: &str) -> &'static str`
- [L797](../../rust/export/crates/gpu/src/executor/types.rs#L797) `pub(crate) fn adjustment_below_layers<'a>( graph: &'a ner_render_graph::RenderGraph, adjustment_id: &str, ) -> Result<&'a [CompositeLayer]>`
- [L810](../../rust/export/crates/gpu/src/executor/types.rs#L810) `pub(crate) fn topological_order(graph: &ner_render_graph::RenderGraph) -> Result<Vec<&str>>`
- [L895](../../rust/export/crates/gpu/src/executor/types.rs#L895) `pub(crate) fn blend_mode_to_f32(mode: &BlendMode) -> f32`
- [L933](../../rust/export/crates/gpu/src/executor/types.rs#L933) `pub(crate) fn crop_rgba( frame: &[u8], frame_w: u32, frame_h: u32, bounds: (f64, f64, f64, f64), ) -> Option<(Vec<u8>, u32, u32)>`

## [rust/export/crates/gpu/src/parity_probe.rs](../../rust/export/crates/gpu/src/parity_probe.rs)

- [L27](../../rust/export/crates/gpu/src/parity_probe.rs#L27) `fn acquire_device() -> Result<GpuDevice>`
- [L43](../../rust/export/crates/gpu/src/parity_probe.rs#L43) `pub fn render_effect_probe( kind: &str, params: &EffectParams, input_rgba: &[u8], width: u32, height: u32, ) -> Result<Vec<u8>>`
- [L74](../../rust/export/crates/gpu/src/parity_probe.rs#L74) `pub fn render_transition_probe_with_frames( kind: &str, progress: f64, params: &HashMap<String, f64>, a_rgba: &[u8], b_rgba: &[u8], width: u32, height: u32, ) -> Result<Vec<u8>>`

## [rust/export/crates/gpu/src/readback_ring.rs](../../rust/export/crates/gpu/src/readback_ring.rs)

- [L86](../../rust/export/crates/gpu/src/readback_ring.rs#L86) `pub fn buffer(&self) -> &wgpu::Buffer`
- [L92](../../rust/export/crates/gpu/src/readback_ring.rs#L92) `pub fn padded_row_pitch(&self) -> u32`
- [L98](../../rust/export/crates/gpu/src/readback_ring.rs#L98) `pub fn mark_mapped(&mut self)`
- [L103](../../rust/export/crates/gpu/src/readback_ring.rs#L103) `pub fn mark_unmapped(&mut self)`
- [L108](../../rust/export/crates/gpu/src/readback_ring.rs#L108) `pub fn release(self)`
- [L114](../../rust/export/crates/gpu/src/readback_ring.rs#L114) `fn drop(&mut self)`
- [L155](../../rust/export/crates/gpu/src/readback_ring.rs#L155) `fn compute_free_bytes(free: &[ReadbackSlot]) -> u64`
- [L161](../../rust/export/crates/gpu/src/readback_ring.rs#L161) `fn sync_accounting_locked( accounting: &SubsystemAccounting, free: &[ReadbackSlot], in_flight_bytes: &AtomicU64, )`
- [L172](../../rust/export/crates/gpu/src/readback_ring.rs#L172) `pub fn row_pitch_for_format(width: u32, format: wgpu::TextureFormat) -> Option<u32>`
- [L185](../../rust/export/crates/gpu/src/readback_ring.rs#L185) `pub fn new() -> Self`
- [L191](../../rust/export/crates/gpu/src/readback_ring.rs#L191) `pub fn with_capacity(capacity: usize) -> Self`
- [L234](../../rust/export/crates/gpu/src/readback_ring.rs#L234) `fn add_in_flight(&self, bytes: u64)`
- [L238](../../rust/export/crates/gpu/src/readback_ring.rs#L238) `fn release_in_flight_locked(&self, bytes: u64)`
- [L246](../../rust/export/crates/gpu/src/readback_ring.rs#L246) `fn release_in_flight_and_sync(&self, bytes: u64)`
- [L252](../../rust/export/crates/gpu/src/readback_ring.rs#L252) `fn sync_accounting(&self)`
- [L259](../../rust/export/crates/gpu/src/readback_ring.rs#L259) `pub fn acquire_leased( &self, device: &wgpu::Device, width: u32, height: u32, ) -> ReadbackLease<'_>`
- [L269](../../rust/export/crates/gpu/src/readback_ring.rs#L269) `pub fn acquire_leased_for_format( &self, device: &wgpu::Device, width: u32, height: u32, format: wgpu::TextureFormat, ) -> ReadbackLease<'_>`
- [L293](../../rust/export/crates/gpu/src/readback_ring.rs#L293) `pub fn acquire(&self, device: &wgpu::Device, width: u32, height: u32) -> (wgpu::Buffer, u32)`
- [L298](../../rust/export/crates/gpu/src/readback_ring.rs#L298) `pub fn acquire_for_format(&self, device: &wgpu::Device, width: u32, height: u32, format: wgpu::TextureFormat) -> (wgpu::Buffer, u32)`
- [L342](../../rust/export/crates/gpu/src/readback_ring.rs#L342) `pub fn release(&self, buffer: wgpu::Buffer, width: u32, height: u32, padded_row_pitch: u32)`
- [L346](../../rust/export/crates/gpu/src/readback_ring.rs#L346) `pub fn release_for_format(&self, buffer: wgpu::Buffer, width: u32, height: u32, padded_row_pitch: u32, format: wgpu::TextureFormat)`
- [L380](../../rust/export/crates/gpu/src/readback_ring.rs#L380) `fn release_and_push_slot(&self, slot: ReadbackSlot, released_bytes: u64)`
- [L405](../../rust/export/crates/gpu/src/readback_ring.rs#L405) `fn push_slot(&self, slot: ReadbackSlot)`
- [L410](../../rust/export/crates/gpu/src/readback_ring.rs#L410) `pub fn free_slots(&self) -> usize`
- [L415](../../rust/export/crates/gpu/src/readback_ring.rs#L415) `pub fn free_bytes(&self) -> usize`
- [L421](../../rust/export/crates/gpu/src/readback_ring.rs#L421) `pub fn in_flight_bytes(&self) -> u64`
- [L427](../../rust/export/crates/gpu/src/readback_ring.rs#L427) `pub fn accounting_bytes(&self) -> u64`
- [L435](../../rust/export/crates/gpu/src/readback_ring.rs#L435) `pub fn clear(&self)`
- [L443](../../rust/export/crates/gpu/src/readback_ring.rs#L443) `fn default() -> Self`
- [L453](../../rust/export/crates/gpu/src/readback_ring.rs#L453) `fn placeholder(width: u32, height: u32) -> ReadbackSlot`
- [L464](../../rust/export/crates/gpu/src/readback_ring.rs#L464) `fn the_capacity_is_bounded()`
- [L482](../../rust/export/crates/gpu/src/readback_ring.rs#L482) `fn a_zero_capacity_ring_reuses_nothing()`
- [L489](../../rust/export/crates/gpu/src/readback_ring.rs#L489) `fn clearing_releases_every_slot()`
- [L498](../../rust/export/crates/gpu/src/readback_ring.rs#L498) `fn the_default_capacity_is_bounded()`
- [L507](../../rust/export/crates/gpu/src/readback_ring.rs#L507) `fn row_pitch_respects_format_and_alignment()`

## [rust/export/crates/gpu/src/resource_budget.rs](../../rust/export/crates/gpu/src/resource_budget.rs)

- [L39](../../rust/export/crates/gpu/src/resource_budget.rs#L39) `fn the_gpu_budget_is_named_and_positive()`

## [rust/export/crates/gpu/src/shader_cache.rs](../../rust/export/crates/gpu/src/shader_cache.rs)

- [L9](../../rust/export/crates/gpu/src/shader_cache.rs#L9) `pub fn new() -> Self`
- [L16](../../rust/export/crates/gpu/src/shader_cache.rs#L16) `pub fn get(&self, name: &str) -> Option<&wgpu::ShaderModule>`
- [L21](../../rust/export/crates/gpu/src/shader_cache.rs#L21) `pub fn compile( &mut self, device: &wgpu::Device, name: &str, source: &str, ) -> &wgpu::ShaderModule`
- [L36](../../rust/export/crates/gpu/src/shader_cache.rs#L36) `pub fn get_or_compile( &mut self, device: &wgpu::Device, name: &str, source: &str, ) -> &wgpu::ShaderModule`
- [L53](../../rust/export/crates/gpu/src/shader_cache.rs#L53) `pub fn has(&self, name: &str) -> bool`
- [L58](../../rust/export/crates/gpu/src/shader_cache.rs#L58) `pub fn clear(&mut self)`
- [L64](../../rust/export/crates/gpu/src/shader_cache.rs#L64) `fn default() -> Self`

## [rust/export/crates/gpu/src/shaders/common.rs](../../rust/export/crates/gpu/src/shaders/common.rs)

- [L8](../../rust/export/crates/gpu/src/shaders/common.rs#L8) `fn vs_fullscreen_quad(@builtin(vertex_index) idx: u32) -> VertexOutput`
- [L32](../../rust/export/crates/gpu/src/shaders/common.rs#L32) `fn fs_copy(input: VertexOutput) -> @location(0) vec4<f32>`
- [L61](../../rust/export/crates/gpu/src/shaders/common.rs#L61) `fn fs_transform(input: VertexOutput) -> @location(0) vec4<f32>`
- [L145](../../rust/export/crates/gpu/src/shaders/common.rs#L145) `pub fn new( output_width: f32, output_height: f32, position: [f32; 2], scale: [f32; 2], anchor: [f32; 2], rotate_radians: f32, source_width: f32, source_height: f32, flip_x: bool, flip_y: bool, ) -> Self`

## [rust/export/crates/gpu/src/shaders/composite.rs](../../rust/export/crates/gpu/src/shaders/composite.rs)

- [L29](../../rust/export/crates/gpu/src/shaders/composite.rs#L29) `fn dissolve_hash(x: f32, y: f32, seed: f32) -> f32`
- [L38](../../rust/export/crates/gpu/src/shaders/composite.rs#L38) `fn blend_channel(src: f32, dst: f32, mode: i32) -> f32`
- [L124](../../rust/export/crates/gpu/src/shaders/composite.rs#L124) `fn w3c_lum(c: vec3<f32>) -> f32`
- [L125](../../rust/export/crates/gpu/src/shaders/composite.rs#L125) `fn w3c_sat(c: vec3<f32>) -> f32`
- [L126](../../rust/export/crates/gpu/src/shaders/composite.rs#L126) `fn w3c_clip_color(c: vec3<f32>) -> vec3<f32>`
- [L142](../../rust/export/crates/gpu/src/shaders/composite.rs#L142) `fn w3c_set_sat(c: vec3<f32>, s: f32) -> vec3<f32>`
- [L151](../../rust/export/crates/gpu/src/shaders/composite.rs#L151) `fn w3c_set_lum(c: vec3<f32>, l: f32) -> vec3<f32>`
- [L157](../../rust/export/crates/gpu/src/shaders/composite.rs#L157) `fn fs_composite(input: VertexOutput) -> @location(0) vec4<f32>`
- [L305](../../rust/export/crates/gpu/src/shaders/composite.rs#L305) `fn erf(x: f32) -> f32`
- [L318](../../rust/export/crates/gpu/src/shaders/composite.rs#L318) `fn sd_oval(px: f32, py: f32, elem_w: f32, elem_h: f32) -> f32`
- [L330](../../rust/export/crates/gpu/src/shaders/composite.rs#L330) `fn sd_round_rect(px: f32, py: f32, elem_w: f32, elem_h: f32) -> f32`
- [L345](../../rust/export/crates/gpu/src/shaders/composite.rs#L345) `fn sd_polygon(px: f32, py: f32, elem_w: f32, elem_h: f32) -> f32`
- [L391](../../rust/export/crates/gpu/src/shaders/composite.rs#L391) `fn mask_sdf(px: f32, py: f32, elem_w: f32, elem_h: f32) -> f32`
- [L406](../../rust/export/crates/gpu/src/shaders/composite.rs#L406) `fn combine_start(mode: f32) -> f32`
- [L414](../../rust/export/crates/gpu/src/shaders/composite.rs#L414) `fn combine_cov(a0: f32, m0: f32, mode: f32) -> f32`
- [L431](../../rust/export/crates/gpu/src/shaders/composite.rs#L431) `fn sample_matte(uv: vec2<f32>) -> f32`
- [L454](../../rust/export/crates/gpu/src/shaders/composite.rs#L454) `fn fs_mask(input: VertexOutput) -> @location(0) vec4<f32>`
- [L532](../../rust/export/crates/gpu/src/shaders/composite.rs#L532) `pub fn fp16_mask_fragment() -> String`
- [L589](../../rust/export/crates/gpu/src/shaders/composite.rs#L589) `pub fn new( x: f64, y: f64, width: f64, height: f64, shape: f32, inverted: bool, feather_norm: f64, corner_radius: f64, opacity: f64, point_count: u32, expansion_norm: f64, combine: f32, is_first: bool, matte: [f32; 4], ) -> Self`
- [L657](../../rust/export/crates/gpu/src/shaders/composite.rs#L657) `pub fn new( output_width: f32, output_height: f32, src_rect: [f32; 4], dst_rect: [f32; 4], opacity: f32, blend_mode: f32, blend_mode_param: f32, ) -> Self`

## [rust/export/crates/gpu/src/shaders/dissolve.rs](../../rust/export/crates/gpu/src/shaders/dissolve.rs)

- [L18](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L18) `fn fs_dissolve(input: VertexOutput) -> @location(0) vec4<f32>`
- [L47](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L47) `fn fs_additive_dissolve(input: VertexOutput) -> @location(0) vec4<f32>`
- [L75](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L75) `fn na_luma(c: vec3<f32>) -> f32`
- [L80](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L80) `fn fs_non_additive(input: VertexOutput) -> @location(0) vec4<f32>`
- [L117](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L117) `fn lin_to_srgb(c: f32) -> f32`
- [L121](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L121) `fn srgb_to_lin(c: f32) -> f32`
- [L125](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L125) `fn lin_to_srgb3(v: vec3<f32>) -> vec3<f32>`
- [L128](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L128) `fn srgb_to_lin3(v: vec3<f32>) -> vec3<f32>`
- [L132](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L132) `fn fl_luma(c: vec3<f32>) -> f32`
- [L136](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L136) `fn fl_lin(c: vec3<f32>) -> vec3<f32>`
- [L140](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L140) `fn fl_unlin(c: vec3<f32>) -> vec3<f32>`
- [L145](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L145) `fn fs_film_dissolve(input: VertexOutput) -> @location(0) vec4<f32>`
- [L186](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L186) `fn lin_to_srgb(c: f32) -> f32`
- [L190](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L190) `fn srgb_to_lin(c: f32) -> f32`
- [L194](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L194) `fn lin_to_srgb3(v: vec3<f32>) -> vec3<f32>`
- [L197](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L197) `fn srgb_to_lin3(v: vec3<f32>) -> vec3<f32>`
- [L202](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L202) `fn fs_dip_to_black(input: VertexOutput) -> @location(0) vec4<f32>`
- [L237](../../rust/export/crates/gpu/src/shaders/dissolve.rs#L237) `fn fs_dip_to_white(input: VertexOutput) -> @location(0) vec4<f32>`

## [rust/export/crates/gpu/src/shaders/effects.rs](../../rust/export/crates/gpu/src/shaders/effects.rs)

- [L30](../../rust/export/crates/gpu/src/shaders/effects.rs#L30) `fn lin_to_srgb(c: f32) -> f32`
- [L34](../../rust/export/crates/gpu/src/shaders/effects.rs#L34) `fn srgb_to_lin(c: f32) -> f32`
- [L38](../../rust/export/crates/gpu/src/shaders/effects.rs#L38) `fn lin_to_srgb3(v: vec3<f32>) -> vec3<f32>`
- [L41](../../rust/export/crates/gpu/src/shaders/effects.rs#L41) `fn srgb_to_lin3(v: vec3<f32>) -> vec3<f32>`
- [L44](../../rust/export/crates/gpu/src/shaders/effects.rs#L44) `fn luma(c: vec3<f32>) -> f32`
- [L55](../../rust/export/crates/gpu/src/shaders/effects.rs#L55) `fn fs_vr_chroma_leaks(input: VertexOutput) -> @location(0) vec4<f32>`
- [L125](../../rust/export/crates/gpu/src/shaders/effects.rs#L125) `fn hw_hash(p: vec2<f32>) -> f32`
- [L128](../../rust/export/crates/gpu/src/shaders/effects.rs#L128) `fn hw_noise(p: vec2<f32>) -> f32`
- [L145](../../rust/export/crates/gpu/src/shaders/effects.rs#L145) `fn lin_to_srgb(c: f32) -> f32`
- [L149](../../rust/export/crates/gpu/src/shaders/effects.rs#L149) `fn srgb_to_lin(c: f32) -> f32`
- [L153](../../rust/export/crates/gpu/src/shaders/effects.rs#L153) `fn lin_to_srgb3(v: vec3<f32>) -> vec3<f32>`
- [L156](../../rust/export/crates/gpu/src/shaders/effects.rs#L156) `fn srgb_to_lin3(v: vec3<f32>) -> vec3<f32>`
- [L161](../../rust/export/crates/gpu/src/shaders/effects.rs#L161) `fn fs_fi_glitch_2(input: VertexOutput) -> @location(0) vec4<f32>`
- [L194](../../rust/export/crates/gpu/src/shaders/effects.rs#L194) `fn fs_fi_blur_to_color(input: VertexOutput) -> @location(0) vec4<f32>`
- [L232](../../rust/export/crates/gpu/src/shaders/effects.rs#L232) `fn fs_vr_spherical_blur(input: VertexOutput) -> @location(0) vec4<f32>`
- [L265](../../rust/export/crates/gpu/src/shaders/effects.rs#L265) `fn ss_sin(x: f32) -> f32`
- [L277](../../rust/export/crates/gpu/src/shaders/effects.rs#L277) `fn ss_hash(p: vec2<f32>) -> f32`
- [L284](../../rust/export/crates/gpu/src/shaders/effects.rs#L284) `fn ss_noise(p: vec2<f32>) -> f32`
- [L298](../../rust/export/crates/gpu/src/shaders/effects.rs#L298) `fn fs_fi_earthquake(input: VertexOutput) -> @location(0) vec4<f32>`
- [L344](../../rust/export/crates/gpu/src/shaders/effects.rs#L344) `fn ihash(p: vec2<f32>) -> f32`
- [L351](../../rust/export/crates/gpu/src/shaders/effects.rs#L351) `fn fs_fi_flicker(input: VertexOutput) -> @location(0) vec4<f32>`
- [L395](../../rust/export/crates/gpu/src/shaders/effects.rs#L395) `fn fs_fi_liquid_distortion(input: VertexOutput) -> @location(0) vec4<f32>`
- [L429](../../rust/export/crates/gpu/src/shaders/effects.rs#L429) `fn fs_fi_vhs_damage(input: VertexOutput) -> @location(0) vec4<f32>`
- [L505](../../rust/export/crates/gpu/src/shaders/effects.rs#L505) `fn lin_to_srgb(c: f32) -> f32`
- [L509](../../rust/export/crates/gpu/src/shaders/effects.rs#L509) `fn srgb_to_lin(c: f32) -> f32`
- [L513](../../rust/export/crates/gpu/src/shaders/effects.rs#L513) `fn lin_to_srgb3(v: vec3<f32>) -> vec3<f32>`
- [L516](../../rust/export/crates/gpu/src/shaders/effects.rs#L516) `fn srgb_to_lin3(v: vec3<f32>) -> vec3<f32>`
- [L521](../../rust/export/crates/gpu/src/shaders/effects.rs#L521) `fn fs_fi_flip_motion(input: VertexOutput) -> @location(0) vec4<f32>`
- [L554](../../rust/export/crates/gpu/src/shaders/effects.rs#L554) `fn fs_fi_fold_motion(input: VertexOutput) -> @location(0) vec4<f32>`
- [L590](../../rust/export/crates/gpu/src/shaders/effects.rs#L590) `fn fs_fi_spin_motion(input: VertexOutput) -> @location(0) vec4<f32>`
- [L615](../../rust/export/crates/gpu/src/shaders/effects.rs#L615) `fn fs_fi_3d_roll(input: VertexOutput) -> @location(0) vec4<f32>`
- [L646](../../rust/export/crates/gpu/src/shaders/effects.rs#L646) `fn fs_fi_3d_spin(input: VertexOutput) -> @location(0) vec4<f32>`
- [L684](../../rust/export/crates/gpu/src/shaders/effects.rs#L684) `fn fs_fi_louver(input: VertexOutput) -> @location(0) vec4<f32>`
- [L718](../../rust/export/crates/gpu/src/shaders/effects.rs#L718) `fn fs_fi_page_peel_impact(input: VertexOutput) -> @location(0) vec4<f32>`

## [rust/export/crates/gpu/src/shaders/fp16.rs](../../rust/export/crates/gpu/src/shaders/fp16.rs)

- [L39](../../rust/export/crates/gpu/src/shaders/fp16.rs#L39) `fn dissolve_hash(x: f32, y: f32, seed: f32) -> f32`
- [L48](../../rust/export/crates/gpu/src/shaders/fp16.rs#L48) `fn blend_channel(src: f32, dst: f32, mode: i32) -> f32`
- [L114](../../rust/export/crates/gpu/src/shaders/fp16.rs#L114) `fn w3c_lum(c: vec3<f32>) -> f32`
- [L115](../../rust/export/crates/gpu/src/shaders/fp16.rs#L115) `fn w3c_sat(c: vec3<f32>) -> f32`
- [L116](../../rust/export/crates/gpu/src/shaders/fp16.rs#L116) `fn w3c_clip_color(c: vec3<f32>) -> vec3<f32>`
- [L132](../../rust/export/crates/gpu/src/shaders/fp16.rs#L132) `fn w3c_set_sat(c: vec3<f32>, s: f32) -> vec3<f32>`
- [L141](../../rust/export/crates/gpu/src/shaders/fp16.rs#L141) `fn w3c_set_lum(c: vec3<f32>, l: f32) -> vec3<f32>`
- [L147](../../rust/export/crates/gpu/src/shaders/fp16.rs#L147) `fn fs_fp16_composite(input: VertexOutput) -> @location(0) vec4<f32>`
- [L233](../../rust/export/crates/gpu/src/shaders/fp16.rs#L233) `fn fs_fp16_temporal_blend(input: VertexOutput) -> @location(0) vec4<f32>`
- [L263](../../rust/export/crates/gpu/src/shaders/fp16.rs#L263) `fn unpremul(c: vec4<f32>) -> vec3<f32>`
- [L266](../../rust/export/crates/gpu/src/shaders/fp16.rs#L266) `fn lin_to_srgb(c: f32) -> f32`
- [L270](../../rust/export/crates/gpu/src/shaders/fp16.rs#L270) `fn srgb_to_lin(c: f32) -> f32`
- [L274](../../rust/export/crates/gpu/src/shaders/fp16.rs#L274) `fn lin_to_srgb3(v: vec3<f32>) -> vec3<f32>`
- [L277](../../rust/export/crates/gpu/src/shaders/fp16.rs#L277) `fn srgb_to_lin3(v: vec3<f32>) -> vec3<f32>`
- [L282](../../rust/export/crates/gpu/src/shaders/fp16.rs#L282) `fn fs_fp16_dissolve(input: VertexOutput) -> @location(0) vec4<f32>`
- [L292](../../rust/export/crates/gpu/src/shaders/fp16.rs#L292) `fn fs_fp16_additive(input: VertexOutput) -> @location(0) vec4<f32>`
- [L301](../../rust/export/crates/gpu/src/shaders/fp16.rs#L301) `fn fs_fp16_non_additive(input: VertexOutput) -> @location(0) vec4<f32>`
- [L329](../../rust/export/crates/gpu/src/shaders/fp16.rs#L329) `fn fs_fp16_film(input: VertexOutput) -> @location(0) vec4<f32>`
- [L357](../../rust/export/crates/gpu/src/shaders/fp16.rs#L357) `fn fs_fp16_dip_black(input: VertexOutput) -> @location(0) vec4<f32>`
- [L372](../../rust/export/crates/gpu/src/shaders/fp16.rs#L372) `fn fs_fp16_dip_white(input: VertexOutput) -> @location(0) vec4<f32>`

## [rust/export/crates/gpu/src/shaders/grading.rs](../../rust/export/crates/gpu/src/shaders/grading.rs)

- [L5](../../rust/export/crates/gpu/src/shaders/grading.rs#L5) `pub fn fp16_grading_fragment() -> String`
- [L86](../../rust/export/crates/gpu/src/shaders/grading.rs#L86) `fn srgb_to_linear(c: f32) -> f32`
- [L93](../../rust/export/crates/gpu/src/shaders/grading.rs#L93) `fn linear_to_srgb(c: f32) -> f32`
- [L102](../../rust/export/crates/gpu/src/shaders/grading.rs#L102) `fn sample_byte(uv: vec2<f32>) -> vec4<f32>`
- [L107](../../rust/export/crates/gpu/src/shaders/grading.rs#L107) `fn emit_byte(rgb: vec3<f32>, a: f32) -> vec4<f32>`
- [L112](../../rust/export/crates/gpu/src/shaders/grading.rs#L112) `fn wmod(x: f32, y: f32) -> f32`
- [L116](../../rust/export/crates/gpu/src/shaders/grading.rs#L116) `fn apply_curve(value: f32, curve_value: f32) -> f32`
- [L122](../../rust/export/crates/gpu/src/shaders/grading.rs#L122) `fn fs_grading(input: VertexOutput) -> @location(0) vec4<f32>`

## [rust/export/crates/gpu/src/shaders/iris.rs](../../rust/export/crates/gpu/src/shaders/iris.rs)

- [L21](../../rust/export/crates/gpu/src/shaders/iris.rs#L21) `fn fs_iris_circle(input: VertexOutput) -> @location(0) vec4<f32>`
- [L62](../../rust/export/crates/gpu/src/shaders/iris.rs#L62) `fn fs_iris_box(input: VertexOutput) -> @location(0) vec4<f32>`
- [L89](../../rust/export/crates/gpu/src/shaders/iris.rs#L89) `fn fs_star(input: VertexOutput) -> @location(0) vec4<f32>`
- [L123](../../rust/export/crates/gpu/src/shaders/iris.rs#L123) `fn fs_iris_diamond(input: VertexOutput) -> @location(0) vec4<f32>`
- [L153](../../rust/export/crates/gpu/src/shaders/iris.rs#L153) `fn fs_iris_cross(input: VertexOutput) -> @location(0) vec4<f32>`

## [rust/export/crates/gpu/src/shaders/motion.rs](../../rust/export/crates/gpu/src/shaders/motion.rs)

- [L32](../../rust/export/crates/gpu/src/shaders/motion.rs#L32) `fn hw_dir(d: f32) -> vec2<f32>`
- [L38](../../rust/export/crates/gpu/src/shaders/motion.rs#L38) `fn hw_inbounds(uv: vec2<f32>) -> bool`
- [L43](../../rust/export/crates/gpu/src/shaders/motion.rs#L43) `fn fs_transform_core(input: VertexOutput) -> @location(0) vec4<f32>`
- [L170](../../rust/export/crates/gpu/src/shaders/motion.rs#L170) `fn lin_to_srgb(c: f32) -> f32`
- [L174](../../rust/export/crates/gpu/src/shaders/motion.rs#L174) `fn srgb_to_lin(c: f32) -> f32`
- [L178](../../rust/export/crates/gpu/src/shaders/motion.rs#L178) `fn lin_to_srgb3(v: vec3<f32>) -> vec3<f32>`
- [L181](../../rust/export/crates/gpu/src/shaders/motion.rs#L181) `fn srgb_to_lin3(v: vec3<f32>) -> vec3<f32>`
- [L186](../../rust/export/crates/gpu/src/shaders/motion.rs#L186) `fn fs_fi_mosaic_impact(input: VertexOutput) -> @location(0) vec4<f32>`
- [L218](../../rust/export/crates/gpu/src/shaders/motion.rs#L218) `fn fs_push(input: VertexOutput) -> @location(0) vec4<f32>`
- [L271](../../rust/export/crates/gpu/src/shaders/motion.rs#L271) `fn fs_slide(input: VertexOutput) -> @location(0) vec4<f32>`
- [L314](../../rust/export/crates/gpu/src/shaders/motion.rs#L314) `fn lin_to_srgb(c: f32) -> f32`
- [L318](../../rust/export/crates/gpu/src/shaders/motion.rs#L318) `fn srgb_to_lin(c: f32) -> f32`
- [L322](../../rust/export/crates/gpu/src/shaders/motion.rs#L322) `fn lin_to_srgb3(v: vec3<f32>) -> vec3<f32>`
- [L325](../../rust/export/crates/gpu/src/shaders/motion.rs#L325) `fn srgb_to_lin3(v: vec3<f32>) -> vec3<f32>`
- [L330](../../rust/export/crates/gpu/src/shaders/motion.rs#L330) `fn fs_page_peel(input: VertexOutput) -> @location(0) vec4<f32>`
- [L363](../../rust/export/crates/gpu/src/shaders/motion.rs#L363) `fn lin_to_srgb(c: f32) -> f32`
- [L367](../../rust/export/crates/gpu/src/shaders/motion.rs#L367) `fn srgb_to_lin(c: f32) -> f32`
- [L371](../../rust/export/crates/gpu/src/shaders/motion.rs#L371) `fn lin_to_srgb3(v: vec3<f32>) -> vec3<f32>`
- [L374](../../rust/export/crates/gpu/src/shaders/motion.rs#L374) `fn srgb_to_lin3(v: vec3<f32>) -> vec3<f32>`
- [L379](../../rust/export/crates/gpu/src/shaders/motion.rs#L379) `fn fs_page_turn(input: VertexOutput) -> @location(0) vec4<f32>`

## [rust/export/crates/gpu/src/shaders/transitions.rs](../../rust/export/crates/gpu/src/shaders/transitions.rs)

- [L27](../../rust/export/crates/gpu/src/shaders/transitions.rs#L27) `fn lin_to_srgb(c: f32) -> f32`
- [L31](../../rust/export/crates/gpu/src/shaders/transitions.rs#L31) `fn srgb_to_lin(c: f32) -> f32`
- [L35](../../rust/export/crates/gpu/src/shaders/transitions.rs#L35) `fn lin_to_srgb3(v: vec3<f32>) -> vec3<f32>`
- [L38](../../rust/export/crates/gpu/src/shaders/transitions.rs#L38) `fn srgb_to_lin3(v: vec3<f32>) -> vec3<f32>`
- [L41](../../rust/export/crates/gpu/src/shaders/transitions.rs#L41) `fn mod1(x: f32, y: f32) -> f32`
- [L45](../../rust/export/crates/gpu/src/shaders/transitions.rs#L45) `fn sample_checked(tex: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32>`
- [L55](../../rust/export/crates/gpu/src/shaders/transitions.rs#L55) `fn sample_clamp(tex: texture_2d<f32>, uv: vec2<f32>) -> vec4<f32>`
- [L62](../../rust/export/crates/gpu/src/shaders/transitions.rs#L62) `fn fs_slide(input: VertexOutput) -> @location(0) vec4<f32>`
- [L104](../../rust/export/crates/gpu/src/shaders/transitions.rs#L104) `fn fs_whip(input: VertexOutput) -> @location(0) vec4<f32>`
- [L133](../../rust/export/crates/gpu/src/shaders/transitions.rs#L133) `fn fs_cross_zoom(input: VertexOutput) -> @location(0) vec4<f32>`
- [L181](../../rust/export/crates/gpu/src/shaders/transitions.rs#L181) `fn ss_sin(x: f32) -> f32`
- [L193](../../rust/export/crates/gpu/src/shaders/transitions.rs#L193) `fn hw_hash(p: vec2<f32>) -> f32`
- [L198](../../rust/export/crates/gpu/src/shaders/transitions.rs#L198) `fn hw_noise(p: vec2<f32>) -> f32`
- [L214](../../rust/export/crates/gpu/src/shaders/transitions.rs#L214) `fn ihash(p: vec2<f32>) -> f32`
- [L220](../../rust/export/crates/gpu/src/shaders/transitions.rs#L220) `fn iinoise(p: vec2<f32>) -> f32`
- [L231](../../rust/export/crates/gpu/src/shaders/transitions.rs#L231) `fn tca(uv: vec2<f32>) -> vec3<f32>`
- [L235](../../rust/export/crates/gpu/src/shaders/transitions.rs#L235) `fn tcb(uv: vec2<f32>) -> vec3<f32>`
- [L239](../../rust/export/crates/gpu/src/shaders/transitions.rs#L239) `fn tcav(uv: vec2<f32>) -> vec4<f32>`
- [L244](../../rust/export/crates/gpu/src/shaders/transitions.rs#L244) `fn tcbv(uv: vec2<f32>) -> vec4<f32>`
- [L253](../../rust/export/crates/gpu/src/shaders/transitions.rs#L253) `fn fs_fi_block_motion(input: VertexOutput) -> @location(0) vec4<f32>`
- [L356](../../rust/export/crates/gpu/src/shaders/transitions.rs#L356) `fn fs_fi_pop_motion(input: VertexOutput) -> @location(0) vec4<f32>`
- [L379](../../rust/export/crates/gpu/src/shaders/transitions.rs#L379) `fn fs_fi_pull_motion(input: VertexOutput) -> @location(0) vec4<f32>`
- [L412](../../rust/export/crates/gpu/src/shaders/transitions.rs#L412) `fn fs_fi_spring_motion(input: VertexOutput) -> @location(0) vec4<f32>`
- [L433](../../rust/export/crates/gpu/src/shaders/transitions.rs#L433) `fn fs_fi_stretch(input: VertexOutput) -> @location(0) vec4<f32>`
- [L463](../../rust/export/crates/gpu/src/shaders/transitions.rs#L463) `fn fs_fi_motion_camera(input: VertexOutput) -> @location(0) vec4<f32>`
- [L505](../../rust/export/crates/gpu/src/shaders/transitions.rs#L505) `fn fs_fi_motion_tween(input: VertexOutput) -> @location(0) vec4<f32>`
- [L527](../../rust/export/crates/gpu/src/shaders/transitions.rs#L527) `fn fs_fi_film_roll(input: VertexOutput) -> @location(0) vec4<f32>`
- [L556](../../rust/export/crates/gpu/src/shaders/transitions.rs#L556) `fn fs_fi_mirror_impact(input: VertexOutput) -> @location(0) vec4<f32>`
- [L572](../../rust/export/crates/gpu/src/shaders/transitions.rs#L572) `fn fs_fi_slice(input: VertexOutput) -> @location(0) vec4<f32>`
- [L599](../../rust/export/crates/gpu/src/shaders/transitions.rs#L599) `fn fs_fi_split_impact(input: VertexOutput) -> @location(0) vec4<f32>`
- [L627](../../rust/export/crates/gpu/src/shaders/transitions.rs#L627) `fn fs_fi_stretch_wipe(input: VertexOutput) -> @location(0) vec4<f32>`
- [L649](../../rust/export/crates/gpu/src/shaders/transitions.rs#L649) `fn fs_fi_panel_wipe(input: VertexOutput) -> @location(0) vec4<f32>`
- [L670](../../rust/export/crates/gpu/src/shaders/transitions.rs#L670) `fn fs_fi_plateau_wipe(input: VertexOutput) -> @location(0) vec4<f32>`
- [L690](../../rust/export/crates/gpu/src/shaders/transitions.rs#L690) `fn luma(c: vec3<f32>) -> f32`
- [L695](../../rust/export/crates/gpu/src/shaders/transitions.rs#L695) `fn fs_fi_shape_flow(input: VertexOutput) -> @location(0) vec4<f32>`
- [L731](../../rust/export/crates/gpu/src/shaders/transitions.rs#L731) `fn fs_fi_wave(input: VertexOutput) -> @location(0) vec4<f32>`
- [L752](../../rust/export/crates/gpu/src/shaders/transitions.rs#L752) `fn fs_fi_vr_gradient_wipe(input: VertexOutput) -> @location(0) vec4<f32>`
- [L769](../../rust/export/crates/gpu/src/shaders/transitions.rs#L769) `fn fs_fi_vr_iris_wipe(input: VertexOutput) -> @location(0) vec4<f32>`
- [L794](../../rust/export/crates/gpu/src/shaders/transitions.rs#L794) `fn fs_fi_burn_chroma(input: VertexOutput) -> @location(0) vec4<f32>`
- [L815](../../rust/export/crates/gpu/src/shaders/transitions.rs#L815) `fn fs_fi_star_wipe(input: VertexOutput) -> @location(0) vec4<f32>`
- [L843](../../rust/export/crates/gpu/src/shaders/transitions.rs#L843) `fn fs_fi_typewriter(input: VertexOutput) -> @location(0) vec4<f32>`
- [L863](../../rust/export/crates/gpu/src/shaders/transitions.rs#L863) `fn fs_fi_chaos(input: VertexOutput) -> @location(0) vec4<f32>`

## [rust/export/crates/gpu/src/shaders/wipes.rs](../../rust/export/crates/gpu/src/shaders/wipes.rs)

- [L31](../../rust/export/crates/gpu/src/shaders/wipes.rs#L31) `fn lin_to_srgb(c: f32) -> f32`
- [L35](../../rust/export/crates/gpu/src/shaders/wipes.rs#L35) `fn srgb_to_lin(c: f32) -> f32`
- [L39](../../rust/export/crates/gpu/src/shaders/wipes.rs#L39) `fn lin_to_srgb3(v: vec3<f32>) -> vec3<f32>`
- [L42](../../rust/export/crates/gpu/src/shaders/wipes.rs#L42) `fn srgb_to_lin3(v: vec3<f32>) -> vec3<f32>`
- [L72](../../rust/export/crates/gpu/src/shaders/wipes.rs#L72) `fn checker_wipe_hash(gx: i32, gy: i32) -> f32`
- [L77](../../rust/export/crates/gpu/src/shaders/wipes.rs#L77) `fn checkerboard_hash(gx: i32, gy: i32) -> f32`
- [L82](../../rust/export/crates/gpu/src/shaders/wipes.rs#L82) `fn random_wipe_hash(col: i32) -> f32`
- [L90](../../rust/export/crates/gpu/src/shaders/wipes.rs#L90) `fn fs_checkerboard(input: VertexOutput) -> @location(0) vec4<f32>`
- [L104](../../rust/export/crates/gpu/src/shaders/wipes.rs#L104) `fn fs_random_blocks(input: VertexOutput) -> @location(0) vec4<f32>`
- [L118](../../rust/export/crates/gpu/src/shaders/wipes.rs#L118) `fn fs_vr_random_blocks(input: VertexOutput) -> @location(0) vec4<f32>`
- [L133](../../rust/export/crates/gpu/src/shaders/wipes.rs#L133) `fn fs_random_wipe(input: VertexOutput) -> @location(0) vec4<f32>`
- [L182](../../rust/export/crates/gpu/src/shaders/wipes.rs#L182) `fn hw_hash(p: vec2<f32>) -> f32`
- [L185](../../rust/export/crates/gpu/src/shaders/wipes.rs#L185) `fn hw_noise(p: vec2<f32>) -> f32`
- [L195](../../rust/export/crates/gpu/src/shaders/wipes.rs#L195) `fn hw_mod2(x: f32) -> f32`
- [L200](../../rust/export/crates/gpu/src/shaders/wipes.rs#L200) `fn fs_mask_wipe(input: VertexOutput) -> @location(0) vec4<f32>`
- [L403](../../rust/export/crates/gpu/src/shaders/wipes.rs#L403) `fn fs_linear_wipe(input: VertexOutput) -> @location(0) vec4<f32>`
- [L438](../../rust/export/crates/gpu/src/shaders/wipes.rs#L438) `fn fs_soft_wipe(input: VertexOutput) -> @location(0) vec4<f32>`
- [L443](../../rust/export/crates/gpu/src/shaders/wipes.rs#L443) `fn fs_neon_wipe(input: VertexOutput) -> @location(0) vec4<f32>`
- [L506](../../rust/export/crates/gpu/src/shaders/wipes.rs#L506) `fn fs_wipe(input: VertexOutput) -> @location(0) vec4<f32>`
- [L556](../../rust/export/crates/gpu/src/shaders/wipes.rs#L556) `fn fs_clock_wipe(input: VertexOutput) -> @location(0) vec4<f32>`

## [rust/export/crates/gpu/src/surface.rs](../../rust/export/crates/gpu/src/surface.rs)

- [L26](../../rust/export/crates/gpu/src/surface.rs#L26) `fn diagnostic_swapchain_readback() -> bool`
- [L58](../../rust/export/crates/gpu/src/surface.rs#L58) `pub fn is_recoverable(&self) -> bool`
- [L96](../../rust/export/crates/gpu/src/surface.rs#L96) `fn record(self, stage: &'static str, elapsed_us: u64, gpu_ns: Option<f64>, device_generation: u64)`
- [L104](../../rust/export/crates/gpu/src/surface.rs#L104) `fn acquire() -> Option<Self>`
- [L110](../../rust/export/crates/gpu/src/surface.rs#L110) `fn drop(&mut self)`
- [L114](../../rust/export/crates/gpu/src/surface.rs#L114) `fn trace_readbacks() -> &'static std::sync::atomic::AtomicUsize`
- [L140](../../rust/export/crates/gpu/src/surface.rs#L140) `pub fn present_diagnostic_bars(&mut self) -> Result<PresentResult, SurfacePresentError>`
- [L168](../../rust/export/crates/gpu/src/surface.rs#L168) `pub fn diagnostic_readback(&self, texture: &wgpu::Texture) -> Result<Vec<u8>, String>`
- [L175](../../rust/export/crates/gpu/src/surface.rs#L175) `pub fn present_canonical( &mut self, frame: &crate::canonical::GpuCanonicalFrame, ) -> Result<PresentResult, SurfacePresentError>`
- [L183](../../rust/export/crates/gpu/src/surface.rs#L183) `pub fn present_canonical_with_trace( &mut self, frame: &crate::canonical::GpuCanonicalFrame, trace: Option<GpuPresentTrace>, ) -> Result<PresentResult, SurfacePresentError>`
- [L201](../../rust/export/crates/gpu/src/surface.rs#L201) `pub unsafe fn new( hwnd: isize, device: GpuDevice, width: u32, height: u32, ) -> Result<Self, SurfacePresentError>`
- [L255](../../rust/export/crates/gpu/src/surface.rs#L255) `pub fn set_overlay(&mut self, overlay: Option<SurfaceOverlay>)`
- [L261](../../rust/export/crates/gpu/src/surface.rs#L261) `pub fn generation(&self) -> u64`
- [L266](../../rust/export/crates/gpu/src/surface.rs#L266) `pub fn is_lost(&self) -> bool`
- [L271](../../rust/export/crates/gpu/src/surface.rs#L271) `pub fn size(&self) -> (u32, u32)`
- [L276](../../rust/export/crates/gpu/src/surface.rs#L276) `pub fn resize(&mut self, width: u32, height: u32) -> Result<(), SurfacePresentError>`
- [L303](../../rust/export/crates/gpu/src/surface.rs#L303) `pub fn present( &mut self, texture: &wgpu::Texture, device_generation: Option<u64>, ) -> Result<PresentResult, SurfacePresentError>`
- [L311](../../rust/export/crates/gpu/src/surface.rs#L311) `fn present_with_pipeline( &mut self, texture: &wgpu::Texture, device_generation: Option<u64>, fp16: bool, trace: Option<GpuPresentTrace>, ) -> Result<PresentResult, SurfacePresentError>`
- [L557](../../rust/export/crates/gpu/src/surface.rs#L557) `fn build_config( surface: &wgpu::Surface<'_>, device: &GpuDevice, width: u32, height: u32, ) -> Result<wgpu::SurfaceConfiguration, SurfacePresentError>`
- [L588](../../rust/export/crates/gpu/src/surface.rs#L588) `fn diagnostic_readback_permits_are_bounded_and_released()`
- [L597](../../rust/export/crates/gpu/src/surface.rs#L597) `async fn fp16_and_rgba8_blit_pipelines_build_on_real_device()`
- [L617](../../rust/export/crates/gpu/src/surface.rs#L617) `fn device_and_surface_loss_are_recoverable_but_configuration_is_not()`
- [L631](../../rust/export/crates/gpu/src/surface.rs#L631) `fn present_result_is_copy_eq()`
- [L639](../../rust/export/crates/gpu/src/surface.rs#L639) `fn error_messages_are_lowercase_without_trailing_punctuation()`

## [rust/export/crates/gpu/src/surface/blit.rs](../../rust/export/crates/gpu/src/surface/blit.rs)

- [L28](../../rust/export/crates/gpu/src/surface/blit.rs#L28) `fn fs_fp16_to_display(input: VertexOutput) -> @location(0) vec4<f32>`
- [L48](../../rust/export/crates/gpu/src/surface/blit.rs#L48) `fn lin_to_srgb(c: f32) -> f32`
- [L54](../../rust/export/crates/gpu/src/surface/blit.rs#L54) `fn fs_fp16_to_display(input: VertexOutput) -> @location(0) vec4<f32>`
- [L66](../../rust/export/crates/gpu/src/surface/blit.rs#L66) `fn is_srgb_attachment(format: TextureFormat) -> bool`
- [L74](../../rust/export/crates/gpu/src/surface/blit.rs#L74) `pub(crate) fn build_blit( device: &GpuDevice, format: TextureFormat, layout: &BindGroupLayout, ) -> (RenderPipeline, Sampler)`
- [L86](../../rust/export/crates/gpu/src/surface/blit.rs#L86) `pub(crate) fn build_fp16_blit( device: &GpuDevice, format: TextureFormat, layout: &BindGroupLayout, ) -> (RenderPipeline, Sampler)`
- [L97](../../rust/export/crates/gpu/src/surface/blit.rs#L97) `pub(crate) fn create_blit_layout(device: &GpuDevice) -> BindGroupLayout`
- [L123](../../rust/export/crates/gpu/src/surface/blit.rs#L123) `fn build_blit_for_source( device: &GpuDevice, format: TextureFormat, fp16: bool, layout: &BindGroupLayout, ) -> (RenderPipeline, Sampler)`

## [rust/export/crates/gpu/src/surface/overlay.rs](../../rust/export/crates/gpu/src/surface/overlay.rs)

- [L44](../../rust/export/crates/gpu/src/surface/overlay.rs#L44) `pub(super) fn new(device: &GpuDevice, format: wgpu::TextureFormat) -> Self`
- [L108](../../rust/export/crates/gpu/src/surface/overlay.rs#L108) `pub(super) fn update( &mut self, device: &GpuDevice, overlay: Option<&SurfaceOverlay>, size: (u32, u32), format: wgpu::TextureFormat, )`
- [L135](../../rust/export/crates/gpu/src/surface/overlay.rs#L135) `pub(super) fn draw<'a>(&'a self, pass: &mut wgpu::RenderPass<'a>)`
- [L144](../../rust/export/crates/gpu/src/surface/overlay.rs#L144) `fn vertices(overlay: &SurfaceOverlay, size: (u32, u32), srgb: bool) -> Vec<Vertex>`
- [L265](../../rust/export/crates/gpu/src/surface/overlay.rs#L265) `fn lines_map_to_target_pixels_at_different_sizes()`
- [L284](../../rust/export/crates/gpu/src/surface/overlay.rs#L284) `fn invalid_canvas_is_empty_and_dashes_are_bounded()`
- [L300](../../rust/export/crates/gpu/src/surface/overlay.rs#L300) `async fn overlay_draws_into_presentation_target_only()`

## [rust/export/crates/protocol/src/rendering_profile.rs](../../rust/export/crates/protocol/src/rendering_profile.rs)

- [L36](../../rust/export/crates/protocol/src/rendering_profile.rs#L36) `pub const fn as_str(self) -> &'static str`
- [L44](../../rust/export/crates/protocol/src/rendering_profile.rs#L44) `pub const fn bits_per_channel(self) -> u8`
- [L52](../../rust/export/crates/protocol/src/rendering_profile.rs#L52) `pub const fn is_quality(self) -> bool`
- [L58](../../rust/export/crates/protocol/src/rendering_profile.rs#L58) `pub fn parse(value: &str) -> Option<Self>`
- [L70](../../rust/export/crates/protocol/src/rendering_profile.rs#L70) `fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result`
- [L78](../../rust/export/crates/protocol/src/rendering_profile.rs#L78) `fn from_str(value: &str) -> Result<Self, Self::Err>`
- [L92](../../rust/export/crates/protocol/src/rendering_profile.rs#L92) `fn default_profile_is_rgba8_fast()`
- [L99](../../rust/export/crates/protocol/src/rendering_profile.rs#L99) `fn profile_roundtrips_through_serde_and_text()`
- [L112](../../rust/export/crates/protocol/src/rendering_profile.rs#L112) `fn export_settings_without_profile_field_default_to_rgba8_fast()`

## [rust/export/crates/render-graph/src/types.rs](../../rust/export/crates/render-graph/src/types.rs)

- [L27](../../rust/export/crates/render-graph/src/types.rs#L27) `fn default() -> Self`
- [L31](../../rust/export/crates/render-graph/src/types.rs#L31) `pub const fn bytes_per_pixel(self) -> u32`
- [L34](../../rust/export/crates/render-graph/src/types.rs#L34) `pub const fn alpha_mode(self) -> AlphaMode`
- [L37](../../rust/export/crates/render-graph/src/types.rs#L37) `pub const fn color_space(self) -> ColorSpace`
- [L42](../../rust/export/crates/render-graph/src/types.rs#L42) `pub const fn from_profile(profile: ner_protocol::rendering_profile::RenderingProfile) -> Self`
- [L51](../../rust/export/crates/render-graph/src/types.rs#L51) `fn default() -> Self`
- [L62](../../rust/export/crates/render-graph/src/types.rs#L62) `fn profile_maps_to_working_format()`
- [L97](../../rust/export/crates/render-graph/src/types.rs#L97) `fn default() -> Self`
- [L110](../../rust/export/crates/render-graph/src/types.rs#L110) `pub fn new(node_id: &str) -> Self`
- [L118](../../rust/export/crates/render-graph/src/types.rs#L118) `fn from(s: &str) -> Self`
- [L315](../../rust/export/crates/render-graph/src/types.rs#L315) `pub fn node_id(&self) -> &str`
- [L466](../../rust/export/crates/render-graph/src/types.rs#L466) `fn is_false(v: &bool) -> bool`
- [L471](../../rust/export/crates/render-graph/src/types.rs#L471) `fn default() -> Self`
- [L542](../../rust/export/crates/render-graph/src/types.rs#L542) `fn default() -> Self`

## [rust/export/crates/renderer/src/color.rs](../../rust/export/crates/renderer/src/color.rs)

- [L6](../../rust/export/crates/renderer/src/color.rs#L6) `pub fn hue_rotate(r: f64, g: f64, b: f64, angle: f64) -> (f64, f64, f64)`
- [L34](../../rust/export/crates/renderer/src/color.rs#L34) `pub fn adjust_saturation(r: f64, g: f64, b: f64, factor: f64) -> (f64, f64, f64)`
- [L45](../../rust/export/crates/renderer/src/color.rs#L45) `pub fn adjust_color(r: f64, g: f64, b: f64, factor: f64) -> (f64, f64, f64)`
- [L57](../../rust/export/crates/renderer/src/color.rs#L57) `pub(crate) fn w3c_lum(r: f64, g: f64, b: f64) -> f64`
- [L61](../../rust/export/crates/renderer/src/color.rs#L61) `pub(crate) fn w3c_sat(r: f64, g: f64, b: f64) -> f64`
- [L64](../../rust/export/crates/renderer/src/color.rs#L64) `pub(crate) fn w3c_clip_color(r: f64, g: f64, b: f64) -> (f64, f64, f64)`
- [L81](../../rust/export/crates/renderer/src/color.rs#L81) `pub(crate) fn w3c_set_sat(c: (f64, f64, f64), s: f64) -> (f64, f64, f64)`
- [L95](../../rust/export/crates/renderer/src/color.rs#L95) `pub(crate) fn w3c_set_lum(c: (f64, f64, f64), l: f64) -> (f64, f64, f64)`
- [L101](../../rust/export/crates/renderer/src/color.rs#L101) `pub(crate) fn blend_channel( src: f64, dst: f64, src_rgb: (f64, f64, f64), dst_rgb: (f64, f64, f64), mode: BlendMode, _blend_param: f64, ) -> (f64, f64, f64)`
- [L270](../../rust/export/crates/renderer/src/color.rs#L270) `pub(crate) fn composite_blend( dst_r: f64, dst_g: f64, dst_b: f64, dst_a: f64, src_r: f64, src_g: f64, src_b: f64, src_a: f64, mode: BlendMode, blend_param: f64, ) -> (f64, f64, f64, f64)`
- [L342](../../rust/export/crates/renderer/src/color.rs#L342) `pub(crate) fn pixel_in_rounded_rect(px: f64, py: f64, w: f64, h: f64, radius_px: f64) -> bool`
- [L362](../../rust/export/crates/renderer/src/color.rs#L362) `pub(crate) fn srgb_to_linear(c: f64) -> f64`
- [L418](../../rust/export/crates/renderer/src/color.rs#L418) `pub(crate) fn linear_to_srgb_lut(c: f64) -> f64`
- [L428](../../rust/export/crates/renderer/src/color.rs#L428) `pub(crate) fn srgb_byte_to_linear(b: u8) -> f64`
- [L432](../../rust/export/crates/renderer/src/color.rs#L432) `pub(crate) fn linear_to_srgb(c: f64) -> f64`
- [L442](../../rust/export/crates/renderer/src/color.rs#L442) `pub(crate) fn dissolve_hash(x: i64, y: i64, seed: f64) -> f64`
- [L465](../../rust/export/crates/renderer/src/color.rs#L465) `pub(crate) fn css_geom_remap( pixels: &mut [u8], width: u32, height: u32, scale: f32, flip_x: bool, tx: f32, ty: f32, rot_deg: f32, )`
- [L545](../../rust/export/crates/renderer/src/color.rs#L545) `pub(crate) fn css_corner_radius_alpha(pixels: &mut [u8], width: u32, height: u32, pct: f32)`
- [L580](../../rust/export/crates/renderer/src/color.rs#L580) `pub(crate) fn css_mosaic(pixels: &mut [u8], width: u32, height: u32, block_px: f32)`
- [L600](../../rust/export/crates/renderer/src/color.rs#L600) `pub(crate) fn css_vignette(pixels: &mut [u8], width: u32, height: u32, amount: f32, mid: f32)`
- [L631](../../rust/export/crates/renderer/src/color.rs#L631) `pub(crate) fn css_ring_band( pixels: &mut [u8], width: u32, height: u32, size_px: f32, color: [f32; 3], )`

## [rust/export/crates/renderer/src/effects/blur.rs](../../rust/export/crates/renderer/src/effects/blur.rs)

- [L5](../../rust/export/crates/renderer/src/effects/blur.rs#L5) `pub fn apply_bokeh_blur( pixels: &mut [u8], width: u32, height: u32, amount: f32, shape: f32, rotation_deg: f32, highlight_pct: f32, threshold_pct: f32, )`
- [L151](../../rust/export/crates/renderer/src/effects/blur.rs#L151) `pub(crate) fn bokeh_work_size(width: u32, height: u32, radius: f32) -> (u32, u32, f32)`
- [L168](../../rust/export/crates/renderer/src/effects/blur.rs#L168) `pub(crate) fn downsample_rgba( src: &[u8], width: u32, height: u32, factor: f32, ) -> anyhow::Result<Vec<u8>>`
- [L210](../../rust/export/crates/renderer/src/effects/blur.rs#L210) `pub(crate) fn upsample_rgba( src: &[u8], sw: u32, sh: u32, width: u32, height: u32, ) -> anyhow::Result<Vec<u8>>`
- [L253](../../rust/export/crates/renderer/src/effects/blur.rs#L253) `pub fn apply_channel_blur( pixels: &mut [u8], width: u32, height: u32, blurriness: [f32; 4], repeat_edge: bool, dimensions: f32, )`
- [L304](../../rust/export/crates/renderer/src/effects/blur.rs#L304) `pub fn apply_compound_blur(pixels: &mut [u8], width: u32, height: u32, max_px: f32, invert: bool)`
- [L355](../../rust/export/crates/renderer/src/effects/blur.rs#L355) `pub fn apply_focus_blur( pixels: &mut [u8], width: u32, height: u32, amount: f32, cx_pct: f32, cy_pct: f32, shape: f32, angle_deg: f32, size_px: f32, feather_px: f32, show: bool, )`

## [rust/export/crates/renderer/src/effects/color.rs](../../rust/export/crates/renderer/src/effects/color.rs)

- [L4](../../rust/export/crates/renderer/src/effects/color.rs#L4) `pub fn apply_black_white(pixels: &mut [u8])`
- [L24](../../rust/export/crates/renderer/src/effects/color.rs#L24) `pub fn apply_color_pass(pixels: &mut [u8], key_255: [f32; 3], similarity_pct: f32, reverse: bool)`
- [L48](../../rust/export/crates/renderer/src/effects/color.rs#L48) `pub fn apply_gamma_correction(pixels: &mut [u8], gamma_1_28: f32)`
- [L65](../../rust/export/crates/renderer/src/effects/color.rs#L65) `pub fn apply_channel_mix(pixels: &mut [u8], matrix_pct_12: [f32; 12], mono: bool)`
- [L89](../../rust/export/crates/renderer/src/effects/color.rs#L89) `pub fn apply_color_replace( pixels: &mut [u8], similarity_pct: f32, solid: bool, target_255: [f32; 3], replace_255: [f32; 3], )`
- [L138](../../rust/export/crates/renderer/src/effects/color.rs#L138) `pub fn apply_alpha_adjust( pixels: &mut [u8], opacity_pct: f32, ignore: bool, invert: bool, mask_only: bool, )`
- [L175](../../rust/export/crates/renderer/src/effects/color.rs#L175) `pub fn apply_vignette( pixels: &mut [u8], width: u32, height: u32, amount_pct: f32, midpoint_pct: f32, roundness: f32, feather_pct: f32, color_255: [f32; 3], )`
- [L228](../../rust/export/crates/renderer/src/effects/color.rs#L228) `pub fn apply_cineon( pixels: &mut [u8], mode: f64, black10: f64, white10: f64, black_internal: f64, white_internal: f64, gamma: f64, rolloff: f64, )`
- [L263](../../rust/export/crates/renderer/src/effects/color.rs#L263) `pub fn apply_noise( pixels: &mut [u8], width: u32, height: u32, amount_pct: f32, colored: bool, clip: bool, grain_size: f32, seconds: f64, )`

## [rust/export/crates/renderer/src/effects/distort.rs](../../rust/export/crates/renderer/src/effects/distort.rs)

- [L17](../../rust/export/crates/renderer/src/effects/distort.rs#L17) `pub fn apply_twirl( pixels: &mut [u8], width: u32, height: u32, angle_deg: f32, radius_px: f32, cx_pct: f32, cy_pct: f32, )`
- [L58](../../rust/export/crates/renderer/src/effects/distort.rs#L58) `pub(crate) fn apply_warp_map( pixels: &mut [u8], width: u32, height: u32, mut map: impl FnMut(f64, f64) -> Option<(f64, f64)>, )`
- [L93](../../rust/export/crates/renderer/src/effects/distort.rs#L93) `pub fn apply_wave_warp( pixels: &mut [u8], width: u32, height: u32, height_px: f32, width_px: f32, dir_deg: f32, phase_rad: f32, shape_code: f32, )`
- [L123](../../rust/export/crates/renderer/src/effects/distort.rs#L123) `pub fn apply_lens_distortion( pixels: &mut [u8], width: u32, height: u32, curvature: f32, h_dec: f32, v_dec: f32, )`
- [L146](../../rust/export/crates/renderer/src/effects/distort.rs#L146) `pub fn apply_spherize( pixels: &mut [u8], width: u32, height: u32, radius_pct: f32, axis_code: f32, cx_pct: f32, cy_pct: f32, )`
- [L175](../../rust/export/crates/renderer/src/effects/distort.rs#L175) `pub fn apply_mirror( pixels: &mut [u8], width: u32, height: u32, angle_deg: f32, cx_pct: f32, cy_pct: f32, )`
- [L198](../../rust/export/crates/renderer/src/effects/distort.rs#L198) `pub fn apply_offset( pixels: &mut [u8], width: u32, height: u32, shift_x: f32, shift_y: f32, blend_pct: f32, )`
- [L242](../../rust/export/crates/renderer/src/effects/distort.rs#L242) `pub fn apply_magnify( pixels: &mut [u8], width: u32, height: u32, mag_pct: f32, cx_pct: f32, cy_pct: f32, size_px: f32, square: bool, feather_px: f32, opacity_pct: f32, blend_mode: f32, )`
- [L307](../../rust/export/crates/renderer/src/effects/distort.rs#L307) `pub fn apply_turbulent_displace( pixels: &mut [u8], width: u32, height: u32, kind: u32, amount: f32, size_px: f32, offset: vendor::turbulent::TurbulentOffset, complexity: f32, evolution_deg: f32, cycle: bool, cycle_revs: f32, seed: f32, pinning: u32, )`

## [rust/export/crates/renderer/src/effects/generate.rs](../../rust/export/crates/renderer/src/effects/generate.rs)

- [L5](../../rust/export/crates/renderer/src/effects/generate.rs#L5) `pub fn apply_ellipse( pixels: &mut [u8], width: u32, height: u32, cx_pct: f32, cy_pct: f32, width_px: f32, height_px: f32, thickness_px: f32, softness_pct: f32, inside_255: [f32; 3], outside_255: [f32; 3], composite: bool, )`
- [L38](../../rust/export/crates/renderer/src/effects/generate.rs#L38) `pub fn apply_checkerboard( pixels: &mut [u8], width: u32, height: u32, anchor_x_pct: f32, anchor_y_pct: f32, cell_w_px: f32, cell_h_px: f32, square: bool, feather_px: f32, color_255: [f32; 3], opacity_pct: f32, mode: f32, )`
- [L70](../../rust/export/crates/renderer/src/effects/generate.rs#L70) `pub fn apply_cell_pattern( pixels: &mut [u8], width: u32, height: u32, pattern: f32, invert: bool, contrast_pct: f32, overflow: f32, disperse: f32, size_px: f32, offset_x_px: f32, offset_y_px: f32, evolution_deg: f32, seed: f32, )`
- [L105](../../rust/export/crates/renderer/src/effects/generate.rs#L105) `pub fn apply_paint_bucket( pixels: &mut [u8], width: u32, height: u32, point_x_pct: f32, point_y_pct: f32, selector: f32, tolerance_255: f32, invert_fill: bool, color_255: [f32; 3], opacity_pct: f32, mode: f32, )`
- [L137](../../rust/export/crates/renderer/src/effects/generate.rs#L137) `pub fn apply_gradient( pixels: &mut [u8], width: u32, height: u32, start_x_pct: f32, start_y_pct: f32, start_255: [f32; 3], end_x_pct: f32, end_y_pct: f32, end_255: [f32; 3], shape: f32, scatter_pct: f32, mid_pct: f32, blend_pct: f32, )`
- [L201](../../rust/export/crates/renderer/src/effects/generate.rs#L201) `pub fn apply_four_color_gradient( pixels: &mut [u8], width: u32, height: u32, c1_255: [f32; 3], c2_255: [f32; 3], c3_255: [f32; 3], c4_255: [f32; 3], blend: f32, opacity_pct: f32, )`
- [L238](../../rust/export/crates/renderer/src/effects/generate.rs#L238) `pub fn apply_spacer( pixels: &mut [u8], width: u32, height: u32, left: f32, top: f32, right: f32, bottom: f32, uniform: bool, radius: f32, fill: bool, color_255: [f32; 3], )`

## [rust/export/crates/renderer/src/effects/keying.rs](../../rust/export/crates/renderer/src/effects/keying.rs)

- [L6](../../rust/export/crates/renderer/src/effects/keying.rs#L6) `pub fn apply_alpha_glow( pixels: &mut [u8], width: u32, height: u32, glow: f32, brightness_255: f32, start_255: [f32; 3], end_255: [f32; 3], use_end: bool, fade_out: bool, )`
- [L47](../../rust/export/crates/renderer/src/effects/keying.rs#L47) `pub fn apply_ultra_key( pixels: &mut [u8], width: u32, height: u32, key_color_255: [f32; 3], output: f32, setting: f32, transparency: f32, highlight_pct: f32, shadow_pct: f32, tolerance: f32, pedestal: f32, choke_pct: f32, soften_pct: f32, spill: f32, contrast_pct: f32, mid_point_pct: f32, desaturate_pct: f32, spill_range_pct: f32, spill_luma_pct: f32, cc_saturation_pct: f32, cc_hue_deg: f32, cc_luminance_pct: f32, )`
- [L185](../../rust/export/crates/renderer/src/effects/keying.rs#L185) `pub(crate) fn blur_alpha_plane(alpha: &[f32], width: u32, height: u32, radius_px: f32) -> Vec<f32>`
- [L207](../../rust/export/crates/renderer/src/effects/keying.rs#L207) `pub fn apply_color_key( pixels: &mut [u8], key_color_255: [f32; 3], tolerance_255: f32, feather: f32, )`
- [L245](../../rust/export/crates/renderer/src/effects/keying.rs#L245) `pub fn apply_luma_key(pixels: &mut [u8], threshold_pct: f32, cutoff_pct: f32)`
- [L293](../../rust/export/crates/renderer/src/effects/keying.rs#L293) `pub fn subject_matte(pixels: &[u8], width: u32, height: u32) -> Option<Vec<f32>>`
- [L321](../../rust/export/crates/renderer/src/effects/keying.rs#L321) `pub(crate) fn buffer_is_opaque(pixels: &[u8], width: u32, height: u32) -> bool`

## [rust/export/crates/renderer/src/effects/lights.rs](../../rust/export/crates/renderer/src/effects/lights.rs)

- [L6](../../rust/export/crates/renderer/src/effects/lights.rs#L6) `pub fn apply_echo_glow( pixels: &mut [u8], width: u32, height: u32, threshold_pct: f32, echoes: f32, radius_px: f32, spread: f32, intensity_pct: f32, decay_pct: f32, color_255: [f32; 3], )`
- [L87](../../rust/export/crates/renderer/src/effects/lights.rs#L87) `pub fn apply_edge_glow( pixels: &mut [u8], width: u32, height: u32, threshold_pct: f32, width_px: f32, radius_px: f32, intensity_pct: f32, color_255: [f32; 3], only: bool, )`
- [L160](../../rust/export/crates/renderer/src/effects/lights.rs#L160) `pub fn apply_glint( pixels: &mut [u8], width: u32, height: u32, threshold_pct: f32, rays_choice: f32, length_px: f32, rotation_deg: f32, intensity_pct: f32, color_255: [f32; 3], colorize_pct: f32, )`
- [L259](../../rust/export/crates/renderer/src/effects/lights.rs#L259) `pub fn apply_light_leaks( pixels: &mut [u8], width: u32, height: u32, c1_255: [f32; 3], c2_255: [f32; 3], intensity_pct: f32, scale_pct: f32, direction_deg: f32, leak_t: f32, seed: f32, mode: f32, )`
- [L317](../../rust/export/crates/renderer/src/effects/lights.rs#L317) `pub fn apply_rgb_split( pixels: &mut [u8], width: u32, height: u32, radial: bool, amount_px: f32, angle_deg: f32, cx_pct: f32, cy_pct: f32, blend_pct: f32, )`
- [L366](../../rust/export/crates/renderer/src/effects/lights.rs#L366) `pub fn apply_volumetric_rays( pixels: &mut [u8], width: u32, height: u32, cx_pct: f32, cy_pct: f32, threshold_pct: f32, length_pct: f32, intensity_pct: f32, color_255: [f32; 3], only: bool, )`
- [L491](../../rust/export/crates/renderer/src/effects/lights.rs#L491) `pub fn apply_wonder_glow( pixels: &mut [u8], width: u32, height: u32, threshold_pct: f32, radius_px: f32, intensity_pct: f32, saturation_pct: f32, use_color: bool, color_255: [f32; 3], screen: bool, )`
- [L573](../../rust/export/crates/renderer/src/effects/lights.rs#L573) `pub fn apply_lens_flare( pixels: &mut [u8], width: u32, height: u32, cx_pct: f32, cy_pct: f32, brightness_pct: f32, blend_pct: f32, lens_type: f32, color_255: [f32; 3], size_pct: f32, ghosts: f32, )`

## [rust/export/crates/renderer/src/effects/motion.rs](../../rust/export/crates/renderer/src/effects/motion.rs)

- [L6](../../rust/export/crates/renderer/src/effects/motion.rs#L6) `pub fn apply_long_shadow( pixels: &mut [u8], width: u32, height: u32, angle_deg: f32, length_px: f32, color_255: [f32; 3], opacity_pct: f32, fade: bool, only: bool, )`
- [L114](../../rust/export/crates/renderer/src/effects/motion.rs#L114) `pub fn apply_drop_shadow( pixels: &mut [u8], width: u32, height: u32, color_255: [f32; 3], opacity_pct: f32, direction_deg: f32, distance_px: f32, softness: f32, only: bool, )`
- [L221](../../rust/export/crates/renderer/src/effects/motion.rs#L221) `pub fn apply_basic_3d( pixels: &mut [u8], width: u32, height: u32, swivel_deg: f32, tilt_deg: f32, distance: f32, )`
- [L267](../../rust/export/crates/renderer/src/effects/motion.rs#L267) `pub(crate) fn warp_place(pixels: &mut [u8], width: u32, height: u32, m: &[f64; 6])`
- [L298](../../rust/export/crates/renderer/src/effects/motion.rs#L298) `pub fn apply_grow_shrink( pixels: &mut [u8], width: u32, height: u32, scale_pct: f32, cx_pct: f32, cy_pct: f32, )`
- [L325](../../rust/export/crates/renderer/src/effects/motion.rs#L325) `pub fn apply_move_fx( pixels: &mut [u8], width: u32, height: u32, from_x: f32, from_y: f32, to_x: f32, to_y: f32, easing: f32, progress: f32, blur: f32, span: f32, )`
- [L377](../../rust/export/crates/renderer/src/effects/motion.rs#L377) `pub fn apply_spin( pixels: &mut [u8], width: u32, height: u32, angle_deg: f32, cx_pct: f32, cy_pct: f32, scale_pct: f32, )`
- [L404](../../rust/export/crates/renderer/src/effects/motion.rs#L404) `pub fn apply_wiggle( pixels: &mut [u8], width: u32, height: u32, wiggle_t: f64, seed: f32, amount_px: f32, rotation_deg: f32, scale_pct: f32, dims: f32, )`
- [L448](../../rust/export/crates/renderer/src/effects/motion.rs#L448) `pub fn apply_camera_shake( pixels: &mut [u8], width: u32, height: u32, t0_seconds: f64, freq: f32, seed: f32, amount_px: f32, rotation_deg: f32, zoom_pct: f32, octaves: f32, blur: f32, fps: f32, )`
- [L500](../../rust/export/crates/renderer/src/effects/motion.rs#L500) `pub fn apply_rotate_3d( pixels: &mut [u8], width: u32, height: u32, ax_deg: f32, ay_deg: f32, az_deg: f32, z: f32, perspective: f32, hide_back: bool, )`
- [L556](../../rust/export/crates/renderer/src/effects/motion.rs#L556) `pub fn apply_css_fx( pixels: &mut [u8], width: u32, height: u32, p: &ner_evaluation::types::EffectParams, )`
- [L619](../../rust/export/crates/renderer/src/effects/motion.rs#L619) `pub(crate) fn pixel_checksum(pixels: &[u8]) -> u64`

## [rust/export/crates/renderer/src/effects/stylize.rs](../../rust/export/crates/renderer/src/effects/stylize.rs)

- [L7](../../rust/export/crates/renderer/src/effects/stylize.rs#L7) `pub fn apply_logo_cutout( pixels: &mut [u8], bg_mode: f32, bg_color_255: [f32; 3], threshold_pct: f32, softness_pct: f32, unmult: bool, invert: bool, )`
- [L60](../../rust/export/crates/renderer/src/effects/stylize.rs#L60) `pub(crate) fn load_linear_premult(pixels: &[u8]) -> anyhow::Result<Vec<f32>>`
- [L81](../../rust/export/crates/renderer/src/effects/stylize.rs#L81) `pub(crate) fn store_linear_premult(pixels: &mut [u8], buf: &[f32])`
- [L110](../../rust/export/crates/renderer/src/effects/stylize.rs#L110) `pub fn apply_brush_strokes( pixels: &mut [u8], width: u32, height: u32, angle_deg: f32, size: f32, length: f32, density: f32, randomness: f32, surface: f32, blend_pct: f32, )`
- [L182](../../rust/export/crates/renderer/src/effects/stylize.rs#L182) `pub fn apply_color_emboss( pixels: &mut [u8], width: u32, height: u32, dir_deg: f32, relief: f32, contrast_pct: f32, blend_pct: f32, )`
- [L223](../../rust/export/crates/renderer/src/effects/stylize.rs#L223) `pub fn apply_roughen_edges( pixels: &mut [u8], width: u32, height: u32, edge_type: f32, edge_color_255: [f32; 3], border_px: f32, sharpness: f32, influence_pct: f32, scale_pct: f32, stretch: f32, off_x: f32, off_y: f32, complexity: f32, evolution_deg: f32, seed: f32, )`
- [L330](../../rust/export/crates/renderer/src/effects/stylize.rs#L330) `pub fn apply_mosaic( pixels: &mut [u8], width: u32, height: u32, blocks_x: f32, blocks_y: f32, softness_pct: f32, )`
- [L403](../../rust/export/crates/renderer/src/effects/stylize.rs#L403) `pub fn apply_find_edges(pixels: &mut [u8], width: u32, height: u32, invert: bool, blend_pct: f32)`
- [L441](../../rust/export/crates/renderer/src/effects/stylize.rs#L441) `pub fn apply_strobe(pixels: &mut [u8], strobe_on: bool, color_255: [f32; 3], blend_pct: f32)`
- [L466](../../rust/export/crates/renderer/src/effects/stylize.rs#L466) `pub fn apply_stroke( pixels: &mut [u8], width: u32, height: u32, color_255: [f32; 3], width_px: f32, position: f32, opacity_pct: f32, only: bool, )`

## [rust/export/crates/renderer/src/effects/transform.rs](../../rust/export/crates/renderer/src/effects/transform.rs)

- [L7](../../rust/export/crates/renderer/src/effects/transform.rs#L7) `pub(crate) fn apply_affine_resample( pixels: &mut [u8], width: u32, height: u32, map: vendor::adopted::Affine2, opacity_pct: f32, )`
- [L42](../../rust/export/crates/renderer/src/effects/transform.rs#L42) `pub fn apply_crop( pixels: &mut [u8], width: u32, height: u32, left_pct: f32, top_pct: f32, right_pct: f32, bottom_pct: f32, zoom: bool, feather_px: f32, )`
- [L86](../../rust/export/crates/renderer/src/effects/transform.rs#L86) `pub fn apply_edge_feather(pixels: &mut [u8], width: u32, height: u32, amount_pct: f32)`
- [L112](../../rust/export/crates/renderer/src/effects/transform.rs#L112) `pub fn apply_transform( pixels: &mut [u8], width: u32, height: u32, anchor_x_pct: f32, anchor_y_pct: f32, pos_x_pct: f32, pos_y_pct: f32, uniform: bool, scale_w_pct: f64, scale_h_pct: f64, skew_deg: f64, skew_axis_deg: f64, rotation_deg: f64, opacity_pct: f32, )`
- [L151](../../rust/export/crates/renderer/src/effects/transform.rs#L151) `pub fn apply_corner_pin(pixels: &mut [u8], width: u32, height: u32, corners_pct: [f32; 8])`
- [L183](../../rust/export/crates/renderer/src/effects/transform.rs#L183) `pub fn apply_hflip(pixels: &mut [u8], width: u32, height: u32)`
- [L200](../../rust/export/crates/renderer/src/effects/transform.rs#L200) `pub fn apply_vflip(pixels: &mut [u8], width: u32, height: u32)`

## [rust/export/crates/renderer/src/fonts.rs](../../rust/export/crates/renderer/src/fonts.rs)

- [L37](../../rust/export/crates/renderer/src/fonts.rs#L37) `pub fn infer_font_weight(post_script_name: &str, name: &str) -> u16`
- [L75](../../rust/export/crates/renderer/src/fonts.rs#L75) `pub fn infer_font_style(post_script_name: &str, name: &str) -> String`
- [L88](../../rust/export/crates/renderer/src/fonts.rs#L88) `pub fn infer_font_family(post_script_name: &str) -> Option<String>`
- [L158](../../rust/export/crates/renderer/src/fonts.rs#L158) `pub fn canonical_family_key(name: &str) -> String`
- [L223](../../rust/export/crates/renderer/src/fonts.rs#L223) `pub fn url_hash(url: &str) -> String`
- [L235](../../rust/export/crates/renderer/src/fonts.rs#L235) `pub fn load_cached_font( client: &reqwest::blocking::Client, url: &str, cache_path: &Path, meta_path: &Path, ) -> Option<Vec<u8>>`
- [L300](../../rust/export/crates/renderer/src/fonts.rs#L300) `pub fn used_families_for(clips: &[ner_snapshot::Clip]) -> HashSet<String>`
- [L338](../../rust/export/crates/renderer/src/fonts.rs#L338) `pub fn build_font_store( fonts: &[Font], used_families: &HashSet<String>, cache_dir: &Path, ) -> FontStore`
- [L368](../../rust/export/crates/renderer/src/fonts.rs#L368) `pub fn build_font_store_with_deadline( fonts: &[Font], used_families: &HashSet<String>, cache_dir: &Path, deadline: Instant, ) -> Result<FontStore, FontStoreTimeout>`
- [L522](../../rust/export/crates/renderer/src/fonts.rs#L522) `fn infer_font_family_strips_weight_style_suffixes()`
- [L551](../../rust/export/crates/renderer/src/fonts.rs#L551) `fn font_store_with_expired_deadline_fails_fast_naming_the_family()`
- [L576](../../rust/export/crates/renderer/src/fonts.rs#L576) `fn infer_font_family_returns_none_when_unresolvable()`
- [L583](../../rust/export/crates/renderer/src/fonts.rs#L583) `fn weight_inference_matches_names()`
- [L591](../../rust/export/crates/renderer/src/fonts.rs#L591) `fn style_inference_matches_names()`
- [L597](../../rust/export/crates/renderer/src/fonts.rs#L597) `fn canonical_key_strips_style_and_punctuates()`

## [rust/export/crates/renderer/src/frame.rs](../../rust/export/crates/renderer/src/frame.rs)

- [L35](../../rust/export/crates/renderer/src/frame.rs#L35) `pub fn rendered_frame_to_canonical(frame: &RenderedFrame) -> Result<CanonicalFrame, FrameError>`
- [L53](../../rust/export/crates/renderer/src/frame.rs#L53) `pub fn rendered_frame_into_canonical(frame: RenderedFrame) -> Result<CanonicalFrame, FrameError>`
- [L72](../../rust/export/crates/renderer/src/frame.rs#L72) `pub fn rendered_frame_into_canonical_at( frame: RenderedFrame, timeline_frame: u64, output_frame: u64, fps_num: u32, fps_den: u32, ) -> anyhow::Result<CanonicalFrame>`
- [L94](../../rust/export/crates/renderer/src/frame.rs#L94) `pub fn rendered_frame_from_canonical(frame: &CanonicalFrame) -> Result<RenderedFrame, FrameError>`
- [L116](../../rust/export/crates/renderer/src/frame.rs#L116) `pub fn rendered_frame_to_preview_rgba8( frame: RenderedFrame, ) -> Result<RenderedFrame, FrameError>`
- [L130](../../rust/export/crates/renderer/src/frame.rs#L130) `fn rendered(width: u32, height: u32, rgba: Vec<u8>) -> RenderedFrame`
- [L143](../../rust/export/crates/renderer/src/frame.rs#L143) `fn rendered_frame_roundtrips_byte_for_byte()`
- [L159](../../rust/export/crates/renderer/src/frame.rs#L159) `fn owned_renderer_frame_keeps_pixel_allocation()`
- [L168](../../rust/export/crates/renderer/src/frame.rs#L168) `fn export_boundary_keeps_exact_time_and_identity()`
- [L182](../../rust/export/crates/renderer/src/frame.rs#L182) `fn empty_readback_is_rejected_not_silently_accepted()`
- [L195](../../rust/export/crates/renderer/src/frame.rs#L195) `fn fp16_rendered_frame_crosses_canonical_boundary_as_working()`
- [L227](../../rust/export/crates/renderer/src/frame.rs#L227) `fn preview_boundary_converts_fp16_and_leaves_rgba8_untouched()`
- [L254](../../rust/export/crates/renderer/src/frame.rs#L254) `fn working_canonical_frame_converts_to_renderer_encoding()`

## [rust/export/crates/renderer/src/grading.rs](../../rust/export/crates/renderer/src/grading.rs)

- [L10](../../rust/export/crates/renderer/src/grading.rs#L10) `fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32`
- [L15](../../rust/export/crates/renderer/src/grading.rs#L15) `fn mix(a: f32, b: f32, t: f32) -> f32`
- [L19](../../rust/export/crates/renderer/src/grading.rs#L19) `fn wmod(x: f32, y: f32) -> f32`
- [L23](../../rust/export/crates/renderer/src/grading.rs#L23) `fn apply_curve(value: f32, curve_value: f32) -> f32`
- [L29](../../rust/export/crates/renderer/src/grading.rs#L29) `pub fn apply_global_grading( rgba: &mut [u8], width: u32, height: u32, params: &GlobalGradingParams, )`
- [L369](../../rust/export/crates/renderer/src/grading.rs#L369) `fn solid(rgb: [u8; 3]) -> Vec<u8>`
- [L377](../../rust/export/crates/renderer/src/grading.rs#L377) `fn dominant(canvas: &[u8]) -> (u8, u8, u8, u8)`
- [L381](../../rust/export/crates/renderer/src/grading.rs#L381) `fn at(canvas: &[u8], x: usize, y: usize) -> (u8, u8, u8, u8)`
- [L387](../../rust/export/crates/renderer/src/grading.rs#L387) `fn disabled_grading_leaves_canvas_untouched()`
- [L395](../../rust/export/crates/renderer/src/grading.rs#L395) `fn exposure_one_stop_doubles_brightness()`
- [L407](../../rust/export/crates/renderer/src/grading.rs#L407) `fn white_balance_temperature_warms_gray()`
- [L419](../../rust/export/crates/renderer/src/grading.rs#L419) `fn saturation_zero_desaturates_red_to_luma()`
- [L431](../../rust/export/crates/renderer/src/grading.rs#L431) `fn negative_exposure_darkens_gray()`
- [L443](../../rust/export/crates/renderer/src/grading.rs#L443) `fn vignette_negative_amount_lightens_center()`
- [L472](../../rust/export/crates/renderer/src/grading.rs#L472) `fn vignette_positive_amount_darkens_center()`

## [rust/export/crates/renderer/src/lumetri.rs](../../rust/export/crates/renderer/src/lumetri.rs)

- [L13](../../rust/export/crates/renderer/src/lumetri.rs#L13) `fn smoothstep(e0: f32, e1: f32, x: f32) -> f32`
- [L19](../../rust/export/crates/renderer/src/lumetri.rs#L19) `fn hue2rgb(mut t: f32, p: f32, q: f32) -> f32`
- [L39](../../rust/export/crates/renderer/src/lumetri.rs#L39) `fn hsl2rgb(c: [f32; 3]) -> [f32; 3]`
- [L57](../../rust/export/crates/renderer/src/lumetri.rs#L57) `fn rgb2hsl(c_in: [f32; 3]) -> [f32; 3]`
- [L91](../../rust/export/crates/renderer/src/lumetri.rs#L91) `fn rgb_curve_lut(pts: &[f32], count: usize) -> Vec<f32>`
- [L121](../../rust/export/crates/renderer/src/lumetri.rs#L121) `fn hs_linear(pts: &[f32], count: usize, input_x: f32) -> f32`
- [L151](../../rust/export/crates/renderer/src/lumetri.rs#L151) `fn hs_hue(pts: &[f32], count: usize, input_x: f32) -> f32`
- [L204](../../rust/export/crates/renderer/src/lumetri.rs#L204) `fn hue_weight(pts: &[f32], count: usize, pixel_hue: f32) -> f32`
- [L228](../../rust/export/crates/renderer/src/lumetri.rs#L228) `fn hsl_key_mask(rgb: &[f32; 3], ranges: &[f32; 6], feather_pct: f32) -> f32`
- [L264](../../rust/export/crates/renderer/src/lumetri.rs#L264) `fn box_blur_f32(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32>`
- [L295](../../rust/export/crates/renderer/src/lumetri.rs#L295) `pub fn apply_lumetri_full(pixels: &mut [u8], width: u32, height: u32, p: &EffectParams)`
- [L756](../../rust/export/crates/renderer/src/lumetri.rs#L756) `fn two_points(x0: f32, y0: f32, x1: f32, y1: f32) -> ([f32; 20], usize)`
- [L766](../../rust/export/crates/renderer/src/lumetri.rs#L766) `fn hs_hue_returns_neutral_outside_the_control_range()`
- [L796](../../rust/export/crates/renderer/src/lumetri.rs#L796) `fn hs_linear_also_returns_neutral_outside_the_control_range()`

## [rust/export/crates/renderer/src/pipeline.rs](../../rust/export/crates/renderer/src/pipeline.rs)

- [L20](../../rust/export/crates/renderer/src/pipeline.rs#L20) `fn diag_enabled() -> bool`
- [L26](../../rust/export/crates/renderer/src/pipeline.rs#L26) `fn should_log_frame(frame_idx: u64) -> bool`
- [L30](../../rust/export/crates/renderer/src/pipeline.rs#L30) `fn gpu_failure_reason(reason: GpuFetchFailureReason) -> FrameFetchFailureReason`
- [L91](../../rust/export/crates/renderer/src/pipeline.rs#L91) `pub fn get(&self) -> Option<ner_gpu::GpuDevice>`
- [L102](../../rust/export/crates/renderer/src/pipeline.rs#L102) `pub fn is_warm(&self) -> bool`
- [L113](../../rust/export/crates/renderer/src/pipeline.rs#L113) `pub fn publish(&self, device: ner_gpu::GpuDevice) -> bool`
- [L133](../../rust/export/crates/renderer/src/pipeline.rs#L133) `pub fn try_claim_warm(&self) -> bool`
- [L161](../../rust/export/crates/renderer/src/pipeline.rs#L161) `pub fn finish_warm(&self)`
- [L173](../../rust/export/crates/renderer/src/pipeline.rs#L173) `pub fn wait_for_warm(&self) -> Option<ner_gpu::GpuDevice>`
- [L211](../../rust/export/crates/renderer/src/pipeline.rs#L211) `pub fn get_or_init_blocking( &self, init: impl FnOnce() -> Option<ner_gpu::GpuDevice>, ) -> Option<ner_gpu::GpuDevice>`
- [L256](../../rust/export/crates/renderer/src/pipeline.rs#L256) `pub fn retire_if_lost(&self) -> bool`
- [L285](../../rust/export/crates/renderer/src/pipeline.rs#L285) `pub fn as_str(&self) -> &'static str`
- [L301](../../rust/export/crates/renderer/src/pipeline.rs#L301) `fn cpu_only_transition_in_frame(evaluated: &EvaluatedFrame) -> bool`
- [L316](../../rust/export/crates/renderer/src/pipeline.rs#L316) `fn cpu_only_effect_in_frame(evaluated: &EvaluatedFrame) -> bool`
- [L330](../../rust/export/crates/renderer/src/pipeline.rs#L330) `fn time_interpolation_requires_cpu(evaluated: &EvaluatedFrame) -> bool`
- [L344](../../rust/export/crates/renderer/src/pipeline.rs#L344) `fn input_lut_requires_cpu(evaluated: &EvaluatedFrame) -> bool`
- [L361](../../rust/export/crates/renderer/src/pipeline.rs#L361) `fn frame_blend_requires_cpu(evaluated: &EvaluatedFrame) -> bool`
- [L378](../../rust/export/crates/renderer/src/pipeline.rs#L378) `fn cpu_only_feature_in_frame(evaluated: &EvaluatedFrame) -> Option<&'static str>`
- [L401](../../rust/export/crates/renderer/src/pipeline.rs#L401) `fn fp16_unsupported_feature_in_frame(evaluated: &EvaluatedFrame) -> Option<&'static str>`
- [L419](../../rust/export/crates/renderer/src/pipeline.rs#L419) `fn attach_temporal_blends( graph: &mut ner_render_graph::types::RenderGraph, evaluated: &EvaluatedFrame, providers: &HashMap<String, Arc<dyn FrameProvider>>, )`
- [L528](../../rust/export/crates/renderer/src/pipeline.rs#L528) `pub async fn new(width: u32, height: u32) -> Self`
- [L537](../../rust/export/crates/renderer/src/pipeline.rs#L537) `pub async fn with_backend(width: u32, height: u32, prefer_backend: Option<Backend>) -> Self`
- [L562](../../rust/export/crates/renderer/src/pipeline.rs#L562) `pub async fn with_backend_profile( width: u32, height: u32, prefer_backend: Option<Backend>, profile: RenderingProfile, ) -> Result<Self>`
- [L615](../../rust/export/crates/renderer/src/pipeline.rs#L615) `fn cpu_pipeline(width: u32, height: u32) -> Self`
- [L638](../../rust/export/crates/renderer/src/pipeline.rs#L638) `fn gpu_pipeline( width: u32, height: u32, executor: ner_gpu::RenderGraphExecutor, profile: RenderingProfile, ) -> Result<Self>`
- [L680](../../rust/export/crates/renderer/src/pipeline.rs#L680) `pub fn with_backend_blocking(width: u32, height: u32, prefer_backend: Option<Backend>) -> Self`
- [L685](../../rust/export/crates/renderer/src/pipeline.rs#L685) `pub fn with_backend_profile_blocking( width: u32, height: u32, prefer_backend: Option<Backend>, profile: RenderingProfile, ) -> Result<Self>`
- [L707](../../rust/export/crates/renderer/src/pipeline.rs#L707) `pub fn with_device(width: u32, height: u32, device: ner_gpu::GpuDevice) -> Self`
- [L724](../../rust/export/crates/renderer/src/pipeline.rs#L724) `pub fn with_device_profile( width: u32, height: u32, device: ner_gpu::GpuDevice, profile: RenderingProfile, ) -> Result<Self>`
- [L740](../../rust/export/crates/renderer/src/pipeline.rs#L740) `pub fn profile(&self) -> RenderingProfile`
- [L753](../../rust/export/crates/renderer/src/pipeline.rs#L753) `pub fn preview_boundary_rgba8(&mut self, frame: &RenderedFrame) -> Result<RenderedFrame>`
- [L783](../../rust/export/crates/renderer/src/pipeline.rs#L783) `pub fn export_boundary_rgba8(&mut self, frame: &RenderedFrame) -> Result<RenderedFrame>`
- [L799](../../rust/export/crates/renderer/src/pipeline.rs#L799) `pub fn set_readback_enabled(&mut self, enabled: bool)`
- [L803](../../rust/export/crates/renderer/src/pipeline.rs#L803) `pub fn is_readback_enabled(&self) -> bool`
- [L810](../../rust/export/crates/renderer/src/pipeline.rs#L810) `pub fn gpu_device(&self) -> Option<ner_gpu::GpuDevice>`
- [L819](../../rust/export/crates/renderer/src/pipeline.rs#L819) `pub fn gpu_device_lost(&self) -> bool`
- [L826](../../rust/export/crates/renderer/src/pipeline.rs#L826) `pub fn gpu_device_generation(&self) -> Option<u64>`
- [L839](../../rust/export/crates/renderer/src/pipeline.rs#L839) `pub fn warm_pipelines(&mut self) -> Option<std::time::Duration>`
- [L870](../../rust/export/crates/renderer/src/pipeline.rs#L870) `pub fn backend(&self) -> Backend`
- [L874](../../rust/export/crates/renderer/src/pipeline.rs#L874) `pub fn has_gpu(&self) -> bool`
- [L881](../../rust/export/crates/renderer/src/pipeline.rs#L881) `pub fn last_backend(&self) -> Backend`
- [L895](../../rust/export/crates/renderer/src/pipeline.rs#L895) `fn clip_for_src(&self, src: &str) -> String`
- [L920](../../rust/export/crates/renderer/src/pipeline.rs#L920) `pub fn invalidate_held_media(&mut self)`
- [L926](../../rust/export/crates/renderer/src/pipeline.rs#L926) `pub fn take_fetch_failures(&mut self) -> Vec<FrameFetchFailure>`
- [L978](../../rust/export/crates/renderer/src/pipeline.rs#L978) `pub fn set_size(&mut self, width: u32, height: u32)`
- [L998](../../rust/export/crates/renderer/src/pipeline.rs#L998) `pub fn size(&self) -> (u32, u32)`
- [L1005](../../rust/export/crates/renderer/src/pipeline.rs#L1005) `pub fn set_cancel_flag(&mut self, cancel: Arc<AtomicBool>)`
- [L1013](../../rust/export/crates/renderer/src/pipeline.rs#L1013) `pub fn set_live_nonblocking(&mut self, live: bool)`
- [L1022](../../rust/export/crates/renderer/src/pipeline.rs#L1022) `pub fn set_live_tick(&mut self, tick: u64)`
- [L1030](../../rust/export/crates/renderer/src/pipeline.rs#L1030) `pub fn take_live_underruns(&mut self) -> u64`
- [L1040](../../rust/export/crates/renderer/src/pipeline.rs#L1040) `fn is_cancelled(&self) -> bool`
- [L1049](../../rust/export/crates/renderer/src/pipeline.rs#L1049) `pub fn set_font_store(&mut self, font_store: Arc<crate::FontStore>)`
- [L1057](../../rust/export/crates/renderer/src/pipeline.rs#L1057) `pub fn with_font_store(mut self, font_store: std::sync::Arc<crate::FontStore>) -> Self`
- [L1064](../../rust/export/crates/renderer/src/pipeline.rs#L1064) `pub fn set_matte_provider( &mut self, provider: Option<Arc<dyn ner_mask_intel::MatteFrameProvider>>, )`
- [L1081](../../rust/export/crates/renderer/src/pipeline.rs#L1081) `pub fn graph_for( &self, evaluated: &EvaluatedFrame, ) -> Result<ner_render_graph::types::RenderGraph, ner_render_graph::types::RenderGraphBuildError>`
- [L1099](../../rust/export/crates/renderer/src/pipeline.rs#L1099) `pub fn render_frame( &mut self, evaluated: &EvaluatedFrame, providers: &HashMap<String, Arc<dyn FrameProvider>>, ) -> Result<RenderedFrame>`
- [L1118](../../rust/export/crates/renderer/src/pipeline.rs#L1118) `pub fn render_frame_cancellable( &mut self, evaluated: &EvaluatedFrame, providers: &HashMap<String, Arc<dyn FrameProvider>>, cancel: &Arc<AtomicBool>, ) -> Result<Option<(RenderedFrame, RasterStageTimings, Backend)>>`
- [L1143](../../rust/export/crates/renderer/src/pipeline.rs#L1143) `pub fn render_frame_timed( &mut self, evaluated: &EvaluatedFrame, providers: &HashMap<String, Arc<dyn FrameProvider>>, ) -> Result<(RenderedFrame, RasterStageTimings, Backend)>`
- [L1699](../../rust/export/crates/renderer/src/pipeline.rs#L1699) `fn block_on<F: std::future::Future>(future: F) -> F::Output`
- [L1710](../../rust/export/crates/renderer/src/pipeline.rs#L1710) `fn wake(self: Arc<Self>)`
- [L1714](../../rust/export/crates/renderer/src/pipeline.rs#L1714) `fn wake_by_ref(self: &Arc<Self>)`
- [L1745](../../rust/export/crates/renderer/src/pipeline.rs#L1745) `fn gpu_cancellation_stays_distinct_from_real_decode_failure()`
- [L1757](../../rust/export/crates/renderer/src/pipeline.rs#L1757) `fn shared_device_starts_cold_and_unclaimed()`
- [L1767](../../rust/export/crates/renderer/src/pipeline.rs#L1767) `fn concurrent_get_or_init_runs_the_build_exactly_once()`
- [L1797](../../rust/export/crates/renderer/src/pipeline.rs#L1797) `fn claim_release_allows_exactly_one_owner_then_a_retry()`

## [rust/export/crates/renderer/src/timeline/clips.rs](../../rust/export/crates/renderer/src/timeline/clips.rs)

- [L9](../../rust/export/crates/renderer/src/timeline/clips.rs#L9) `pub(crate) fn render_media_clip( &self, canvas: &mut [u8], clip: &EvaluatedClip, providers: &HashMap<String, Arc<dyn FrameProvider>>, frame_idx: u64, is_representative: bool, timings: &mut RasterStageTimings, ) -> Result<()>`
- [L368](../../rust/export/crates/renderer/src/timeline/clips.rs#L368) `pub(crate) fn render_text_clip( &self, canvas: &mut [u8], clip: &EvaluatedClip, frame_idx: u64, is_representative: bool, )`
- [L535](../../rust/export/crates/renderer/src/timeline/clips.rs#L535) `pub(crate) fn render_text_clip_transformed( &self, canvas: &mut [u8], clip: &EvaluatedClip, typography: &EvaluatedTypography, frame_idx: u64, is_representative: bool, )`
- [L662](../../rust/export/crates/renderer/src/timeline/clips.rs#L662) `pub(crate) fn render_colormatte( &self, canvas: &mut [u8], clip: &EvaluatedClip, frame_idx: u64, is_representative: bool, ) -> Result<()>`
- [L903](../../rust/export/crates/renderer/src/timeline/clips.rs#L903) `pub(crate) fn render_shape( &self, canvas: &mut [u8], clip: &EvaluatedClip, frame_idx: u64, is_representative: bool, ) -> Result<()>`
- [L1151](../../rust/export/crates/renderer/src/timeline/clips.rs#L1151) `pub(crate) fn render_adjustment_layer( &self, canvas: &mut [u8], clip: &EvaluatedClip, frame_idx: u64, is_representative: bool, ) -> Result<()>`
- [L1254](../../rust/export/crates/renderer/src/timeline/clips.rs#L1254) `pub(crate) fn render_merged_clip( &self, canvas: &mut [u8], clip: &EvaluatedClip, providers: &HashMap<String, Arc<dyn FrameProvider>>, frame_idx: u64, is_representative: bool, ) -> Result<()>`

## [rust/export/crates/renderer/src/timeline/composite/media.rs](../../rust/export/crates/renderer/src/timeline/composite/media.rs)

- [L14](../../rust/export/crates/renderer/src/timeline/composite/media.rs#L14) `pub(crate) fn composite_clip( &self, canvas: &mut [u8], src_pixels: &[u8], src_w: u32, src_h: u32, clip: &EvaluatedClip, frame_idx: u64, is_representative: bool, detail: &mut CompositeDetail, ) -> Result<()>`

## [rust/export/crates/renderer/src/timeline/composite/transition.rs](../../rust/export/crates/renderer/src/timeline/composite/transition.rs)

- [L21](../../rust/export/crates/renderer/src/timeline/composite/transition.rs#L21) `pub(crate) fn warm_transition_side( providers: &HashMap<String, Arc<dyn FrameProvider>>, clip: &EvaluatedClip, )`
- [L38](../../rust/export/crates/renderer/src/timeline/composite/transition.rs#L38) `pub(crate) fn render_transition_clip( &self, canvas: &mut [u8], outgoing: &EvaluatedClip, incoming: Option<&EvaluatedClip>, providers: &HashMap<String, Arc<dyn FrameProvider>>, frame_idx: u64, is_representative: bool, timings: &mut RasterStageTimings, ) -> Result<()>`
- [L210](../../rust/export/crates/renderer/src/timeline/composite/transition.rs#L210) `pub(crate) fn render_clip_to_buffer( &self, buffer: &mut [u8], clip: &EvaluatedClip, providers: &HashMap<String, Arc<dyn FrameProvider>>, frame_idx: u64, is_representative: bool, timings: &mut RasterStageTimings, ) -> Result<()>`

## [rust/export/crates/renderer/src/timeline/core.rs](../../rust/export/crates/renderer/src/timeline/core.rs)

- [L20](../../rust/export/crates/renderer/src/timeline/core.rs#L20) `pub(crate) fn temporal_frame( &self, providers: &HashMap<String, Arc<dyn FrameProvider>>, src: &str, time_ms: f64, ) -> Option<ner_decoder::VideoFrame>`
- [L76](../../rust/export/crates/renderer/src/timeline/core.rs#L76) `pub(crate) fn is_diag_enabled() -> bool`
- [L80](../../rust/export/crates/renderer/src/timeline/core.rs#L80) `pub(crate) fn diag_capture_rgba(data: &[u8], width: u32, height: u32, label: &str, suffix: &str)`
- [L140](../../rust/export/crates/renderer/src/timeline/core.rs#L140) `pub fn new(width: u32, height: u32) -> Self`
- [L157](../../rust/export/crates/renderer/src/timeline/core.rs#L157) `pub fn with_font_store(mut self, font_store: std::sync::Arc<FontStore>) -> Self`
- [L165](../../rust/export/crates/renderer/src/timeline/core.rs#L165) `pub fn with_cancel_flag(mut self, cancel: Arc<AtomicBool>) -> Self`
- [L171](../../rust/export/crates/renderer/src/timeline/core.rs#L171) `pub fn set_font_store(&mut self, font_store: Arc<FontStore>)`
- [L176](../../rust/export/crates/renderer/src/timeline/core.rs#L176) `pub fn set_matte_provider( &mut self, provider: Option<Arc<dyn ner_mask_intel::MatteFrameProvider>>, )`
- [L186](../../rust/export/crates/renderer/src/timeline/core.rs#L186) `pub(crate) fn resolve_mask_stack<'a>( &self, masks: &'a [Mask], ) -> Result<ResolvedMaskStack<'a>>`
- [L197](../../rust/export/crates/renderer/src/timeline/core.rs#L197) `pub fn set_cancel_flag(&mut self, cancel: Arc<AtomicBool>)`
- [L204](../../rust/export/crates/renderer/src/timeline/core.rs#L204) `pub fn set_live_nonblocking(&self, live: bool)`
- [L209](../../rust/export/crates/renderer/src/timeline/core.rs#L209) `pub(crate) fn is_live_nonblocking(&self) -> bool`
- [L215](../../rust/export/crates/renderer/src/timeline/core.rs#L215) `pub fn set_live_tick(&self, tick: u64)`
- [L220](../../rust/export/crates/renderer/src/timeline/core.rs#L220) `pub(crate) fn live_tick(&self) -> u64`
- [L225](../../rust/export/crates/renderer/src/timeline/core.rs#L225) `pub(crate) fn record_live_underrun(&self)`
- [L232](../../rust/export/crates/renderer/src/timeline/core.rs#L232) `pub fn take_live_underruns(&self) -> u64`
- [L245](../../rust/export/crates/renderer/src/timeline/core.rs#L245) `pub(crate) fn record_fetch_failure( &self, clip_id: &str, node_id: &str, src: &str, local_time_ms: f64, reason: FrameFetchFailureReason, )`
- [L269](../../rust/export/crates/renderer/src/timeline/core.rs#L269) `pub fn take_fetch_failures(&self) -> Vec<FrameFetchFailure>`
- [L276](../../rust/export/crates/renderer/src/timeline/core.rs#L276) `pub(crate) fn is_cancelled(&self) -> bool`
- [L282](../../rust/export/crates/renderer/src/timeline/core.rs#L282) `pub(crate) fn cancelled<T>(&self) -> Result<T>`
- [L286](../../rust/export/crates/renderer/src/timeline/core.rs#L286) `pub fn render_frame( &self, evaluated: &EvaluatedFrame, providers: &HashMap<String, Arc<dyn FrameProvider>>, ) -> Result<RenderedFrame>`
- [L297](../../rust/export/crates/renderer/src/timeline/core.rs#L297) `pub fn render_frame_timed( &self, evaluated: &EvaluatedFrame, providers: &HashMap<String, Arc<dyn FrameProvider>>, ) -> Result<(RenderedFrame, RasterStageTimings)>`

## [rust/export/crates/renderer/src/timeline/effects.rs](../../rust/export/crates/renderer/src/timeline/effects.rs)

- [L23](../../rust/export/crates/renderer/src/timeline/effects.rs#L23) `pub(crate) fn temporal_neighbour( media: &ner_evaluation::types::MediaRef, source_fps: f64, ) -> Option<(f64, f32)>`
- [L88](../../rust/export/crates/renderer/src/timeline/effects.rs#L88) `pub(crate) fn apply_temporal_effects( &self, pixels: &mut [u8], frame: &ner_decoder::VideoFrame, clip: &EvaluatedClip, providers: &HashMap<String, Arc<dyn FrameProvider>>, frame_idx: u64, is_representative: bool, ) -> Result<()>`
- [L195](../../rust/export/crates/renderer/src/timeline/effects.rs#L195) `pub(crate) fn apply_effects( &self, pixels: &mut [u8], width: u32, height: u32, effects: &[EvaluatedEffect], frame_idx: u64, clip_id: &str, is_representative: bool, ) -> Result<()>`

## [rust/export/crates/renderer/src/transform.rs](../../rust/export/crates/renderer/src/transform.rs)

- [L19](../../rust/export/crates/renderer/src/transform.rs#L19) `pub(crate) fn composite_block_transform( canvas: &mut [u8], canvas_w: u32, canvas_h: u32, src: &[u8], src_w: u32, src_h: u32, dst_x: f64, dst_y: f64, scale_x: f64, scale_y: f64, rotate_deg: f64, anchor_x: f64, anchor_y: f64, flip_x: bool, flip_y: bool, src_box_w: f64, src_box_h: f64, )`
- [L48](../../rust/export/crates/renderer/src/transform.rs#L48) `pub(crate) fn composite_block_transform_masked( canvas: &mut [u8], canvas_w: u32, canvas_h: u32, src: &[u8], src_w: u32, src_h: u32, dst_x: f64, dst_y: f64, scale_x: f64, scale_y: f64, rotate_deg: f64, anchor_x: f64, anchor_y: f64, flip_x: bool, flip_y: bool, src_box_w: f64, src_box_h: f64, mask_stack: Option<&ResolvedMaskStack<'_>>, )`
- [L218](../../rust/export/crates/renderer/src/transform.rs#L218) `pub(crate) fn sample_bilinear( src: &[u8], src_w: u32, src_h: u32, sx: f64, sy: f64, ) -> (u8, u8, u8, u8)`
- [L290](../../rust/export/crates/renderer/src/transform.rs#L290) `pub(crate) fn sample_bilinear_zero_pad( src: &[u8], src_w: u32, src_h: u32, sx: f64, sy: f64, ) -> (u8, u8, u8, u8)`

## [rust/export/crates/renderer/src/transitions.rs](../../rust/export/crates/renderer/src/transitions.rs)

- [L5](../../rust/export/crates/renderer/src/transitions.rs#L5) `pub(crate) fn apply_transition_pixel( kind: &str, progress: f64, params: &HashMap<String, f64>, a_r: u8, a_g: u8, a_b: u8, a_a: u8, b_r: u8, b_g: u8, b_b: u8, b_a: u8, x: usize, y: usize, w: usize, h: usize, ) -> (u8, u8, u8, u8)`
- [L686](../../rust/export/crates/renderer/src/transitions.rs#L686) `pub(crate) fn warn_once_per_kind(kind: &str)`
- [L739](../../rust/export/crates/renderer/src/transitions.rs#L739) `pub(crate) fn checker_wipe_hash(gx: i32, gy: i32) -> f32`
- [L744](../../rust/export/crates/renderer/src/transitions.rs#L744) `pub(crate) fn checkerboard_hash(gx: i32, gy: i32) -> f32`
- [L749](../../rust/export/crates/renderer/src/transitions.rs#L749) `pub(crate) fn random_wipe_hash(col: i32) -> f32`
- [L755](../../rust/export/crates/renderer/src/transitions.rs#L755) `pub fn ihash(x: f32, y: f32) -> f32`
- [L765](../../rust/export/crates/renderer/src/transitions.rs#L765) `pub fn iinoise(px: f32, py: f32) -> f32`
- [L780](../../rust/export/crates/renderer/src/transitions.rs#L780) `pub(crate) fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32`
- [L790](../../rust/export/crates/renderer/src/transitions.rs#L790) `pub(crate) fn mix_srgb( ar: u8, ag: u8, ab: u8, br: u8, bg: u8, bb: u8, t: f32, alpha: u8, ) -> (u8, u8, u8, u8)`
- [L808](../../rust/export/crates/renderer/src/transitions.rs#L808) `fn mix_dissolve_rgba(a: [u8; 4], b: [u8; 4], t: f32) -> (u8, u8, u8, u8)`
- [L828](../../rust/export/crates/renderer/src/transitions.rs#L828) `pub(crate) fn mix_linear( ar: u8, ag: u8, ab: u8, br: u8, bg: u8, bb: u8, t: f32, alpha: u8, ) -> (u8, u8, u8, u8)`
- [L860](../../rust/export/crates/renderer/src/transitions.rs#L860) `pub(crate) fn sample_buf_clamped(src: &[u8], w: usize, h: usize, sx: f64, sy: f64) -> [f32; 4]`
- [L874](../../rust/export/crates/renderer/src/transitions.rs#L874) `pub(crate) fn is_frame_level_transition(kind: &str) -> bool`
- [L886](../../rust/export/crates/renderer/src/transitions.rs#L886) `pub(crate) fn apply_transition_frame( kind: &str, progress: f64, params: &HashMap<String, f64>, buf_a: &[u8], buf_b: &[u8], out: &mut [u8], w: usize, h: usize, ) -> bool`

## [rust/export/crates/renderer/src/types.rs](../../rust/export/crates/renderer/src/types.rs)

- [L40](../../rust/export/crates/renderer/src/types.rs#L40) `pub fn pixel_format(&self) -> PixelFormat`
- [L48](../../rust/export/crates/renderer/src/types.rs#L48) `pub fn alpha_mode(&self) -> AlphaMode`
- [L56](../../rust/export/crates/renderer/src/types.rs#L56) `pub fn color_info(&self) -> ColorInfo`
- [L64](../../rust/export/crates/renderer/src/types.rs#L64) `pub fn bytes_per_pixel(&self) -> usize`
- [L69](../../rust/export/crates/renderer/src/types.rs#L69) `pub fn is_fp16(&self) -> bool`
- [L75](../../rust/export/crates/renderer/src/types.rs#L75) `fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result`
- [L92](../../rust/export/crates/renderer/src/types.rs#L92) `pub fn rgba8_len(width: u32, height: u32) -> anyhow::Result<usize>`
- [L104](../../rust/export/crates/renderer/src/types.rs#L104) `pub(crate) fn try_zeroed_rgba(tag: &'static str, len: usize) -> anyhow::Result<Vec<u8>>`
- [L115](../../rust/export/crates/renderer/src/types.rs#L115) `pub(crate) fn try_clone_bytes(tag: &'static str, src: &[u8]) -> anyhow::Result<Vec<u8>>`
- [L128](../../rust/export/crates/renderer/src/types.rs#L128) `pub(crate) fn try_zeroed_f32(tag: &'static str, len: usize) -> anyhow::Result<Vec<f32>>`
- [L146](../../rust/export/crates/renderer/src/types.rs#L146) `pub(crate) fn try_zeroed_f64(tag: &'static str, len: usize) -> anyhow::Result<Vec<f64>>`
- [L164](../../rust/export/crates/renderer/src/types.rs#L164) `pub(crate) fn try_clone_f32(tag: &'static str, src: &[f32]) -> anyhow::Result<Vec<f32>>`
- [L312](../../rust/export/crates/renderer/src/types.rs#L312) `pub fn set_composite_section_diagnosis(on: bool)`
- [L324](../../rust/export/crates/renderer/src/types.rs#L324) `pub(crate) fn start(diagnose: bool) -> Self`
- [L338](../../rust/export/crates/renderer/src/types.rs#L338) `pub(crate) fn split(&mut self, diagnose: bool, slot: &mut u64)`
- [L457](../../rust/export/crates/renderer/src/types.rs#L457) `pub(crate) fn new(capacity: usize) -> Self`
- [L470](../../rust/export/crates/renderer/src/types.rs#L470) `pub(crate) fn resident_bytes(&self) -> usize`
- [L474](../../rust/export/crates/renderer/src/types.rs#L474) `pub(crate) fn get(&mut self, key: &(String, i64)) -> Option<ner_decoder::VideoFrame>`
- [L487](../../rust/export/crates/renderer/src/types.rs#L487) `pub(crate) fn put(&mut self, key: (String, i64), frame: ner_decoder::VideoFrame) -> bool`
- [L518](../../rust/export/crates/renderer/src/types.rs#L518) `pub(crate) fn clear(&mut self)`
- [L524](../../rust/export/crates/renderer/src/types.rs#L524) `fn evict_if_needed(&mut self)`
- [L705](../../rust/export/crates/renderer/src/types.rs#L705) `fn try_zeroed_rgba_rejects_impossible_allocation()`
- [L713](../../rust/export/crates/renderer/src/types.rs#L713) `fn try_clone_bytes_roundtrips()`
- [L728](../../rust/export/crates/renderer/src/types.rs#L728) `fn frame(capacity: usize) -> ner_decoder::VideoFrame`
- [L741](../../rust/export/crates/renderer/src/types.rs#L741) `fn retained_bytes(cache: &TemporalFrameCache) -> usize`
- [L746](../../rust/export/crates/renderer/src/types.rs#L746) `fn accounting_lock() -> std::sync::MutexGuard<'static, ()>`
- [L754](../../rust/export/crates/renderer/src/types.rs#L754) `fn empty_cache_accounts_zero()`
- [L761](../../rust/export/crates/renderer/src/types.rs#L761) `fn single_insertion_accounts_actual_capacity()`
- [L772](../../rust/export/crates/renderer/src/types.rs#L772) `fn multiple_sizes_sum_exactly()`
- [L788](../../rust/export/crates/renderer/src/types.rs#L788) `fn replacement_counts_latest_allocation_once()`
- [L801](../../rust/export/crates/renderer/src/types.rs#L801) `fn eviction_by_count_and_bytes()`
- [L822](../../rust/export/crates/renderer/src/types.rs#L822) `fn clear_and_drop_return_accounting_to_zero()`
- [L843](../../rust/export/crates/renderer/src/types.rs#L843) `fn rejected_insertion_leaks_no_accounting()`
- [L856](../../rust/export/crates/renderer/src/types.rs#L856) `fn clone_out_is_not_double_counted()`
- [L869](../../rust/export/crates/renderer/src/types.rs#L869) `fn concurrent_put_get_reconciles_exactly()`
- [L892](../../rust/export/crates/renderer/src/types.rs#L892) `fn critical_tier_halves_byte_budget()`
- [L935](../../rust/export/crates/renderer/src/types.rs#L935) `fn retained_bytes_visible_in_global_snapshot()`
- [L956](../../rust/export/crates/renderer/src/types.rs#L956) `fn position_below_ceiling(hard: u64, headroom: u64)`
- [L966](../../rust/export/crates/renderer/src/types.rs#L966) `fn restore_globals()`
- [L971](../../rust/export/crates/renderer/src/types.rs#L971) `fn publish_system_tier(tier: ner_protocol::resource_pressure::ResourcePressureTier)`
- [L991](../../rust/export/crates/renderer/src/types.rs#L991) `fn replacement_equal_capacity_admitted_at_threshold()`
- [L1006](../../rust/export/crates/renderer/src/types.rs#L1006) `fn replacement_smaller_shrinks_accounting()`
- [L1019](../../rust/export/crates/renderer/src/types.rs#L1019) `fn replacement_larger_admitted_within_headroom()`
- [L1033](../../rust/export/crates/renderer/src/types.rs#L1033) `fn replacement_larger_rejected_preserves_existing_entry()`
- [L1050](../../rust/export/crates/renderer/src/types.rs#L1050) `fn critical_budget_restores_when_pressure_falls()`
- [L1072](../../rust/export/crates/renderer/src/types.rs#L1072) `fn oversized_single_frame_evicts_without_corrupting_accounting()`
