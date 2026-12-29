//! Core AppState definition and store initialization.

use crate::*;

#[derive(Debug, Clone, PartialEq)]
pub struct PlaybackPreroll {
    pub(crate) generation: u64,
    pub(crate) revision: u64,
    pub(crate) time_ms: f64,
    pub(crate) fps: octavius_core::time::FrameRate,
    pub(crate) started: std::time::Instant,
}

impl PlaybackPreroll {
    /// How far a published frame's timestamp may sit from the start playhead
    /// and still count as "the frame this play starts on" — one frame cell.
    pub(crate) fn frame_window_ms(&self) -> f64 {
        1000.0 / self.fps.as_f64().max(1e-6)
    }
}

/// Identity allocated for ONE IPC still request before it enters the render
/// scheduler (T1). The worker consumes this epoch instead of mutating the
/// generation, so a request can never cancel itself.
pub(crate) struct StillEpoch {
    pub(crate) private_project_epoch: Option<uuid::Uuid>,
    pub(crate) generation: u64,
    pub(crate) revision: u64,
    pub(crate) cancel: Arc<std::sync::atomic::AtomicBool>,
}

/// Play must start from a rendered frame; if the pipeline cannot produce one
/// (broken media, disabled worker, cold snapshot that never completes), play
/// still starts — bounded, so latency never becomes a lock.
pub const PREROLL_MAX_WAIT: std::time::Duration = std::time::Duration::from_millis(500);

/// Built-in VCS kill-switch.
///
/// Development-mode default: the Octavius built-in version control system is
/// disabled. No repository is ever opened or initialized, so no `.octavius-vcs`
/// history is created, reopened or recorded. The UI bridge mirrors this switch
/// so VCS calls become silent no-ops instead of surfacing errors.
/// Set to `true` to restore normal VCS behavior.
/// Built-in VCS switch (D-27: enabled across release and test builds).
pub const VCS_ENABLED: bool = false;

/// The one authoritative native project lives here.
///
/// `octavius-app::Store` already implements TS-exact dispatch (history-excluded
/// commands reduce directly; mutating commands snapshot + push; batches
/// collapse; undo/redo), so the shell does NOT invent a second state system ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â
/// it manages the existing one. `parking_lot::Mutex` gives `Send + Sync` for
/// Tauri's `State`, with poisoning-free interior mutability.
pub struct AppState {
    pub store: Arc<Mutex<Store>>,
    /// Native playback transport clock. The authoritative playhead truth still
    /// lives in the `Store` (via `SET_PLAYHEAD`); this engine is the per-frame
    /// authority during playback and mirrors into the store after every tick /
    /// seek / scrub (engine.rs doc: "the desktop layer mirrors it into the
    /// Store via SET_PLAYHEAD"). Two independent locks, never held together.
    pub playback: Mutex<PlaybackEngine>,
    pub(crate) transport_gate: Mutex<()>,
    /// Preview-render configuration for the native render loop (Phase 9). Off by
    /// default so the (already-verified) transport behavior is unchanged until
    /// the UI opts in; when enabled, the render loop streams frames at the
    /// configured size while playing.
    pub preview: Mutex<PreviewConfig>,
    /// Native audio sink (Phase 10). Real cpal device when `audio-device` is
    /// compiled in; `NullSink` otherwise. Driven by the transport so audio
    /// follows the native video clock.
    pub audio: Mutex<PreviewAudioSink>,
    /// Native audio SESSION (audio-effect migration, Milestone 1). A long-lived,
    /// seekable per-clip mixer: per-clip decoded PCM + racks, one shared cpal
    /// output lifecycle, cursor-only seeks, and live effect-parameter updates
    /// that never re-render the whole project. `None` until
    /// `octavius_audio_session_create`. Deliberately separate from `audio`
    /// above: the legacy render-once sink stays untouched until adoption is
    /// separately approved.
    pub audio_session: Mutex<Option<octavius_playback::audio_session::AudioSession>>,
    /// Source Monitor audition session (Phase 1b): independent
    /// `AudioSession` over a synthetic one-clip snapshot of the opened
    /// asset. Never armed simultaneously with `audio_session` above —
    /// source play pauses the program session and vice versa (single
    /// audible owner by policy; see commands/source_audio.rs).
    pub source_audio_session: Mutex<Option<octavius_playback::audio_session::AudioSession>>,
    pub(crate) audio_session_epoch: AtomicU64,
    pub(crate) audio_session_owner: Mutex<Option<(String, uuid::Uuid, u64, uuid::Uuid)>>,
    /// Monotonic token for every transport transition that can affect audio.
    /// Async audio commands stamp it at entry and refuse to apply a stale
    /// completion after an await, so a slow session create/seek cannot park a
    /// newer play. This is an audio fence: `preview_generation` only fences
    /// render frames and must not be reused here.
    pub(crate) audio_transition_seq: AtomicU64,
    /// Per-clip media-resolution outcome from the last `octavius_audio_load`.
    ///
    /// Diagnostic only, and the reason it exists: a clip whose `src` is a
    /// browser asset URL that the asset protocol refuses (403) used to produce a
    /// ZERO-LENGTH PCM buffer and a completely silent sink with no error
    /// anywhere ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â "no sound" that named nothing. This is the record that makes
    /// the cause reportable, per clip, on the native side.
    pub audio_sources: Mutex<Vec<AudioSourceReport>>,
    /// Fine waveform envelopes, keyed by asset identity + size + mtime + the
    /// requested time window. Each entry covers only the decoded window, so the
    /// first waveform for a range never requires decoding the whole file.
    pub(crate) waveform_peaks:
        Mutex<crate::commands::audio::WaveformCache>,
    /// Per-window decode generation, keyed by the same waveform cache key.
    /// Bumping a slot supersedes an in-flight decode for that window, which is
    /// how a superseded request is cancelled between 32 s decode windows.
    pub(crate) waveform_generation:
        Mutex<std::collections::HashMap<String, std::sync::Arc<std::sync::atomic::AtomicU64>>>,
    /// Phase 11: rasterized preview-frame cache. The render loop serves from
    /// here on a hit and stores on a miss, so scrub/loop replay skips the
    /// expensive `render_monitor` pass.
    pub frame_cache: Mutex<FrameCache>,
    /// Phase 12/13: the native export queue. Engine-owned job state
    /// (`octavius_app::export_manager`) plus the per-job render params the
    /// engine type deliberately doesn't carry.
    pub export: Mutex<ExportQueue>,
    /// Derived proxy/media index for preview-vs-export source selection.
    ///
    /// NOT a second source of truth: the project remains authoritative and
    /// this index is refreshed from `project.media_assets` whenever the store
    /// revision changes. Proxy bindings are keyed separately and survive a
    /// refresh; their persistence across project reloads is an open step.
    pub asset_registry: Mutex<(u64, octavius_media::AssetRegistry)>,
    /// Offline clipping jobs: status, progress and cancellation tokens.
    pub clipping: Mutex<crate::commands::clipping::ClippingQueue>,
    /// Offline caption jobs: per-job cancellation tokens (never global flags).
    pub(crate) caption_jobs: Mutex<crate::commands::captions::CaptionJobs>,
    /// In-flight matte set transfers for export (staging id → stager +
    /// destination root). Drained by `octavius_matte_stage_finish/abort`.
    pub(crate) matte_staging:
        Mutex<HashMap<String, crate::commands::mattes::MatteStagingSession>>,
    /// Shared bounded in-memory matte frame cache shared with preview's
    /// `DirectoryMatteProvider` and integrated with `resource_pressure`
    /// reclamation via `_matte_cache_reclaimer`. Uses `std::sync::Mutex` so
    /// `ner-mask-intel` requires no extra locking dependency.
    pub matte_cache: Arc<std::sync::Mutex<ner_mask_intel::MatteCache>>,
    /// RAII registration keeping `matte_cache` hooked into the global
    /// pressure reclaimer for the lifetime of `AppState`.
    _matte_cache_reclaimer: ner_protocol::resource_pressure::ReclaimerGuard,
    /// Fix 6: per-phase render-loop timings, drained by
    /// `octavius_perf_snapshot`. Measurement only ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â nothing reads it on the
    /// render path, so it cannot affect frame behaviour.
    pub perf: PerfCounters,
    /// Lock 4-safe media decoders for the preview render path.
    ///
    /// `render_monitor` resolves a media clip's pixels by looking its
    /// `details.src` up in a provider map; with an empty map every media clip
    /// rasterized transparent, which is why Native Preview was black. This
    /// cache owns the live providers and opens them OUTSIDE the store lock
    /// (opening one spawns ffmpeg). See `media_providers`.
    pub media: MediaProviderCache,
    /// Base directory for project-owned native asset storage. The shell sets
    /// this at boot from the app-data directory (`octavius_assets_init`); it
    /// defaults to the process working directory so headless tests keep
    /// working without a Tauri app handle.
    pub assets_base: Mutex<PathBuf>,
    /// In-flight blob/OPFS migration uploads (upload id ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ temp file +
    /// byte count). Drained by `octavius_ingest_blob_finish/abort`.
    pub blob_uploads: Mutex<HashMap<String, BlobUpload>>,
    pub blob_finish_status: Mutex<HashMap<String, crate::models::BlobFinishStatus>>,
    /// Bounds concurrent HEAVY media jobs (file import, blob ingest finish,
    /// thumbnail extraction) to one at a time. Background import work must
    /// never flood the CPU against an interactive preview render; the frontend
    /// already serializes picks, so a cap of one costs nothing interactive
    /// and makes the bound explicit instead of incidental. Taken as the
    /// OUTERMOST lock in those commands (never held while waiting on the
    /// store mutex at a different nesting order — the slot is always
    /// acquired first).
    ///
    /// Item 2 removed audio extraction from this slot: a full-clip PCM encode
    /// held it for 1.15–1.60 s and made unrelated imports wait 1.08–1.40 s
    /// (Item 1). Audio extraction now uses [`AppState::audio_extract_lane`].
    pub import_slot: Mutex<()>,
    /// Dedicated, independently bounded lane for full audio extraction.
    ///
    /// Item 2: the measured bottleneck was that audio extraction (a light
    /// ffmpeg decode + content-addressed copy) shared the heavy copy/probe
    /// slot, so it serialized with unrelated imports. This lane removes that
    /// serialization WITHOUT unbounded concurrency: it is a `Mutex<()>`, so at
    /// most ONE audio extraction runs at a time. A second extraction queues
    /// behind the first (or fails with the same 45 s deadline), exactly as
    /// before — only the coupling to imports is gone.
    ///
    /// Same discipline as `import_slot`: it is the OUTERMOST lock in the audio
    /// command, acquired before the store/asset locks. Because the two lanes
    /// are independent mutexes that are never both acquired by one operation,
    /// there is no lock-order cycle between them.
    pub audio_extract_lane: Mutex<()>,
    /// Newest-frame-wins preview scheduler (Phase 3 of the preview pipeline
    /// refactor). The playback clock publishes the desired `PreviewFrameKey`
    /// here atomically; the render worker compares its in-flight render against
    /// this value and discards any result whose key has moved on.
    pub preview_scheduler: FrameScheduler,
    /// Wall time the playback clock last published a desired frame, keyed by
    /// frame index. The render worker reads it at pickup to measure queue
    /// delay (desired-publish → worker-start) separately from render cost —
    /// the number that answers "slow frame, or delayed behind another
    /// request". Written at the 8 ms clock cadence; a one-field lock is
    /// noise next to the per-tick store reads the worker already does.
    pub preview_desired_stamp: Mutex<Option<(u64, std::time::Instant)>>,
    /// Newest-frame delivery ring. The render worker publishes; presentation
    /// takes the newest ready frame. Never accumulates a backlog ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â a slow
    /// presentation path coalesces intermediate frames.
    pub preview_delivery: PreviewRing,
    pub(crate) preview_gpu_budget: parking_lot::Mutex<crate::preview_pipeline::gpu_flight::PreviewGpuBudget>,
    /// Non-destructive tap on the newest DELIVERED frame (Phase 1). The
    /// delivery worker records a copy of every consumed frame here; analysis
    /// consumers (scopes, AI vision, eyedropper) read clones of it through
    /// `octavius_preview_readback` instead of re-rendering. Internally
    /// locked, so no outer lock is needed.
    pub preview_tap: LastFrameTap,
    /// Span latency in microseconds, exponentially smoothed
    /// (`(7·prev + new) / 8`). Updated by the delivery worker after each
    /// frame handed to the frontend stream; read by the render worker as one
    /// input to the latency lead (A/V sync): pixels paint after they render
    /// AND cross the IPC channel, so the render target is led by the measured
    /// pipeline delay.
    pub preview_sink_us_ema: AtomicU64,
    /// Cached immutable render state (Phase 2). Holds `Arc<Project>` plus the
    /// cached media provider map and font store. Rebuilt only when the
    /// render-relevant slices of the project change; served to the renderer
    /// by `Arc::clone` for every frame during steady-state playback.
    pub preview_snapshot: SnapshotCache,
    /// Render-request generation (stale-frame fix). Bumped on every explicit
    /// preview/transport/content transition (`preview_configure`, play, pause,
    /// stop, seek, step, `sync_from_store`, render-cache invalidation) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â never
    /// by the 8 ms clock ticks. Both the live render worker and the on-demand
    /// `octavius_render_frame` path capture it before rendering and drop any
    /// result whose generation (or snapshot revision) moved on, so a slow
    /// paused one-shot can never overwrite newer live frames and an edit can
    /// never be painted over by an in-flight pre-edit render.
    pub preview_generation: AtomicU64,
    pub(crate) native_program_context_id: u64,
    pub(crate) native_presentation_sequence: AtomicU64,
    pub(crate) native_presentation_gate: Mutex<()>,
    pub(crate) preview_analysis_gate: Mutex<()>,
    pub(crate) export_preview_request: Mutex<(u64, Option<Arc<std::sync::atomic::AtomicBool>>)>,
    pub(crate) export_preview_work_gate: Mutex<()>,
    /// Phase 4: single bounded still-acquisition executor shared by all
    /// on-demand still renders. One blocking decode at a time; newest-wins.
    pub still_executor: Arc<crate::state::still_acquisition::StillExecutor>,
    /// Stage 2: bounded, priority-aware scheduler for on-demand `octavius_render_frame`.
    pub render_scheduler: Arc<crate::state::render_scheduler::RenderScheduler<crate::commands::preview::RenderedFrameView>>,
    /// Phase 4: monotone request id for still acquisition (never `sequence`,
    /// which changes on every 8 ms transport tick).
    pub still_request_seq: AtomicU64,
    /// Phase 5: monitor presentation state (retained pixels vs current validity).
    pub monitor_state: crate::monitor_presentation::MonitorState,
    /// Phase 5: bounded (context_id, sequence) -> composition identity sidecar.
    pub presentation_sidecar: Arc<crate::monitor_presentation::PresentationSidecar>,
    /// Phase 5: frame-deadline presentation counters.
    pub deadline_counters: Mutex<crate::monitor_presentation::DeadlineCounters>,
    /// P0 deadline integration: measured A/V drift (audio device clock minus the
    /// video playhead) in microseconds. Refreshed every 8 ms tick from a real
    /// `AudioSession::clock_playhead_ms()` sample; the presentation decision
    /// reads it instead of inventing a drift value. A dropped/held video frame
    /// never writes this and never touches the audio session.
    pub(crate) av_drift_us: std::sync::atomic::AtomicI64,
    /// True only on ticks where a real audio clock sample existed this
    /// tick. Separates a measured zero drift from an absent sample so a
    /// gauge poller never reads "no data" as perfect sync.
    pub(crate) av_drift_valid: AtomicBool,
    /// P0 deadline integration: true only while a usable audio device clock is
    /// available (session playing at 1x, non-looping, before content end).
    /// Cleared on any tick where no valid clock sample exists, so a stale drift
    /// reading can never masquerade as an active audio master.
    pub(crate) audio_clock_master: AtomicBool,
    /// PHASE 1 (startup readiness): true until the first `reason=revision`
    /// still has been served at preview resolution. Startup hydration emits
    /// that still immediately after attach; at Full it produced the measured
    /// 3840x2160 / 75 ms first frame. Only that first revision is downgraded
    /// to the display-need "attach" raster — every later revision and all
    /// seek/manual/transport stills stay Full, so paused inspection and effect
    /// parity are unchanged.
    pub initial_still_pending: AtomicBool,
    /// Effective INTERNAL raster scale in milli-units (1000 = 1.0) for the
    /// frame the render worker is rasterizing right now. Written on every
    /// worker iteration (including cache hits); read by presentation-side
    /// consumers that must agree with the worker's insert key ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â chiefly the
    /// PNG fallback sink, which re-derives the raster cache key from it.
    /// Re-deriving from `PreviewQuality` instead would disagree the moment
    /// the frame-rate governor steps down (perpetual cache miss ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ PNG
    /// re-encoded every frame).
    pub preview_raster_scale_milli: AtomicU32,
    pub(crate) preview_cancel: Mutex<Arc<AtomicBool>>,
    /// Live playback owns its cancellation flag. Superseding live work must
    /// never cancel an independent still render (or a historical session).
    pub(crate) live_cancel: Mutex<Arc<AtomicBool>>,
    /// Serializes generation/revision transitions with the final publish
    /// decision so a frame cannot pass the check while a newer era begins.
    pub(crate) publish_gate: Mutex<()>,
    /// Heavy media-import cancellation. Set by `octavius_cancel_import`;
    /// checked between the ingest stages (hash → copy → probe → dispatch).
    /// Cleared at the start of every heavy import command. A cancelled
    /// import leaves the staged/stored copy on disk unregistered (deleting
    /// it would race a concurrent import of the same content-addressed
    /// bytes), and nothing is ever registered into the project.
    pub import_cancel: AtomicBool,
    /// Audio-extraction cancellation, independent of [`AppState::import_cancel`].
    ///
    /// Before Item 2 these operations could never overlap (they shared one
    /// slot), so one global flag was enough. Now an import and an extraction
    /// can run concurrently: a shared flag would let either operation's
    /// start-of-run reset clear the other's cancel request, and a cancel would
    /// stop both. `octavius_cancel_import` sets BOTH flags (it still cancels
    /// whatever media work is in flight); each operation resets and observes
    /// only its own token, so neither can clobber the other.
    pub audio_cancel: AtomicBool,
    /// Active mask-tracking runs by request id. `octavius_track_mask_cancel`
    /// (Stop, or a superseding request for the same mask) flips the flag; the
    /// tracker stops at the next frame boundary and keeps partial keyframes.
    pub(crate) mask_track_cancels:
        Mutex<std::collections::HashMap<String, Arc<AtomicBool>>>,
    /// PREVIEW_FIX 2.5 — dedicated reusable context for paused scrub/still
    /// renders (`octavius_render_frame`). Reuses the evaluator/renderer setup
    /// across one-shot requests instead of paying construction per frame.
    /// NEVER shared with the live streaming worker (which owns its own
    /// context): paused stills must not inherit or retain worker render
    /// state. The context itself is frame-agnostic (engine stateless;
    /// renderer recreated on size change; font store + cancel flag re-seated
    /// per render), and providers/fonts arrive per call via the snapshot.
    pub paused_preview_context: Mutex<octavius_playback::scene::PreviewRenderContext>,
    pub(crate) export_preview_context: Mutex<octavius_playback::scene::PreviewRenderContext>,
    /// Matte provider shared by every native preview renderer (live worker,
    /// paused stills, baked segments) — the preview half of the same staged
    /// delivery export reads. Rebuilt when a matte set publishes, cloned into
    /// each render context before it rasterizes; see `state::preview_matte`.
    pub(crate) preview_matte: Mutex<crate::state::preview_matte::PreviewMatteSlot>,
    /// The one warm GPU device shared by the live worker and paused stills.
    /// `None` until the first successful initialization (published by
    /// whichever context cold-initializes first); empty forever on machines
    /// without an adapter. Stills clone from it without ever paying cold
    /// acquisition; holders only lock to clone-or-store the handle.
    pub(crate) shared_gpu_device: octavius_playback::scene::SharedGpuDevice,
    /// Optional native preview surface. Empty until the opt-in experiment
    /// attaches it; the ORPV/WebView path stays authoritative otherwise.
    pub(crate) preview_surface: Mutex<crate::preview_surface::PreviewSurfaceState>,
    pub(crate) frame_stream: crate::frame_stream::FrameStream,
    /// Source Monitor stream + session: fully independent of the Program
    /// frame stream above (own FrameStream, own attach surface, own clock).
    pub(crate) source_frame_stream: std::sync::Arc<crate::frame_stream::FrameStream>,
    pub(crate) source_monitor: Mutex<crate::source_monitor::SourceMonitorState>,
    /// XP-2/B6 hardware-decoder safety: the startup policy summary
    /// (`ner_decoder::resolve_decoder_safety`), for diagnostics.
    pub(crate) decoder_policy: Mutex<String>,
    /// XP-2/B6: true when this session armed the crash marker (clean
    /// shutdown may clear it; a demoted session must keep it).
    pub(crate) hw_decode_armed: Mutex<bool>,
    /// XP-2/B6: crash-marker path resolved at startup.
    pub(crate) decoder_marker_path: Mutex<Option<PathBuf>>,
    /// Idle waker for the preview workers (freeze fix). The playback clock
    /// and the render worker park on this instead of waking every 8/33 ms
    /// while there is nothing to do (preview disabled or transport paused).
    /// Signaled by transport transitions (`play` / `pause` / `stop` / `seek` /
    /// `step` / `sync_from_store`) and by `preview_configure`. Deliberately
    /// NOT signaled by `FrameScheduler::publish` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the 8 ms clock cadence
    /// must not become an 8 ms render cadence.
    pub preview_waker: PreviewWaker,
pub browser: Mutex<browser::runtime::BrowserRuntimeManager>,
    /// The **embedded** browser: a child `WS_CHILD` window with a WebView2
    /// controller, parented to the Octavius window. This is the browser.
    ///
    /// `browser` above no longer owns a browser process. It used to: it drove a
    /// bundled Chrome-for-Testing under a Node worker, and that comment described
    /// a split that was still half-true. There is now one transport — the embedded
    /// one — so the manager above holds only what a transport-independent layer
    /// owns: per-session status, the model cache, authorization tokens, the
    /// ownership map, the download ledger and the research sessions. The native
    /// browser itself lives entirely in `browser_host`.
    ///
    /// Deliberately a separate field from `browser` above. They have different
    /// lifetimes and different locking: the manager is one `Mutex` because every
    /// mutating command goes through it, while the host is internally synchronised
    /// and is reachable from any thread, because every one of its operations
    /// dispatches onto the WebView2 UI thread itself.
    ///
    /// Not a `Mutex`: the host is internally synchronised and is meant to be
    /// reachable from any thread, because every one of its operations dispatches
    /// onto the WebView2 UI thread itself.
    pub browser_host: browser::host::BrowserHost,
    /// Rust AI Gateway state: the ONE LLM credential vault + in-flight
    /// inference streams. Agent X reaches providers only through here.
    pub ai: ai::credentials::AiGatewayState,
    /// Decode-warm requests for the background warmer thread. The live render
    /// path fills this (it is the only place that knows which clips are on
    /// screen and which sources are entering their dead tail); the warmer
    /// thread drains it and decodes off the render loop. Empty when the
    /// renderer is running in blocking (still) mode.
    pub warm_requests: std::sync::Arc<octavius_playback::scene::WarmRequestQueue>,
    /// The unified preview-render pipeline (persistent preview artifact
    /// cache). Late-bound: `AppState::new` runs before an `AppHandle`
    /// exists; `run()` binds the service in Tauri setup. Every command
    /// resolves through [`preview_render::PreviewRenderHolder::service`],
    /// which fails loudly when binding never happened (e.g. no ffmpeg).
    pub preview_render: preview_render::PreviewRenderHolder,
    /// Isolated, read-only historical VCS preview. Completely separate from
    /// the authoritative store, live snapshot, live generation and live
    /// render contexts: a historical session produces frames stamped with its
    /// own context id and never writes back to the live editor.
    pub historical_preview:
        Mutex<Option<Arc<crate::historical_preview::HistoricalPreviewSession>>>,
    /// Armed play-preroll request (PR2). `Some` from the instant a play arms
    /// until the playback clock promotes it to a real play (frame ready) or
    /// the bounded forced-start fallback fires — or it is abandoned by a later
    /// transition. The render worker treats an armed request like "playing"
    /// for its run gate (frames must be renderable while the transport is
    /// still paused), and the clock thread consumes it in its idle branch.
    pub playback_preroll: Mutex<Option<PlaybackPreroll>>,
    /// Active file path for the authoritative project on disk.
    pub current_project_path: Mutex<Option<PathBuf>>,
    /// Serializes project replacement and publication of file/VCS ownership.
    /// Ordinary content edits continue to use the Store lock.
    pub(crate) project_lifecycle: Arc<Mutex<()>>,
    /// Orders file saves, including their completion, without blocking the async runtime.
    pub(crate) project_save_serial: tokio::sync::Mutex<()>,
    /// P0-7: single-use capabilities issued by native project dialogs. The
    /// renderer presents a token; it never supplies a save/load path.
    pub project_io_caps: Mutex<crate::state::ProjectIoCapabilities>,
    /// Native Version Control System (VCS) engine instance.
    pub vcs_engine: Mutex<Option<octavius_vcs::VcsEngine>>,
    /// Revision number when the project was last permanently saved.
    pub saved_revision: AtomicU64,
    /// Timestamp when crash recovery was last saved.
    pub last_recovery_save: Mutex<Option<std::time::Instant>>,
    /// Timestamp when project first became dirty since last recovery save.
    pub recovery_first_dirty: Mutex<Option<std::time::Instant>>,
    /// OS-locked crash recovery session.
    pub recovery_session: Mutex<Option<octavius_format::RecoverySession>>,
    pub(crate) shutdown_coordinator: Arc<crate::process_lifecycle::ShutdownCoordinator>,
    pub(crate) supervisor: Arc<crate::process_lifecycle::WorkerSupervisor>,
}

/// Outcome of [`AppState::live_cache_insert`].
pub enum LiveCacheInsert {
    /// The era still matched; the frame is in the cache.
    Inserted,
    /// An edit or transition committed since the render, so the insert was
    /// refused. `cache_revision` is what the cache actually held, which is
    /// what the caller logs.
    Superseded { cache_revision: u64 },
    /// The frame's key or payload disagrees with the cache's rendering profile
    /// or exact pixel format. No conversion is attempted: an RGBA8 boundary
    /// artifact must never be stored as an FP16 working frame.
    Incompatible {
        expected_profile: ner_protocol::rendering_profile::RenderingProfile,
        expected_format: octavius_playback::frame_cache::CachePixelFormat,
        actual_profile: ner_protocol::rendering_profile::RenderingProfile,
        actual_format: octavius_playback::frame_cache::CachePixelFormat,
    },
}

impl AppState {
    /// Run `f` against the derived asset registry, refreshing it from the
    /// authoritative project when the store revision has changed.
    ///
    /// The project remains the single source of truth; this index only caches
    /// it for path selection. Proxy bindings live in a separate map keyed by
    /// asset id, so they survive a refresh of the asset records.
    pub fn with_asset_registry<T>(
        &self,
        f: impl FnOnce(&mut octavius_media::AssetRegistry) -> T,
    ) -> T {
        let (revision, assets) = {
            let store = self.store.lock();
            (store.revision(), store.project.media_assets.clone())
        };
        let mut guard = self.asset_registry.lock();
        if guard.0 != revision {
            for asset in &assets {
                let Some(path) = asset
                    .native_path
                    .clone()
                    .or_else(|| asset.source_url.clone())
                else {
                    continue;
                };
                let ext = std::path::Path::new(&path)
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("");
                guard.1.insert(octavius_media::AssetRecord {
                    id: octavius_media::AssetId::new(&asset.id),
                    kind: octavius_media::AssetKind::from_extension(ext),
                    path,
                    hash: asset.content_hash.clone().unwrap_or_default(),
                    // MediaAsset.duration is seconds by producer convention
                    // (media_ops.rs:408); the registry stores milliseconds.
                    duration_ms: asset.duration.map(|s| s * 1000.0),
                    width: asset.width,
                    height: asset.height,
                    fps: asset.fps,
                    rotation_deg: None,
                    vfr: false,
                });
            }
            guard.0 = revision;
        }
        f(&mut guard.1)
    }

    pub fn new() -> Self {
        // THE SHELL IS THE PER-FRAME SAMPLE PRODUCER in this process. The
        // renderer would otherwise record the same frame too, and two samples
        // for one frame corrupt every percentile. The shell claims the role
        // because it owns the stages the renderer cannot see — the queue wait,
        // the snapshot, the PNG encode and the delivery.
        //
        // The EXPORT runtime is a different process with no shell, so there
        // the renderer claims the role and the bake is measured by the same
        // schema.
        ner_protocol::perf::perf().claim_producer();
        // The ONE warm-device slot, built before the struct literal so both
        // the field and the paused context below reference the SAME `Arc`.
        let shared_gpu_device = octavius_playback::scene::SharedGpuDevice::default();

        // Adaptive frame cache scaling based on host physical memory:
        let sys_mem = preview_perf::system_memory();
        let ram_bytes = sys_mem.total_physical_bytes;
        let (cache_capacity, cache_budget) = if ram_bytes >= 14 * 1024 * 1024 * 1024 {
            // >= 14 GB (16 GB systems, e.g. Ryzen 5/7 + RTX 3050/GTX 1650/1660):
            // 120 frames capacity, 512 MB memory budget
            (120, 512 * 1024 * 1024)
        } else if ram_bytes >= 7 * 1024 * 1024 * 1024 {
            // >= 7 GB (8 GB configurations): 60 frames capacity, 256 MB budget
            (60, 256 * 1024 * 1024)
        } else {
            // Safe baseline for < 8 GB RAM: 60 frames, 128 MB budget
            (
                octavius_playback::frame_cache::DEFAULT_FRAME_CACHE_CAPACITY,
                octavius_playback::frame_cache::DEFAULT_FRAME_CACHE_BYTE_BUDGET,
            )
        };
        let frame_cache = FrameCache::with_byte_budget(cache_capacity, cache_budget);
        let matte_cache = Arc::new(std::sync::Mutex::new(ner_mask_intel::MatteCache::new()));
        let matte_cache_weak = Arc::downgrade(&matte_cache);
        let matte_cache_reclaimer = ner_protocol::resource_pressure::register_reclaimer_guard(
            "matte_cache",
            move |tier| {
                let Some(cache) = matte_cache_weak.upgrade() else {
                    return 0;
                };
                let freed = cache
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .reclaim_for_tier(tier) as u64;
                freed
            },
        );

        // Seed the store, then REPLACE the random seed id with the loud
        // sentinel. If hydration (or any command that replaces project
        // identity) never lands, every media path derived from the seed
        // carries the sentinel and the corruption is visible instead of a
        // perfectly plausible uuid pointing at the wrong assets directory.
        let mut seed = Store::new("Untitled video");
        seed.project.id = "unhydrated-native-placeholder".to_string();

        Self {
            store: Arc::new(Mutex::new(seed)),
            playback: Mutex::new(PlaybackEngine::new()),
            playback_preroll: Mutex::new(None),
            preview: Mutex::new(PreviewConfig::default()),
            audio: Mutex::new(PreviewAudioSink::new()),
            transport_gate: Mutex::new(()),
            audio_session: Mutex::new(None),
            source_audio_session: Mutex::new(None),
            audio_session_epoch: AtomicU64::new(0),
            audio_session_owner: Mutex::new(None),
            audio_transition_seq: AtomicU64::new(0),
            audio_sources: Mutex::new(Vec::new()),
            waveform_peaks: Mutex::new(crate::commands::audio::WaveformCache::new(
                crate::commands::audio::waveform_cache_budget_bytes(ram_bytes),
            )),
            waveform_generation: Mutex::new(std::collections::HashMap::new()),
            frame_cache: Mutex::new(frame_cache),
            export: Mutex::new(ExportQueue::default()),
            asset_registry: Mutex::new((0, octavius_media::AssetRegistry::new())),
            clipping: Mutex::new(crate::commands::clipping::ClippingQueue::default()),
            caption_jobs: Mutex::new(crate::commands::captions::CaptionJobs::default()),
            matte_staging: Mutex::new(HashMap::new()),
            matte_cache,
            _matte_cache_reclaimer: matte_cache_reclaimer,
            perf: PerfCounters::default(),
            media: MediaProviderCache::new(
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            ),
            assets_base: Mutex::new(
                std::env::var_os("APPDATA")
                    .map(|d| PathBuf::from(d).join("studio.octavius.editor").join("projects"))
                    .unwrap_or_else(|| std::env::temp_dir().join("octavius_projects")),
            ),
            blob_uploads: Mutex::new(HashMap::new()),
            blob_finish_status: Mutex::new(HashMap::new()),
            import_slot: Mutex::new(()),
            audio_extract_lane: Mutex::new(()),
            preview_scheduler: FrameScheduler::new(),
            preview_desired_stamp: Mutex::new(None),
            preview_delivery: PreviewRing::new(),
            preview_gpu_budget: parking_lot::Mutex::new(crate::preview_pipeline::gpu_flight::PreviewGpuBudget::new()),
            preview_tap: LastFrameTap::new(),
            preview_snapshot: SnapshotCache::new(),
            preview_generation: AtomicU64::new(0),
            native_program_context_id: crate::preview_identity::next_context_id(),
            native_presentation_sequence: AtomicU64::new(0),
            native_presentation_gate: Mutex::new(()),
            preview_analysis_gate: Mutex::new(()),
            export_preview_request: Mutex::new((0, None)),
            export_preview_work_gate: Mutex::new(()),
            still_executor: Arc::new(crate::state::still_acquisition::StillExecutor::new(Box::new(
                crate::state::still_acquisition_types::ProviderStillDecode,
            ))),
            render_scheduler: Arc::new(crate::state::render_scheduler::RenderScheduler::new(
                crate::state::render_scheduler::DEFAULT_MAX_ACTIVE_RENDERS,
                crate::state::render_scheduler::DEFAULT_MAX_PENDING_RENDERS,
                crate::commands::preview::RENDER_SUPERSEDED_MESSAGE,
            )),
            still_request_seq: AtomicU64::new(0),
            monitor_state: crate::monitor_presentation::MonitorState::default(),
            presentation_sidecar: Arc::new(crate::monitor_presentation::PresentationSidecar::default()),
            deadline_counters: Mutex::new(crate::monitor_presentation::DeadlineCounters::default()),
            av_drift_us: std::sync::atomic::AtomicI64::new(0),
            av_drift_valid: AtomicBool::new(false),
            audio_clock_master: AtomicBool::new(false),
            initial_still_pending: AtomicBool::new(true),
            preview_raster_scale_milli: AtomicU32::new(1000),
            preview_sink_us_ema: AtomicU64::new(0),
            preview_cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
            live_cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
            publish_gate: Mutex::new(()),
            import_cancel: AtomicBool::new(false),
            audio_cancel: AtomicBool::new(false),
            mask_track_cancels: Mutex::new(std::collections::HashMap::new()),
            preview_matte: Mutex::new(crate::state::preview_matte::PreviewMatteSlot::default()),
            // Paused stills reuse the process-wide warm device when one exists
            // and stay on the identical CPU path otherwise: a one-shot seek
            // never pays cold GPU acquisition, and the fail-loudly fetch
            // verdict is preserved on both backends (see the shared
            // fetch-failure contract).
            shared_gpu_device: shared_gpu_device.clone(),
            paused_preview_context: Mutex::new({
                let mut ctx =
                    octavius_playback::scene::PreviewRenderContext::new_paused_preview(
                        shared_gpu_device.clone(),
                    );
                ctx.set_readback_enabled(true);
                ctx
            }),
            export_preview_context: Mutex::new({
                let mut ctx = octavius_playback::scene::PreviewRenderContext::new_paused_preview(
                    shared_gpu_device,
                );
                ctx.set_readback_enabled(true);
                ctx
            }),
            preview_waker: PreviewWaker::new(),
            browser: Mutex::new(browser::runtime::BrowserRuntimeManager::new()),
            browser_host: browser::host::BrowserHost::new(),
            ai: ai::credentials::AiGatewayState::default(),
            warm_requests: std::sync::Arc::new(octavius_playback::scene::WarmRequestQueue::new()),
            preview_render: preview_render::PreviewRenderHolder::new(),
            historical_preview: Mutex::new(None),
            current_project_path: Mutex::new(None),
            project_lifecycle: Arc::new(Mutex::new(())),
            project_save_serial: tokio::sync::Mutex::new(()),
            project_io_caps: Mutex::new(crate::state::ProjectIoCapabilities::new()),
            vcs_engine: Mutex::new(None),
            saved_revision: AtomicU64::new(0),
            last_recovery_save: Mutex::new(None),
            recovery_first_dirty: Mutex::new(None),
            recovery_session: Mutex::new(None),
            shutdown_coordinator: Arc::new(crate::process_lifecycle::ShutdownCoordinator::new()),
            supervisor: Arc::new(crate::process_lifecycle::WorkerSupervisor::new()),
            preview_surface: Mutex::new(crate::preview_surface::PreviewSurfaceState::default()),
            frame_stream: crate::frame_stream::FrameStream::new(),
            source_frame_stream: std::sync::Arc::new(crate::frame_stream::FrameStream::new()),
            source_monitor: Mutex::new(crate::source_monitor::SourceMonitorState::new()),
            decoder_policy: Mutex::new("unresolved".to_string()),
            hw_decode_armed: Mutex::new(false),
            decoder_marker_path: Mutex::new(None),
        }
    }

    /// Resolves or initializes the VCS engine for the active project.
    pub fn ensure_vcs_engine(&self) -> Result<octavius_vcs::VcsEngine, String> {
        if !VCS_ENABLED {
            return Err("Octavius built-in VCS is disabled in this build.".to_string());
        }
        let store = self.store.lock();
        let proj_id = store.project.id.clone();
        drop(store);

        let mut vcs_slot = self.vcs_engine.lock();
        if let Some(ref engine) = *vcs_slot {
            if engine.repo.meta.project_id == proj_id {
                return Ok(engine.clone());
            }
        }

        let proj_path = self.current_project_path.lock().clone();
        let proj_dir = if let Some(ref path) = proj_path {
            path.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
        } else {
            let base = self.assets_base.lock().clone();
            if base.file_name().and_then(|s| s.to_str()) == Some("projects") {
                base.join(format!("project-{proj_id}"))
            } else {
                base.join("projects").join(format!("project-{proj_id}"))
            }
        };

        tracing::info!(
            target: "octavius_vcs",
            "[VCS] Active engine target directory: {}",
            proj_dir.display()
        );

        let engine = octavius_vcs::VcsEngine::open_or_init(&proj_dir, &proj_id)
            .map_err(|e| format!("Failed to open or initialize VCS engine at {}: {e}", proj_dir.display()))?;

        *vcs_slot = Some(engine.clone());
        Ok(engine)
    }

    /// The frame cache's content era, derived from the current render
    /// snapshot (sequence, revision, exact timebase). Read WITHOUT holding the
    /// frame-cache lock so lock order stays snapshot→frame_cache.
    fn frame_cache_identity(&self) -> octavius_playback::frame_cache::CacheIdentity {
        match self.preview_snapshot.current() {
            Some(snapshot) => octavius_playback::frame_cache::CacheIdentity::new(
                snapshot.project.root_sequence_id.clone(),
                snapshot.revision,
                octavius_core::selectors::select_frame_rate(&snapshot.project),
            ),
            None => octavius_playback::frame_cache::CacheIdentity::unset(),
        }
    }

    /// Drop raster coverage and mark the immutable render snapshot stale after
    /// a project mutation. Both caches must move together; otherwise a fresh
    /// frame cache can serve pixels from a project the snapshot no longer
    /// describes, or vice versa.
    pub fn invalidate_render_caches(&self) {
        let _publish_gate = self.publish_gate.lock();
        let cold = self.preview_snapshot.current().is_none();
        // The snapshot revision IS the cache era: an entry is only valid
        // under the snapshot revision it was rendered for. `clear()` alone
        // leaves a stale era number, which would make the live worker's
        // insert guard (`frame_cache.revision() == tick_revision`) refuse
        // every insert until the first content edit re-aligned them.
        self.preview_snapshot.invalidate();
        // R0-B2: the era also names the sequence and exact timebase - a
        // project swap or rate change is a guaranteed miss, not a coincidence
        // of matching frame indices.
        let identity = self.frame_cache_identity();
        {
            let mut cache = self.frame_cache.lock();
            cache.set_revision(self.preview_snapshot.revision());
            cache.set_identity(identity);
        }
        self.bump_preview_generation_locked();
        // Stage B: hard invalidation edge (import / transport / project swap).
        crate::preview_edit_trace::trace_invalidation(
            crate::preview_diag::diag(),
            self.preview_snapshot.revision(),
            self.preview_generation.load(std::sync::atomic::Ordering::Acquire),
            cold,
        );
    }

    /// Kick off asynchronous GPU warm-up into the shared device slot.
    ///
    /// Fire-and-forget from project-prepare paths (new/load/hydrate,
    /// preview-enable): returns immediately, holds no lock while the device
    /// builds, runs on a dedicated short-lived thread (never the UI/IPC
    /// thread, never the render worker). Idempotent — a warm slot, a `cpu`
    /// kill-switch, or an in-progress build makes it a no-op — and
    /// failure-safe: no adapter (or any init error) logs and leaves the slot
    /// empty, so playback stays on the proven CPU path. Single-flight: the
    /// claim below (not the set-if-empty publish) is what guarantees three
    /// simultaneous kicks produce exactly ONE device initialization, with
    /// every waiter receiving the same shared result.
    pub fn kick_gpu_warm(&self) {
        if !gpu_warm_wanted(&self.shared_gpu_device) {
            return;
        }
        if !self.shared_gpu_device.try_claim_warm() {
            return;
        }
        let shared = self.shared_gpu_device.clone();
        let worker = shared.clone();
        if std::thread::Builder::new()
            .name("octavius-gpu-warm".into())
            .spawn(move || warm_shared_gpu_device_claimed(&worker))
            .is_err()
        {
            // No worker took the claim: release it so a later kick (or the
            // live worker's first frame) can still warm.
            shared.finish_warm();
            tracing::warn!(
                target: "native_preview",
                "[NATIVE-PREVIEW][GPU] warm thread failed to spawn; first Play pays cold init",
            );
        }
    }

    /// Advance the render-request generation and wake parked preview workers.
    /// Every explicit preview/transport/content transition calls this so an
    /// in-flight render from an older state is cancelled at its next stage
    /// boundary and dropped rather than delivered.
    pub fn bump_preview_generation(&self) {
        let _publish_gate = self.publish_gate.lock();
        self.bump_preview_generation_locked();
    }

    /// Caller holds `publish_gate`. The native program context is independent
    /// of source-monitor stream attachments.
    pub(crate) fn fence_presentation_domain_locked(&self) {
        let domain = crate::monitor_presentation::PresentationDomain {
            context_id: self.native_program_context_id,
            generation: self.preview_generation.load(Ordering::Acquire),
            revision: self.preview_snapshot.revision(),
        };
        self.presentation_sidecar.fence(domain);
        self.monitor_state.on_domain_changed();
    }

    /// Caller holds `publish_gate`. Advance the live generation and cancel
    /// in-flight live work. It deliberately does NOT touch the armed preroll:
    /// each caller decides whether this boundary supersedes the play INTENT
    /// (transport) or only the prerolled pixels (content edit).
    fn advance_preview_generation_locked(&self) -> u64 {
        // Only the LIVE operation is superseded. Stills own `preview_cancel`
        // and remain valid until their own token is cancelled; a transport
        // transition must not abort an independent still render.
        let next = Arc::new(AtomicBool::new(false));
        let previous = std::mem::replace(&mut *self.live_cancel.lock(), next);
        previous.store(true, Ordering::Release);
        let next_gen = self.preview_generation.fetch_add(1, Ordering::Release) + 1;
        let current_rev = self.preview_snapshot.revision();
        self.fence_presentation_domain_locked();
        self.render_scheduler.cancel_obsolete(
            next_gen,
            current_rev,
            crate::commands::preview::RENDER_SUPERSEDED_MESSAGE,
        );
        next_gen
    }

    /// Generation bump shared by transport transitions AND non-transport
    /// events (still requests, preview configure).
    ///
    /// PRA-06: this used to DROP any armed preroll. That made a valid play
    /// intent fragile to unrelated bumps racing the ≤500 ms preroll window
    /// — reproduced at cold boot: a first Play after import was silently
    /// abandoned (transport stayed paused, no forced start) because a
    /// non-transport bump cleared the slot. The bump now RETARGETS the
    /// armed request at the new identity (deadline preserved), exactly
    /// like the content-edit path: readiness still requires the ring
    /// frame to match the CURRENT generation/revision, so stale-frame
    /// protection is unchanged.
    ///
    /// Superseding the play INTENT itself (pause / stop / seek / step /
    /// store-truth assertions) is now explicit: those callers invoke
    /// [`Self::clear_armed_preroll`] under `transport_gate` before bumping.
    pub(crate) fn bump_preview_generation_locked(&self) {
        let next_gen = self.advance_preview_generation_locked();
        let current_rev = self.preview_snapshot.revision();
        if let Some(req) = self.playback_preroll.lock().as_mut() {
            req.generation = next_gen;
            req.revision = current_rev;
        }
        preview_diag::diag().wake_notify();
        self.preview_waker.notify();
    }

    /// Explicitly supersede any armed play intent. Called by transport
    /// boundaries (pause / stop / seek / step) and by store-truth
    /// assertions (sync / mirror) under `transport_gate`, so a pending
    /// promotion can never race the newer decision: promotion is
    /// identity-checked under the same gate and will observe the empty
    /// slot and abandon instead.
    pub(crate) fn clear_armed_preroll(&self) {
        *self.playback_preroll.lock() = None;
    }

    /// Re-target an armed play-preroll request at a newer render identity,
    /// preserving its deadline (`started`).
    ///
    /// Called when the content moved under a pending play (an edit or a
    /// revision invalidation). The play INTENT is unchanged — only the frame it
    /// will start on is newer — so the bounded `PREROLL_MAX_WAIT` keeps running
    /// from the original arm instant. Identity-checked: if the slot was cleared
    /// or replaced by a transport transition between the caller's read and this
    /// call, nothing changes and the caller's next read observes that.
    pub(crate) fn retarget_playback_preroll(
        &self,
        expected: &PlaybackPreroll,
        generation: u64,
        revision: u64,
    ) {
        let mut slot = self.playback_preroll.lock();
        if let Some(current) = slot.as_mut() {
            if current == expected {
                current.generation = generation;
                current.revision = revision;
            }
        }
    }

    /// Promote an armed play-preroll deadline to a real play (PR2).
    ///
    /// Only the request currently armed may promote: between the preroll
    /// loop's last readiness check and this call, a pause/seek/second play may
    /// have replaced or dropped the request, in which case the transport is
    /// left exactly as it is and the caller's loop simply re-enters park.
    /// Successful promotion runs the full production play path
    /// ([`AppState::transport_play_prepared`]) — engine anchor, store
    /// dispatches, audio device, generation bump — so no playback contract is
    /// rested outside the command surface.
    pub(crate) fn promote_playback_preroll(&self, expected: &PlaybackPreroll, upper: f64) {
        let _transition = self.transport_gate.lock();
        {
            let mut slot = self.playback_preroll.lock();
            if slot.as_ref() != Some(expected) {
                return;
            }
            *slot = None;
        }
        // Phase 1 (Issue #1) latency instrumentation: one line per promotion,
        // transition-only — the armed age is the preroll segment of the
        // gesture-to-playing budget (deadline is PREROLL_MAX_WAIT).
        tracing::info!(
            target: "native_preview",
            elapsed_ms = expected.started.elapsed().as_millis() as u64,
            start_ms = expected.time_ms,
            "[NATIVE-PREVIEW][TRANSPORT] preroll promoted"
        );
        self.transport_play_prepared(upper);
    }

    /// Render-relevant edit boundary shared by the dispatch hooks.
    ///
    /// `octavius_dispatch` and `dispatch_content` clear frame coverage
    /// separately, then call this: stale snapshot plus superseded generation,
    /// so an in-flight render is cancelled at its next stage boundary and
    /// parked workers wake to target the edited project. A bare snapshot
    /// invalidate here would leave the old generation live — the "edit does
    /// not appear in native preview" failure.
    ///
    /// Unlike a transport transition, an edit must NOT cancel a pending Play:
    /// it supersedes the prerolled PIXELS, not the play INTENT. The armed
    /// request is therefore retargeted at the new generation/revision (keeping
    /// its original deadline) and the preroll loop keeps driving toward
    /// promotion. Stale-frame protection is preserved — readiness still
    /// requires the ring frame to match the NEW identity exactly.
    pub fn supersede_preview_for_edit(&self) {
        let _publish_gate = self.publish_gate.lock();
        self.preview_snapshot.invalidate();
        let revision = self.preview_snapshot.revision();
        // Keep the cache era locked to the snapshot revision (same rule as
        // `note_preview_content_edit`, on the explicit-transition boundary);
        // the live worker's cache-insert guard compares against exactly this
        // revision, so any invalidate that skips the alignment would wedge
        // inserts until an unrelated edit moved them again.
        self.frame_cache.lock().set_revision(revision);
        let next_gen = self.advance_preview_generation_locked();
        // Retarget a pending play instead of dropping it. The loop also
        // self-heals on any identity it observes, but doing it here removes a
        // beat of latency and keeps the invariant local to the bump.
        if let Some(req) = self.playback_preroll.lock().as_mut() {
            req.generation = next_gen;
            req.revision = revision;
        }
        preview_diag::diag().wake_notify();
        // Wake the snapshot rebuilder thread so it starts rebuilding the
        // snapshot and opening new media providers without waiting the 6s retry timeout.
        self.preview_waker.notify();
        // Wake the preview-render reader worker NOW instead of waiting its
        // 200 ms beat: the table rebuild (new revision → new expected keys)
        // and the skip-marker clear start one beat earlier, so the green bar
        // and the first re-rendered frame after an explicit transition land
        // as soon as possible. Fire-and-forget: unbound service → no-op.
        if let Some(service) = self.preview_render.get() {
            service.shared.gate.wake();
        }
    }

    /// Content-history restore boundary (undo / redo / batch rollback).
    ///
    /// A history restore is a CONTENT boundary, not a transport boundary: the
    /// play INTENT survives, only the pixels it will start on moved. It
    /// therefore takes the same non-clearing path as an edit — snapshot
    /// invalidated, generation advanced, an armed preroll retargeted at the
    /// restored identity with its original deadline kept — instead of
    /// `invalidate_render_caches`, which drops the armed request. Project
    /// replacement / import still use `invalidate_render_caches`.
    pub fn supersede_preview_for_history_restore(&self) {
        self.supersede_preview_for_edit();
    }

    /// Content-edit boundary for high-frequency edits (effect-slider ticks,
    /// scrub-coalesced updates): invalidate the snapshot and wake parked
    /// workers so the NEXT render rebuilds against the edited project — but
    /// do NOT cancel the in-flight render and do NOT bump the generation.
    ///
    /// Rationale: an in-flight still renders an immutable `Arc<RenderSnapshot>`
    /// whose providers are refcounted, so completing it is always memory-safe;
    /// the UI discards the result when a newer request exists (its epoch
    /// check) and the trailing refresh corrects the rest. Cancelling here
    /// instead starved delivery outright (field log: 53 of 107 still renders
    /// superseded, active-effect frames needing ~220 ms killed ~40 ms after
    /// starting on every tick). The still path therefore treats revision moves
    /// as "rebuild next time", and only a generation move (explicit
    /// transition: transport, seek-cancel, project replacement) aborts work —
    /// see `render_generation_is_current`. The live worker keeps the stricter
    /// `render_output_is_current` check, so playing edits still re-render on
    /// the revision axis alone.
    ///
    /// RASTER CACHE MOVES WITH THE SNAPSHOT. The preview frame cache is keyed
    /// by frame index + raster size — neither of which changes when an effect
    /// parameter does — so without this a frame rendered before the edit is
    /// served verbatim after it (loop replay, or a seek back to an already
    /// rendered frame), which is the "my effect change did not show up"
    /// signature. `set_revision` is a no-op unless the revision actually
    /// moved, so a repeated edit at one revision costs one cheap compare.
    pub fn note_preview_content_edit(&self) {
        let _publish_gate = self.publish_gate.lock();
        let cold = self.preview_snapshot.current().is_none();
        self.preview_snapshot.invalidate();
        let revision = self.preview_snapshot.revision();
        self.fence_presentation_domain_locked();
        let identity = self.frame_cache_identity();
        {
            let mut cache = self.frame_cache.lock();
            cache.set_revision(revision);
            cache.set_identity(identity);
        }
        self.preview_waker.notify();
        // Stage B: soft invalidation edge (content edit, no generation bump).
        crate::preview_edit_trace::trace_invalidation(
            crate::preview_diag::diag(),
            revision,
            self.preview_generation.load(std::sync::atomic::Ordering::Acquire),
            cold,
        );
    }

    /// Cancellation flag for the current preview generation. A render started
    /// before the most recent explicit transition observes cancellation.
    #[allow(dead_code)]
    pub(crate) fn preview_cancel_flag(&self) -> Arc<AtomicBool> {
        self.preview_cancel.lock().clone()
    }

    /// Cancellation token owned by the live render worker only.
    pub(crate) fn live_cancel_flag(&self) -> Arc<AtomicBool> {
        self.live_cancel.lock().clone()
    }

    /// Cancel only the still operation's token. Live playback is unaffected.
    pub(crate) fn cancel_still_render(&self) {
        self.preview_cancel.lock().store(true, Ordering::Release);
        self.presentation_sidecar.invalidate_kind(
            crate::preview_identity::PreviewContextKind::PausedStill.as_u32(),
        );
    }

    /// Still renders advance the generation without cancelling live work.
    /// Preroll is invalidated in the same operation so a still can never leave
    /// an armed preroll whose identity belongs to an older generation.
    pub(crate) fn bump_still_generation(&self) {
        let _publish_gate = self.publish_gate.lock();
        let next_gen = self.preview_generation.fetch_add(1, Ordering::Release) + 1;
        let current_rev = self.preview_snapshot.revision();
        self.fence_presentation_domain_locked();
        self.render_scheduler.cancel_obsolete(
            next_gen,
            current_rev,
            crate::commands::preview::RENDER_SUPERSEDED_MESSAGE,
        );
        // T7: a paused still must not stay parked behind a live-underrun gate
        // that only a PUBLISH can clear. Requesting a still is itself proof
        // that still work is wanted now.
        self.still_executor.set_live_underrun(false);
        // PRA-06: a still is not a transport boundary — it must not kill a
        // valid armed play intent (reproduced at cold boot: a trailing
        // still raced the first Play and the preroll was silently
        // abandoned). Retarget at the new identity like every other
        // non-transport bump; the loop's identity-checked promotion and
        // ready predicate keep stale-frame protection intact.
        if let Some(req) = self.playback_preroll.lock().as_mut() {
            req.generation = next_gen;
            req.revision = current_rev;
        }
        preview_diag::diag().wake_notify();
        self.preview_waker.notify();
    }

    /// Allocate the identity for an IPC still request *before* it is submitted.
    ///
    /// T1 fix: the scheduler admits a job under a generation snapshot. The old
    /// code submitted under generation N, then the worker called
    /// `bump_still_generation()` (N → N+1), whose `cancel_obsolete(N+1)` then
    /// cancelled the very job that had just bumped — a deterministic
    /// self-cancel that surfaced as "superseded" stills on pause and scrub.
    ///
    /// The bump now happens here, before submission, so the job is admitted
    /// with the new generation and the worker never moves it. Transport
    /// validation stays inside the same `transport_gate` hold so a pause
    /// position and its generation advance are atomic.
    pub(crate) fn begin_still_request(
        &self,
        time_ms: f64,
        transport_still: bool,
    ) -> Result<StillEpoch, String> {
        let _transition = self.transport_gate.lock();
        if transport_still {
            let transport = self.playback.lock().transport;
            if transport.playing
                || self.playback_preroll.lock().is_some()
                || (transport.playhead_ms - time_ms).abs() > 0.5
            {
                return Err(crate::commands::preview::RENDER_SUPERSEDED_MESSAGE.to_string());
            }
        }
        self.bump_still_generation();
        self.cancel_still_render();
        Ok(StillEpoch {
            private_project_epoch: None,
            generation: self.preview_generation.load(Ordering::Acquire),
            revision: self.preview_snapshot.revision(),
            // `cancel_still_render` just set the current flag; this replaces it
            // with a fresh unset token for THIS request.
            cancel: self.cancel_flag_for_still(),
        })
    }

    /// Cancellation flag for a starting still render: the current flag,
    /// unless it is still set from an older explicit transition (seek,
    /// transport, project replacement) — then a fresh unset one replaces it.
    ///
    /// Rationale (Phase 4 corrected): this token is passed to the cancellable
    /// renderer, which checks it at stage boundaries, and to the still
    /// executor, which installs it ONLY on a PRIVATE fallback child. It is
    /// deliberately NEVER installed into the shared snapshot providers —
    /// those serve live playback, and `park_stream()` would kill the playback
    /// decoder. A flag left set by an older transition would abort THIS render
    /// at its first boundary, so a fresh unset flag is issued on transition.
    /// No generation move here and no waker notify (pure flag hygiene).
    pub(crate) fn cancel_flag_for_still(&self) -> Arc<AtomicBool> {
        let mut slot = self.preview_cancel.lock();
        if slot.load(Ordering::Acquire) {
            let fresh = Arc::new(AtomicBool::new(false));
            *slot = fresh.clone();
            return fresh;
        }
        slot.clone()
    }

    /// Repoint the media provider cache at the active project's asset
    /// directory and return it.
    ///
    /// Every command that swaps the project (new / load / hydrate) or grows
    /// the library (import / blob finish) calls this so relative `src`
    /// values and fresh `native_path`s resolve against the project that owns
    /// them ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â never against the process working directory. Loud on failure
    /// (Lock 7): resolving media against the wrong base is exactly how a
    /// clip renders black while the file sits untouched on disk.
    pub fn sync_project_assets(&self) -> Result<PathBuf, String> {
        let (id, name, base) = {
            let store = self.store.lock();
            (
                store.project.id.clone(),
                store.project.name.clone(),
                self.assets_base.lock().clone(),
            )
        };
        let dir = octavius_app::asset_store::project_assets_dir(&base, &id, &name)
            .map_err(|error| error.to_string())?;
        std::fs::create_dir_all(&dir)
            .map_err(|error| format!("create project assets {}: {error}", dir.display()))?;
        self.media.set_assets_dir(dir.clone());
        Ok(dir)
    }

    /// True when a render started under `generation`/`revision` is still the
    /// newest request: no transition or content edit has superseded it.
    /// Used by the LIVE worker, which must re-render on content edits.
    pub fn render_output_is_current(&self, generation: u64, revision: u64) -> bool {
        self.render_generation_is_current(generation)
            && self.preview_snapshot.revision() == revision
    }

    /// Install (`Some`) or clear (`None`) a cancellation flag on every
    /// provider in `providers`. This is ONLY for providers private to one
    /// operation (historical preview owns its own media cache). Live and still
    /// paths must never call it with the shared snapshot's providers: one
    /// operation's cancellation must not abort another's decode wait. Both
    /// pass their own token directly to `render_frame_cancellable` instead.
    /// Dispatches through the `FrameProvider` trait — no downcast, and
    /// providers that never block ignore it via the default no-op.
    pub fn install_provider_cancel_flag(
        providers: &std::collections::HashMap<
            String,
            std::sync::Arc<dyn ner_decoder::FrameProvider>,
        >,
        cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    ) {
        for provider in providers.values() {
            provider.set_cancel_flag(cancel.clone());
        }
    }

    /// Apply a typed decode configuration to every provider in a snapshot.
    /// Live passes its governed raster edge; stills pass Full. No process
    /// environment is mutated, so concurrent operations cannot overwrite each
    /// other's decode resolution. Once a stream is open its dimensions are
    /// fixed; only future streams observe the new value.
    pub(crate) fn apply_decode_config(
        providers: &std::collections::HashMap<
            String,
            std::sync::Arc<dyn ner_decoder::FrameProvider>,
        >,
        config: ner_decoder::PreviewDecodeConfig,
    ) {
        for provider in providers.values() {
            provider.set_decode_config(config);
        }
    }

    /// True when no explicit transition (transport, seek-cancel, project
    /// replacement) has superseded `generation`.
    /// Content-edit revision moves do NOT obsolete the render: the still
    /// path renders its immutable snapshot to completion (see
    /// `note_preview_content_edit`) and staleness is decided at publish time
    /// by the UI epoch check. Used by `render_frame_png` at every stage
    /// boundary so slider ticks stop aborting useful frames ~40 ms in.
    pub fn render_generation_is_current(&self, generation: u64) -> bool {
        self.preview_generation.load(Ordering::Acquire) == generation
    }

    /// LIVE worker's cache-insert guard: a frame rendered for
    /// `(generation, revision)` may be stored in the raster cache only while
    /// BOTH identities are still current. The cache-revision half runs under
    /// the same mutex `note_preview_content_edit` /
    /// `supersede_preview_for_edit` use, so an edit that commits between the
    /// render and the insert can never slip a pre-edit frame into the era
    /// that cleared for it.
    pub fn cache_insert_is_current(&self, generation: u64, revision: u64) -> bool {
        self.frame_cache.lock().revision() == revision
            && self.render_generation_is_current(generation)
    }

    /// Guard-taking form of [`Self::cache_insert_is_current`], for callers that
    /// ALREADY hold the `frame_cache` lock.
    ///
    /// # Why this exists
    ///
    /// `frame_cache` is a `parking_lot::Mutex` and is NOT reentrant. Calling
    /// [`Self::cache_insert_is_current`] while holding the guard parks that
    /// thread forever, still holding the first guard. The LIVE worker must
    /// hold the guard across the revision check AND the insert — that atomicity
    /// is the whole point of the check — so it needs the revision read to go
    /// through the guard it already has rather than a fresh acquisition.
    ///
    /// See `live_cache_insert_never_self_deadlocks_on_frame_cache`, which is
    /// the behavioural proof that this path stays live.
    pub fn cache_insert_is_current_holding(
        &self,
        cache: &octavius_playback::frame_cache::FrameCache,
        generation: u64,
        revision: u64,
    ) -> bool {
        cache.revision() == revision && self.render_generation_is_current(generation)
    }

    /// The live worker's GUARDED raster-cache insert: one `frame_cache` hold
    /// covering both the era check and the insert.
    ///
    /// This is the whole operation, not a fragment of it, so
    /// `live_cache_insert_never_self_deadlocks_on_frame_cache` exercises the
    /// exact production path rather than a re-implementation of it.
    ///
    /// The hold is mandatory: `note_preview_content_edit` moves the cache
    /// revision under this same mutex, so a check performed outside the hold
    /// could still race an edit and slip a pre-edit frame into the era that
    /// cleared for it. The hold must therefore never be broken by calling
    /// [`Self::cache_insert_is_current`] inside it — that method acquires the
    /// same non-reentrant mutex, and the worker parks forever still holding the
    /// first guard. Use [`Self::cache_insert_is_current_holding`] instead.
    pub fn live_cache_insert(
        &self,
        key: FrameKey,
        frame: RgbaFrame,
        fps: f64,
        generation: u64,
        revision: u64,
    ) -> LiveCacheInsert {
        let mut cache = self.frame_cache.lock();
        if !cache.frame_is_compatible(key, &frame) {
            return LiveCacheInsert::Incompatible {
                expected_profile: cache.profile(),
                expected_format: cache.pixel_format(),
                actual_profile: key.profile,
                actual_format: frame.format,
            };
        }
        if !self.cache_insert_is_current_holding(&cache, generation, revision) {
            return LiveCacheInsert::Superseded {
                cache_revision: cache.revision(),
            };
        }
        cache.insert(key, frame, fps);
        LiveCacheInsert::Inserted
    }
}

/// Still-render raster scale (v13 Phase 2).
///
/// The Program Monitor's default display mode is `fit` (contain/letterbox),
/// so a still only needs to rasterise at the CONTAINED delivered geometry:
/// BOTH axes fit inside the delivered size. The old `max()` was a cover-style
/// policy and the stale `MIN_RASTER_SCALE=0.4` floor forced a 3840×2160 canvas
/// delivered at ~725×408 to rasterise all 3840×2160 (~33 MB) — the confirmed
/// E8 defect. Neither applies now.
///
/// `InspectRaster` is the explicit, typed opt-in for a full-canvas compositor
/// raster (over the unchanged 1920 decode cap, so it is upscaled — not full
/// source fidelity). Gesture intermediates (`drag`/`attach`) still follow the
/// delivered geometry, capped at Half for speed, and never exceed it.
pub(crate) fn still_raster_scale(
    quality: StillQuality,
    reason: Option<&str>,
    out_w: u32,
    out_h: u32,
    canvas_w: u32,
    canvas_h: u32,
) -> f64 {
    if quality == StillQuality::InspectRaster {
        return 1.0;
    }
    let need = (f64::from(out_w.max(1)) / f64::from(canvas_w.max(1)))
        .min(f64::from(out_h.max(1)) / f64::from(canvas_h.max(1)))
        .min(1.0);
    match reason {
        // `attach` is the post-attach provisional still: put pixels on the
        // monitor as soon as it attaches rather than waiting on a cold 4K
        // decode. Half cap bounds the gesture cost; it never exceeds need.
        Some("drag") | Some("attach") => need.min(PreviewQuality::Half.scale()),
        _ => need,
    }
}

impl AppState {
    /// Phase 5: record a presentation decision from the still/live publication
    /// path. Counters are additive and strictly separated per §4a/§5c.
    pub(crate) fn note_presentation_decision(
        &self,
        decision: crate::monitor_presentation::PresentationDecision,
        first_frame: bool,
    ) {
        self.deadline_counters.lock().apply(decision, first_frame);
    }

    /// Phase 5: mark the presented composition (full identity) as accepted.
    pub(crate) fn note_composition_accepted(
        &self,
        composition: crate::monitor_presentation::CompositionIdentity,
        matches_expected: bool,
    ) {
        let _publish_gate = self.publish_gate.lock();
        // A `Failed` monitor state is NOT terminal: a frame that passes the
        // domain checks below and uploaded successfully proves the failure was
        // transient, and `on_frame_accepted` restores `Displaying`. Refusing it
        // here made one delivery failure poison every later valid frame in the
        // same generation.
        if composition.generation != self.preview_generation.load(Ordering::Acquire)
            || composition.revision != self.preview_snapshot.revision()
            || (composition.context_id != self.native_program_context_id
                && self.frame_stream.is_attached()
                && composition.context_id != self.frame_stream.context_id())
        {
            self.presentation_sidecar.note_frame_rejected();
            return;
        }
        // Native presentation assigns the sequence at the swapchain boundary.
        let composition = composition;
        self.monitor_state.on_frame_accepted(composition, matches_expected);
    }

    /// Phase 5: expected composition structure changed — retained pixels are
    /// obsolete even without an explicit asset-replacement command.
    pub(crate) fn note_expected_structure(
        &self,
        structure: &[crate::monitor_presentation::CompositionStructureEntry],
    ) {
        self.monitor_state.on_expected_structure(structure);
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
