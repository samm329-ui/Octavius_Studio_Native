use super::*;

/// Whole-snapshot wall-clock budget for the interactive preview path.
///
/// Covers media opens + font acquisition together: a single toggle must
/// never wait longer than this before the worker serves *something* (fresh
/// snapshot, or the previous one on timeout). Individual ffmpeg operations
/// receive only the *remaining* budget (see
/// [`MediaProviderCache::snapshot_with_deadline`]), so this deadline is real
/// rather than a between-sources check one 10 s probe could blow past.
pub const SNAPSHOT_BUDGET: Duration = Duration::from_secs(8);

/// Remaining budget below which a font rebuild is not even attempted: the
/// cached store is reused verbatim instead of starting network work that
/// cannot finish in time.
const FONT_REUSE_MIN_REMAINING: Duration = Duration::from_millis(500);

/// Typed failure for a budgeted snapshot build.
///
/// Every variant preserves the underlying cause for structured logging; the
/// shell maps these to counters and keeps serving the previous snapshot, so
/// a bad source degrades one rebuild instead of taking the pipeline down.
///
/// # Errors
///
/// Returned by [`build_snapshot`] when the whole-operation deadline expires
/// (`DeadlineExceeded`), a media open exceeds its remaining slice, or fonts
/// cannot be resolved with no cached fallback (`FontTimeout`).
#[derive(thiserror::Error, Debug)]
pub enum SnapshotBuildError {
    /// The whole-snapshot deadline expired before the build finished.
    #[error("snapshot build exceeded budget of {budget:?}")]
    DeadlineExceeded {
        /// The total budget the build was given, for attribution.
        budget: Duration,
    },
    /// A media source could not be opened within its remaining slice
    /// (includes ffmpeg timeouts, whose child is already killed). The
    /// message carries the underlying reason inline (`String` cannot be a
    /// `#[source]` under thiserror 1.x).
    #[error("media source timed out: {src} ({op}): {reason}")]
    MediaTimeout {
        /// The `details.src` that failed, verbatim.
        src: String,
        /// Which ffmpeg operation stalled (`probe`).
        op: &'static str,
        /// The underlying failure, including the killed-child timeout.
        reason: String,
    },
    /// Fonts could not be resolved within the remaining budget and no
    /// cached store was available to fall back on.
    #[error("font timed out: {family}")]
    FontTimeout {
        /// The family being resolved when the deadline expired.
        family: String,
    },
}


// ---------------------------------------------------------------------------
// Render snapshot
// ---------------------------------------------------------------------------

/// One rendered frame's identity + pixels. Internal — never crosses the IPC
/// boundary (the presentation sink decides the wire shape).
///
/// A frame carries exactly one pixel representation: RGBA, freshly rendered
/// or served from the raster cache. `encoded_png` may carry already-encoded
/// PNG bytes for the compatibility fallback; those frames must never be
/// mistaken for raw pixels. The two are never mixed — stuffing PNG bytes
/// into `rgba` would poison the frame cache if a sink ever re-encoded them.
#[derive(Clone, Default)]
pub struct RenderedFrame {
    pub key: PreviewFrameKey,
    pub time_ms: f64,
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub texture: Option<Arc<wgpu::Texture>>,
    pub before_texture: Option<Arc<wgpu::Texture>>,
    /// Process-unique identity of the device that created `texture` (see
    /// `ner_gpu::GpuDevice::generation`). `None` for CPU frames and for
    /// sources that do not know their device. The presenter MUST refuse a
    /// frame whose generation disagrees with the presenter's own device —
    /// the texture cannot legally be sampled by another device.
    pub device_generation: Option<u64>,
    /// PNG bytes already produced for this key (fallback path only). When
    /// `Some`, the PNG sink must use these bytes directly and must NOT run
    /// `rgba` through the PNG encoder.
    pub encoded_png: Option<Vec<u8>>,
    /// Sorted list of sources the renderer had to skip (mirrors the existing
    /// `PreviewFrame.skipped_sources` for the presentation sink to copy).
    pub skipped_sources: Vec<String>,
}

impl std::fmt::Debug for RenderedFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RenderedFrame")
            .field("key", &self.key)
            .field("time_ms", &self.time_ms)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("rgba_len", &self.rgba.len())
            .field("has_texture", &self.texture.is_some())
            .field("has_before_texture", &self.before_texture.is_some())
            .field("device_generation", &self.device_generation)
            .field("has_encoded_png", &self.encoded_png.is_some())
            .field("skipped_sources", &self.skipped_sources)
            .finish()
    }
}

/// Immutable render input. The renderer holds `Arc<RenderSnapshot>`; only when
/// the relevant slices of the project change does a new snapshot get built.
///
/// The `Arc<Project>` is the *only* handle on the project that the renderer
/// sees — never a deep clone.
pub struct RenderSnapshot {
    /// Store lifetime at clone time. A reopened file receives a new lifetime
    /// even when its persisted project ID is unchanged.
    pub project_epoch: uuid::Uuid,
    /// Identity for invalidation. Increments when the project's render-relevant
    /// slices change (clips/tracks/sequences/transitions/effects/keyframes/fonts/
    /// mediaAssets). Not a counter on the project itself, because transport
    /// mirrors (SetPlayhead) must NOT invalidate the renderer.
    pub revision: u64,
    /// Whether every required media source was available when this snapshot
    /// was built. A partial snapshot remains servable, but it must not be
    /// mistaken for a complete picture of the current revision.
    pub complete: bool,
    pub project: Arc<Project>,
    /// The project→state conversion, built once here and reused for every frame
    /// this snapshot serves.
    ///
    /// It is a pure function of `project`, so it cannot change while this
    /// snapshot is current — recomputing it per frame redoes identical work
    /// 30-60×/s. [`render_preview_cancellable_with_state`] consumes this
    /// instead of re-deriving it; callers holding a `&Project` rather than a
    /// snapshot use [`octavius_playback::scene::render_preview_cancellable`],
    /// which converts and delegates here.
    ///
    /// Built in `build_snapshot` alongside the used-font-family set, which
    /// already needed it.
    pub state: Arc<octavius_playback::scene::ProjectState>,
    /// Sorted list of media sources the renderer needs. Equal to the
    /// `MediaProviderCache`'s last-snapshotted set.
    pub required_sources: Vec<String>,
    /// Cached provider map (from `MediaProviderCache`).
    pub providers: Arc<std::collections::HashMap<String, Arc<dyn FrameProvider>>>,
    /// Cached font store. Reused across frames; only rebuilt when the
    /// (fonts, used-families) pair changes. Consumed by
    /// `render_monitor_with_cached_resources`, which is what makes the cache
    /// real — without that call site this field would be dead weight.
    pub font_store: Arc<FontStore>,
    /// Sorted list of font family names used by the project's text/caption
    /// clips. Together with the font list itself, this is the cache key.
    pub font_key: Vec<String>,
}

// ---------------------------------------------------------------------------
// Cached snapshot accessor
// ---------------------------------------------------------------------------

/// Owns the most recent `RenderSnapshot` for the renderer.
///
/// The snapshot is rebuilt only when the project changes (revision bump)
/// OR when the font/used-families pair changes. During steady-state playback
/// the renderer holds the same `Arc<RenderSnapshot>` across many frames.
/// Minimum interval between rebuild attempts for a snapshot whose media set
/// is incomplete. A partial result must be retried without turning every
/// render-loop pass into another full-budget rebuild.
pub const SNAPSHOT_RETRY_INTERVAL: Duration = Duration::from_secs(8);

pub struct SnapshotCache {
    inner: Mutex<Option<Arc<RenderSnapshot>>>,
    pub(crate) project_memory: super::snapshot_memory::ProjectMemoryTracker,
    /// Weak handles observe snapshots retained by readers without extending their lifetime.
    published: Mutex<Vec<std::sync::Weak<RenderSnapshot>>>,
    /// Monotonic counter incremented by the dispatch listener whenever the
    /// project's render-relevant slices change. The render loop compares
    /// against this to decide whether to rebuild.
    pub revision: AtomicU64,
    last_attempt: Mutex<Option<Instant>>,
    /// Failed full builds must not spin while a cold project has no snapshot.
    /// A different project lifetime or revision may retry immediately.
    failed_build: Mutex<Option<(uuid::Uuid, u64, Instant)>>,
    /// Single-flight claim for `ensure_snapshot` (rebuilder vs render request).
    building: AtomicBool,
}

impl SnapshotCache {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
            project_memory: Default::default(),
            published: Mutex::new(Vec::new()),
            revision: AtomicU64::new(0),
            last_attempt: Mutex::new(None),
            failed_build: Mutex::new(None),
            building: AtomicBool::new(false),
        }
    }

    pub(crate) fn try_begin_build(&self) -> bool {
        !self.building.swap(true, Ordering::AcqRel)
    }
    pub(crate) fn end_build(&self) {
        self.building.store(false, Ordering::Release);
    }

    fn track_published(&self, snapshot: &Arc<RenderSnapshot>) {
        let mut published = self.published.lock();
        published.retain(|item| item.strong_count() > 0);
        published.push(Arc::downgrade(snapshot));
    }

    /// Number of published snapshot objects still retained by the cache or readers.
    /// This is a lifetime count, not an estimate of their allocated bytes.
    pub fn live_published_count(&self) -> usize {
        let mut published = self.published.lock();
        published.retain(|item| item.strong_count() > 0);
        published.len()
    }

    /// Capture distinct tracked project Arcs for an explicit diagnostic request.
    /// The caller may inspect them after releasing cache locks.
    pub(crate) fn project_owners(&self) -> Vec<(&'static str, Arc<Project>)> {
        let current = self.current();
        let active = current.as_ref().map(|s| Arc::as_ptr(&s.project));
        let published: Vec<_> = self.published.lock().iter().filter_map(|w| w.upgrade()).collect();
        let pointers: Vec<_> = published.iter().map(|s| Arc::as_ptr(&s.project)).collect();
        self.project_memory.owners(active, &pointers)
    }

    /// Mark the project dirty; the next render pass will rebuild.
    ///
    /// Stale-while-revalidate: the previous snapshot is KEPT, not dropped, so
    /// a rebuild that times out (slow source, remote fonts) keeps serving the
    /// last valid state instead of blacking the preview. Freshness is decided
    /// by comparing [`RenderSnapshot::revision`] against this counter — see
    /// [`SnapshotCache::is_fresh`].
    pub fn invalidate(&self) {
        // Hold the snapshot slot while bumping the revision so a concurrent
        // publish cannot stamp an in-flight build with the new generation.
        let _slot = self.inner.lock();
        self.revision.fetch_add(1, Ordering::Release);
    }

    /// The renderer's current snapshot, or `None` if it has not built one yet.
    /// May be stale (older revision) right after [`SnapshotCache::invalidate`]
    /// until the next successful rebuild publishes.
    pub fn current(&self) -> Option<Arc<RenderSnapshot>> {
        self.inner.lock().clone()
    }

    /// True when a cached snapshot exists, matches the current revision, and
    /// contains the complete media set (no rebuild needed).
    pub fn is_fresh(&self) -> bool {
        let slot = self.inner.lock();
        let revision = self.revision.load(Ordering::Acquire);
        slot.as_ref()
            .is_some_and(|snap| snap.revision == revision && snap.complete)
    }

    /// Whether a rebuild should be attempted now. A missing or stale snapshot
    /// always qualifies. An incomplete snapshot at the current revision
    /// qualifies only after the retry interval, so a persistently slow source
    /// does not consume a full rebuild budget on every render pass.
    pub fn rebuild_due(&self) -> bool {
        let current = self.current();
        let Some(snapshot) = current else {
            return true;
        };
        if snapshot.revision != self.revision.load(Ordering::Acquire) {
            return true;
        }
        if snapshot.complete {
            return false;
        }
        match *self.last_attempt.lock() {
            None => true,
            Some(attempt) => attempt.elapsed() >= SNAPSHOT_RETRY_INTERVAL,
        }
    }

    /// Record that a rebuild attempt has started. Partial snapshots use this
    /// timestamp to pace their next retry.
    pub fn mark_rebuild_attempt(&self) {
        *self.last_attempt.lock() = Some(Instant::now());
    }

    pub(crate) fn record_build_failure(&self, epoch: uuid::Uuid, revision: u64) {
        *self.failed_build.lock() = Some((epoch, revision, Instant::now()));
    }

    pub(crate) fn clear_build_failure(&self) {
        *self.failed_build.lock() = None;
    }

    pub(crate) fn build_retry_delay(&self, epoch: uuid::Uuid, revision: u64) -> Option<Duration> {
        let (failed_epoch, failed_revision, at) = (*self.failed_build.lock())?;
        if failed_epoch != epoch || failed_revision != revision {
            return None;
        }
        let remaining = SNAPSHOT_RETRY_INTERVAL.saturating_sub(at.elapsed());
        (!remaining.is_zero()).then_some(remaining)
    }

    /// Publish a freshly-built snapshot, stamping it with the current
    /// revision so [`SnapshotCache::is_fresh`] recognizes it.
    pub fn publish(&self, snap: RenderSnapshot) {
        self.publish_if_current(snap, self.revision.load(Ordering::Acquire));
    }

    /// Publish a snapshot stamped (at project-clone time) with
    /// `snap.revision`, provided no NEWER-stamped snapshot is cached.
    ///
    /// F-03: unlike `publish_if_current`, an edit landing DURING the build
    /// does not discard the result outright — under continuous editing that
    /// discarded every build and starved publication for the whole gesture.
    /// The snapshot is stored honestly stamped with its clone-era revision:
    /// `is_fresh`/`rebuild_due` still report it stale against the newer
    /// cache revision, so the next pass rebuilds, but the preview advances
    /// in build-sized steps instead of freezing. An older-stamped build
    /// finishing late can never overwrite a newer-stamped one.
    pub fn publish_monotonic(&self, snap: RenderSnapshot) -> bool {
        self.replace_monotonic(snap).is_ok()
    }

    /// Return the retired snapshot so callers holding the Store lock can release
    /// it before destroying any project or decoder resources.
    pub(crate) fn replace_monotonic(&self, snap: RenderSnapshot) -> Result<Option<Arc<RenderSnapshot>>, RenderSnapshot> {
        let mut slot = self.inner.lock();
        if let Some(existing) = slot.as_ref() {
            if existing.revision > snap.revision {
                return Err(snap);
            }
        }
        let snapshot = Arc::new(snap);
        self.track_published(&snapshot);
        Ok(slot.replace(snapshot))
    }

    /// Publish only when `expected_revision` is still current. Returns whether
    /// the snapshot was stored. A build that overlapped an invalidation is
    /// discarded instead of being stamped as the newer generation.
    pub fn publish_if_current(&self, mut snap: RenderSnapshot, expected_revision: u64) -> bool {
        let mut slot = self.inner.lock();
        if self.revision.load(Ordering::Acquire) != expected_revision {
            return false;
        }
        snap.revision = expected_revision;
        let snapshot = Arc::new(snap);
        self.track_published(&snapshot);
        let previous = slot.replace(snapshot);
        drop(slot);
        drop(previous);
        true
    }

    /// The current revision. Caller compares against the project state to
    /// decide whether to rebuild.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }
}

impl Default for SnapshotCache {
    fn default() -> Self {
        Self::new()
    }
}

/// Whether serving `snapshot` would serve pixels that no longer describe the
/// current revision (or an incomplete media set).
///
/// This is the exact predicate the render loop reports as
/// `render-loop.snapshot-stale-serve`. It lives here, next to the cache it
/// reasons about, so the reuse slot can be tested against the SAME condition
/// the loop uses instead of a copy that can drift.
pub fn snapshot_is_stale(snapshot: &RenderSnapshot, current_revision: u64) -> bool {
    snapshot.revision != current_revision || !snapshot.complete
}

/// Identity of one render-loop iteration's snapshot era.
///
/// `generation` is the preview generation (bumped by every explicit
/// transition: seek, play/pause, content-edit supersede) and `revision` is
/// the snapshot revision (bumped only by render-relevant content changes).
/// Both are monotonic. A snapshot is reusable ONLY under the exact pair it
/// was validated against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnapshotEpoch {
    /// Preview generation of the iteration reading the snapshot.
    pub generation: u64,
    /// Snapshot revision of the iteration reading the snapshot.
    pub revision: u64,
}

/// Single-entry reuse slot for the render worker's snapshot reads.
///
/// The worker reads the snapshot several times per iteration (geometry, skip
/// list, the serve itself). Each read through [`SnapshotCache::current`]
/// takes the cache mutex and clones the `Arc`; this slot turns repeated reads
/// of one era into a key compare with at most one clone on change.
///
/// Correctness rule: reuse requires BOTH the generation and the revision to
/// match exactly. A generation move (seek/transport), a revision move
/// (content edit) or an explicit [`SnapshotReuse::invalidate`] is a miss, and
/// a miss falls back to the authoritative cache. The slot never serves a
/// snapshot under an identity it was not validated against, and it records
/// the SNAPSHOT's own revision, so a stale-while-revalidate serve is never
/// re-labelled as a newer era.
#[derive(Default)]
pub struct SnapshotReuse {
    entry: Option<(SnapshotEpoch, Arc<RenderSnapshot>)>,
}

impl SnapshotReuse {
    /// An empty reuse slot.
    pub fn new() -> Self {
        Self::default()
    }

    /// The snapshot stored for exactly this era, if any.
    pub fn get(&self, epoch: SnapshotEpoch) -> Option<Arc<RenderSnapshot>> {
        match &self.entry {
            Some((stored, snapshot)) if *stored == epoch => Some(Arc::clone(snapshot)),
            _ => None,
        }
    }

    /// Remember `snapshot` for `epoch`.
    ///
    /// The recorded revision is the snapshot's OWN revision: an iteration
    /// whose epoch is newer than the snapshot it was served (stale-while-
    /// revalidate) must not make those pixels look current on a later read.
    pub fn store(&mut self, epoch: SnapshotEpoch, snapshot: Arc<RenderSnapshot>) {
        self.entry = Some((
            SnapshotEpoch {
                generation: epoch.generation,
                revision: snapshot.revision,
            },
            snapshot,
        ));
    }

    /// Drop the entry. For callers that cannot express an invalidation as a
    /// key change; the next read re-enters through the authoritative cache.
    pub fn invalidate(&mut self) {
        self.entry = None;
    }
}

// ---------------------------------------------------------------------------
// Build the snapshot from a project
// ---------------------------------------------------------------------------

/// Build a fresh `RenderSnapshot` from a project within a wall-clock budget.
/// Caller passes the long-lived `MediaProviderCache`; the expensive parts
/// (ffmpeg open, font download/load) happen inside
/// `MediaProviderCache::snapshot_with_deadline` and the
/// `ner_renderer::fonts::build_font_store_with_deadline` boundary, and are
/// amortized by the `SnapshotCache`.
///
/// The budget is a REAL deadline: `deadline = now + budget` is computed once
/// and the *remaining* time is propagated into every blocking media/font
/// operation, so no single probe, decode, or font fetch outlives the whole
/// build. `fallback_font_store` (the last valid store, if any) is reused
/// verbatim when the remaining budget cannot cover a rebuild, and is the
/// fallback when a font fetch times out — Native activation is never a
/// network operation.
///
/// Invalidation is explicit: the shell calls `SnapshotCache::invalidate()`
/// when a render-relevant slice changes (see `is_render_relevant` in
/// `lib.rs`). Transport mirrors (playhead/playing) never invalidate.
///
/// # Errors
///
/// Returns [`SnapshotBuildError`] when the deadline expires before providers
/// or fonts resolve and no fallback covers the gap. The caller must keep
/// serving its previous snapshot on error (see `ensure_snapshot` in
/// `lib.rs`).
#[must_use = "a failed build must keep the previous snapshot and bump the timeout counter, never be dropped silently"]
pub fn build_snapshot(
    project: Arc<Project>,
    media: &super::media_providers::MediaProviderCache,
    budget: Duration,
    fallback_font_store: Option<Arc<FontStore>>,
) -> Result<RenderSnapshot, SnapshotBuildError> {
    build_snapshot_with_registry(project, media, budget, fallback_font_store, None)
}

/// Preview snapshot with proxy-aware source selection.
///
/// `registry` is a snapshot of the asset registry taken by the caller
/// (the live preview warmer); it is never locked here. Export does not use
/// this path - it resolves original media through its own snapshot.
pub fn build_snapshot_with_registry(
    project: Arc<Project>,
    media: &super::media_providers::MediaProviderCache,
    budget: Duration,
    fallback_font_store: Option<Arc<FontStore>>,
    registry: Option<&octavius_media::AssetRegistry>,
) -> Result<RenderSnapshot, SnapshotBuildError> {
    let start = Instant::now();
    let deadline = start + budget;
    tracing::debug!(
        target: "native_preview",
        budget_ms = budget.as_millis() as u64,
        "snapshot.start",
    );
    let timed_out = |stage: &'static str| {
        tracing::warn!(
            target: "native_preview",
            stage,
            elapsed_ms = start.elapsed().as_millis() as u64,
            "snapshot.timeout",
        );
        SnapshotBuildError::DeadlineExceeded { budget }
    };

    // A zero budget is a caller bug, not a slow source: fail fast without
    // spawning anything. Any NON-zero budget proceeds and degrades per
    // stage (deadline-skipped sources, font fallback) instead of failing —
    // expiry mid-build is transient, so it must not fail the whole snapshot.
    if budget.is_zero() {
        return Err(timed_out("budget"));
    }
    let stage = Instant::now();
    let required_sources = super::media_providers::required_sources_pub(&project);
    crate::preview_production_diag::event("snapshot_build_stage", || serde_json::json!({
        "stage": "required_sources", "elapsed_us": stage.elapsed().as_micros() as u64,
        "source_count": required_sources.len(), "clip_count": project.clips.len()
    }));
    let stage = Instant::now();
    let media_outcome = media.snapshot_with_selection(
        &project,
        deadline,
        super::media_providers::SourceSelection::Preview,
        registry,
    );
    crate::preview_production_diag::event("snapshot_build_stage", || serde_json::json!({
        "stage": "media_providers", "elapsed_us": stage.elapsed().as_micros() as u64,
        "deadline_skipped": media_outcome.timed_out_sources().len()
    }));
    let complete = media_outcome.timed_out_sources().is_empty();
    if !complete {
        tracing::warn!(
            target: "native_preview",
            timed_out = ?media_outcome.timed_out_sources(),
            elapsed_ms = start.elapsed().as_millis() as u64,
            "snapshot.sources.timeout",
        );
    }
    let providers = Arc::new(media_outcome.providers());

    // The project→state conversion. Pure in `project`, so it belongs to the
    // snapshot, not to the frame: this build already needed it for the used
    // font families, and keeping it here is what lets the per-frame render
    // path skip it entirely.
    let stage = Instant::now();
    let state = Arc::new(octavius_playback::scene::project_to_state(&project));
    let used = ner_renderer::fonts::used_families_for(&state.clips);
    let mut font_key: Vec<String> = used.iter().cloned().collect();
    font_key.sort();
    crate::preview_production_diag::event("snapshot_build_stage", || serde_json::json!({
        "stage": "timeline_evaluation", "elapsed_us": stage.elapsed().as_micros() as u64,
        "font_family_count": font_key.len()
    }));

    let stage = Instant::now();
    let remaining = deadline.saturating_duration_since(Instant::now());
    let font_store = match fallback_font_store {
        Some(previous) if remaining < FONT_REUSE_MIN_REMAINING => {
            tracing::debug!(
                target: "native_preview",
                remaining_ms = remaining.as_millis() as u64,
                "snapshot.fonts.reused",
            );
            previous
        }
        fallback => {
            let cache_dir = octavius_playback::scene::font_cache_dir();
            match build_font_store_with_deadline(&state.fonts, &used, &cache_dir, deadline) {
                Ok(store) => Arc::new(store),
                Err(e) => {
                    crate::preview_production_diag::event("snapshot_build_stage", || serde_json::json!({
                        "stage": "fonts", "elapsed_us": stage.elapsed().as_micros() as u64,
                        "error": e.to_string(), "fallback_available": fallback.is_some()
                    }));
                    tracing::warn!(
                        target: "native_preview",
                        error = %e,
                        elapsed_ms = start.elapsed().as_millis() as u64,
                        "snapshot.fonts.timeout",
                    );
                    // With a cached store, degrade to it and still deliver a
                    // frame. WITHOUT one there is nothing truthful to render
                    // text with, so surface the typed timeout: the caller
                    // keeps its previous snapshot (or retries — the disk
                    // cache converges across attempts) instead of hanging.
                    match fallback {
                        Some(previous) => previous,
                        None => {
                            let family = match e {
                                ner_renderer::fonts::FontStoreTimeout::DeadlineExceeded {
                                    family,
                                } => family,
                            };
                            return Err(SnapshotBuildError::FontTimeout { family });
                        }
                    }
                }
            }
        }
    };
    crate::preview_production_diag::event("snapshot_build_stage", || serde_json::json!({
        "stage": "fonts", "elapsed_us": stage.elapsed().as_micros() as u64
    }));

    tracing::debug!(
        target: "native_preview",
        elapsed_ms = start.elapsed().as_millis() as u64,
        providers = providers.len(),
        "snapshot.end",
    );
    Ok(RenderSnapshot {
        project_epoch: uuid::Uuid::nil(), // stamped by the live store's snapshot builder
        revision: 0, // stamped by SnapshotCache::publish_if_current
        complete,
        project,
        state,
        required_sources,
        providers,
        font_store,
        font_key,
    })
}

