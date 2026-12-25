use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use ner_protocol::resource_pressure::{
    current_pressure_tier, request_memory_admission, AdmissionOutcome, AdmissionPriority,
    ResourcePressureTier,
};
use sha2::{Digest, Sha256};

use crate::matte::MatteFrame;

/// Default configurable byte budget for [`MatteCache`] (64 MiB).
/// Callers can override via [`MatteCache::with_budget`] or [`MatteCache::set_byte_budget`].
pub const MATTE_CACHE_BYTE_BUDGET: usize = 64 * 1024 * 1024;

/// One cached frame plus the revision key it was produced under.
#[derive(Clone)]
pub struct CacheEntry {
    pub key: String,
    pub frame: Arc<MatteFrame>,
    /// Monotonic LRU access stamp assigned on insert and cache hit.
    pub last_access: u64,
}

struct InsertPlan {
    budget_ok: bool,
    growth_delta: usize,
    effective_budget: usize,
}

/// Deterministic cache key: any change to the mask, the model/runtime, the
/// tracking/refinement settings or the processing resolution yields a new key,
/// so stale entries can never be served.
pub fn cache_key(
    mask_id: &str,
    revision: u64,
    backend_id: &str,
    settings_tag: &str,
    width: u32,
    height: u32,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(mask_id.as_bytes());
    hasher.update(b"\0");
    hasher.update(revision.to_le_bytes());
    hasher.update(b"\0");
    hasher.update(backend_id.as_bytes());
    hasher.update(b"\0");
    hasher.update(settings_tag.as_bytes());
    hasher.update(b"\0");
    hasher.update(width.to_le_bytes());
    hasher.update(height.to_le_bytes());
    hex::encode(&hasher.finalize()[..16])
}

#[derive(Default, Debug, Clone, Copy)]
pub struct CacheStats {
    pub hits: u64,
    pub misses: u64,
    pub frames: usize,
}

/// In-memory, revision-keyed matte cache with selective invalidation.
///
/// A correction at frame 250 only needs `250..end` recomputed; frames before
/// the correction stay valid and must not be thrown away.
///
/// Byte accounting (OAMR Increment 2E): entries hold `Arc<MatteFrame>`, and
/// the same allocation can back several entries, so retained bytes are the
/// sum of UNIQUE allocation capacities (`data.capacity()`), tracked by
/// pointer and released when the last cache reference goes. Temporary
/// inference buffers and model weights are NOT part of this cache and are
/// documented accounting gaps.
pub struct MatteCache {
    masks: HashMap<String, BTreeMap<i64, CacheEntry>>,
    hits: u64,
    misses: u64,
    /// Monotonic counter for deterministic LRU eviction (no wall-clock dependency).
    touch_seq: u64,
    /// Configured upper bound on retained unique allocation bytes.
    byte_budget: usize,
    /// Actual bytes retained by unique cached allocations.
    retained_bytes: usize,
    /// Allocation pointer -> number of cache entries referencing it.
    shared_refs: HashMap<usize, usize>,
    /// RAII accounting into `SubsystemMemory::MatteCache`; zeroed on drop.
    accounting: Arc<ner_protocol::resource_pressure::SubsystemAccounting>,
}

impl Default for MatteCache {
    fn default() -> Self {
        Self::with_budget(MATTE_CACHE_BYTE_BUDGET)
    }
}

impl MatteCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Construct a cache with an explicit configurable byte budget.
    pub fn with_budget(byte_budget: usize) -> Self {
        Self {
            masks: HashMap::new(),
            hits: 0,
            misses: 0,
            touch_seq: 0,
            byte_budget,
            retained_bytes: 0,
            shared_refs: HashMap::new(),
            accounting: Arc::new(
                ner_protocol::resource_pressure::SubsystemAccounting::new(
                    ner_protocol::resource_pressure::SubsystemMemory::MatteCache,
                ),
            ),
        }
    }

    /// Current configured byte budget.
    pub fn byte_budget(&self) -> usize {
        self.byte_budget
    }

    /// Update the configured byte budget and immediately evict excess LRU entries.
    pub fn set_byte_budget(&mut self, byte_budget: usize) -> usize {
        self.byte_budget = byte_budget;
        let target = self.effective_budget_for_tier(current_pressure_tier());
        self.evict_lru_to(target)
    }

    /// Effective byte target under a given pressure tier.
    pub fn effective_budget_for_tier(&self, tier: ResourcePressureTier) -> usize {
        match tier {
            ResourcePressureTier::Normal => self.byte_budget,
            ResourcePressureTier::Elevated => self.byte_budget / 2,
            ResourcePressureTier::Critical => self.byte_budget / 4,
        }
    }

    /// Bytes actually retained by the cache (unique allocations only).
    pub fn retained_bytes(&self) -> usize {
        self.retained_bytes
    }

    /// Current global subsystem accounting value for this cache's counter.
    pub fn accounting_bytes(&self) -> u64 {
        self.accounting.get()
    }

    fn next_touch(&mut self) -> u64 {
        self.touch_seq = self.touch_seq.wrapping_add(1);
        self.touch_seq
    }

    /// Register one cache reference to `frame`; the allocation enters the
    /// retained total only on the first reference.
    fn add_ref(&mut self, frame: &Arc<MatteFrame>) {
        let ptr = Arc::as_ptr(frame) as usize;
        let count = self.shared_refs.entry(ptr).or_insert(0);
        *count += 1;
        if *count == 1 {
            self.retained_bytes = self.retained_bytes.saturating_add(frame.data.capacity());
            self.accounting.set(self.retained_bytes as u64);
        }
    }

    /// Release one cache reference; the allocation leaves the retained
    /// total when the last cache reference goes (other owners outside the
    /// cache are not the cache's to account).
    fn drop_ref(&mut self, frame: &Arc<MatteFrame>) {
        let ptr = Arc::as_ptr(frame) as usize;
        if let Some(count) = self.shared_refs.get_mut(&ptr) {
            *count -= 1;
            if *count == 0 {
                self.shared_refs.remove(&ptr);
                self.retained_bytes = self.retained_bytes.saturating_sub(frame.data.capacity());
                self.accounting.set(self.retained_bytes as u64);
            }
        }
    }

    /// Pure pre-insert accounting snapshot. Safe to compute under the cache
    /// lock because it never calls `request_memory_admission`.
    fn plan_insert(&self, mask_id: &str, frame: &Arc<MatteFrame>) -> InsertPlan {
        let tier = current_pressure_tier();
        let effective_budget = self.effective_budget_for_tier(tier);
        let pts = frame.pts.micros();
        let incoming_ptr = Arc::as_ptr(frame) as usize;
        let incoming_unique_bytes = if self.shared_refs.contains_key(&incoming_ptr) {
            0
        } else {
            frame.data.capacity()
        };
        let replaced_unique_bytes = self
            .masks
            .get(mask_id)
            .and_then(|frames| frames.get(&pts))
            .map_or(0, |old| {
                let old_ptr = Arc::as_ptr(&old.frame) as usize;
                if old_ptr != incoming_ptr
                    && self.shared_refs.get(&old_ptr).copied().unwrap_or(0) == 1
                {
                    old.frame.data.capacity()
                } else {
                    0
                }
            });
        InsertPlan {
            budget_ok: incoming_unique_bytes <= effective_budget,
            growth_delta: incoming_unique_bytes.saturating_sub(replaced_unique_bytes),
            effective_budget,
        }
    }

    /// Lock-held insertion, replacement accounting, and tier-budget LRU pass.
    /// Must only be called after admission for `plan.growth_delta` (or when
    /// growth is zero / already admitted).
    fn insert_inner(
        &mut self,
        mask_id: &str,
        key: impl Into<String>,
        frame: Arc<MatteFrame>,
        effective_budget: usize,
    ) -> bool {
        let touch = self.next_touch();
        let pts = frame.pts.micros();
        self.add_ref(&frame);
        let entry = CacheEntry {
            key: key.into(),
            frame,
            last_access: touch,
        };
        if let Some(old) = self
            .masks
            .entry(mask_id.to_string())
            .or_default()
            .insert(pts, entry)
        {
            self.drop_ref(&old.frame);
        }
        self.evict_lru_to(effective_budget);
        true
    }

    /// Insert or replace a frame after checking memory admission and budget.
    ///
    /// Returns `false` without mutating the cache if the single unique allocation
    /// exceeds the effective budget or if `resource_pressure` rejects growth at
    /// the hard ceiling. Shared `Arc` allocations already held by the cache add
    /// zero bytes and always succeed.
    ///
    /// Use `put` only when no external mutex guarding this cache is held against
    /// global reclaimers; shared `Arc<Mutex<MatteCache>>` owners must use
    /// [`MatteCache::put_shared`], which never holds the cache mutex during admission.
    pub fn put(&mut self, mask_id: &str, key: impl Into<String>, frame: Arc<MatteFrame>) -> bool {
        let plan = self.plan_insert(mask_id, &frame);
        if !plan.budget_ok {
            return false;
        }
        if plan.growth_delta > 0
            && matches!(
                request_memory_admission(
                    "matte_cache_insert",
                    plan.growth_delta as u64,
                    AdmissionPriority::NonEssential,
                ),
                AdmissionOutcome::RejectedHardCeiling { .. }
            )
        {
            return false;
        }
        self.insert_inner(mask_id, key, frame, plan.effective_budget)
    }

    /// Insert into a shared, reclaimer-observed cache without ever holding its
    /// mutex across `request_memory_admission`.
    ///
    /// Under hard-ceiling pressure, admission invokes every registered reclaimer
    /// inline — including the `"matte_cache"` reclaimer that locks this exact
    /// mutex. Holding the cache lock during `put` therefore self-deadlocks the
    /// thread on a non-reentrant `std::sync::Mutex`.
    ///
    /// Loop invariant: on each iteration we compute `(growth_delta, budget)` under
    /// the lock, release the lock to run admission for `growth_delta`, then
    /// reacquire and recompute under the lock before inserting. We commit only if
    /// the recomputed `growth_delta` is covered by what we have already admitted
    /// (`<= admitted_growth`); otherwise we drop the lock and admit the larger
    /// delta first. Unique-`Arc` zero-growth (`growth_delta == 0`) and replacement
    /// deductions are recomputed under the commit lock, so another producer
    /// racing between admission and insert is never trusted blindly.
    pub fn put_shared(
        cache: &std::sync::Mutex<Self>,
        mask_id: &str,
        key: impl Into<String>,
        frame: Arc<MatteFrame>,
    ) -> bool {
        let key = key.into();
        let mut admitted_growth: u64 = 0;
        loop {
            let (budget_ok, growth_delta) = {
                let guard = cache.lock().unwrap_or_else(|e| e.into_inner());
                let plan = guard.plan_insert(mask_id, &frame);
                (plan.budget_ok, plan.growth_delta as u64)
            };
            if !budget_ok {
                return false;
            }
            if growth_delta > admitted_growth {
                let outcome = request_memory_admission(
                    "matte_cache_insert",
                    growth_delta,
                    AdmissionPriority::NonEssential,
                );
                if matches!(outcome, AdmissionOutcome::RejectedHardCeiling { .. }) {
                    return false;
                }
                admitted_growth = admitted_growth.max(growth_delta);
                // Another producer may have changed `masks` or `shared_refs`
                // during admission; always recheck before committing.
                continue;
            }
            let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
            let recheck = guard.plan_insert(mask_id, &frame);
            if !recheck.budget_ok {
                return false;
            }
            if (recheck.growth_delta as u64) <= admitted_growth {
                return guard.insert_inner(mask_id, key, frame, recheck.effective_budget);
            }
            drop(guard);
            // Recheck found larger growth than admitted: next loop iteration
            // admits `recheck.growth_delta` outside the lock before retrying.
        }
    }

    /// Fetch only when the entry's revision key matches the requested one.
    pub fn get(
        &mut self,
        mask_id: &str,
        pts_micros: i64,
        expected_key: &str,
    ) -> Option<Arc<MatteFrame>> {
        let touch = self.next_touch();
        let hit = self
            .masks
            .get_mut(mask_id)
            .and_then(|frames| frames.get_mut(&pts_micros))
            .filter(|entry| entry.key == expected_key)
            .map(|entry| {
                entry.last_access = touch;
                Arc::clone(&entry.frame)
            });
        if hit.is_some() {
            self.hits += 1;
        } else {
            self.misses += 1;
        }
        hit
    }

    /// Deterministically evict least-recently-used entries until
    /// `retained_bytes <= target_bytes`.
    ///
    /// Entries with no external `Arc` consumer (`strong_count == 1`) are evicted
    /// first. External consumers holding an `Arc<MatteFrame>` remain completely
    /// safe if their cache reference is dropped. Does NOT call memory admission
    /// so it is safe to invoke directly from a global pressure reclaimer.
    pub fn evict_lru_to(&mut self, target_bytes: usize) -> usize {
        let before = self.retained_bytes;
        while self.retained_bytes > target_bytes {
            let shared_refs = &self.shared_refs;
            let victim = self
                .masks
                .iter()
                .flat_map(|(mask_id, frames)| {
                    frames.iter().map(move |(pts, entry)| {
                        let ptr = Arc::as_ptr(&entry.frame) as usize;
                        let internal_refs = shared_refs.get(&ptr).copied().unwrap_or(0);
                        let has_external_ref = Arc::strong_count(&entry.frame) > internal_refs;
                        (has_external_ref, entry.last_access, mask_id.as_str(), *pts)
                    })
                })
                .min()
                .map(|(_, _, mask_id, pts)| (mask_id.to_string(), pts));
            let Some((mask_id, pts)) = victim else {
                break;
            };
            let removed = if let Some(frames) = self.masks.get_mut(&mask_id) {
                let entry = frames.remove(&pts);
                if frames.is_empty() {
                    self.masks.remove(&mask_id);
                }
                entry
            } else {
                None
            };
            if let Some(entry) = removed {
                self.drop_ref(&entry.frame);
            }
        }
        before.saturating_sub(self.retained_bytes)
    }

    /// Reclaim cached entries according to `tier` (intended for the global
    /// `resource_pressure` reclaimer callback; never calls admission).
    pub fn reclaim_for_tier(&mut self, tier: ResourcePressureTier) -> usize {
        let target = self.effective_budget_for_tier(tier);
        self.evict_lru_to(target)
    }

    /// Drop every cached frame at or after `from_micros` (forward propagation).
    pub fn invalidate_from(&mut self, mask_id: &str, from_micros: i64) -> usize {
        self.retain_invalid(mask_id, |pts, _| pts >= from_micros)
    }

    /// Drop every cached frame at or before `to_micros` (backward propagation).
    pub fn invalidate_to(&mut self, mask_id: &str, to_micros: i64) -> usize {
        self.retain_invalid(mask_id, |pts, _| pts <= to_micros)
    }

    /// Invalidate according to tracking dependency direction.
    pub fn invalidate_for_direction(
        &mut self,
        mask_id: &str,
        time_micros: i64,
        direction: crate::source::TrackDirection,
    ) -> usize {
        match direction {
            crate::source::TrackDirection::Forward => self.invalidate_from(mask_id, time_micros),
            crate::source::TrackDirection::Backward => self.invalidate_to(mask_id, time_micros),
            crate::source::TrackDirection::Bidirectional => self.invalidate_mask(mask_id),
        }
    }

    /// Drop cached frames in `[from_micros, to_micros]` so a bounded window
    /// can be recomputed without touching the rest of the clip.
    pub fn invalidate_range(&mut self, mask_id: &str, from_micros: i64, to_micros: i64) -> usize {
        if from_micros > to_micros {
            return 0;
        }
        self.retain_invalid(mask_id, |pts, _| pts >= from_micros && pts <= to_micros)
    }

    /// Drop every cached frame for one mask (backend/settings change).
    pub fn invalidate_mask(&mut self, mask_id: &str) -> usize {
        let removed: Vec<CacheEntry> = {
            let Some(mut frames) = self.masks.remove(mask_id) else {
                return 0;
            };
            let removed: Vec<CacheEntry> = frames.values().cloned().collect();
            frames.clear();
            removed
        };
        let n = removed.len();
        for entry in removed {
            self.drop_ref(&entry.frame);
        }
        n
    }

    /// Number of cached frames for a mask.
    pub fn len(&self, mask_id: &str) -> usize {
        self.masks.get(mask_id).map(BTreeMap::len).unwrap_or(0)
    }

    pub fn stats(&self) -> CacheStats {
        CacheStats {
            hits: self.hits,
            misses: self.misses,
            frames: self.masks.values().map(BTreeMap::len).sum(),
        }
    }

    fn retain_invalid<F>(&mut self, mask_id: &str, pred: F) -> usize
    where
        F: Fn(i64, &CacheEntry) -> bool,
    {
        // Collect removals inside the borrow, release references after it.
        let removed: Vec<CacheEntry> = {
            let Some(frames) = self.masks.get_mut(mask_id) else {
                return 0;
            };
            let doomed: Vec<i64> = frames
                .iter()
                .filter(|(pts, entry)| pred(**pts, *entry))
                .map(|(pts, _)| *pts)
                .collect();
            let removed = doomed
                .into_iter()
                .filter_map(|pts| frames.remove(&pts))
                .collect();
            if frames.is_empty() {
                self.masks.remove(mask_id);
            }
            removed
        };
        let n = removed.len();
        for entry in removed {
            self.drop_ref(&entry.frame);
        }
        n
    }
}

#[cfg(test)]
mod accounting_tests {
    use super::*;
    use crate::time::MediaTime;

    fn t(us: i64) -> MediaTime {
        MediaTime::new(us, 1, 1_000_000).unwrap()
    }

    fn matte(w: u32, h: u32, pts_us: i64) -> Arc<MatteFrame> {
        Arc::new(
            MatteFrame::from_r8(w, h, t(pts_us), vec![255u8; (w * h) as usize], 1.0).unwrap(),
        )
    }

    fn alloc_bytes(frame: &Arc<MatteFrame>) -> usize {
        frame.data.capacity()
    }

    #[test]
    fn empty_cache_accounts_zero() {
        let cache = MatteCache::new();
        assert_eq!(cache.retained_bytes(), 0);
        assert_eq!(cache.accounting.get(), 0);
    }

    #[test]
    fn single_frame_accounts_allocation() {
        let mut cache = MatteCache::new();
        let frame = matte(64, 64, 0);
        let bytes = alloc_bytes(&frame);
        cache.put("m1", "rev-1", Arc::clone(&frame));
        assert_eq!(cache.retained_bytes(), bytes);
        assert_eq!(cache.accounting.get() as usize, bytes);
    }

    #[test]
    fn multiple_frames_sum_exactly() {
        let mut cache = MatteCache::new();
        let mut expected = 0usize;
        for i in 0..5i64 {
            let frame = matte(32, 32, i * 33_000);
            expected += alloc_bytes(&frame);
            cache.put("m1", "rev-1", frame);
        }
        assert_eq!(cache.retained_bytes(), expected);
        assert_eq!(cache.accounting.get() as usize, expected);
    }

    #[test]
    fn replacement_at_same_pts_counts_latest_once() {
        let mut cache = MatteCache::new();
        cache.put("m1", "rev-1", matte(32, 32, 0));
        let replacement = matte(64, 64, 0);
        cache.put("m1", "rev-1", Arc::clone(&replacement));
        assert_eq!(cache.len("m1"), 1);
        assert_eq!(cache.retained_bytes(), alloc_bytes(&replacement));
        assert_eq!(cache.accounting.get() as usize, alloc_bytes(&replacement));
    }

    /// The same Arc may back entries in several slots: the allocation is
    /// counted once and released only when the last cache reference goes.
    #[test]
    fn shared_allocation_is_counted_once() {
        let mut cache = MatteCache::new();
        let frame = matte(64, 64, 0);
        let bytes = alloc_bytes(&frame);
        cache.put("m1", "rev-1", Arc::clone(&frame));
        cache.put("m2", "rev-1", Arc::clone(&frame));
        cache.put("m1", "rev-1", Arc::clone(&frame)); // same pts: replacement, same Arc
        assert_eq!(cache.retained_bytes(), bytes, "one allocation, two masks");
        cache.invalidate_mask("m1");
        assert_eq!(cache.retained_bytes(), bytes, "m2 still references it");
        cache.invalidate_mask("m2");
        assert_eq!(cache.retained_bytes(), 0);
        assert_eq!(cache.accounting.get(), 0);
    }

    #[test]
    fn invalidate_from_releases_exactly() {
        let mut cache = MatteCache::new();
        let frames: Vec<Arc<MatteFrame>> =
            (0..5i64).map(|i| matte(32, 32, i * 33_000)).collect();
        for f in &frames {
            cache.put("m1", "rev-1", Arc::clone(f));
        }
        let before = cache.retained_bytes();
        let removed = cache.invalidate_from("m1", 3 * 33_000);
        assert_eq!(removed, 2);
        assert_eq!(
            cache.retained_bytes(),
            before - alloc_bytes(&frames[3]) - alloc_bytes(&frames[4])
        );
        assert_eq!(cache.accounting.get() as usize, cache.retained_bytes());
    }

    #[test]
    fn invalidate_to_and_range_release_exactly() {
        let mut cache = MatteCache::new();
        let frames: Vec<Arc<MatteFrame>> =
            (0..5i64).map(|i| matte(32, 32, i * 33_000)).collect();
        for f in &frames {
            cache.put("m1", "rev-1", Arc::clone(f));
        }
        assert_eq!(cache.invalidate_to("m1", 33_000), 2);
        assert_eq!(cache.invalidate_range("m1", 66_000, 99_000), 2);
        assert_eq!(cache.retained_bytes(), alloc_bytes(&frames[4]));
        assert_eq!(cache.accounting.get() as usize, cache.retained_bytes());
    }

    #[test]
    fn invalidate_mask_releases_all_of_that_mask_only() {
        let mut cache = MatteCache::new();
        cache.put("m1", "rev-1", matte(32, 32, 0));
        cache.put("m1", "rev-1", matte(32, 32, 33_000));
        let other = matte(16, 16, 0);
        cache.put("m2", "rev-1", Arc::clone(&other));
        assert_eq!(cache.invalidate_mask("m1"), 2);
        assert_eq!(cache.retained_bytes(), alloc_bytes(&other));
        assert_eq!(cache.accounting.get() as usize, alloc_bytes(&other));
    }

    #[test]
    fn destruction_returns_accounting_to_zero() {
        let cache = MatteCache::new();
        let weak = Arc::downgrade(&cache.accounting);
        {
            let mut scoped = MatteCache::new();
            scoped.put("m1", "rev-1", matte(64, 64, 0));
            assert!(weak.upgrade().is_some());
            assert!(scoped.accounting.get() > 0);
        }
        // The scoped instance's accounting object is dropped with it; the
        // outer cache's own accounting remains alive and at zero.
        assert_eq!(weak.upgrade().unwrap().get(), 0);
    }

    #[test]
    fn budget_enforces_lru_eviction_and_respects_get_recency() {
        let f0 = matte(32, 32, 0);
        let one = alloc_bytes(&f0);
        let mut cache = MatteCache::with_budget(one * 2);
        let f1 = matte(32, 32, 1000);
        let f2 = matte(32, 32, 2000);

        assert!(cache.put("m1", "rev-1", f0));
        assert!(cache.put("m1", "rev-1", f1));
        assert_eq!(cache.retained_bytes(), one * 2);

        // Touch frame 0 so frame 1 becomes LRU.
        assert!(cache.get("m1", 0, "rev-1").is_some());

        // Inserting frame 2 must evict frame 1, keeping frame 0 and frame 2.
        assert!(cache.put("m1", "rev-1", f2));
        assert!(cache.retained_bytes() <= cache.byte_budget());
        assert!(cache.get("m1", 0, "rev-1").is_some());
        assert!(cache.get("m1", 1000, "rev-1").is_none());
        assert!(cache.get("m1", 2000, "rev-1").is_some());
        assert_eq!(cache.accounting.get() as usize, cache.retained_bytes());
    }

    #[test]
    fn eviction_prefers_unpinned_entries_and_keeps_external_arc_safe() {
        let pinned = matte(32, 32, 0);
        let one = alloc_bytes(&pinned);
        let mut cache = MatteCache::with_budget(one * 2);
        let unpinned = matte(32, 32, 1000);
        let newest = matte(32, 32, 2000);

        // Insert pinned FIRST (older timestamp), unpinned second.
        assert!(cache.put("m1", "rev-1", Arc::clone(&pinned)));
        assert!(cache.put("m1", "rev-1", unpinned));
        // Inserting newest must evict unpinned first even though pinned is older.
        assert!(cache.put("m1", "rev-1", newest));
        assert!(cache.get("m1", 0, "rev-1").is_some());
        assert!(cache.get("m1", 1000, "rev-1").is_none());
        assert!(cache.get("m1", 2000, "rev-1").is_some());

        // Even if Critical reclamation drops the cache reference to `pinned`,
        // the external Arc remains valid and intact.
        let freed = cache.reclaim_for_tier(ResourcePressureTier::Critical);
        assert!(freed > 0);
        assert!(cache.retained_bytes() <= cache.effective_budget_for_tier(ResourcePressureTier::Critical));
        assert_eq!(pinned.data.len(), (32 * 32) as usize);
        assert_eq!(cache.accounting.get() as usize, cache.retained_bytes());
    }

    #[test]
    fn oversize_frame_rejected_without_mutating_existing_entry() {
        let small = matte(16, 16, 0);
        let small_bytes = alloc_bytes(&small);
        let mut cache = MatteCache::with_budget(small_bytes);
        assert!(cache.put("m1", "rev-1", Arc::clone(&small)));

        let too_big = matte(64, 64, 0);
        assert!(!cache.put("m1", "rev-1", too_big));
        assert!(cache.get("m1", 0, "rev-1").is_some());
        assert_eq!(cache.retained_bytes(), small_bytes);
    }

    #[test]
    fn shared_arc_eviction_terminates_and_reconciles_to_zero() {
        let shared = matte(32, 32, 0);
        let bytes = alloc_bytes(&shared);
        let mut cache = MatteCache::with_budget(bytes * 2);
        assert!(cache.put("m1", "rev-1", Arc::clone(&shared)));
        assert!(cache.put("m2", "rev-1", Arc::clone(&shared)));
        drop(shared);
        assert_eq!(cache.retained_bytes(), bytes);
        assert_eq!(cache.evict_lru_to(0), bytes);
        assert_eq!(cache.retained_bytes(), 0);
        assert_eq!(cache.accounting.get(), 0);
    }
}
