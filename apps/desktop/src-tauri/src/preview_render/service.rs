//! The preview-render service: the shell-side orchestrator.
//!
//! It coordinates three threads:
//!
//! * the **bake worker** (`worker.rs`) — queue → isolated snapshot →
//!   render through the canonical evaluator/renderer → encode → validate
//!   → commit;
//! * the **reader worker** (`reader.rs`) — decodes validated cached
//!   segments and publishes them into the SAME `PreviewRing` the live
//!   worker publishes into, stamped with the CURRENT generation/revision
//!   (presentation identity), never the bake identity;
//! * the **status flusher** (`status.rs`) — coalesces statuses to the UI
//!   at ~8 Hz, terminal states bypassing the throttle.
//!
//! The service holds NO pixel code and NO renderer. It never holds two of
//! {store lock, queue lock, UI lock} at once.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;

use parking_lot::{Condvar, Mutex};
use tauri::AppHandle;

use octavius_preview_cache::codec::PreviewCodecPolicy;
use octavius_preview_cache::key::expected_segment_key;
use octavius_preview_cache::manifest::{PersistedArtifactStatus, PreviewSegmentState, SegmentProvenance};
use octavius_preview_cache::profile::{build_profile, PreviewQualityTier, PreviewRenderProfile};
use octavius_preview_cache::queue::{ChunkJob, PreviewJob, PreviewJobPriority, PreviewJobState, PreviewRenderQueue};
use octavius_preview_cache::store::{CachePolicy, FreeSpaceProbe, PreviewArtifactStore};
use octavius_preview_cache::table::{ChunkStatus, ChunkStatusTable, StatusTableHolder};
use octavius_preview_cache::time::{chunk_frames_for, plan_chunks, FrameRange};
use octavius_preview_cache::RENDERER_BUILD_ID;

use crate::models::PreviewConfig;
use crate::AppState;

use super::isolate::{projection_for, sequence_frame_count, CHUNK_SECONDS};
use super::resolver::{resolve, CachedSegment, FrameSource};
use super::status::{cancelled_wire, state_to_wire, SegmentStatusDto, StatusBroadcaster};

/// The current render context: WHAT the cache is keyed against right now.
///
/// NOT the pixels — the workers read the actual inputs from the AppState
/// snapshot per chunk ("snapshot once per chunk").
pub struct RenderContext {
    pub revision: u64,
    pub sequence_id: String,
    pub fps: f64,
    pub canvas: (u32, u32),
    pub profile: PreviewRenderProfile,
    /// The chunk plan for the FULL sequence at the profile's chunk size.
    pub chunks: Vec<FrameRange>,
}

impl RenderContext {
    /// The expected chunk grid.
    pub fn chunk_frames(&self) -> i64 {
        chunk_frames_for(CHUNK_SECONDS, self.fps)
    }
}

/// The worker gate: a boolean condvar both workers park on.
#[derive(Default)]
pub struct Gate {
    work_ready: Mutex<bool>,
    signal: Condvar,
}

impl Gate {
    /// Set the flag and wake both parked workers.
    pub fn wake(&self) {
        let mut ready = self.work_ready.lock();
        *ready = true;
        self.signal.notify_all();
    }

    /// Consume the flag, waiting up to `timeout` for it.
    pub fn wait_for_work(&self, timeout: std::time::Duration) -> bool {
        let mut ready = self.work_ready.lock();
        if !*ready {
            self.signal.wait_for(&mut ready, timeout);
        }
        std::mem::take(&mut *ready)
    }
}

/// The state shared by the workers.
pub struct PreviewRenderShared {
    pub app: AppHandle,
    pub ffmpeg: String,
    pub ffprobe: String,
    pub store: Arc<PreviewArtifactStore>,
    pub queue: Arc<PreviewRenderQueue>,
    /// The chunk-status table the readers consume. Rebuilt by the reader
    /// worker when the snapshot revision or the profile changes.
    pub table: StatusTableHolder,
    pub status: Arc<StatusBroadcaster>,
    context: Mutex<Option<Arc<RenderContext>>>,
    pub enabled: AtomicBool,
    /// 0 = quarter, 1 = half, 2 = full.
    pub tier: AtomicU8,
    /// The (revision, profile_hash) the CURRENT table was built against.
    pub table_identity: Mutex<(u64, String)>,
    pub stop: Arc<AtomicBool>,
    /// The frame index most recently PUBLISHED from a cached segment. The
    /// live worker consults this to skip a redundant live render of a
    /// frame the cache already delivered.
    pub last_cached_published_frame: AtomicU64,
    pub gate: Gate,
}

impl PreviewRenderShared {
    /// The current render context, if any.
    pub fn render_context(&self) -> Option<Arc<RenderContext>> {
        self.context.lock().clone()
    }

    /// Replace the render context.
    fn store_context(&self, ctx: Arc<RenderContext>) {
        *self.context.lock() = Some(ctx);
    }

    /// Clear the live-skip marker ONLY if it still names `frame_index`.
    ///
    /// The reader calls this whenever the cache question for a frame was
    /// answered "no" (live territory, decode failure, size mismatch): the
    /// marker a PREVIOUS beat published for that frame is no longer backed
    /// by the cache, so the live worker must render it again. Without this
    /// clear, an edit that moves the content keys but not the playhead
    /// would leave live skipping forever while the monitor shows the
    /// pre-edit pixels.
    pub fn clear_skip_if(&self, frame_index: u64) {
        let _ = self.last_cached_published_frame.compare_exchange(
            frame_index,
            u64::MAX,
            Ordering::Release,
            Ordering::Acquire,
        );
    }
}

/// The shell-side service held on `AppState`.
pub struct PreviewRenderService {
    pub shared: Arc<PreviewRenderShared>,
    /// Bake and reader handles. The status flusher is owned inside
    /// `StatusBroadcaster`, which exposes only a stop flag (see shutdown).
    workers: Mutex<Vec<(&'static str, std::thread::JoinHandle<()>)>>,
}

/// The late-bound handle on `AppState`.
///
/// `AppState::new()` runs before an `AppHandle` exists, and the service
/// needs one (status events, `app.state::<AppState>()` in the workers).
/// The holder is empty until `run()` binds it in Tauri setup; every command
/// resolves through [`PreviewRenderHolder::service`], which fails LOUDLY
/// ("preview_render_not_ready") when binding never happened — for example
/// when ffmpeg was not found on this machine.
pub struct PreviewRenderHolder(std::sync::OnceLock<Arc<PreviewRenderService>>);

impl Default for PreviewRenderHolder {
    fn default() -> Self {
        Self::new()
    }
}

impl PreviewRenderHolder {
    pub fn new() -> Self {
        Self(std::sync::OnceLock::new())
    }

    /// Bind the service (once; later binds are ignored). Failure to bind is
    /// logged by the caller.
    pub fn bind(&self, service: PreviewRenderService) -> bool {
        std::sync::OnceLock::set(&self.0, Arc::new(service)).is_ok()
    }

    /// The bound service, if any.
    pub fn get(&self) -> Option<Arc<PreviewRenderService>> {
        self.0.get().cloned()
    }

    /// The bound service, or the typed error the UI surfaces as
    /// "Preview Render is unavailable on this machine".
    pub fn service(&self) -> Result<Arc<PreviewRenderService>, String> {
        self.0
            .get()
            .cloned()
            .ok_or_else(|| "preview_render_not_ready".to_string())
    }

    /// Stop workers + flusher and join what can be joined.
    pub fn shutdown(&self) -> Vec<&'static str> {
        self.0
            .get()
            .map(|service| service.shutdown())
            .unwrap_or_default()
    }

    /// TRUE when the reader worker already published THIS exact frame from
    /// a validated cached segment — the live worker's skip signal.
    ///
    /// The marker is only ever set after a successful ring publish, so a
    /// false positive is impossible: if this returns true, the frame is IN
    /// the delivery ring and a live render of it would be redundant work
    /// competing with the cache for the same thread budget. Unbound service
    /// or disabled pipeline → false (the live path is untouched).
    pub fn cached_frame_published(&self, frame_index: u64) -> bool {
        let Some(service) = self.0.get() else {
            return false;
        };
        let shared = &service.shared;
        if !shared.enabled.load(Ordering::Acquire) {
            return false;
        }
        shared.last_cached_published_frame.load(Ordering::Acquire) == frame_index
    }

    /// The frame index the reader most recently published (`u64::MAX` = none).
    /// Diagnostic: the render loop logs cache-skip lag against this value.
    pub fn last_cached_published(&self) -> u64 {
        let Some(service) = self.0.get() else {
            return u64::MAX;
        };
        service
            .shared
            .last_cached_published_frame
            .load(Ordering::Acquire)
    }
}

impl PreviewRenderService {
    /// Construct the service, open the store and spawn the workers.
    pub fn new(
        app: AppHandle,
        cache_root: std::path::PathBuf,
        free_space: Option<FreeSpaceProbe>,
    ) -> Result<Self, String> {
        let t0 = std::time::Instant::now();
        let ffmpeg = ner_decoder::find_ffmpeg().map_err(|e| format!("ffmpeg: {e}"))?;
        eprintln!(
            "[preview-service-timing] find_ffmpeg_ms={}",
            t0.elapsed().as_millis()
        );
        let t = std::time::Instant::now();
        let ffprobe = ner_decoder::find_ffprobe().map_err(|e| format!("ffprobe: {e}"))?;
        eprintln!(
            "[preview-service-timing] find_ffprobe_ms={}",
            t.elapsed().as_millis()
        );
        let t = std::time::Instant::now();
        let mut store = PreviewArtifactStore::open(cache_root, CachePolicy::default())
            .map_err(|e| format!("preview store: {e}"))?;
        eprintln!(
            "[preview-service-timing] store_open_ms={}",
            t.elapsed().as_millis()
        );
        let t = std::time::Instant::now();
        if let Some(probe) = free_space {
            store = store.with_free_space_probe(probe);
        }
        // D-34: `PreviewArtifactStore::open` already reconciled the store once;
        // do not reconcile a second time on the main setup thread.
        eprintln!(
            "[preview-service-timing] reconcile_ms=0 (delegated to store::open)"
        );
        let t = std::time::Instant::now();
        let store = Arc::new(store);
        let status = StatusBroadcaster::start(app.clone());
        eprintln!(
            "[preview-service-timing] status_broadcast_ms={}",
            t.elapsed().as_millis()
        );
        let shared = Arc::new(PreviewRenderShared {
            app: app.clone(),
            ffmpeg,
            ffprobe,
            store,
            queue: Arc::new(PreviewRenderQueue::new()),
            table: StatusTableHolder::new(),
            status,
            context: Mutex::new(None),
            enabled: AtomicBool::new(false),
            tier: AtomicU8::new(2),
            table_identity: Mutex::new((u64::MAX, String::new())),
            stop: Arc::new(AtomicBool::new(false)),
            last_cached_published_frame: AtomicU64::new(u64::MAX),
            gate: Gate::default(),
        });

        let t = std::time::Instant::now();
        // ONE bake worker (chunks are sequential resources; a second worker
        // would just double GPU queue pressure).
        let worker_shared = shared.clone();
        let bake = std::thread::Builder::new()
            .name("preview-render-bake".into())
            .spawn(move || super::worker::run(worker_shared))
            .map_err(|e| format!("spawn bake worker: {e}"))?;

        // Native presentation consumes GPU output. Cached CPU frames are
        // available to private still consumers without publishing to the
        // program presentation ring.
        eprintln!(
            "[preview-service-timing] worker_spawns_ms={} total_ms={}",
            t.elapsed().as_millis(),
            t0.elapsed().as_millis()
        );

        Ok(Self {
            shared,
            workers: Mutex::new(vec![("preview-render-bake", bake)]),
        })
    }

    /// Enable or disable the cache path. Disabling stops serving cached
    /// frames IMMEDIATELY (the table clears) but never invalidates
    /// artifacts: re-enabling reuses them.
    pub fn set_enabled(&self, enabled: bool) {
        self.shared.enabled.store(enabled, Ordering::Release);
        if !enabled {
            self.shared.table.clear();
            self.shared.status.publish(std::iter::empty());
            self.shared
                .status
                .context(0, "", false, 0, 0, 0);
        }
        self.shared.gate.wake();
    }

    /// Set the quality tier. A tier change invalidates NOTHING on disk:
    /// each tier has its own profile hash and its own artifacts.
    pub fn set_tier(&self, tier: PreviewQualityTier) {
        self.shared.tier.store(tier_code(tier), Ordering::Release);
        self.shared.gate.wake();
    }

    /// The current tier.
    pub fn tier(&self) -> PreviewQualityTier {
        tier_from_code(self.shared.tier.load(Ordering::Acquire))
    }

    /// Whether the cache path is enabled.
    pub fn enabled(&self) -> bool {
        self.shared.enabled.load(Ordering::Acquire)
    }

    /// The status table snapshot (for the UI's readonly pull).
    pub fn status_snapshot(&self) -> Arc<ChunkStatusTable> {
        self.shared.table.load()
    }

    /// Queue "Render In-to-Out" over `from_ms..to_ms` (or the full
    /// sequence when the range is absent). Returns the job id.
    pub fn enqueue_render(
        &self,
        state: &AppState,
        from_ms: Option<f64>,
        to_ms: Option<f64>,
    ) -> Result<String, String> {
        if !self.enabled() {
            // Rendering with the cache path off would silently throw the
            // artifacts away: refuse loudly (the UI turns this into the
            // "Preview Render is disabled" notice).
            return Err("preview_render_disabled".into());
        }
        if state.preview_snapshot.rebuild_due() {
            let _ = crate::preview_loop::warmer_and_rebuilder::ensure_snapshot(state);
        }
        let Some(context) = sync_context(&self.shared, state) else {
            return Err("no_sequence".into());
        };
        let Some(snapshot) = state.preview_snapshot.current() else {
            return Err("no_snapshot".into());
        };
        let fps = context.fps;
        let total_frames = sequence_frame_count(&snapshot.state);

        // The marked range (or full sequence when marks are absent).
        let (start_frame, end_frame_exclusive) = match (from_ms, to_ms) {
            (Some(from), Some(to)) => {
                let s = octavius_preview_cache::time::range_start_frame(from.min(to), fps);
                let e = octavius_preview_cache::time::range_end_frame(from.max(to), fps);
                (s.clamp(0, total_frames), e.clamp(0, total_frames))
            }
            (Some(from), None) => {
                let s = octavius_preview_cache::time::range_start_frame(from, fps);
                (s.clamp(0, total_frames), total_frames)
            }
            (None, Some(to)) => {
                let e = octavius_preview_cache::time::range_end_frame(to, fps);
                (0, e.clamp(0, total_frames))
            }
            (None, None) => (0, total_frames),
        };
        if end_frame_exclusive <= start_frame {
            return Err("empty_range".into());
        }
        let frames = FrameRange::new(start_frame, end_frame_exclusive);
        let chunks: Vec<FrameRange> = context
            .chunks
            .iter()
            .copied()
            .filter(|c| c.intersects(&frames))
            .collect();
        if chunks.is_empty() {
            return Err("empty_range".into());
        }

        // Every chunk's expected key is computed HERE, at enqueue time,
        // from the CURRENT snapshot — the worker re-validates before it
        // commits ("commit only if current").
        let mut chunk_jobs = Vec::with_capacity(chunks.len());
        let assets_base = state.assets_base.lock().clone();
        for frames in chunks {
            let projection = projection_for(&snapshot.state, frames, fps, &assets_base)
                .map_err(|e| e.to_string())?;
            let key = expected_segment_key(
                &context.sequence_id,
                &projection,
                &context.profile,
                RENDERER_BUILD_ID,
            )
            .map_err(|e| e.to_string())?;
            chunk_jobs.push(ChunkJob {
                sequence_id: context.sequence_id.clone(),
                frames,
                key,
                snapshot_revision: context.revision,
            });
        }

        let job = PreviewJob {
            id: self.shared.queue.next_job_id("preview-render"),
            sequence_id: context.sequence_id.clone(),
            range: frames,
            priority: PreviewJobPriority::UserRequested,
            chunks: chunk_jobs,
            state: PreviewJobState::Queued,
            cancel: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        };
        self.shared.status.set_active_job(Some(job.id.clone()));
        let mut queued_dtos = Vec::with_capacity(job.chunks.len());
        for chunk in &job.chunks {
            if let Some(existing) = self.shared.store.lookup(&chunk.key) {
                if existing.status == PersistedArtifactStatus::Ready {
                    continue;
                }
            }
            queued_dtos.push((
                chunk.frames,
                SegmentStatusDto {
                    start_frame: chunk.frames.start_inclusive,
                    end_frame_exclusive: chunk.frames.end_exclusive,
                    state: "queued".to_string(),
                    expected_key_hash: chunk.key.short_hash().to_string(),
                    completed_frames: 0,
                    total_frames: chunk.frames.len().max(0) as u64,
                    failure_code: None,
                    failure_message: None,
                },
            ));
        }
        if !queued_dtos.is_empty() {
            self.shared.status.publish(queued_dtos);
        }
        let outcome = self.shared.queue.enqueue(job);
        // Both workers wake: the bake worker picks the job up, the reader
        // sees queued chunks appear in its table pass.
        self.shared.gate.wake();
        Ok(outcome.job_id)
    }

    /// Cancel one job (or everything with `None`).
    ///
    /// Queued chunks that never started get a terminal `cancelled` status
    /// published here: the queue drops them silently, and without this the
    /// bar would keep showing their stale `queued` DTO forever. A running
    /// chunk publishes its own cancelled state from the bake loop; the
    /// table merge makes the duplicate publish idempotent.
    pub fn cancel(&self, job_id: Option<&str>) -> usize {
        let ids: Vec<String> = match job_id {
            Some(id) => vec![id.to_string()],
            None => self
                .shared
                .queue
                .jobs()
                .into_iter()
                .map(|(id, _state)| id)
                .collect(),
        };
        let mut cancelled = 0usize;
        for id in &ids {
            let chunks = self.shared.queue.job_chunks(id);
            if self.shared.queue.cancel(id) {
                cancelled += 1;
                let dtos: Vec<(FrameRange, SegmentStatusDto)> = chunks
                    .iter()
                    .map(|c| {
                        (
                            c.frames,
                            SegmentStatusDto {
                                start_frame: c.frames.start_inclusive,
                                end_frame_exclusive: c.frames.end_exclusive,
                                state: cancelled_wire().to_string(),
                                expected_key_hash: c.key.short_hash().to_string(),
                                completed_frames: 0,
                                total_frames: c.frames.len().max(0) as u64,
                                failure_code: None,
                                failure_message: None,
                            },
                        )
                    })
                    .collect();
                if !dtos.is_empty() {
                    self.shared.status.publish(dtos);
                }
            }
        }
        cancelled
    }

    /// A cached frame for `frame_index`, if one is validated and current.
    ///
    /// Channel B (scrub / `octavius_render_frame`) resolves through here;
    /// channel A (continuous playback) resolves through the reader worker
    /// — both call the SAME `resolver::resolve`.
    pub fn resolve_cached(&self, state: &AppState, frame_index: u64) -> Option<CachedSegment> {
        if !self.enabled() {
            return None;
        }
        let table = self.shared.table.load();
        // STALENESS GATE: the table carries the snapshot revision it was
        // built from; the SnapshotCache counter may already be ahead (an
        // edit landed, stale-while-revalidate). A lagging table describes
        // PRE-EDIT pixels — serve live until it catches up.
        if table.snapshot_revision != state.preview_snapshot.revision() {
            return None;
        }
        let store = self.shared.store.clone();
        // The closure borrows the store; the borrow ends when `resolve`
        // returns, so the pin below can use the same store handle.
        let found = resolve(frame_index, &table, |key| store.lookup(key));
        match found {
            FrameSource::Cached(hit) if hit.artifact_relative_path.is_empty() => None,
            FrameSource::Cached(hit) => {
                // The segment is in play: pin it so eviction cannot delete
                // it mid-decode. NOTE: the returned lease is deliberately
                // dropped — an extended pin would block eviction of a
                // segment that may never be decoded again (the reader
                // worker opens its own lease-free decode; eviction is
                // also blocked by the bake's write path).
                let _ = store.pin(&hit.key);
                store.note_access(&hit.key);
                Some(hit)
            }
            FrameSource::Live => None,
        }
    }

    /// The absolute path of an artifact.
    pub fn artifact_path(&self, relative: &str) -> std::path::PathBuf {
        self.shared.store.root().join(relative)
    }

    /// Drop every artifact. The UI confirms before calling; this is also
    /// the "Clear preview cache" action on the Render panel.
    pub fn clear_cache(&self) -> Result<(), String> {
        self.shared.store.clear().map_err(|e| e.to_string())
    }

    /// Stop all workers and the flusher, then join bake, reader and status
    /// within a bounded period. Returns survivor labels for unjoined workers.
    pub fn shutdown(&self) -> Vec<&'static str> {
        self.shared.stop.store(true, Ordering::Release);
        self.shared.gate.wake();
        self.shared.status.stop();
        let mut survivors = Vec::new();
        if let Some(label) = self.shared.status.join(std::time::Duration::from_secs(3)) {
            survivors.push(label);
        }
        let mut handles = self.workers.lock();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        let mut retained = Vec::new();
        for (label, handle) in handles.drain(..) {
            loop {
                if handle.is_finished() {
                    let _ = handle.join();
                    break;
                }
                if std::time::Instant::now() >= deadline {
                    retained.push((label, handle));
                    survivors.push(label);
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
        *handles = retained;
        survivors
    }

    // ------------------------------------------------------------------
    // context + table
    // ------------------------------------------------------------------

    /// The planned chunk covering a frame, from the CURRENT context.
    pub fn chunk_covering(&self, frame_index: u64) -> Option<FrameRange> {
        self.shared
            .render_context()?
            .chunks
            .iter()
            .find(|c| c.contains(frame_index as i64))
            .copied()
    }
}

/// Rebuild the render context (profile + chunk plan) from the CURRENT
/// snapshot. Called by the workers and by the status command.
pub(super) fn sync_context(
    shared: &Arc<PreviewRenderShared>,
    state: &AppState,
) -> Option<Arc<RenderContext>> {
    let snapshot = state.preview_snapshot.current()?;
    let fps = snapshot.state.fps;
    if !(fps.is_finite() && fps > 0.0 && fps <= 1000.0) {
        return None;
    }
    let canvas = (snapshot.state.width.max(1), snapshot.state.height.max(1));
    // R0-B2/E-01: the artifact identity must carry the working precision the
    // bake runs under today. The worker re-reads the same config at bake
    // time and the profile-hash check there turns a mid-queue profile change
    // into a stale (never wrong-profile) commit.
    let rendering_profile = state.preview.lock().rendering_profile;
    // CONSUMPTION RULE: the reader and the still path serve a cached frame
    // ONLY when its pixels are EXACTLY the preview config's size (the
    // reader's dimension gate / the still path's size gate). A bake at any
    // other size is cost without benefit — a full GPU render + encode whose
    // artifacts can never be shown. So when a monitor config is active and
    // codec-legal, the bake renders at the MONITOR'S EXACT size; the
    // canvas-derived tiers remain only for the no-monitor fallback.
    let codec = PreviewCodecPolicy::default();
    let profile = match monitor_bake_size(*state.preview.lock(), &codec) {
        Some((w, h)) => build_profile(
            PreviewQualityTier::Full,
            (w, h),
            fps,
            &codec,
            PreviewConfig::MAX_DIMENSION,
            RENDERER_BUILD_ID,
        )
        .ok()?
        .with_rendering_profile(rendering_profile),
        None => build_profile(
            tier_from_code(shared.tier.load(Ordering::Acquire)),
            canvas,
            fps,
            &codec,
            octavius_preview_cache::profile::DEFAULT_PROFILE_MAX_EDGE,
            RENDERER_BUILD_ID,
        )
        .ok()?
        .with_rendering_profile(rendering_profile),
    };
    let total_frames = sequence_frame_count(&snapshot.state);
    if total_frames == 0 {
        return None;
    }
    let chunk_frames = chunk_frames_for(CHUNK_SECONDS, fps);
    let chunks = plan_chunks(FrameRange::new(0, total_frames), chunk_frames)
        .unwrap_or_default();
    let context = Arc::new(RenderContext {
        revision: snapshot.revision,
        sequence_id: state.store.lock().project.root_sequence_id.clone(),
        fps,
        canvas,
        profile,
        chunks,
    });
    shared.store_context(context.clone());

    // The status context refreshes with it.
    shared.status.context(
        context.revision,
        &context.profile.profile_hash(),
        shared.enabled.load(Ordering::Acquire),
        context.profile.width,
        context.profile.height,
        context.profile.fps.frame_budget_us(),
    );
    Some(context)
}

/// The size a bake should render at, from the CURRENT preview config.
///
/// `Some((w, h))` = the monitor's EXACT size — only when the preview is
/// enabled and its dimensions are already codec-legal, so an artifact can
/// pass the exact-size consumption gates (reader.rs / still.rs) unmodified.
/// `None` = fall back to the canvas-derived tier size (no monitor yet, or
/// an odd size the proxy codec cannot carry unchanged).
pub(crate) fn monitor_bake_size(
    cfg: PreviewConfig,
    codec: &PreviewCodecPolicy,
) -> Option<(u32, u32)> {
    if !cfg.enabled {
        return None;
    }
    let constrained = codec.constrain_dimensions(cfg.width, cfg.height);
    if constrained != (cfg.width, cfg.height) || constrained.0 < 2 || constrained.1 < 2 {
        return None;
    }
    Some(constrained)
}

/// Rebuild the chunk-status table (the reader worker's beat).
///
/// The table is the authority for "which chunks are green RIGHT NOW".
/// It is computed from the CURRENT snapshot and the store: a chunk is
/// Ready iff a validated artifact exists for its EXPECTED key — never
/// merely because a file exists.
pub(super) fn rebuild_table(
    shared: &Arc<PreviewRenderShared>,
    state: &AppState,
) {
    if !shared.enabled.load(Ordering::Acquire) {
        shared.table.clear();
        return;
    }
    let Some(context) = sync_context(shared, state) else {
        return;
    };
    let identity = (context.revision, context.profile.profile_hash());
    if *shared.table_identity.lock() == identity {
        return; // unchanged: nothing to rebuild
    }
    // The old table's artifact-relative paths are dropped with it; a
    // reader's in-flight lease keeps its pinned manifest by key.
    let Some(snapshot) = state.preview_snapshot.current() else {
        return;
    };
    let assets_base = state.assets_base.lock().clone();
    let mut table = ChunkStatusTable {
        snapshot_revision: context.revision,
        profile_hash: context.profile.profile_hash(),
        chunks: std::collections::HashMap::new(),
    };
    let mut updates: Vec<(FrameRange, SegmentStatusDto)> =
        Vec::with_capacity(context.chunks.len());
    for frames in &context.chunks {
        let projection =
            match projection_for(&snapshot.state, *frames, context.fps, &assets_base) {
                Ok(projection) => projection,
                Err(_) => continue,
            };
        let Ok(key) = expected_segment_key(
            &context.sequence_id,
            &projection,
            &context.profile,
            RENDERER_BUILD_ID,
        ) else {
            continue;
        };
        let (chunk_state, provenance) = match shared.store.lookup(&key) {
            Some(manifest) if manifest.status == PersistedArtifactStatus::Ready => {
                let provenance = SegmentProvenance::from_manifest(&manifest, context.revision);
                (PreviewSegmentState::Ready, Some(provenance))
            }
            Some(_manifest) => {
                // Quarantined artifacts exist on disk but are NOT servable:
                // they failed validation. The reader never decodes them.
                // (The quarantine reason stays in the store's index for
                // forensics; the status carries the failed code.)
                (PreviewSegmentState::Failed, None)
            }
            None => (PreviewSegmentState::Missing, None),
        };
        table.chunks.insert(
            *frames,
            ChunkStatus {
                key: key.clone(),
                state: chunk_state,
                provenance: provenance.clone(),
            },
        );
        // LIVE-STATUS PROTECTION: the status map may hold a live
        // `rendering`/`queued` entry the bake worker published for this
        // very chunk. A rebuild must never downgrade live progress to a
        // terminal or missing state — the bake worker owns that chunk's
        // status until it finishes or fails.
        // Genuinely failed chunks for the current key remain visibly failed.
        if let Some(current) = shared.status.current_status(frames) {
            if current.state == "rendering" || current.state == "queued" {
                continue;
            }
            if current.state == "failed" && current.expected_key_hash == key.short_hash() {
                continue;
            }
            // A cancelled chunk of a cancelled job also stays visible
            // until the job itself is replaced; the durable table state
            // (missing) would erase the cancel evidence immediately.
            if current.state == "cancelled"
                && current.expected_key_hash == key.short_hash()
                && chunk_state == PreviewSegmentState::Missing
            {
                continue;
            }
        }
        updates.push((
            *frames,
            SegmentStatusDto {
                start_frame: frames.start_inclusive,
                end_frame_exclusive: frames.end_exclusive,
                state: state_to_wire(chunk_state).to_string(),
                expected_key_hash: key.short_hash().to_string(),
                completed_frames: 0,
                total_frames: frames.len().max(0) as u64,
                failure_code: None,
                failure_message: None,
            },
        ));
    }
    *shared.table_identity.lock() = identity;
    shared.table.store(table);
    shared.status.publish(updates);
}

/// Rebuild the chunk-status table — a free function so both the reader
/// worker (holding only `shared`) and the status command can call it.
fn tier_code(tier: PreviewQualityTier) -> u8 {
    match tier {
        PreviewQualityTier::Quarter => 0,
        PreviewQualityTier::Half => 1,
        PreviewQualityTier::Full => 2,
    }
}

fn tier_from_code(code: u8) -> PreviewQualityTier {
    match code {
        0 => PreviewQualityTier::Quarter,
        1 => PreviewQualityTier::Half,
        _ => PreviewQualityTier::Full,
    }
}
