//! Frame cache — tiers + real RGBA frame storage.
//!
//! Port of `preview-cache/*` invalidation rules (N4). TS colors are preserved:
//! green baked / yellow cached / red uncached. Storage moves from OPFS/IDB to
//! native memory (native FS backing is a later N12/N13 step) and — unlike the
//! TS stub this replaces — actually *holds* rasterized frames so the preview
//! loop can skip re-rendering.
//!
//! TS sources (frozen): `render/preview-cache/*` (invalidation + tiers),
//! `render/frame-cache.ts`. Behaviour mirrored: any clip edit drops baked/
//! cached coverage at/after the edit time.
//!
//! Frames are keyed by *quantized frame index* + render size, because video is
//! discrete: the preview shows the frame for its index, and two different
//! preview sizes must never collide.
//!
//! Wave 2C-2 adds the precision axis to that identity. A cache entry carries
//! both the rendering profile that produced it and the exact CPU payload
//! format. An RGBA8 sRGB straight artifact is a legitimate fast-profile cache
//! entry and a legitimate RGBA8 *boundary* artifact, but it is never a valid
//! FP16 cache hit. A profile change clears the cache; a format mismatch is a
//! miss, not a conversion.

use std::collections::{HashMap, VecDeque};

use ner_protocol::rendering_profile::RenderingProfile;
use ner_protocol::resource_pressure::{
    current_pressure_tier, check_memory_budget_no_reclaim, MemoryBudgetCheck,
    ResourcePressureTier, SubsystemAccounting, SubsystemMemory,
};

use crate::scene::DEFAULT_FPS;

/// Exact CPU pixel representation held by a cache entry.
///
/// This is deliberately not inferred from the byte length or from the
/// consumer's rendering profile. The shell's RGBA8 boundary conversion is a
/// real RGBA8 artifact even when the frame was rendered in FP16; promoting it
/// to an FP16 cache hit would silently change precision and colour semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CachePixelFormat {
    /// Packed 8 bits/channel sRGB pixels with straight alpha.
    Rgba8SrgbStraight,
    /// Packed half-float linear-light pixels with premultiplied alpha.
    Rgba16FloatLinearPremultiplied,
}

impl CachePixelFormat {
    /// The working CPU format for a production rendering profile.
    pub const fn from_profile(profile: RenderingProfile) -> Self {
        match profile {
            RenderingProfile::Rgba8Fast => Self::Rgba8SrgbStraight,
            RenderingProfile::Rgba16FloatQuality => Self::Rgba16FloatLinearPremultiplied,
        }
    }

    /// Stable spelling for diagnostics.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rgba8SrgbStraight => "rgba8_srgb_straight",
            Self::Rgba16FloatLinearPremultiplied => "rgba16_float_linear_premultiplied",
        }
    }

    pub const fn bytes_per_pixel(self) -> u8 {
        match self {
            Self::Rgba8SrgbStraight => 4,
            Self::Rgba16FloatLinearPremultiplied => 8,
        }
    }
}

/// One cached rasterized frame.
///
/// `format` is part of the frame's identity, not a hint. It travels with the
/// bytes so a profile change or a boundary conversion can never make an
/// RGBA8 payload look like FP16 working data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub format: CachePixelFormat,
}

impl RgbaFrame {
    /// Construct the historical fast-profile RGBA8 payload.
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self::new_with_format(width, height, rgba, CachePixelFormat::Rgba8SrgbStraight)
    }

    /// Construct a frame with an explicit CPU pixel format.
    pub fn new_with_format(
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        format: CachePixelFormat,
    ) -> Self {
        Self {
            width,
            height,
            rgba,
            format,
        }
    }

    /// Bytes held by this frame (memory accounting for stats).
    pub fn byte_len(&self) -> usize {
        self.rgba.len()
    }
}

/// The content era a cache entry belongs to: one sequence at one snapshot
/// revision and one exact timebase (R0-B2 / R0.1 rendered identity).
///
/// `FrameKey` names a frame inside an era; this names the era. An entry is
/// never served outside the era it was inserted in, so a sequence revision,
/// timebase or (via the profile on `FrameKey`) rendering-profile change is a
/// guaranteed miss even if the frame index and geometry coincide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheIdentity {
    pub sequence_id: String,
    pub revision: u64,
    pub timebase_num: i64,
    pub timebase_den: i64,
}

impl CacheIdentity {
    pub fn new(
        sequence_id: impl Into<String>,
        revision: u64,
        rate: octavius_core::time::FrameRate,
    ) -> Self {
        Self {
            sequence_id: sequence_id.into(),
            revision,
            timebase_num: rate.num,
            timebase_den: rate.den,
        }
    }

    /// The empty era used before the shell installs the real one. It is a
    /// real, comparable identity - not a wildcard - so an uninstalled
    /// identity can never serve a key from another era.
    pub fn unset() -> Self {
        Self {
            sequence_id: String::new(),
            revision: 0,
            timebase_num: 0,
            timebase_den: 1,
        }
    }
}

/// One cache entry: the rasterized frame plus its **lazily-produced PNG bytes**.
///
/// I.4 sets the removal condition for the per-frame base64 loop: the diagnostic
/// transport may stay, but it must not re-encode on every cache hit. Keeping the
/// encoding next to the frame (rather than in a side table) means eviction,
/// invalidation and `clear` cannot leave the two out of sync — a stale encoded
/// blob is impossible by construction.
#[derive(Debug, Clone)]
struct CacheEntry {
    frame: RgbaFrame,
    /// PNG encoding of `frame.rgba`. `None` until the first consumer asks for it.
    png: Option<Vec<u8>>,
    /// The identity epoch this entry was inserted under. A lookup in another
    /// epoch is a miss even before `set_identity` clears (defence in depth).
    identity_epoch: u64,
    /// Timeline span `[span_start_ms, span_end_ms)` this frame covers,
    /// recorded at insert (from the fps in force then). Eviction
    /// rebuilds `cached_ranges` from retained entries' spans, so
    /// coverage can never outlive the frames it describes.
    span_start_ms: f64,
    span_end_ms: f64,
}

/// N4 cache-bar colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheTier {
    Baked,
    Cached,
    Uncached,
}

/// Identity of one cached frame: the quantized frame index plus render size.
///
/// `width`/`height` are the DELIVERED (output) size; `raster_width`/
/// `raster_height` are the size the scene was internally rasterized at. Both
/// participate because a Half-raster live frame and a Full-raster still at
/// the same output size are different pixels and must never collide — the
/// whole point of the live/parked quality split.
///
/// Constructors default the raster size to the output size (the Full still:
/// raster == output). Live Half renders MUST go through [`FrameKey::with_raster`]
/// so their entries cannot shadow — or be shadowed by — Full stills.
///
/// The profile and pixel format are part of the same identity. Switching from
/// `Rgba8Fast` to `Rgba16FloatQuality` changes the key, and
/// [`FrameCache::set_profile`] additionally clears entries from the previous
/// profile so stale artifacts cannot survive under a new key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FrameKey {
    pub frame_index: i64,
    pub width: u32,
    pub height: u32,
    pub raster_width: u32,
    pub raster_height: u32,
    pub profile: RenderingProfile,
    pub pixel_format: CachePixelFormat,
}

impl FrameKey {
    pub fn new(frame_index: i64, width: u32, height: u32) -> Self {
        Self {
            frame_index,
            width,
            height,
            raster_width: width,
            raster_height: height,
            profile: RenderingProfile::Rgba8Fast,
            pixel_format: CachePixelFormat::Rgba8SrgbStraight,
        }
    }

    /// Re-key this entry for the raster size it was actually rendered at.
    /// A Half entry and a Full entry for the same frame and output size are
    /// different pixels; this is what keeps them apart.
    pub fn with_raster(mut self, raster_width: u32, raster_height: u32) -> Self {
        self.raster_width = raster_width;
        self.raster_height = raster_height;
        self
    }

    /// Re-key this entry for a production rendering profile and its working
    /// CPU format. This is the only constructor that produces an FP16 key.
    pub fn with_profile(mut self, profile: RenderingProfile) -> Self {
        self.profile = profile;
        self.pixel_format = CachePixelFormat::from_profile(profile);
        self
    }

    /// Re-key an RGBA8 boundary artifact produced while a profile was active.
    ///
    /// The profile is retained for invalidation, but the payload is explicitly
    /// RGBA8. A quality-profile boundary artifact therefore cannot satisfy a
    /// quality-profile FP16 lookup.
    pub fn with_payload_format(mut self, profile: RenderingProfile, format: CachePixelFormat) -> Self {
        self.profile = profile;
        self.pixel_format = format;
        self
    }

    /// Quantize an absolute time onto the project's frame grid.
    ///
    /// Video is discrete, so the preview serves the frame for its index rather
    /// than a unique key per continuous timestamp — that is what makes the
    /// cache hit at all during scrub/playback.
    ///
    /// Floor semantics: frame `idx` owns `[idx/fps, (idx+1)/fps)`, the
    /// same mapping as insert spans, `tier_at`, `scene::frame_index_at`
    /// and the shell's exact-rational `FrameRate::frame_at_ms`. (This
    /// previously used `round()`, which disagreed with all of them in
    /// every frame's second half — `invalidate_from_ms` then spared
    /// the frame containing the edit time.)
    pub fn at_time(time_ms: f64, fps: f64, width: u32, height: u32) -> Self {
        let safe_fps = if fps > 0.0 { fps } else { DEFAULT_FPS };
        Self::new((time_ms / 1000.0 * safe_fps).floor() as i64, width, height)
    }
}

/// Default number of frames retained (~55 MB at 640×360 RGBA).
pub const DEFAULT_FRAME_CACHE_CAPACITY: usize = 60;

/// The DEFAULT byte budget for the frame cache.
///
/// The count capacity alone is not a memory bound: a 640×360 RGBA frame is
/// ~0.9 MB, but a 1920×1080 one is ~8.3 MB, and each cached frame may also
/// carry a PNG encoding. 60 frames is therefore ~55 MB at the small raster
/// and ~500 MB at HD — the same "capacity" number, a 9× different
/// footprint.
///
/// The byte budget is the real bound. The count capacity stays as a
/// secondary limit so the small-raster case does not keep hundreds of
/// tiny frames alive.
///
/// This is the SHARED PREVIEW budget (C9.9/C9.11). The GPU-side budget is
/// separate and lives with the renderer — the two must not be conflated,
/// because the GPU holds textures and mapped buffers, not decoded RGBA.
pub const DEFAULT_FRAME_CACHE_BYTE_BUDGET: usize = 128 * 1024 * 1024;

/// Bounded, keyed frame store with tier reporting and edit invalidation.
#[derive(Debug)]
pub struct FrameCache {
    frames: HashMap<FrameKey, CacheEntry>,
    /// Insertion order, used for FIFO eviction.
    order: VecDeque<FrameKey>,
    capacity: usize,
    /// The byte budget: the cache evicts until the total held bytes fit.
    byte_budget: usize,
    /// The running total of the bytes held, so eviction does not have to
    /// re-sum the whole map on every insert.
    bytes_held: usize,
    baked_up_to_ms: f64,
    cached_ranges: Vec<(f64, f64)>,
    /// Project revision; bumping it invalidates everything (native stand-in for
    /// TS hash invalidation — cheaper than hashing the whole project).
    revision: u64,
    /// Authoritative rendering profile this cache may serve. Any other
    /// profile is a hard miss, and changing it clears the cache.
    profile: RenderingProfile,
    /// Exact CPU payload format this cache may hold. Derived from `profile`
    /// for working frames; RGBA8 boundary artifacts are not cacheable under
    /// the FP16 profile.
    pixel_format: CachePixelFormat,
    /// The content era this cache serves (R0-B2). Entries carry the epoch;
    /// a change clears and increments, so no entry outlives its era.
    identity: CacheIdentity,
    identity_epoch: u64,
    accounting: SubsystemAccounting,
}

impl Default for FrameCache {
    fn default() -> Self {
        Self::new(DEFAULT_FRAME_CACHE_CAPACITY)
    }
}

impl FrameCache {
    pub fn new(capacity: usize) -> Self {
        Self::with_byte_budget(capacity, DEFAULT_FRAME_CACHE_BYTE_BUDGET)
    }

    /// A cache with an explicit count capacity AND an explicit byte budget.
    pub fn with_byte_budget(capacity: usize, byte_budget: usize) -> Self {
        Self {
            frames: HashMap::new(),
            order: VecDeque::new(),
            capacity: capacity.max(1),
            byte_budget: byte_budget.max(1),
            bytes_held: 0,
            baked_up_to_ms: 0.0,
            cached_ranges: Vec::new(),
            revision: 0,
            profile: RenderingProfile::Rgba8Fast,
            pixel_format: CachePixelFormat::Rgba8SrgbStraight,
            identity: CacheIdentity::unset(),
            identity_epoch: 0,
            accounting: SubsystemAccounting::new(SubsystemMemory::FrameCache),
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// The byte budget this cache enforces.
    pub fn byte_budget(&self) -> usize {
        self.byte_budget
    }

    /// Change the byte budget, evicting oldest entries if it shrank.
    pub fn set_byte_budget(&mut self, byte_budget: usize) {
        self.byte_budget = byte_budget.max(1);
        self.evict_if_needed();
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Approximate bytes held by all cached frames, **including** any PNG
    /// encodings. Counting only RGBA would under-report by roughly the encoded
    /// size of every frame that has been streamed at least once.
    pub fn byte_len(&self) -> usize {
        self.frames
            .values()
            .map(|e| e.frame.byte_len() + e.png.as_ref().map_or(0, |p| p.len()))
            .sum()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Authoritative profile this cache is allowed to serve.
    pub fn profile(&self) -> RenderingProfile {
        self.profile
    }

    /// Exact CPU payload format this cache is allowed to hold.
    pub fn pixel_format(&self) -> CachePixelFormat {
        self.pixel_format
    }

    /// Select the rendering profile for this cache.
    ///
    /// A profile change clears ALL entries and coverage, including PNG
    /// encodings: an RGBA8 fast artifact is never a valid FP16 cache hit and
    /// must not survive under a new profile key. Calling this with the current
    /// profile is a no-op on the hot path.
    pub fn set_profile(&mut self, profile: RenderingProfile) {
        let format = CachePixelFormat::from_profile(profile);
        if self.profile == profile && self.pixel_format == format {
            return;
        }
        self.profile = profile;
        self.pixel_format = format;
        self.clear();
    }

    /// Whether a key names an entry this cache may legally serve.
    pub fn key_is_compatible(&self, key: FrameKey) -> bool {
        key.profile == self.profile && key.pixel_format == self.pixel_format
    }

    /// The content era this cache serves.
    pub fn identity(&self) -> &CacheIdentity {
        &self.identity
    }

    /// Select the content era. A change is a full invalidation: entries from
    /// another sequence, revision or timebase are never served.
    pub fn set_identity(&mut self, identity: CacheIdentity) {
        if self.identity == identity {
            return;
        }
        self.identity = identity;
        self.identity_epoch = self.identity_epoch.wrapping_add(1);
        self.clear();
    }

    /// Whether a frame's actual payload matches both its key and this cache.
    pub fn frame_is_compatible(&self, key: FrameKey, frame: &RgbaFrame) -> bool {
        self.key_is_compatible(key) && frame.format == key.pixel_format
    }

    /// Cached coverage ranges for the UI cache bar.
    pub fn cached_ranges(&self) -> &[(f64, f64)] {
        &self.cached_ranges
    }

    pub fn baked_up_to_ms(&self) -> f64 {
        self.baked_up_to_ms
    }

    /// Change capacity, evicting oldest entries if it shrank.
    pub fn set_capacity(&mut self, capacity: usize) {
        self.capacity = capacity.max(1);
        self.evict_if_needed();
    }

    /// Bump the project revision. Any change drops ALL cached coverage — the
    /// native equivalent of TS hash invalidation.
    pub fn set_revision(&mut self, revision: u64) {
        if revision != self.revision {
            self.revision = revision;
            self.clear();
        }
    }

    pub fn get(&self, key: FrameKey) -> Option<&RgbaFrame> {
        if !self.key_is_compatible(key) {
            return None;
        }
        self.frames
            .get(&key)
            .filter(|e| e.identity_epoch == self.identity_epoch)
            .map(|e| &e.frame)
    }

    pub fn contains(&self, key: FrameKey) -> bool {
        self.key_is_compatible(key)
            && self
                .frames
                .get(&key)
                .is_some_and(|e| e.identity_epoch == self.identity_epoch)
    }

    /// The PNG bytes for a cached frame, if they have already been produced.
    ///
    /// `None` means "cached but never encoded" — a consumer should encode once
    /// and call [`FrameCache::set_encoded`] so the next hit is free.
    pub fn get_encoded(&self, key: FrameKey) -> Option<&[u8]> {
        if !self.key_is_compatible(key) {
            return None;
        }
        self.frames
            .get(&key)
            .filter(|e| e.identity_epoch == self.identity_epoch)
            .and_then(|e| e.png.as_deref())
    }

    /// Encoded PNG **plus** its dimensions, in one lookup.
    ///
    /// This is the preview loop's fast path: it needs the size for the IPC
    /// payload but must not clone the RGBA buffer to get it. Returns `None`
    /// when the frame is absent *or* not yet encoded.
    pub fn get_encoded_frame(&self, key: FrameKey) -> Option<(u32, u32, &[u8])> {
        if !self.key_is_compatible(key) {
            return None;
        }
        self.frames
            .get(&key)
            .filter(|e| e.identity_epoch == self.identity_epoch)
            .and_then(|e| {
                e.png
                    .as_deref()
                    .map(|png| (e.frame.width, e.frame.height, png))
            })
    }

    /// Attach the PNG encoding of an already-cached frame.
    ///
    /// Returns `false` if the key is not cached or is not compatible with this
    /// cache's profile/format — the caller must not create an entry for a frame
    /// it did not render (that would break eviction ordering, since `order` is
    /// only appended in [`FrameCache::insert`]).
    pub fn set_encoded(&mut self, key: FrameKey, png: Vec<u8>) -> bool {
        if !self.key_is_compatible(key) {
            return false;
        }
        let png_len = png.len();
        match self.frames.get_mut(&key) {
            Some(entry) if entry.identity_epoch == self.identity_epoch => {
                // The encoding ADDS to the entry's footprint: the old one
                // leaves the running total and the new one enters it.
                let old_png_len = entry.png.as_ref().map_or(0, |p| p.len());
                let added = png_len.saturating_sub(old_png_len);
                if added > 0
                    && matches!(
                        check_memory_budget_no_reclaim(added as u64),
                        MemoryBudgetCheck::OverBudget { .. }
                    )
                {
                    // Keep the previously cached encoding; do not publish an
                    // unaccounted buffer over the hard ceiling.
                    return false;
                }
                self.bytes_held = self.bytes_held.saturating_sub(old_png_len);
                entry.png = Some(png);
                self.bytes_held = self.bytes_held.saturating_add(png_len);
                // A PNG can push the cache over its budget on its own.
                self.evict_if_needed();
                true
            }
            _ => false,
        }
    }

    /// Insert a rendered frame, extending cached coverage by that frame's span.
    ///
    /// The frame arrives un-encoded (`png: None`); the first consumer to need
    /// the encoded form stores it via [`FrameCache::set_encoded`].
    ///
    /// Returns `false` when the key/frame disagrees with this cache's profile
    /// or exact pixel format. This is a compatibility refusal, not a silent
    /// conversion: an RGBA8 boundary artifact is never accepted as an FP16
    /// working frame.
    pub fn insert(&mut self, key: FrameKey, frame: RgbaFrame, fps: f64) -> bool {
        if !self.frame_is_compatible(key, &frame) {
            return false;
        }
        let safe_fps = if fps > 0.0 { fps } else { DEFAULT_FPS };
        let start = key.frame_index as f64 / safe_fps * 1000.0;
        let end = (key.frame_index + 1) as f64 / safe_fps * 1000.0;

        let entry = CacheEntry {
            frame,
            png: None,
            identity_epoch: self.identity_epoch,
            span_start_ms: start,
            span_end_ms: end,
        };
        let incoming = entry.frame.byte_len();
        let existing_bytes = self
            .frames
            .get(&key)
            .map_or(0, |old| old.frame.byte_len() + old.png.as_ref().map_or(0, |p| p.len()));
        if incoming > existing_bytes {
            let delta = (incoming - existing_bytes) as u64;
            if matches!(
                check_memory_budget_no_reclaim(delta),
                MemoryBudgetCheck::OverBudget { .. }
            ) {
                return false;
            }
        }
        if let Some(old) = self.frames.insert(key, entry) {
            // A re-insert replaces the old frame: the old bytes leave the
            // running total, the new ones enter it. The ORDER is unchanged
            // (a re-insert keeps its position).
            self.bytes_held = self
                .bytes_held
                .saturating_sub(old.frame.byte_len() + old.png.as_ref().map_or(0, |p| p.len()));
        } else {
            // New key: track it for eviction.
            self.order.push_back(key);
        }
        self.bytes_held = self.bytes_held.saturating_add(incoming);
        self.mark_cached(start, end);
        self.evict_if_needed();
        true
    }

    /// Drop everything (project closed, revision bumped, undo/redo).
    pub fn clear(&mut self) {
        self.frames.clear();
        self.order.clear();
        self.bytes_held = 0;
        self.baked_up_to_ms = 0.0;
        self.cached_ranges.clear();
        self.accounting.set(0);
    }

    /// TS invalidation: an edit drops baked/cached coverage at/after `t_ms`,
    /// and any cached frame at/after that time is now stale.
    pub fn invalidate_from_ms(&mut self, t_ms: f64, fps: f64) {
        self.baked_up_to_ms = self.baked_up_to_ms.min(t_ms);
        self.cached_ranges.retain(|(_, b)| *b <= t_ms);
        let idx = FrameKey::at_time(t_ms, fps, 0, 0).frame_index;
        // The dropped frames' bytes leave the running total.
        self.frames.retain(|k, e| {
            if k.frame_index < idx {
                true
            } else {
                self.bytes_held = self
                    .bytes_held
                    .saturating_sub(e.frame.byte_len() + e.png.as_ref().map_or(0, |p| p.len()));
                false
            }
        });
        self.order.retain(|k| k.frame_index < idx);
        self.accounting.set(self.bytes_held as u64);
    }

    /// Mark a bake pass as covering everything up to `t_ms` (green tier).
    pub fn mark_baked_up_to(&mut self, t_ms: f64) {
        self.baked_up_to_ms = self.baked_up_to_ms.max(t_ms);
    }

    /// Tier at a time — drives the N4 cache-bar colors.
    ///
    /// `baked_up_to_ms` is an EXCLUSIVE end, matching the `[a, b)` semantics of
    /// `cached_ranges`. (Using `<=` made `t == 0` report Baked even when the
    /// default `baked_up_to_ms == 0` meant nothing was baked yet.)
    pub fn tier_at(&self, t_ms: f64) -> CacheTier {
        if t_ms < self.baked_up_to_ms {
            CacheTier::Baked
        } else if self
            .cached_ranges
            .iter()
            .any(|(a, b)| t_ms >= *a && t_ms < *b)
        {
            CacheTier::Cached
        } else {
            CacheTier::Uncached
        }
    }

    fn evict_if_needed(&mut self) {
        // Evict oldest-first until BOTH limits hold: the count capacity and
        // the byte budget.
        //
        // The byte budget is the one that matters for memory: the count
        // capacity means ~55 MB at 640×360 and ~500 MB at 1920×1080.
        let effective_budget = match current_pressure_tier() {
            ResourcePressureTier::Critical => self.byte_budget / 2,
            _ => self.byte_budget,
        };
        let mut evicted_any = false;
        while self.frames.len() > self.capacity || self.bytes_held > effective_budget {
            let Some(key) = self.order.pop_front() else {
                break;
            };
            if let Some(entry) = self.frames.remove(&key) {
                evicted_any = true;
                self.bytes_held = self.bytes_held.saturating_sub(
                    entry.frame.byte_len() + entry.png.as_ref().map_or(0, |p| p.len()),
                );
            }
        }
        if evicted_any {
            self.rebuild_ranges_from_entries();
        }
        self.accounting.set(self.bytes_held as u64);
    }

    /// Re-derive cached coverage from the spans of frames actually
    /// retained. Eviction previously removed frames but left their
    /// coverage in `cached_ranges`, so `tier_at` reported Cached for
    /// spans whose frames were gone (ghost ranges).
    fn rebuild_ranges_from_entries(&mut self) {
        let mut spans: Vec<(f64, f64)> = self
            .frames
            .values()
            .map(|e| (e.span_start_ms, e.span_end_ms))
            .collect();
        spans.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        self.cached_ranges.clear();
        for (a, b) in spans {
            self.mark_cached(a, b);
        }
    }

    /// Extend cached coverage with `[a,b)`, merging overlapping/adjacent ranges.
    /// Adjacency uses a small epsilon because consecutive frame boundaries are
    /// computed from floats (`n/fps*1000` will not always touch exactly).
    fn mark_cached(&mut self, a: f64, b: f64) {
        const EPS: f64 = 1e-6;
        let mut lo = a;
        let mut hi = b;
        let mut i = 0;
        while i < self.cached_ranges.len() {
            let (ra, rb) = self.cached_ranges[i];
            if ra <= hi + EPS && rb + EPS >= lo {
                lo = lo.min(ra);
                hi = hi.max(rb);
                self.cached_ranges.remove(i);
            } else {
                i += 1;
            }
        }
        self.cached_ranges.push((lo, hi));
        self.cached_ranges
            .sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: u32, h: u32, fill: u8) -> RgbaFrame {
        RgbaFrame::new(w, h, vec![fill; (w * h * 4) as usize])
    }

    /// The byte budget is a REAL bound: the count capacity alone lets the
    /// cache hold ~55 MB at 640×360 and ~500 MB at 1920×1080 with the SAME
    /// "60 frames".
    #[test]
    fn the_byte_budget_evicts_before_the_count_capacity_does() {
        // A 1 MB budget, and frames that are 1 MB each.
        let mut cache = FrameCache::with_byte_budget(60, 1024 * 1024);
        // 512×512×4 = 1 048 576 bytes exactly.
        for i in 0..10 {
            cache.insert(FrameKey::new(i, 512, 512), frame(512, 512, i as u8), 30.0);
        }
        assert!(
            cache.byte_len() <= 1024 * 1024,
            "the cache must stay inside its byte budget, held {}",
            cache.byte_len()
        );
        assert!(
            cache.len() < 10,
            "the byte budget must have evicted, held {} frames",
            cache.len()
        );
        // The OLDEST frames are the ones that went: FIFO.
        assert!(!cache.contains(FrameKey::new(0, 512, 512)));
        // And the NEWEST is still there.
        assert!(cache.contains(FrameKey::new(9, 512, 512)));
    }

    /// The running total must agree with the recomputed total, or the budget
    /// is being enforced against a wrong number.
    #[test]
    fn the_running_byte_total_matches_the_recomputed_one() {
        let mut cache = FrameCache::with_byte_budget(60, 1024 * 1024);
        for i in 0..5 {
            cache.insert(FrameKey::new(i, 64, 64), frame(64, 64, i as u8), 30.0);
        }
        cache.set_encoded(FrameKey::new(0, 64, 64), vec![7; 1000]);
        assert_eq!(cache.byte_len(), cache.bytes_held);
        cache.invalidate_from_ms(100.0, 30.0);
        assert_eq!(cache.byte_len(), cache.bytes_held);
        cache.clear();
        assert_eq!(0, cache.bytes_held);
    }

    /// A PNG encoding counts against the budget too — it is the reason a
    /// "60 frame" cache could hold half a gigabyte.
    #[test]
    fn a_png_encoding_counts_against_the_budget() {
        let mut cache = FrameCache::with_byte_budget(60, 100_000);
        cache.insert(FrameKey::new(0, 64, 64), frame(64, 64, 1), 30.0);
        assert!(cache.set_encoded(FrameKey::new(0, 64, 64), vec![0; 90_000]));
        assert!(
            cache.byte_len() <= 100_000,
            "the encoding must count, held {}",
            cache.byte_len()
        );
    }

    /// The CPU (shared preview) budget and the GPU budget are SEPARATE
    /// constants with SEPARATE scopes.
    ///
    /// The shared preview budget bounds decoded RGBA frames and their PNG
    /// encodings — CPU memory. The GPU budget bounds GPU textures and mapped
    /// buffers — VRAM. They are different kinds of memory in different
    /// memory spaces with different lifetimes, so one shared number would
    /// let a CPU-side budget silently starve the GPU side (or the reverse)
    /// and would make it impossible to reason about either.
    ///
    /// This test fails if someone collapses them into one constant.
    #[test]
    fn the_cpu_and_gpu_budgets_are_separate_constants() {
        use ner_gpu::resource_budget::{
            GPU_LAST_GOOD_MEDIA_MAX_ENTRIES, GPU_MEDIA_TEXTURE_BUDGET_BYTES,
        };

        // Both exist and both are real bounds.
        assert!(DEFAULT_FRAME_CACHE_BYTE_BUDGET > 0);
        assert!(GPU_MEDIA_TEXTURE_BUDGET_BYTES > 0);
        assert!(GPU_LAST_GOOD_MEDIA_MAX_ENTRIES > 0);

        // They are NOT the same number: one shared budget would couple the
        // CPU and the GPU memory ceilings.
        assert_ne!(
            DEFAULT_FRAME_CACHE_BYTE_BUDGET, GPU_MEDIA_TEXTURE_BUDGET_BYTES,
            "the shared preview (CPU) budget and the GPU texture budget must be \
             two independently tuned constants"
        );
    }

    #[test]
    fn frame_key_quantizes_time_onto_the_frame_grid() {
        // 30 fps => 33.333 ms per frame. Floor semantics (Increment E):
        // the frame CONTAINING t — 33.0 ms is still frame 0, 50 ms is
        // frame 1 — matching insert spans, tier_at and the shell's
        // rational frame_at_ms. (This previously asserted round().)
        let k0 = FrameKey::at_time(0.0, 30.0, 640, 360);
        let k1 = FrameKey::at_time(33.0, 30.0, 640, 360);
        let k2 = FrameKey::at_time(50.0, 30.0, 640, 360);
        assert_eq!(0, k0.frame_index);
        assert_eq!(0, k1.frame_index);
        assert_eq!(1, k2.frame_index);
        // Size is part of the identity.
        assert_ne!(k1, FrameKey::at_time(33.0, 30.0, 320, 180));
    }

    /// Regression (Increment E): `at_time` must use the canonical
    /// floor mapping — the frame CONTAINING t — matching insert spans,
    /// `tier_at`, and the shell's exact-rational `frame_at_ms`. The
    /// former round() moved second-half-of-frame requests into the
    /// NEXT frame's key.
    #[test]
    fn at_time_floors_to_containing_frame() {
        // 30 fps: frame 0 = [0,33.33), frame 1 = [33.33,66.67), frame 2 = [66.67,100)
        assert_eq!(FrameKey::at_time(0.0, 30.0, 640, 360).frame_index, 0);
        assert_eq!(FrameKey::at_time(33.0, 30.0, 640, 360).frame_index, 0);
        assert_eq!(FrameKey::at_time(50.0, 30.0, 640, 360).frame_index, 1);
        assert_eq!(FrameKey::at_time(66.0, 30.0, 640, 360).frame_index, 1);
        assert_eq!(FrameKey::at_time(67.0, 30.0, 640, 360).frame_index, 2);
        assert_eq!(FrameKey::at_time(99.9, 30.0, 640, 360).frame_index, 2);
        assert_eq!(FrameKey::at_time(100.1, 30.0, 640, 360).frame_index, 3);
        // Negative: floor owns [-33.33, 0) as frame -1 (the shell
        // clamps t>=0 upstream; the cache mapping itself stays total).
        assert_eq!(FrameKey::at_time(-1.0, 30.0, 640, 360).frame_index, -1);
        assert_eq!(FrameKey::at_time(-34.0, 30.0, 640, 360).frame_index, -2);
    }

    /// Regression: an edit in the second half of frame 1 must drop
    /// frame 1. Round mapped t=50ms to index 2 and spared it, serving
    /// a stale frame after the edit while tier_at already said Uncached.
    #[test]
    fn invalidate_from_ms_drops_frame_containing_edit_time() {
        let mut cache = FrameCache::new(60);
        for i in 0..=5i64 {
            cache.insert(FrameKey::new(i, 32, 32), frame(32, 32, i as u8), 30.0);
        }
        cache.invalidate_from_ms(50.0, 30.0);
        assert!(
            cache.contains(FrameKey::new(0, 32, 32)),
            "frame before the edit is retained"
        );
        assert!(
            !cache.contains(FrameKey::new(1, 32, 32)),
            "frame containing the edit time is dropped"
        );
        assert!(!cache.contains(FrameKey::new(5, 32, 32)));
        assert_eq!(CacheTier::Uncached, cache.tier_at(50.0));
    }

    /// Regression: eviction removed frames but left ghost coverage in
    /// cached_ranges, so tier_at reported Cached for evicted spans.
    #[test]
    fn eviction_prunes_cached_ranges() {
        let mut cache = FrameCache::new(3);
        for i in 0..=3i64 {
            cache.insert(FrameKey::new(i, 32, 32), frame(32, 32, i as u8), 30.0);
        }
        assert!(!cache.contains(FrameKey::new(0, 32, 32)), "oldest evicted");
        assert_eq!(
            CacheTier::Uncached,
            cache.tier_at(10.0),
            "evicted span must not report Cached"
        );
        assert_eq!(
            CacheTier::Cached,
            cache.tier_at(50.0),
            "retained frame 1 span covers 50ms"
        );
    }

    /// NTSC rates: the float path may land one frame BELOW the exact
    /// rational index at an exact boundary (the f64 product lands just
    /// under the integer), which only over-invalidates — the safe
    /// direction. It must never land above the rational index.
    #[test]
    fn at_time_ntsc_boundary_never_exceeds_rational_frame() {
        for k in 1..50i64 {
            let t = k as f64 * 1001.0 / 24.0;
            let idx = FrameKey::at_time(t, 23.976, 640, 360).frame_index;
            assert!(
                idx >= k - 1 && idx <= k,
                "boundary {k}: float idx {idx} outside [k-1, k]"
            );
        }
    }

    #[test]
    fn half_and_full_rasters_never_share_a_cache_entry() {
        // Same frame, same output size, different internal raster: different
        // pixels (live Half vs parked Full). A collision here would serve a
        // soft live frame as a sharp still — or vice versa.
        let full = FrameKey::new(7, 640, 360);
        let half = FrameKey::new(7, 640, 360).with_raster(320, 180);
        assert_ne!(full, half);

        let mut cache = FrameCache::new(8);
        cache.insert(full, frame(640, 360, 9), 30.0);
        assert!(!cache.contains(half), "half key must miss a full entry");
        cache.insert(half, frame(640, 360, 3), 30.0);
        assert_eq!(9, cache.get(full).expect("full entry").rgba[0]);
        assert_eq!(3, cache.get(half).expect("half entry").rgba[0]);
    }

    #[test]
    fn rgba8_cache_entry_is_never_served_as_fp16() {
        let mut cache = FrameCache::new(4);
        let fast_key = FrameKey::new(0, 8, 8);
        let quality_key = FrameKey::new(0, 8, 8)
            .with_profile(RenderingProfile::Rgba16FloatQuality);

        assert!(cache.insert(fast_key, frame(8, 8, 7), 30.0));
        assert!(cache.contains(fast_key));
        // The same frame index, size and raster must NOT cross the precision
        // axis: no implicit promotion of RGBA8 bytes to FP16 working data.
        assert!(!cache.contains(quality_key));
        assert!(cache.get(quality_key).is_none());
        assert!(cache.get_encoded_frame(quality_key).is_none());
    }

    #[test]
    fn fp16_cache_entry_is_never_served_as_rgba8() {
        let mut cache = FrameCache::new(4);
        cache.set_profile(RenderingProfile::Rgba16FloatQuality);
        let quality_key = FrameKey::new(0, 8, 8)
            .with_profile(RenderingProfile::Rgba16FloatQuality);
        let fp16_payload = RgbaFrame::new_with_format(
            8,
            8,
            vec![0u8; (8 * 8 * 8) as usize],
            CachePixelFormat::Rgba16FloatLinearPremultiplied,
        );

        assert!(cache.insert(quality_key, fp16_payload, 30.0));
        assert!(cache.contains(quality_key));
        // And the reverse direction is equally forbidden: FP16 working data is
        // not an RGBA8 sRGB straight cache artifact.
        assert!(!cache.contains(FrameKey::new(0, 8, 8)));
        assert!(cache.get(FrameKey::new(0, 8, 8)).is_none());
    }

    #[test]
    fn insert_refuses_a_format_mismatch_without_converting() {
        let mut cache = FrameCache::new(4);
        cache.set_profile(RenderingProfile::Rgba16FloatQuality);
        // A boundary conversion produces RGBA8 bytes even while the render
        // profile is quality. Tagging the key FP16 would be a silent upgrade.
        let quality_key = FrameKey::new(0, 8, 8)
            .with_profile(RenderingProfile::Rgba16FloatQuality);
        let boundary_artifact = frame(8, 8, 9);
        assert_eq!(
            boundary_artifact.format,
            CachePixelFormat::Rgba8SrgbStraight
        );

        assert!(!cache.insert(quality_key, boundary_artifact, 30.0));
        assert!(cache.is_empty());
        assert!(cache.cached_ranges().is_empty());
    }

    #[test]
    fn profile_change_clears_all_cached_artifacts_and_encodings() {
        let mut cache = FrameCache::new(4);
        let key = FrameKey::new(0, 8, 8);
        assert!(cache.insert(key, frame(8, 8, 4), 30.0));
        assert!(cache.set_encoded(key, vec![1, 2, 3]));

        cache.set_profile(RenderingProfile::Rgba16FloatQuality);
        assert!(cache.is_empty());
        assert_eq!(0, cache.byte_len());
        assert!(cache.cached_ranges().is_empty());
        assert_eq!(RenderingProfile::Rgba16FloatQuality, cache.profile());
        assert_eq!(
            CachePixelFormat::Rgba16FloatLinearPremultiplied,
            cache.pixel_format()
        );
        // Re-selecting the same profile must not clear newly written entries.
        cache.set_profile(RenderingProfile::Rgba16FloatQuality);
        assert!(cache.is_empty());
    }

    #[test]
    fn insert_then_get_round_trips_the_frame() {
        let mut cache = FrameCache::new(8);
        let key = FrameKey::new(3, 64, 64);
        cache.insert(key, frame(64, 64, 7), 30.0);
        let got = cache.get(key).expect("cache hit");
        assert_eq!(64, got.width);
        assert_eq!(7, got.rgba[0]);
        assert_eq!((64 * 64 * 4) as usize, got.byte_len());
        assert!(cache.contains(key));
        assert_eq!(1, cache.len());
    }

    #[test]
    fn capacity_evicts_oldest_frames_first() {
        let mut cache = FrameCache::new(3);
        for i in 0..5 {
            cache.insert(FrameKey::new(i, 32, 32), frame(32, 32, i as u8), 30.0);
        }
        // Over capacity: only the newest 3 survive (0 and 1 evicted).
        assert_eq!(3, cache.len());
        assert!(!cache.contains(FrameKey::new(0, 32, 32)));
        assert!(!cache.contains(FrameKey::new(1, 32, 32)));
        assert!(cache.contains(FrameKey::new(4, 32, 32)));
    }

    #[test]
    fn shrinking_capacity_evicts_immediately() {
        let mut cache = FrameCache::new(10);
        for i in 0..6 {
            cache.insert(FrameKey::new(i, 32, 32), frame(32, 32, 0), 30.0);
        }
        assert_eq!(6, cache.len());
        cache.set_capacity(2);
        assert_eq!(2, cache.len());
    }

    #[test]
    fn tiers_report_baked_cached_and_uncached() {
        let mut cache = FrameCache::new(8);
        // Before anything: uncached.
        assert_eq!(CacheTier::Uncached, cache.tier_at(0.0));
        // Cover frames 0..3 at 30 fps (0 -> 133 ms).
        for i in 0..4 {
            cache.insert(FrameKey::new(i, 32, 32), frame(32, 32, 0), 30.0);
        }
        assert_eq!(CacheTier::Cached, cache.tier_at(50.0));
        assert_eq!(CacheTier::Uncached, cache.tier_at(5000.0));
        // Baking up to 200 ms turns that span green.
        cache.mark_baked_up_to(200.0);
        assert_eq!(CacheTier::Baked, cache.tier_at(50.0));
        // Beyond both the baked range and the cached span: still uncached.
        assert_eq!(CacheTier::Uncached, cache.tier_at(4000.0));
    }

    #[test]
    fn invalidate_from_drops_coverage_and_stale_frames() {
        // Capacity 16 so all 10 frames fit (otherwise eviction trims the set
        // before we can assert on invalidation).
        let mut cache = FrameCache::new(16);
        for i in 0..10 {
            cache.insert(FrameKey::new(i, 32, 32), frame(32, 32, 0), 30.0);
        }
        assert_eq!(10, cache.len());
        // Edit at 100 ms (frame 3 at 30 fps): keep 0..2, drop 3+.
        cache.invalidate_from_ms(100.0, 30.0);
        assert_eq!(3, cache.len(), "frames at/after the edit are stale");
        assert!(cache.contains(FrameKey::new(2, 32, 32)));
        assert!(!cache.contains(FrameKey::new(3, 32, 32)));
        // Coverage after the edit point is gone.
        assert_eq!(CacheTier::Uncached, cache.tier_at(4000.0));
    }

    #[test]
    fn revision_bump_clears_everything() {
        let mut cache = FrameCache::new(8);
        cache.insert(FrameKey::new(0, 32, 32), frame(32, 32, 0), 30.0);
        assert_eq!(1, cache.len());
        // Same revision: no-op.
        cache.set_revision(0);
        assert_eq!(1, cache.len());
        // New revision: full invalidation (TS hash-invalidation equivalent).
        cache.set_revision(1);
        assert!(cache.is_empty());
        assert_eq!(1, cache.revision());
    }

    #[test]
    fn sequence_identity_change_invalidates_and_never_resurrects_entries() {
        let rate = octavius_core::time::FrameRate::FPS_30;
        let mut cache = FrameCache::new(8);
        cache.set_identity(CacheIdentity::new("seq-a", 1, rate));
        let key = FrameKey::new(0, 8, 8);
        assert!(cache.insert(key, frame(8, 8, 1), 30.0));
        assert!(cache.contains(key));

        // Same sequence, new revision: miss.
        cache.set_identity(CacheIdentity::new("seq-a", 2, rate));
        assert!(!cache.contains(key));
        assert!(cache.get(key).is_none());

        // New sequence and timebase: miss.
        assert!(cache.insert(key, frame(8, 8, 2), 25.0));
        cache.set_identity(CacheIdentity::new(
            "seq-b",
            2,
            octavius_core::time::FrameRate::FPS_25,
        ));
        assert!(!cache.contains(key));

        // Returning to an older era must NOT resurrect its pixels.
        cache.set_identity(CacheIdentity::new("seq-a", 1, rate));
        assert!(!cache.contains(key));
        assert!(cache.is_empty());
    }

    #[test]
    fn clear_resets_frames_and_coverage() {
        let mut cache = FrameCache::new(8);
        cache.insert(FrameKey::new(0, 32, 32), frame(32, 32, 0), 30.0);
        cache.mark_baked_up_to(1000.0);
        cache.clear();
        assert!(cache.is_empty());
        assert_eq!(0.0, cache.baked_up_to_ms());
        assert!(cache.cached_ranges().is_empty());
    }

    // -----------------------------------------------------------------------
    // I.4 removal condition: encode once, serve bytes on every later hit.
    // -----------------------------------------------------------------------

    #[test]
    fn a_fresh_frame_is_unencoded_and_stores_its_png_once() {
        let mut cache = FrameCache::new(8);
        let key = FrameKey::new(0, 32, 32);
        cache.insert(key, frame(32, 32, 0), 30.0);

        // Inserted un-encoded: the first consumer must do the work.
        assert_eq!(None, cache.get_encoded(key));
        assert_eq!(None, cache.get_encoded_frame(key));

        assert!(cache.set_encoded(key, vec![1, 2, 3]));
        assert_eq!(Some(&[1u8, 2, 3][..]), cache.get_encoded(key));
        // The fast path also hands back the dimensions without an RGBA clone.
        let (w, h, png) = cache.get_encoded_frame(key).expect("encoded");
        assert_eq!((32, 32), (w, h));
        assert_eq!(&[1u8, 2, 3][..], png);
    }

    #[test]
    fn set_encoded_refuses_to_create_an_entry_for_an_unknown_frame() {
        let mut cache = FrameCache::new(8);
        // Creating an entry here would break eviction (only `insert` appends to
        // `order`), so it must be refused rather than silently accepted.
        assert!(!cache.set_encoded(FrameKey::new(0, 32, 32), vec![9]));
        assert!(cache.is_empty());
        assert_eq!(0, cache.len());
    }

    #[test]
    fn byte_len_counts_encoded_bytes_not_just_rgba() {
        let mut cache = FrameCache::new(8);
        let key = FrameKey::new(0, 4, 4);
        cache.insert(key, frame(4, 4, 0), 30.0);
        let rgba_only = 4 * 4 * 4;
        assert_eq!(rgba_only, cache.byte_len());
        cache.set_encoded(key, vec![0u8; 100]);
        assert_eq!(rgba_only + 100, cache.byte_len());
    }

    #[test]
    fn eviction_drops_the_encoding_with_the_frame() {
        let mut cache = FrameCache::new(2);
        for i in 0..2 {
            let key = FrameKey::new(i, 32, 32);
            cache.insert(key, frame(32, 32, 0), 30.0);
            cache.set_encoded(key, vec![i as u8; 10]);
        }
        // Push frame 0 out.
        cache.insert(FrameKey::new(2, 32, 32), frame(32, 32, 0), 30.0);
        assert!(!cache.contains(FrameKey::new(0, 32, 32)));

        // No orphaned bytes: the evicted frame's encoding went with its RGBA.
        assert_eq!(None, cache.get_encoded(FrameKey::new(0, 32, 32)));
        assert!(cache.get_encoded(FrameKey::new(1, 32, 32)).is_some());
        // Frame 2 was inserted after the loop, so it carries no encoding.
        assert_eq!(None, cache.get_encoded(FrameKey::new(2, 32, 32)));

        // `byte_len` covers RGBA *and* encodings for exactly the two survivors:
        // 2 x (32*32*4) RGBA + 10 bytes of encoding on frame 1 only.
        let rgba = (32 * 32 * 4) as usize;
        assert_eq!(rgba * 2 + 10, cache.byte_len());
    }

    #[test]
    fn invalidation_and_clear_drop_encodings_too() {
        let mut cache = FrameCache::new(16);
        for i in 0..10 {
            let key = FrameKey::new(i, 32, 32);
            cache.insert(key, frame(32, 32, 0), 30.0);
            cache.set_encoded(key, vec![7u8; 8]);
        }
        // Edit at 100 ms => frame 3 at 30 fps, so 0..2 survive.
        cache.invalidate_from_ms(100.0, 30.0);
        assert!(cache.get_encoded(FrameKey::new(2, 32, 32)).is_some());
        assert_eq!(None, cache.get_encoded(FrameKey::new(3, 32, 32)));

        cache.clear();
        assert_eq!(
            0,
            cache.byte_len(),
            "clear must not leave encoded bytes behind"
        );
    }

    /// The behaviour the preview loop depends on: the second hit is free.
    #[test]
    fn second_hit_serves_cached_bytes_without_re_encoding() {
        let mut cache = FrameCache::new(4);
        let key = FrameKey::new(0, 8, 8);
        cache.insert(key, frame(8, 8, 3), 30.0);

        let mut encodes = 0;
        // First hit: no bytes yet, so a consumer encodes once.
        if cache.get_encoded_frame(key).is_none() {
            encodes += 1;
            cache.set_encoded(key, vec![0xAB; 16]);
        }
        // Second and third hits: bytes present, no encode.
        for _ in 0..2 {
            if cache.get_encoded_frame(key).is_none() {
                encodes += 1;
            }
        }
        assert_eq!(1, encodes, "exactly one encode across three hits");
    }
}
