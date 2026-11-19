use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use octavius_core::model::{ClipType, Project};
use parking_lot::Mutex;
use super::*;

pub(crate) type Provider = Arc<dyn ner_decoder::FrameProvider>;

/// Backstop budget for the legacy unbounded [`MediaProviderCache::snapshot`]
/// shape (scrub path). Generous on purpose: per-source ffmpeg timeouts bound
/// each open, this only caps pathological many-source projects.
pub(crate) const SNAPSHOT_FALLBACK_BUDGET: Duration = Duration::from_secs(60);

/// Outcome of a deadline-bounded provider snapshot.
///
/// `providers` is the map the renderer consumes. `timed_out_sources` names
/// sources never attempted because the deadline expired first — the caller
/// must surface them (log + skipped-media reporting) since they are absent
/// from both the provider map and the failure map by design.
pub struct MediaSnapshot {
    providers: HashMap<String, Provider>,
    timed_out: Vec<String>,
}

impl MediaSnapshot {
    pub(crate) fn providers(self) -> HashMap<String, Provider> {
        self.providers
    }

    pub(crate) fn timed_out_sources(&self) -> &[String] {
        &self.timed_out
    }
}

/// Which `ClipType`s can actually *consume* a frame provider.
///
/// This mirrors `ner_evaluation::clip_eval` exactly, which builds a `MediaRef`
/// (and therefore reads `details.src`) **only** for `Video` and `Image`:
///
/// ```text
/// let media = if clip.clip_type == SnapshotClipType::Video
///     || clip.clip_type == SnapshotClipType::Image { ... }
/// ```
///
/// It is deliberately NOT a superset. `Shape` and `ColorMatte` are rasterized
/// procedurally (`render_shape` / `colormatte_color`) and never look a provider
/// up, so asking for one would spawn ffmpeg for a clip that cannot use the
/// result — and, worse, would log a scary "source unavailable" failure and
/// cache it, for a clip that was never broken. Audio is likewise absent: the
/// audio path owns its own decoding via `ner_audio`.
pub(crate) fn needs_frame_provider(clip_type: &ClipType) -> bool {
    matches!(clip_type, ClipType::Video | ClipType::Image)
}

/// Cache of live frame providers, keyed by the clip's `details.src`.
pub struct MediaProviderCache {
    /// Base for relative `src` references. Absolute sources ignore it.
    /// Interior-mutable so the shell can repoint it at the active project's
    /// asset directory without rebuilding the provider cache.
    assets_dir: Mutex<PathBuf>,
    inner: Mutex<Inner>,
    /// Typed decode configuration captured by providers opened from this cache.
    decode_config: Mutex<ner_decoder::PreviewDecodeConfig>,
}

#[derive(Default)]
struct Inner {
    /// Physical decoder cursors, keyed by an opaque slot token — never a file
    /// path. One cursor may back several `provider_key`s (see `routes`).
    cursors: HashMap<String, Provider>,
    /// `provider_key` (and, per source, the plain-`src` compatibility alias) ->
    /// the slot token naming the cursor that answers it.
    routes: HashMap<String, String>,
    /// Sources that failed to open, with the reason. Retrying these every frame
    /// would spawn ffmpeg ~30 times a second for a file that is simply broken.
    /// Keyed by `src` because a broken file breaks every clip that references it.
    failed: HashMap<String, String>,
    /// The relative-src base each base-dependent cursor was opened against
    /// ([`octavius_media::src_resolved_against_assets_dir`]). A cursor for
    /// `assetsB: clip.mp4` opened while project A owned the active assets dir
    /// would otherwise survive a project switch and keep serving project A's
    /// pixels for project B's clip — the relative-src aliasing defect. Absent
    /// for base-independent sources: their file does not depend on the base.
    token_base: HashMap<String, PathBuf>,
    /// The base each base-dependent failure was recorded against, by `src`.
    /// A failure under project A's base does not condemn the same-named file
    /// under project B's base.
    failure_base: HashMap<String, PathBuf>,
}

impl MediaProviderCache {
    pub fn new(assets_dir: PathBuf) -> Self {
        Self {
            assets_dir: Mutex::new(assets_dir),
            inner: Mutex::new(Inner::default()),
            decode_config: Mutex::new(ner_decoder::preview_decode_config()),
        }
    }

    /// Set the typed decode edge used by providers opened from now on.
    /// Already-open streams keep their immutable configuration.
    pub fn set_decode_config(&self, config: ner_decoder::PreviewDecodeConfig) {
        *self.decode_config.lock() = config;
    }

    pub fn decode_config(&self) -> ner_decoder::PreviewDecodeConfig {
        *self.decode_config.lock()
    }

    /// Repoint the relative-`src` base at the active project's asset
    /// directory. Absolute and URL sources are keyed by `src` verbatim and
    /// are unaffected; base-dependent sources ([`octavius_media::src_resolved_against_assets_dir`])
    /// are rebuilt by the NEXT snapshot, because a relative `src` now names a
    /// different file under a different project — reusing the old cursor
    /// would serve the previous project's pixels for this project's clip.
    pub fn set_assets_dir(&self, assets_dir: PathBuf) {
        *self.assets_dir.lock() = assets_dir;
    }

    /// The current relative-`src` base (diagnostics/tests).
    pub fn assets_dir(&self) -> PathBuf {
        self.assets_dir.lock().clone()
    }

    /// Resolve every source the project needs and return the provider map to
    /// hand to `render_monitor_with_providers`.
    ///
    /// MUST be called with the store lock **released** (Lock 4): the first call
    /// for a new source spawns ffmpeg. The caller passes an already-cloned
    /// project for the same reason.
    ///
    /// Backstopped by [`SNAPSHOT_FALLBACK_BUDGET`]: no caller of the
    /// unbounded shape can wait indefinitely. Prefer
    /// [`MediaProviderCache::snapshot_with_deadline`] with the caller's own
    /// deadline wherever one exists (the streaming snapshot path always has
    /// one).
    pub fn snapshot(&self, project: &Project) -> HashMap<String, Provider> {
        self.snapshot_with_deadline(project, Instant::now() + SNAPSHOT_FALLBACK_BUDGET)
            .providers
    }

    /// Deadline-bounded provider snapshot.
    ///
    /// Before each source the remaining budget is checked; a source reached
    /// after the deadline is recorded in [`MediaSnapshot::timed_out_sources`]
    /// and never attempted, so one bad source cannot stall the whole preview.
    /// Each attempted open receives only the *remaining* budget
    /// (`deadline.saturating_duration_since(now)`), so no single ffmpeg
    /// invocation outlives the snapshot deadline.
    ///
    /// Sources skipped by the deadline are NOT recorded as failed: the
    /// deadline is transient, and poisoning the failure map would blacken the
    /// clip until the project changes. Genuinely failing opens (including
    /// ffmpeg timeouts, whose child is already killed) are recorded as failed
    /// exactly like before.
    #[must_use = "timed-out sources must be surfaced (log + skipped_sources), never dropped silently"]
    pub fn snapshot_with_deadline(&self, project: &Project, deadline: Instant) -> MediaSnapshot {
        let slots = allocate_provider_slots(project);
        let needed_srcs = required_sources(project);

        // Every key that must resolve to a cursor after this snapshot: each
        // clip's `provider_key`, plus the plain-`src` alias for each source's
        // primary cursor (so lookups that predate the key migration still work).
        let mut needed_routes: HashSet<String> =
            slots.iter().flat_map(|s| s.keys.iter().cloned()).collect();
        for slot in &slots {
            if slot.primary {
                needed_routes.insert(slot.src.clone());
            }
        }
        let needed_cursors: HashSet<String> = slots.iter().map(|s| s.token.clone()).collect();

        // Phase 1 — drop cursors, routes and failure records for anything the
        // project no longer references. Bounded memory, and a re-imported file is
        // retried instead of being shadowed by a stale failure.
        {
            let mut inner = self.inner.lock();
            // A dropped cursor is a DROPPED DECODER: its `Drop` kills the
            // ffmpeg child and joins the reader thread. That must not happen
            // while the cache mutex is held — a process teardown under a lock
            // can block every other consumer of the cache for as long as the
            // OS takes to reap the child. The handles are moved OUT and
            // dropped after the lock is released.
            let mut retired: Vec<Provider> = Vec::new();
            inner.cursors.retain(|token, provider| {
                if needed_cursors.contains(token) {
                    true
                } else {
                    retired.push(provider.clone());
                    false
                }
            });
            // A route is only usable if the cursor it names is STILL LIVE.
            // Pruning on the key alone kept routes pointing at cursors that
            // had just been dropped, and the flat map then silently dropped
            // that key — a clip whose provider had just been re-allocated
            // would lose its decoder and render transparent.
            let live_cursors: HashSet<String> = inner.cursors.keys().cloned().collect();
            inner
                .routes
                .retain(|key, token| needed_routes.contains(key) && live_cursors.contains(token));
            inner.failed.retain(|src, _| needed_srcs.contains(src));
            // Retire the handles outside the lock (see above).
            drop(inner);
            drop(retired);
        }

        // Phase 2 — open whatever is missing. Done one cursor at a time so a
        // slow or hanging decoder cannot stall the whole preview: each open is
        // independent and failures are isolated. Slots are already ordered
        // deterministically by [`allocate_provider_slots`], which makes
        // multi-source timeout behavior reproducible.
        let mut timed_out = Vec::new();
        let current_base = self.assets_dir();
        let project_is_stable_base = |src: &str| !octavius_media::src_resolved_against_assets_dir(src);
        for slot in &slots {
            // PROJECT SCOPE — resolve the source INSIDE the active project
            // before anything is reused or opened. A clip whose media belongs
            // to another project is refused HERE, loudly, and never served
            // from this project's cache.
            let source = resolve_slot_source(project, slot, &current_base);
            let resolved = match &source {
                SlotSource::Resolved { path, project_scoped } => {
                    Some((path.clone(), *project_scoped))
                }
                SlotSource::Failed(_) => None,
            };
            // A source resolved through the project's own asset records
            // depends on the ACTIVE PROJECT, not only on the `src` string, so
            // its cursor must be rebuilt when the project changes — exactly
            // like a base-dependent relative `src`.
            let base_dependent = !project_is_stable_base(&slot.src)
                || resolved.as_ref().is_some_and(|(_, scoped)| *scoped);
            if resolved.is_some() {
                // Phase 2a — is there already a cursor this slot can reuse? A
                // KEEP decision must consider the base the cursor was opened
                // against: a base-dependent source opened under a previous
                // project's assets dir names a different file under the current
                // project (the relative-src aliasing defect), so it is dropped
                // and rebuilt below. Absolute/URL sources skip this check.
                {
                    let mut inner = self.inner.lock();
                    if inner.cursors.contains_key(&slot.token) {
                        let base_current = match inner.token_base.get(&slot.token) {
                            Some(bound) if base_dependent => *bound == current_base,
                            Some(_) | None => true,
                        };
                        if base_current || !base_dependent {
                            // Reused: RE-BIND the slot's keys.
                            //
                            // The slot's MEMBERSHIP can change between
                            // snapshots without the token changing: a clip
                            // that stopped overlapping another joins this
                            // slot, and the clip that left it now belongs
                            // elsewhere. A key left pointing at its old token
                            // would resolve to a cursor this project no
                            // longer justifies — or to one that was dropped,
                            // leaving the clip with no decoder at all.
                            for key in &slot.keys {
                                inner.routes.insert(key.clone(), slot.token.clone());
                            }
                            if slot.primary || !inner.routes.contains_key(&slot.src) {
                                inner.routes.insert(slot.src.clone(), slot.token.clone());
                            }
                            continue;
                        }
                        // Wrong-project cursor: remove it and every route bound
                        // to it, so the rebuild below re-binds the keys instead
                        // of silently serving the previous project's file.
                        //
                        // The handle is moved OUT of the map and dropped AFTER
                        // the lock is released: dropping a decoder kills a
                        // process and joins a thread, and that must never
                        // happen under the cache mutex.
                        let retired = inner.cursors.remove(&slot.token);
                        inner.token_base.remove(&slot.token);
                        inner.routes.retain(|_, tok| tok != &slot.token);
                        drop(inner);
                        drop(retired);
                    }
                }
                // A broken file is broken for every clip that references it: one
                // failure record covers all of this source's slots — but only for
                // the same base. A failure recorded under project A's assets dir
                // must not poison the same-named file under project B's.
                {
                    let mut inner = self.inner.lock();
                    if inner.failed.contains_key(&slot.src) {
                        let failure_current = match inner.failure_base.get(&slot.src) {
                            Some(bound) if base_dependent => *bound == current_base,
                            Some(_) | None => true,
                        };
                        if failure_current || !base_dependent {
                            continue;
                        }
                        // Failed under a different project's base: retry here.
                        inner.failed.remove(&slot.src);
                        inner.failure_base.remove(&slot.src);
                    }
                }
            }
            if Instant::now() >= deadline {
                if !timed_out.contains(&slot.src) {
                    timed_out.push(slot.src.clone());
                }
                continue;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            let path = match resolved {
                Some((path, _)) => path,
                None => {
                    // The source does not belong to this project (or names no
                    // file at all). Record it ONCE and drop any cursor that was
                    // serving it: a foreign file must never keep a live
                    // decoder, and the reason must name the project, the clip
                    // and the asset.
                    let error = match source {
                        SlotSource::Failed(error) => error,
                        SlotSource::Resolved { .. } => {
                            unreachable!("a resolved source takes the other arm")
                        }
                    };
                    let reason = error.to_string();
                    tracing::warn!(
                        target: "native_preview",
                        src = slot.src.as_str(),
                        reason = reason.as_str(),
                        "media source is outside the active project",
                    );
                    let mut inner = self.inner.lock();
                    inner.cursors.remove(&slot.token);
                    inner.token_base.remove(&slot.token);
                    inner.routes.retain(|_, tok| tok != &slot.token);
                    inner.failed.insert(slot.src.clone(), reason);
                    if base_dependent {
                        inner
                            .failure_base
                            .insert(slot.src.clone(), current_base.clone());
                    } else {
                        inner.failure_base.remove(&slot.src);
                    }
                    continue;
                }
            };
            let clip_id = slot.clip_ids.first().cloned().unwrap_or_default();
            match open_provider_with_timeout(&path, remaining, &clip_id, self.decode_config()) {
                Ok(provider) => {
                    let mut inner = self.inner.lock();
                    inner.cursors.insert(slot.token.clone(), provider);
                    if base_dependent {
                        inner
                            .token_base
                            .insert(slot.token.clone(), current_base.clone());
                    } else {
                        inner.token_base.remove(&slot.token);
                    }
                    for key in &slot.keys {
                        inner.routes.insert(key.clone(), slot.token.clone());
                    }
                    if slot.primary || !inner.routes.contains_key(&slot.src) {
                        // The plain-`src` alias answers the lookups that predate
                        // the key migration. It must point at a cursor that
                        // actually opened, so a REFUSED source never inherits
                        // the alias of a sibling slot.
                        inner.routes.insert(slot.src.clone(), slot.token.clone());
                    }
                }
                Err(error) => {
                    // Loud, once per source (Lock 7): a clip that cannot decode
                    // must be attributable, not just black. The typed error
                    // carries the clip, the asset and the project, and its
                    // Display is what the failure map records.
                    let reason = error.to_string();
                    tracing::warn!(
                        target: "native_preview",
                        src = slot.src.as_str(),
                        reason = reason.as_str(),
                        "media source unavailable",
                    );
                    let mut inner = self.inner.lock();
                    inner.failed.insert(slot.src.clone(), reason);
                    if base_dependent {
                        inner
                            .failure_base
                            .insert(slot.src.clone(), current_base.clone());
                    } else {
                        inner.failure_base.remove(&slot.src);
                    }
                }
            }
        }

        let providers = self.build_provider_map();
        MediaSnapshot {
            providers,
            timed_out,
        }
    }

    /// Project the internal `routes -> cursors` indirection into the flat map
    /// the renderer consumes.
    fn build_provider_map(&self) -> HashMap<String, Provider> {
        let inner = self.inner.lock();
        inner
            .routes
            .iter()
            .filter_map(|(key, token)| inner.cursors.get(token).map(|p| (key.clone(), p.clone())))
            .collect()
    }

    /// How many PHYSICAL decoder cursors are live (not the number of keys).
    /// Diagnostics/tests.
    pub fn provider_count(&self) -> usize {
        self.inner.lock().cursors.len()
    }

    /// How many sources are recorded as failing. Diagnostics/tests.
    pub fn failed_count(&self) -> usize {
        self.inner.lock().failed.len()
    }

    /// The recorded failure reason for a source, if any. Diagnostics/tests.
    pub fn failure_reason(&self, src: &str) -> Option<String> {
        self.inner.lock().failed.get(src).cloned()
    }

    /// The sources the CURRENT project needs but that could not be decoded,
    /// sorted for a stable wire order.
    ///
    /// This is what lets a rendered frame say "I painted, but these clips are
    /// missing from me". Without it the diagnostic surface reports the frame as
    /// fully native, which is literally true (a native frame WAS produced) and
    /// actively misleading: the clip the user is looking for was skipped, so the
    /// monitor is black and the readout says `native`. That is a false green
    /// inside the very tool meant to detect false greens.
    ///
    /// Reads the failure map, which `snapshot` prunes to the live project — so a
    /// source that was removed, or a file that has since become decodable and
    /// been re-snapshotted, does not linger here.
    pub fn unresolved_sources(&self) -> Vec<String> {
        let mut out: Vec<String> = self.inner.lock().failed.keys().cloned().collect();
        out.sort();
        out
    }
}

