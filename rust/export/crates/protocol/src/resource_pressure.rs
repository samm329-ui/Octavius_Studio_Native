use std::collections::VecDeque;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Typed resource-pressure error for fallible large allocations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllocationPressure {
    pub tag: &'static str,
    pub requested_bytes: usize,
}

/// Recorded allocation-pressure event preserving subsystem identity, requested
/// byte count, and monotonic/wall timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllocationPressureEvent {
    pub tag: &'static str,
    pub requested_bytes: usize,
    pub timestamp_ms: u64,
}

impl fmt::Display for AllocationPressure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "resource pressure at {}: {} bytes",
            self.tag, self.requested_bytes
        )
    }
}

impl std::error::Error for AllocationPressure {}

const PRESSURE_EVENT_CAP: usize = 64;
static PRESSURE_COUNT: AtomicU64 = AtomicU64::new(0);
static LAST_PRESSURE: Mutex<Option<AllocationPressure>> = Mutex::new(None);
static PRESSURE_EVENTS: Mutex<Option<VecDeque<AllocationPressureEvent>>> = Mutex::new(None);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SubsystemMemory {
    DecoderMemo,
    GpuTexturePool,
    GpuHeldMedia,
    FrameCache,
    AudioSession,
    ReadbackRing,
    PreviewRing,
    TemporalFrameCache,
    DecodedAudioCache,
    MatteCache,
    ReaderQueue,
    FrameStreamInflight,
    PreviewTap,
    DeliveryHeldFrame,
}

/// How a tracked subsystem participates in pressure reclamation.
///
/// `Registered` names the central registry tag. `Exempt` records the precise
/// reason a central callback would be unsafe or redundant: those subsystems
/// reclaim inside their owner's admission/eviction path, where they can hold
/// `&mut self` or prove sole `Arc` ownership, and cannot be reached from a
/// static registry callback without inventing a second owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReclaimerPolicy {
    Registered(&'static str),
    Exempt(&'static str),
}

pub const RECLAIMER_POLICY: [(SubsystemMemory, ReclaimerPolicy); 14] = [
    (
        SubsystemMemory::DecoderMemo,
        ReclaimerPolicy::Exempt(
            "streaming decoder memo is evicted by its owner under a local byte budget and a hard-ceiling admission gate; a global callback has no handle to the per-source memo map",
        ),
    ),
    (
        SubsystemMemory::GpuTexturePool,
        ReclaimerPolicy::Exempt(
            "intermediate textures are returned only when Arc::strong_count == 1; the pool halves its budget under Elevated and clears under Critical inside execute_to_textures, so central reclamation would duplicate owner-side lock-safe eviction",
        ),
    ),
    (
        SubsystemMemory::GpuHeldMedia,
        ReclaimerPolicy::Exempt(
            "last-good media textures are Arc-cloned into active render graphs; a registry callback could not prove they are unused, so LRU eviction and tier-scaled budget run inside the media owner",
        ),
    ),
    (
        SubsystemMemory::FrameCache,
        ReclaimerPolicy::Exempt(
            "frame eviction requires &mut FrameCache and the cache already halves its byte budget under Critical plus gates every insert; a static callback cannot borrow the Mutex-protected instance safely",
        ),
    ),
    (
        SubsystemMemory::AudioSession,
        ReclaimerPolicy::Registered("audio_clip_reuse_cache"),
    ),
    (
        SubsystemMemory::ReadbackRing,
        ReclaimerPolicy::Registered("readback_ring"),
    ),
    (
        SubsystemMemory::PreviewRing,
        ReclaimerPolicy::Registered("preview_ring"),
    ),
    (
        SubsystemMemory::TemporalFrameCache,
        ReclaimerPolicy::Exempt(
            "temporal frame cache eviction requires &mut TemporalFrameCache behind the renderer Mutex; owner-side byte-budget eviction runs inside put() under tier-scaled budgets, mirroring FrameCache",
        ),
    ),
    (
        SubsystemMemory::DecodedAudioCache,
        ReclaimerPolicy::Registered("decoded_audio_cache"),
    ),
    (
        SubsystemMemory::MatteCache,
        ReclaimerPolicy::Exempt(
            "matte cache is instance-owned behind a Mutex with tier-scaled byte budgets and lock-free admission in MatteCache::put_shared; central callbacks cannot lock cache instances without re-entrant lock risk",
        ),
    ),
    (
        SubsystemMemory::ReaderQueue,
        ReclaimerPolicy::Exempt(
            "reader ahead-queue bytes are transferred by mem::take into the PreviewRing and dropped on seek/generation change inside the reader thread; per-instance SubsystemAccounting tracks them without a global owner handle",
        ),
    ),
    (
        SubsystemMemory::FrameStreamInflight,
        ReclaimerPolicy::Exempt(
            "in-flight IPC payloads are retained by the Tauri transport queue and released only by client ack or detach accounting; a registry callback cannot free transport-queued messages safely",
        ),
    ),
    (
        SubsystemMemory::PreviewTap,
        ReclaimerPolicy::Exempt(
            "last-frame tap buffers are owned by LastFrameTap instance Mutex slots and recycled for reuse across frames; global accounting is per-instance and reclamation belongs to tap owner replacement",
        ),
    ),
    (
        SubsystemMemory::DeliveryHeldFrame,
        ReclaimerPolicy::Exempt(
            "delivery-held frames are local temporaries on the single delivery worker stack between take_latest and transport send; they leave scope synchronously each iteration and need no reclaimer callback",
        ),
    ),
];

pub fn reclaimer_policy(subsystem: SubsystemMemory) -> ReclaimerPolicy {
    RECLAIMER_POLICY
        .iter()
        .find(|(s, _)| *s == subsystem)
        .map(|(_, p)| *p)
        .expect("every SubsystemMemory variant has a reclaimer policy")
}

/// Registry tags currently present, for coverage verification and telemetry.
pub fn registered_reclaimer_tags() -> Vec<&'static str> {
    RECLAIMERS
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|list| list.iter().map(|(_, tag, _)| *tag).collect()))
        .unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub enum ResourcePressureTier {
    Normal = 0,
    Elevated = 1,
    Critical = 2,
}

pub const DEFAULT_SOFT_CEILING_BYTES: u64 = 512 * 1024 * 1024;
pub const DEFAULT_HARD_CEILING_BYTES: u64 = 768 * 1024 * 1024;

/// Pairs the protocol monotonic clock with wall-clock time so telemetry
/// exported from Rust can be correlated with `performance.now()` on the
/// TypeScript side and with filesystem timestamps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct ClockAnchor {
    pub monotonic_ms: u64,
    pub wall_clock_ms: u64,
}

static CLOCK_ORIGIN: OnceLock<Instant> = OnceLock::new();

/// A single, stable monotonic↔wall-clock anchor for this process.
pub fn clock_anchor() -> ClockAnchor {
    let origin = CLOCK_ORIGIN.get_or_init(Instant::now);
    let wall_clock_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    ClockAnchor {
        monotonic_ms: origin.elapsed().as_millis() as u64,
        wall_clock_ms,
    }
}

// ---------------------------------------------------------------------------
// Machine headroom: the second, independent pressure signal
// ---------------------------------------------------------------------------

/// What the MACHINE has left, as opposed to what the editor has allocated.
///
/// [`aggregate_memory_snapshot`] answers "how much has Octavius reserved"; it
/// cannot answer "does this host have room". On a loaded machine the two
/// answers diverge sharply: an editor holding 100 MiB inside a 768 MiB ceiling
/// reports `Normal` while Windows has 1.5 GB free and is compressing pages.
/// Measured on an 8 GB host, that divergence was the difference between 1249
/// published frames and 210 — on the same binary.
///
/// Published by whoever can measure it (the app's governor thread) and read
/// lock-free by every allocation gate, so no consumer calls into the OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct SystemHeadroom {
    pub total_physical_bytes: u64,
    pub available_physical_bytes: u64,
    /// Commit headroom. RAM can be free while the commit limit is exhausted —
    /// that is the failure mode that aborts a small allocation, and physical
    /// memory alone cannot see it.
    pub commit_available_bytes: u64,
}

/// Available physical memory at or below this fraction of total ⇒ Elevated.
pub const SYSTEM_ELEVATED_PER_MILLE: u64 = 150;
/// Available physical memory at or below this fraction of total ⇒ Critical.
pub const SYSTEM_CRITICAL_PER_MILLE: u64 = 70;
/// Commit headroom at or below this ⇒ Elevated.
pub const COMMIT_ELEVATED_BYTES: u64 = 768 * 1024 * 1024;
/// Commit headroom at or below this ⇒ Critical.
pub const COMMIT_CRITICAL_BYTES: u64 = 384 * 1024 * 1024;

/// Samples required before the tier may RISE.
pub const TIER_RISE_SAMPLES: u32 = 2;
/// Samples required before it may FALL. Deliberately slower: releasing and
/// re-applying pressure costs a decoder restart per cycle, which is worse than
/// holding the reduced quality a little longer.
pub const TIER_FALL_SAMPLES: u32 = 4;

static SYS_TOTAL_PHYS: AtomicU64 = AtomicU64::new(0);
static SYS_AVAIL_PHYS: AtomicU64 = AtomicU64::new(0);
static SYS_COMMIT_AVAIL: AtomicU64 = AtomicU64::new(0);
/// The LATCHED system tier, so a reader never observes a single 500 ms flap.
static SYS_TIER: AtomicU64 = AtomicU64::new(0);

/// Dwell state for the system tier.
///
/// Pure, so the whole policy — including the rise/fall asymmetry — is testable
/// without a machine under pressure and without mutating process globals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TierLatch {
    tier: ResourcePressureTier,
    streak: u32,
}

impl TierLatch {
    pub const fn new() -> Self {
        Self {
            tier: ResourcePressureTier::Normal,
            streak: 0,
        }
    }

    pub fn tier(&self) -> ResourcePressureTier {
        self.tier
    }

    /// Observe one raw tier; return the latched tier after this sample.
    ///
    /// Rising needs [`TIER_RISE_SAMPLES`] consecutive samples, falling needs
    /// [`TIER_FALL_SAMPLES`]. A sample in the current tier resets the streak,
    /// so an intermittent reading can never accumulate across unrelated
    /// conditions.
    pub fn observe(&mut self, raw: ResourcePressureTier) -> ResourcePressureTier {
        if raw == self.tier {
            self.streak = 0;
            return self.tier;
        }
        let needed = if raw > self.tier {
            TIER_RISE_SAMPLES
        } else {
            TIER_FALL_SAMPLES
        };
        self.streak = self.streak.saturating_add(1);
        if self.streak >= needed {
            self.tier = raw;
            self.streak = 0;
        }
        self.tier
    }
}

impl Default for TierLatch {
    fn default() -> Self {
        Self::new()
    }
}

static SYS_LATCH: Mutex<TierLatch> = Mutex::new(TierLatch::new());

/// The tier implied by machine headroom alone. Pure.
///
/// `total_physical_bytes == 0` means "not measured", which is `Normal` on
/// purpose: an unmeasured machine must never be treated as constrained, or a
/// platform whose counter is unavailable would run permanently degraded.
pub fn system_tier_for(headroom: SystemHeadroom) -> ResourcePressureTier {
    if headroom.total_physical_bytes == 0 {
        return ResourcePressureTier::Normal;
    }
    let per_mille = (headroom.available_physical_bytes as u128 * 1000
        / headroom.total_physical_bytes as u128) as u64;
    if per_mille <= SYSTEM_CRITICAL_PER_MILLE
        || headroom.commit_available_bytes <= COMMIT_CRITICAL_BYTES
    {
        return ResourcePressureTier::Critical;
    }
    if per_mille <= SYSTEM_ELEVATED_PER_MILLE
        || headroom.commit_available_bytes <= COMMIT_ELEVATED_BYTES
    {
        return ResourcePressureTier::Elevated;
    }
    ResourcePressureTier::Normal
}

/// Publish a fresh headroom reading and return the latched system tier.
///
/// The latch is applied HERE rather than at the reader: `current_pressure_tier`
/// is called from every allocation gate and must stay a cheap atomic read.
pub fn publish_system_headroom(headroom: SystemHeadroom) -> ResourcePressureTier {
    publish_system_headroom_with(headroom, None)
}

/// As [`publish_system_headroom`], but with the RAW observation overridden.
///
/// The override replaces the observation, never the LATCH. A forced tier still
/// needs its dwell samples to take effect and still needs them to be released,
/// so a test that forces `Critical` proves the same rise/fall policy the
/// product runs — not a shortcut path that only exists under test.
///
/// The headroom fields are stored as measured either way: a report must still
/// show what the machine actually had, even while the tier is forced.
pub fn publish_system_headroom_with(
    headroom: SystemHeadroom,
    raw_override: Option<ResourcePressureTier>,
) -> ResourcePressureTier {
    SYS_TOTAL_PHYS.store(headroom.total_physical_bytes, Ordering::Relaxed);
    SYS_AVAIL_PHYS.store(headroom.available_physical_bytes, Ordering::Relaxed);
    SYS_COMMIT_AVAIL.store(headroom.commit_available_bytes, Ordering::Relaxed);
    let raw = raw_override.unwrap_or_else(|| system_tier_for(headroom));
    let latched = match SYS_LATCH.lock() {
        Ok(mut latch) => latch.observe(raw),
        Err(poisoned) => poisoned.into_inner().observe(raw),
    };
    SYS_TIER.store(latched as u64, Ordering::Release);
    latched
}

/// The last published headroom, or `None` before the first sample.
pub fn system_headroom() -> Option<SystemHeadroom> {
    let total_physical_bytes = SYS_TOTAL_PHYS.load(Ordering::Relaxed);
    if total_physical_bytes == 0 {
        return None;
    }
    Some(SystemHeadroom {
        total_physical_bytes,
        available_physical_bytes: SYS_AVAIL_PHYS.load(Ordering::Relaxed),
        commit_available_bytes: SYS_COMMIT_AVAIL.load(Ordering::Relaxed),
    })
}

/// The latched machine tier. `Normal` until the first sample arrives.
pub fn system_pressure_tier() -> ResourcePressureTier {
    match SYS_TIER.load(Ordering::Acquire) {
        2 => ResourcePressureTier::Critical,
        1 => ResourcePressureTier::Elevated,
        _ => ResourcePressureTier::Normal,
    }
}

static DECODER_MEMO_BYTES: AtomicU64 = AtomicU64::new(0);
static GPU_POOL_BYTES: AtomicU64 = AtomicU64::new(0);
static GPU_HELD_BYTES: AtomicU64 = AtomicU64::new(0);

/// GPU-owned bytes that are already resident and must be included in the
/// shared VRAM admission base. Keep this to resources that are (a) on the GPU
/// and (b) accounted exactly by their owners; transient frame work is leased
/// separately in [`crate::vram`] and must not be counted here.
pub fn gpu_accounted_bytes() -> u64 {
    GPU_POOL_BYTES
        .load(Ordering::Acquire)
        .saturating_add(GPU_HELD_BYTES.load(Ordering::Acquire))
        .saturating_add(READBACK_RING_BYTES.load(Ordering::Acquire))
}
static FRAME_CACHE_BYTES: AtomicU64 = AtomicU64::new(0);
static AUDIO_SESSION_BYTES: AtomicU64 = AtomicU64::new(0);
static READBACK_RING_BYTES: AtomicU64 = AtomicU64::new(0);
static PREVIEW_RING_BYTES: AtomicU64 = AtomicU64::new(0);
static TEMPORAL_CACHE_BYTES: AtomicU64 = AtomicU64::new(0);
static DECODED_AUDIO_BYTES: AtomicU64 = AtomicU64::new(0);
static MATTE_CACHE_BYTES: AtomicU64 = AtomicU64::new(0);
static READER_QUEUE_BYTES: AtomicU64 = AtomicU64::new(0);
static FRAME_STREAM_INFLIGHT_BYTES: AtomicU64 = AtomicU64::new(0);
static PREVIEW_TAP_BYTES: AtomicU64 = AtomicU64::new(0);
static DELIVERY_HELD_FRAME_BYTES: AtomicU64 = AtomicU64::new(0);

static SOFT_CEILING_BYTES: AtomicU64 = AtomicU64::new(DEFAULT_SOFT_CEILING_BYTES);
static HARD_CEILING_BYTES: AtomicU64 = AtomicU64::new(DEFAULT_HARD_CEILING_BYTES);
static PROCESS_TREE_PRIVATE_BYTES: AtomicU64 = AtomicU64::new(0);

pub fn publish_process_tree_private_bytes(bytes: Option<u64>) {
    PROCESS_TREE_PRIVATE_BYTES.store(bytes.unwrap_or(0), Ordering::Release);
}

fn process_tree_budget(total_physical: u64) -> u64 {
    (total_physical / 4).clamp(512 * 1024 * 1024, 8 * 1024 * 1024 * 1024)
}
static RECLAIMS_TRIGGERED: AtomicU64 = AtomicU64::new(0);
static BYTES_RECLAIMED_TOTAL: AtomicU64 = AtomicU64::new(0);
static NEXT_RECLAIMER_ID: AtomicU64 = AtomicU64::new(1);

type ReclaimerFn = std::sync::Arc<dyn Fn(ResourcePressureTier) -> u64 + Send + Sync>;
static RECLAIMERS: Mutex<Option<Vec<(u64, &'static str, ReclaimerFn)>>> = Mutex::new(None);

/// RAII handle that unregisters a reclaimer when dropped.
pub struct ReclaimerGuard {
    id: u64,
}

impl Drop for ReclaimerGuard {
    fn drop(&mut self) {
        unregister_reclaimer(self.id);
    }
}

/// RAII per-instance byte tracker that updates a global `SubsystemMemory`
/// counter via symmetric deltas and resets its contribution to 0 on Drop.
#[derive(Debug)]
pub struct SubsystemAccounting {
    subsystem: SubsystemMemory,
    bytes: AtomicU64,
}

impl SubsystemAccounting {
    pub const fn new(subsystem: SubsystemMemory) -> Self {
        Self {
            subsystem,
            bytes: AtomicU64::new(0),
        }
    }

    pub fn set(&self, new_bytes: u64) {
        let prev = self.bytes.swap(new_bytes, Ordering::AcqRel);
        if new_bytes > prev {
            add_subsystem_bytes(self.subsystem, new_bytes - prev);
        } else if prev > new_bytes {
            sub_subsystem_bytes(self.subsystem, prev - new_bytes);
        }
    }

    pub fn get(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }

    /// Add bytes owned by an independently completing background job.
    pub fn add(&self, bytes: u64) {
        if bytes != 0 {
            self.bytes.fetch_add(bytes, Ordering::AcqRel);
            add_subsystem_bytes(self.subsystem, bytes);
        }
    }
}

impl Drop for SubsystemAccounting {
    fn drop(&mut self) {
        self.set(0);
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AggregateMemorySnapshot {
    pub decoder_memo_bytes: u64,
    pub gpu_texture_pool_bytes: u64,
    pub gpu_held_media_bytes: u64,
    pub frame_cache_bytes: u64,
    pub audio_session_bytes: u64,
    pub readback_ring_bytes: u64,
    pub preview_ring_bytes: u64,
    pub temporal_frame_cache_bytes: u64,
    pub decoded_audio_cache_bytes: u64,
    pub matte_cache_bytes: u64,
    pub reader_queue_bytes: u64,
    pub frame_stream_inflight_bytes: u64,
    pub preview_tap_bytes: u64,
    pub delivery_held_frame_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct GlobalResourceSnapshot {
    pub subsystems: AggregateMemorySnapshot,
    /// The EFFECTIVE tier — the more restrictive of the two signals below.
    pub tier: ResourcePressureTier,
    /// The accounting-only tier. Reported separately so a reader can tell
    /// "we have allocated a lot" apart from "this machine is short"; when the
    /// two disagree, the machine is the one that matters.
    pub accounted_tier: ResourcePressureTier,
    /// The last published machine headroom. `None` before the first sample,
    /// which is a fact worth reporting rather than papering over with zeros.
    pub system_headroom: Option<SystemHeadroom>,
    /// Independent process-tree private commit, when sampled. It is never
    /// added to the tracked subsystem bytes.
    pub process_tree_private_bytes: Option<u64>,
    pub soft_ceiling_bytes: u64,
    pub hard_ceiling_bytes: u64,
    pub pressure_events_total: u64,
    pub reclaims_triggered: u64,
    pub bytes_reclaimed_total: u64,
}

/// Configure soft and hard aggregate memory ceilings (bytes).
pub fn set_memory_ceilings(soft_bytes: u64, hard_bytes: u64) {
    let soft = soft_bytes.max(1);
    let hard = hard_bytes.max(soft);
    SOFT_CEILING_BYTES.store(soft, Ordering::Relaxed);
    HARD_CEILING_BYTES.store(hard, Ordering::Relaxed);
}

/// Coarse machine memory class, derived ONLY from total physical RAM the
/// governor published (never from device names or guessed tiers).
///
/// `0` (unpublished) maps to `Standard`: unknown machines keep the
/// historical mid behavior and never the most permissive one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum MemoryClass {
    /// Under 12 GiB total — includes the 8 GB baseline the default
    /// ceilings were tuned on.
    Constrained,
    /// 12–24 GiB, plus the unknown-machine fallback.
    Standard,
    /// 24 GiB and above.
    Large,
}

pub fn machine_memory_class(total_physical_bytes: u64) -> MemoryClass {
    const GIB: u64 = 1024 * 1024 * 1024;
    match total_physical_bytes {
        0 => MemoryClass::Standard,
        t if t < 12 * GIB => MemoryClass::Constrained,
        t if t < 24 * GIB => MemoryClass::Standard,
        _ => MemoryClass::Large,
    }
}

/// RAM-scaled tracked-memory ceilings (Phase 7).
///
/// The defaults (512/768 MiB) were tuned on an 8 GB host and stay the
/// FLOOR on every machine — scaling only ever widens them: hard ceiling =
/// total/10 clamped to [default, 2 GiB], soft = 2/3 of hard. A 32 GiB+
/// machine gets ≈2 GiB of tracked headroom instead of being held to
/// 8 GB-era budgets; a smaller machine never shrinks below what was
/// already proven. `0` (unpublished) returns the defaults unchanged.
pub fn scaled_memory_ceilings(total_physical_bytes: u64) -> (u64, u64) {
    if total_physical_bytes == 0 {
        return (DEFAULT_SOFT_CEILING_BYTES, DEFAULT_HARD_CEILING_BYTES);
    }
    let hard = (total_physical_bytes / 10)
        .max(DEFAULT_HARD_CEILING_BYTES)
        .min(2 * 1024 * 1024 * 1024);
    let soft = (hard * 2 / 3).max(DEFAULT_SOFT_CEILING_BYTES).min(hard);
    (soft, hard)
}

/// Detected machine profile: the facts adaptation policies key on.
/// GPU facts deliberately stay in the gpu crate (`GpuDevice` adapter
/// info) — this profile is the CPU/RAM half, owned here with headroom.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct MachineProfile {
    pub memory_class: MemoryClass,
    /// Total physical RAM in bytes; 0 when the governor has not published.
    pub total_ram_bytes: u64,
    pub logical_cores: usize,
    /// Best-effort CPU model string (platform source; `None` when the
    /// platform does not expose one without new dependencies).
    pub cpu_model: Option<String>,
}

impl MachineProfile {
    /// Snapshot the current profile. Total RAM comes from the last
    /// governor publication (0 until the first tick); cores/model are
    /// detected once and cached.
    pub fn detect() -> Self {
        let total = SYS_TOTAL_PHYS.load(Ordering::Relaxed);
        Self {
            memory_class: machine_memory_class(total),
            total_ram_bytes: total,
            logical_cores: logical_cores(),
            cpu_model: cpu_model_cached().clone(),
        }
    }
}

fn logical_cores() -> usize {
    static CORES: OnceLock<usize> = OnceLock::new();
    *CORES.get_or_init(|| {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .max(1)
    })
}

fn cpu_model_cached() -> Option<String> {
    static MODEL: OnceLock<Option<String>> = OnceLock::new();
    MODEL.get_or_init(detect_cpu_model).clone()
}

fn detect_cpu_model() -> Option<String> {
    #[cfg(windows)]
    {
        std::env::var("PROCESSOR_IDENTIFIER")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }
    #[cfg(target_os = "linux")]
    {
        std::fs::read_to_string("/proc/cpuinfo")
            .ok()
            .and_then(|text| parse_cpu_model_linux(&text))
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        None
    }
}

/// Extract the `model name` value from /proc/cpuinfo-shaped text.
fn parse_cpu_model_linux(cpuinfo: &str) -> Option<String> {
    cpuinfo.lines().find_map(|line| {
        line.strip_prefix("model name")
            .and_then(|rest| rest.split(':').nth(1))
            .map(|v| v.trim().to_string())
            .filter(|s| !s.is_empty())
    })
}

/// Register a subsystem reclamation callback invoked when pressure rises.
pub fn register_reclaimer(
    tag: &'static str,
    reclaim: impl Fn(ResourcePressureTier) -> u64 + Send + Sync + 'static,
) -> u64 {
    let id = NEXT_RECLAIMER_ID.fetch_add(1, Ordering::Relaxed);
    let cb: ReclaimerFn = std::sync::Arc::new(reclaim);
    if let Ok(mut guard) = RECLAIMERS.lock() {
        let list = guard.get_or_insert_with(Vec::new);
        list.push((id, tag, cb));
    }
    id
}

/// Register a subsystem reclamation callback and return an RAII guard that
/// unregisters it on drop.
pub fn register_reclaimer_guard(
    tag: &'static str,
    reclaim: impl Fn(ResourcePressureTier) -> u64 + Send + Sync + 'static,
) -> ReclaimerGuard {
    ReclaimerGuard {
        id: register_reclaimer(tag, reclaim),
    }
}

/// Unregister a previously registered reclaimer by id.
pub fn unregister_reclaimer(id: u64) {
    if let Ok(mut guard) = RECLAIMERS.lock() {
        if let Some(list) = guard.as_mut() {
            list.retain(|(entry_id, _, _)| *entry_id != id);
        }
    }
}

fn subsystem_slot(subsystem: SubsystemMemory) -> &'static AtomicU64 {
    match subsystem {
        SubsystemMemory::DecoderMemo => &DECODER_MEMO_BYTES,
        SubsystemMemory::GpuTexturePool => &GPU_POOL_BYTES,
        SubsystemMemory::GpuHeldMedia => &GPU_HELD_BYTES,
        SubsystemMemory::FrameCache => &FRAME_CACHE_BYTES,
        SubsystemMemory::AudioSession => &AUDIO_SESSION_BYTES,
        SubsystemMemory::ReadbackRing => &READBACK_RING_BYTES,
        SubsystemMemory::PreviewRing => &PREVIEW_RING_BYTES,
        SubsystemMemory::TemporalFrameCache => &TEMPORAL_CACHE_BYTES,
        SubsystemMemory::DecodedAudioCache => &DECODED_AUDIO_BYTES,
        SubsystemMemory::MatteCache => &MATTE_CACHE_BYTES,
        SubsystemMemory::ReaderQueue => &READER_QUEUE_BYTES,
        SubsystemMemory::FrameStreamInflight => &FRAME_STREAM_INFLIGHT_BYTES,
        SubsystemMemory::PreviewTap => &PREVIEW_TAP_BYTES,
        SubsystemMemory::DeliveryHeldFrame => &DELIVERY_HELD_FRAME_BYTES,
    }
}

/// Update the live byte counter for a subsystem.
pub fn set_subsystem_bytes(subsystem: SubsystemMemory, bytes: u64) {
    subsystem_slot(subsystem).store(bytes, Ordering::Relaxed);
}

/// Add `delta` bytes to a subsystem counter.
pub fn add_subsystem_bytes(subsystem: SubsystemMemory, delta: u64) {
    if delta > 0 {
        subsystem_slot(subsystem).fetch_add(delta, Ordering::Relaxed);
    }
}

/// Subtract up to `delta` bytes from a subsystem counter (saturating at 0).
pub fn sub_subsystem_bytes(subsystem: SubsystemMemory, delta: u64) {
    if delta > 0 {
        let _ = subsystem_slot(subsystem).fetch_update(
            Ordering::Relaxed,
            Ordering::Relaxed,
            |cur| Some(cur.saturating_sub(delta)),
        );
    }
}

/// Read the aggregate memory consumption across tracked preview subsystems.
pub fn aggregate_memory_snapshot() -> AggregateMemorySnapshot {
    let decoder_memo_bytes = DECODER_MEMO_BYTES.load(Ordering::Relaxed);
    let gpu_texture_pool_bytes = GPU_POOL_BYTES.load(Ordering::Relaxed);
    let gpu_held_media_bytes = GPU_HELD_BYTES.load(Ordering::Relaxed);
    let frame_cache_bytes = FRAME_CACHE_BYTES.load(Ordering::Relaxed);
    let audio_session_bytes = AUDIO_SESSION_BYTES.load(Ordering::Relaxed);
    let readback_ring_bytes = READBACK_RING_BYTES.load(Ordering::Relaxed);
    let preview_ring_bytes = PREVIEW_RING_BYTES.load(Ordering::Relaxed);
    let temporal_frame_cache_bytes = TEMPORAL_CACHE_BYTES.load(Ordering::Relaxed);
    let decoded_audio_cache_bytes = DECODED_AUDIO_BYTES.load(Ordering::Relaxed);
    let matte_cache_bytes = MATTE_CACHE_BYTES.load(Ordering::Relaxed);
    let reader_queue_bytes = READER_QUEUE_BYTES.load(Ordering::Relaxed);
    let frame_stream_inflight_bytes = FRAME_STREAM_INFLIGHT_BYTES.load(Ordering::Relaxed);
    let preview_tap_bytes = PREVIEW_TAP_BYTES.load(Ordering::Relaxed);
    let delivery_held_frame_bytes = DELIVERY_HELD_FRAME_BYTES.load(Ordering::Relaxed);
    let total_bytes = decoder_memo_bytes
        .saturating_add(gpu_texture_pool_bytes)
        .saturating_add(gpu_held_media_bytes)
        .saturating_add(frame_cache_bytes)
        .saturating_add(audio_session_bytes)
        .saturating_add(readback_ring_bytes)
        .saturating_add(preview_ring_bytes)
        .saturating_add(temporal_frame_cache_bytes)
        .saturating_add(decoded_audio_cache_bytes)
        .saturating_add(matte_cache_bytes)
        .saturating_add(reader_queue_bytes)
        .saturating_add(frame_stream_inflight_bytes)
        .saturating_add(preview_tap_bytes)
        .saturating_add(delivery_held_frame_bytes);
    AggregateMemorySnapshot {
        decoder_memo_bytes,
        gpu_texture_pool_bytes,
        gpu_held_media_bytes,
        frame_cache_bytes,
        audio_session_bytes,
        readback_ring_bytes,
        preview_ring_bytes,
        temporal_frame_cache_bytes,
        decoded_audio_cache_bytes,
        matte_cache_bytes,
        reader_queue_bytes,
        frame_stream_inflight_bytes,
        preview_tap_bytes,
        delivery_held_frame_bytes,
        total_bytes,
    }
}

/// The tier implied by the editor's OWN accounting — the original rule.
///
/// Kept as a named function so a report (and a test) can separate "we have
/// allocated a lot" from "the machine is short". They are different questions
/// and, on a loaded host, they give different answers.
pub fn accounted_pressure_tier() -> ResourcePressureTier {
    let total = aggregate_memory_snapshot().total_bytes;
    let hard = HARD_CEILING_BYTES.load(Ordering::Relaxed);
    let soft = SOFT_CEILING_BYTES.load(Ordering::Relaxed);
    if total >= hard {
        ResourcePressureTier::Critical
    } else if total >= soft {
        ResourcePressureTier::Elevated
    } else {
        ResourcePressureTier::Normal
    }
}

/// The EFFECTIVE tier: the more restrictive of the two independent signals.
///
/// Acting on accounting alone is how the editor reported `Normal` for an entire
/// run while the host had ~1.5 GB free of 8 GB and was compressing pages.
pub fn current_pressure_tier() -> ResourcePressureTier {
    accounted_pressure_tier().max(system_pressure_tier())
}

/// Trigger priority-based reclamation across registered subsystems when
/// pressure is `Elevated` or `Critical` (or when `force` is true).
/// Returns total bytes reclaimed.
pub fn enforce_pressure_policy(force: bool) -> u64 {
    let tier = current_pressure_tier();
    if !force && tier == ResourcePressureTier::Normal {
        return 0;
    }
    let effective_tier = if force && tier == ResourcePressureTier::Normal {
        ResourcePressureTier::Elevated
    } else {
        tier
    };
    RECLAIMS_TRIGGERED.fetch_add(1, Ordering::Relaxed);
    let snapshot: Vec<ReclaimerFn> = match RECLAIMERS.lock() {
        Ok(guard) => guard
            .as_ref()
            .map(|list| list.iter().map(|(_, _, f)| std::sync::Arc::clone(f)).collect())
            .unwrap_or_default(),
        Err(_) => Vec::new(),
    };
    let mut reclaimed = 0u64;
    for f in snapshot {
        reclaimed = reclaimed.saturating_add(f(effective_tier));
    }
    if reclaimed > 0 {
        BYTES_RECLAIMED_TOTAL.fetch_add(reclaimed, Ordering::Relaxed);
    }
    reclaimed
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum AdmissionPriority {
    Essential,
    NonEssential,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum AdmissionOutcome {
    Admitted,
    AdmittedAfterReclaim {
        reclaimed_bytes: u64,
    },
    RejectedHardCeiling {
        requested_bytes: u64,
        total_bytes: u64,
        hard_ceiling_bytes: u64,
    },
}

/// An atomic-only budget observation. This does not reserve bytes and cannot
/// reclaim memory. Owners must enforce their own local limits after checking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryBudgetCheck {
    WithinBudget,
    OverBudget { total_bytes: u64, requested_bytes: u64, hard_ceiling_bytes: u64 },
}

fn memory_budget_check(total: u64, requested: u64, hard: u64) -> MemoryBudgetCheck {
    if total.saturating_add(requested) <= hard {
        MemoryBudgetCheck::WithinBudget
    } else {
        MemoryBudgetCheck::OverBudget {
            total_bytes: total,
            requested_bytes: requested,
            hard_ceiling_bytes: hard,
        }
    }
}

/// Observe tracked pressure without locking, invoking reclaimers or recording
/// events. Deadline-sensitive owners must use preallocated local capacity.
pub fn check_memory_budget_no_reclaim(requested_bytes: u64) -> MemoryBudgetCheck {
    memory_budget_check(
        aggregate_memory_snapshot().total_bytes,
        requested_bytes,
        HARD_CEILING_BYTES.load(Ordering::Relaxed),
    )
}

static BACKGROUND_RESERVATIONS: AtomicU64 = AtomicU64::new(0);
// Shared ceiling for background and explicitly user-initiated work.
static ALL_WORK_RESERVATIONS: AtomicU64 = AtomicU64::new(0);

struct ReservationCounter {
    bytes: u64,
    counter: &'static AtomicU64,
}

impl Drop for ReservationCounter {
    fn drop(&mut self) { self.counter.fetch_sub(self.bytes, Ordering::AcqRel); }
}

/// A short-lived estimate for optional background work. This is separate from
/// owned-byte accounting and is released when the worker actually exits.
pub struct BackgroundReservation {
    bytes: u64,
    counter: &'static AtomicU64,
    _overall: Option<ReservationCounter>,
}

impl Drop for BackgroundReservation {
    fn drop(&mut self) {
        self.counter.fetch_sub(self.bytes, Ordering::AcqRel);
    }
}

/// Best-effort noncritical admission. Never locks or invokes reclaimers.
/// Domain owners retain scheduling, cancellation and their own memory limits.
pub fn try_reserve_background(bytes: u64) -> Option<BackgroundReservation> {
    let physical = SYS_TOTAL_PHYS.load(Ordering::Relaxed);
    let private = PROCESS_TREE_PRIVATE_BYTES.load(Ordering::Acquire);
    let mut reservation = reserve_background_with(
        &BACKGROUND_RESERVATIONS,
        bytes,
        aggregate_memory_snapshot().total_bytes,
        HARD_CEILING_BYTES.load(Ordering::Relaxed),
        (private > 0 && physical > 0).then(|| (private, process_tree_budget(physical))),
        system_pressure_tier(),
    )?;
    reservation._overall = Some(reserve_current_work(bytes)?);
    Some(reservation)
}

/// Admission for an explicitly requested, potentially large foreground job.
/// It shares the hard and process ceilings with background work. The owner
/// controls cancellation and its own maximum job size.
pub struct ForegroundReservation { _counter: ReservationCounter }

pub fn try_reserve_foreground(bytes: u64) -> Option<ForegroundReservation> {
    reserve_current_work(bytes).map(|counter| ForegroundReservation { _counter: counter })
}

// Claim before the final snapshot. Owners publish retained-byte accounting
// before dropping their permit, so a concurrent handoff cannot hide growth.
fn reserve_current_work(bytes: u64) -> Option<ReservationCounter> {
    let physical = SYS_TOTAL_PHYS.load(Ordering::Relaxed);
    let private = PROCESS_TREE_PRIVATE_BYTES.load(Ordering::Acquire);
    let permit = reserve_work_with(
        &ALL_WORK_RESERVATIONS, bytes, aggregate_memory_snapshot().total_bytes,
        HARD_CEILING_BYTES.load(Ordering::Relaxed),
        (private > 0 && physical > 0).then(|| (private, process_tree_budget(physical))),
        system_pressure_tier(),
    )?;
    let reserved = ALL_WORK_RESERVATIONS.load(Ordering::Acquire);
    let total = aggregate_memory_snapshot().total_bytes;
    let private = PROCESS_TREE_PRIVATE_BYTES.load(Ordering::Acquire);
    if total.saturating_add(reserved) > HARD_CEILING_BYTES.load(Ordering::Relaxed)
        || (private > 0 && physical > 0
            && private.saturating_add(reserved) > process_tree_budget(physical))
        || system_pressure_tier() == ResourcePressureTier::Critical
    {
        return None;
    }
    Some(permit)
}

fn reserve_work_with(
    counter: &'static AtomicU64, bytes: u64, total: u64, hard: u64,
    process: Option<(u64, u64)>, tier: ResourcePressureTier,
) -> Option<ReservationCounter> {
    if tier == ResourcePressureTier::Critical { return None; }
    let mut reserved = counter.load(Ordering::Acquire);
    for _ in 0..4 {
        let next = reserved.checked_add(bytes)?;
        if total.saturating_add(next) > hard || process.is_some_and(|(private, limit)| private.saturating_add(next) > limit) {
            return None;
        }
        match counter.compare_exchange_weak(reserved, next, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => return Some(ReservationCounter { bytes, counter }),
            Err(current) => reserved = current,
        }
    }
    None
}

/// The same bounded admission operation is used with isolated counters in tests.
fn reserve_background_with(
    counter: &'static AtomicU64,
    bytes: u64,
    total: u64,
    hard: u64,
    process: Option<(u64, u64)>,
    tier: ResourcePressureTier,
) -> Option<BackgroundReservation> {
    const MAX_BACKGROUND_BYTES: u64 = 128 * 1024 * 1024;
    if tier == ResourcePressureTier::Critical { return None; }
    let mut reserved = counter.load(Ordering::Acquire);
    for _ in 0..4 {
        let next = reserved.checked_add(bytes)?;
        if next > MAX_BACKGROUND_BYTES || total.saturating_add(next) > hard
            || process.is_some_and(|(private, limit)| private.saturating_add(next) > limit) {
            return None;
        }
        match counter.compare_exchange_weak(
            reserved, next, Ordering::AcqRel, Ordering::Acquire,
        ) {
            Ok(_) => return Some(BackgroundReservation { bytes, counter, _overall: None }),
            Err(current) => reserved = current,
        }
    }
    None
}

/// Estimated bytes currently reserved by optional background workers.
pub fn background_reserved_bytes() -> u64 {
    BACKGROUND_RESERVATIONS.load(Ordering::Acquire)
}

/// Estimated bytes reserved by all admitted foreground and background work.
/// Background reservations are a subset of this value, not an additional charge.
pub fn work_reserved_bytes() -> u64 {
    ALL_WORK_RESERVATIONS.load(Ordering::Acquire)
}

/// Workload labels describe admission estimates, never owned allocations.
#[derive(Debug, Clone, Copy)]
#[repr(usize)]
pub enum WorkKind { PreviewWarm, PreviewBake, Export, AudioAnalysis, AudioLab }

const WORK_KINDS: [(&str, WorkKind); 5] = [
    ("preview_warm", WorkKind::PreviewWarm), ("preview_bake", WorkKind::PreviewBake),
    ("export", WorkKind::Export),
    ("audio_analysis", WorkKind::AudioAnalysis), ("audio_lab", WorkKind::AudioLab),
];

struct WorkCounters { active: AtomicU64, jobs: AtomicU64, peak: AtomicU64, attempts: AtomicU64, denied: AtomicU64 }
impl WorkCounters {
    const fn new() -> Self { Self { active: AtomicU64::new(0), jobs: AtomicU64::new(0), peak: AtomicU64::new(0), attempts: AtomicU64::new(0), denied: AtomicU64::new(0) } }
}
static WORK_COUNTERS: [WorkCounters; 5] = [const { WorkCounters::new() }; 5];

/// Keeps the original admission permit alive for the actual worker lifetime.
pub struct AttributedWork<T> { _permit: T, kind: WorkKind, bytes: u64 }
impl<T> Drop for AttributedWork<T> {
    fn drop(&mut self) {
        let counters = &WORK_COUNTERS[self.kind as usize];
        counters.active.fetch_sub(self.bytes, Ordering::AcqRel);
        counters.jobs.fetch_sub(1, Ordering::AcqRel);
    }
}

fn attributed<T>(kind: WorkKind, bytes: u64, reserve: impl FnOnce() -> Option<T>) -> Option<AttributedWork<T>> {
    let counters = &WORK_COUNTERS[kind as usize];
    counters.attempts.fetch_add(1, Ordering::Relaxed);
    match reserve() {
        Some(permit) => {
            counters.jobs.fetch_add(1, Ordering::AcqRel);
            let active = counters.active.fetch_add(bytes, Ordering::AcqRel).saturating_add(bytes);
            counters.peak.fetch_max(active, Ordering::Relaxed);
            Some(AttributedWork { _permit: permit, kind, bytes })
        }
        None => { counters.denied.fetch_add(1, Ordering::Relaxed); None }
    }
}

pub fn reserve_background_for(kind: WorkKind, bytes: u64) -> Option<AttributedWork<BackgroundReservation>> {
    attributed(kind, bytes, || try_reserve_background(bytes))
}
pub fn reserve_foreground_for(kind: WorkKind, bytes: u64) -> Option<AttributedWork<ForegroundReservation>> {
    attributed(kind, bytes, || try_reserve_foreground(bytes))
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WorkUsage { pub kind: String, pub active_jobs: u64, pub active_estimated_bytes: u64, pub peak_estimated_bytes: u64, pub attempts: u64, pub denied: u64 }
pub fn workload_usage() -> Vec<WorkUsage> {
    WORK_KINDS.iter().map(|(name, kind)| {
        let c = &WORK_COUNTERS[*kind as usize];
        WorkUsage { kind: (*name).to_string(), active_jobs: c.jobs.load(Ordering::Acquire), active_estimated_bytes: c.active.load(Ordering::Acquire), peak_estimated_bytes: c.peak.load(Ordering::Relaxed), attempts: c.attempts.load(Ordering::Relaxed), denied: c.denied.load(Ordering::Relaxed) }
    }).collect()
}

#[cfg(test)]
mod workload_tests {
    use super::*;

    #[test]
    fn attributed_permit_releases_its_estimate_on_drop() {
        let index = WorkKind::AudioLab as usize;
        let before = WORK_COUNTERS[index].active.load(Ordering::Acquire);
        let jobs = WORK_COUNTERS[index].jobs.load(Ordering::Acquire);
        let permit = attributed(WorkKind::AudioLab, 4096, || Some(())).unwrap();
        assert_eq!(WORK_COUNTERS[index].active.load(Ordering::Acquire), before + 4096);
        assert_eq!(WORK_COUNTERS[index].jobs.load(Ordering::Acquire), jobs + 1);
        drop(permit);
        assert_eq!(WORK_COUNTERS[index].active.load(Ordering::Acquire), before);
        assert_eq!(WORK_COUNTERS[index].jobs.load(Ordering::Acquire), jobs);
        assert!(attributed::<()>(WorkKind::AudioLab, 4096, || None).is_none());
    }
}

/// Request admission against the global hard resource ceiling (768 MiB default
/// for tracked subsystem budgets; does not cap OS process RAM or physical VRAM).
/// At hard pressure, runs safe reclamation first, recalculates accounted memory,
/// and rejects non-essential allocations when the budget remains exceeded.
pub fn request_memory_admission(
    tag: &'static str,
    requested_bytes: u64,
    priority: AdmissionPriority,
) -> AdmissionOutcome {
    let hard = HARD_CEILING_BYTES.load(Ordering::Relaxed);
    let total = aggregate_memory_snapshot().total_bytes;
    if total.saturating_add(requested_bytes) <= hard {
        return AdmissionOutcome::Admitted;
    }

    let reclaimed_bytes = enforce_pressure_policy(true);
    let total_after = aggregate_memory_snapshot().total_bytes;
    admission_decision(
        tag,
        total_after,
        requested_bytes,
        hard,
        reclaimed_bytes,
        priority,
    )
}

/// The pure admission decision used by every production call site. Exposed so
/// rejection and recovery can be tested deterministically without mutating the
/// process-wide ceiling counters.
pub fn admission_decision(
    tag: &'static str,
    total_bytes: u64,
    requested_bytes: u64,
    hard_ceiling_bytes: u64,
    reclaimed_bytes: u64,
    priority: AdmissionPriority,
) -> AdmissionOutcome {
    if total_bytes.saturating_add(requested_bytes) <= hard_ceiling_bytes {
        return if reclaimed_bytes > 0 {
            AdmissionOutcome::AdmittedAfterReclaim { reclaimed_bytes }
        } else {
            AdmissionOutcome::Admitted
        };
    }
    if priority == AdmissionPriority::Essential {
        return AdmissionOutcome::AdmittedAfterReclaim { reclaimed_bytes };
    }
    record_allocation_pressure(AllocationPressure {
        tag,
        requested_bytes: usize::try_from(requested_bytes).unwrap_or(usize::MAX),
    });
    AdmissionOutcome::RejectedHardCeiling {
        requested_bytes,
        total_bytes,
        hard_ceiling_bytes,
    }
}

pub fn global_resource_snapshot() -> GlobalResourceSnapshot {
    let subsystems = aggregate_memory_snapshot();
    GlobalResourceSnapshot {
        subsystems,
        tier: current_pressure_tier(),
        accounted_tier: accounted_pressure_tier(),
        system_headroom: system_headroom(),
        process_tree_private_bytes: match PROCESS_TREE_PRIVATE_BYTES.load(Ordering::Acquire) {
            0 => None,
            bytes => Some(bytes),
        },
        soft_ceiling_bytes: SOFT_CEILING_BYTES.load(Ordering::Relaxed),
        hard_ceiling_bytes: HARD_CEILING_BYTES.load(Ordering::Relaxed),
        pressure_events_total: PRESSURE_COUNT.load(Ordering::Relaxed),
        reclaims_triggered: RECLAIMS_TRIGGERED.load(Ordering::Relaxed),
        bytes_reclaimed_total: BYTES_RECLAIMED_TOTAL.load(Ordering::Relaxed),
    }
}

/// Record an allocation-pressure event for native diagnostics, preserving
/// subsystem identity (`tag`), `requested_bytes`, and `timestamp_ms`.
pub fn record_allocation_pressure(pressure: AllocationPressure) {
    PRESSURE_COUNT.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut guard) = LAST_PRESSURE.lock() {
        *guard = Some(pressure);
    }
    if let Ok(mut events) = PRESSURE_EVENTS.lock() {
        let ring = events.get_or_insert_with(|| VecDeque::with_capacity(PRESSURE_EVENT_CAP));
        if ring.len() >= PRESSURE_EVENT_CAP {
            ring.pop_front();
        }
        let epoch_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        ring.push_back(AllocationPressureEvent {
            tag: pressure.tag,
            requested_bytes: pressure.requested_bytes,
            timestamp_ms: epoch_ms,
        });
    }
}

/// Recent allocation-pressure events (bounded to 64 entries), preserving
/// subsystem identity, requested byte count, and timestamp.
pub fn recent_allocation_pressure_events() -> Vec<AllocationPressureEvent> {
    PRESSURE_EVENTS
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|r| r.iter().copied().collect()))
        .unwrap_or_default()
}

/// Total number of recorded allocation-pressure events in this process.
pub fn allocation_pressure_count() -> u64 {
    PRESSURE_COUNT.load(Ordering::Relaxed)
}

/// Most recent recorded allocation-pressure event, if any.
pub fn last_allocation_pressure() -> Option<AllocationPressure> {
    LAST_PRESSURE.lock().ok().and_then(|g| *g)
}

/// Checked RGBA byte calculation (`width * height * 4`).
/// Never uses saturating multiplication, which could turn overflow into an
/// enormous allocation request.
pub fn checked_rgba_bytes(
    tag: &'static str,
    width: u32,
    height: u32,
) -> Result<usize, AllocationPressure> {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| {
            let p = AllocationPressure {
                tag,
                requested_bytes: usize::MAX,
            };
            record_allocation_pressure(p);
            p
        })
}

/// Reserve capacity for `len` bytes with FALLIBLE allocation.
pub fn try_bytes_with_capacity(
    tag: &'static str,
    len: usize,
) -> Result<Vec<u8>, AllocationPressure> {
    let mut buf = Vec::new();
    buf.try_reserve_exact(len).map_err(|_| {
        let p = AllocationPressure {
            tag,
            requested_bytes: len,
        };
        record_allocation_pressure(p);
        p
    })?;
    Ok(buf)
}

/// Zero-filled bytes with FALLIBLE allocation.
/// `vec![0u8; n]` aborts on OOM and cannot be caught by `catch_unwind`;
/// `try_reserve_exact` turns a shortage into a normal `Result`.
pub fn try_zeroed_bytes(tag: &'static str, len: usize) -> Result<Vec<u8>, AllocationPressure> {
    let mut buf = try_bytes_with_capacity(tag, len)?;
    buf.resize(len, 0);
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_admission_accounts_concurrency_and_releases_on_all_exits() {
        static RESERVED: AtomicU64 = AtomicU64::new(0);
        const MIB: u64 = 1024 * 1024;
        let reserve = |bytes, total, tier| {
            reserve_background_with(&RESERVED, bytes, total, 256 * MIB, None, tier)
        };
        assert!(reserve(1, 0, ResourcePressureTier::Critical).is_none());
        assert!(reserve(2 * MIB, 255 * MIB, ResourcePressureTier::Normal).is_none());
        let soft = reserve(8 * MIB, 0, ResourcePressureTier::Elevated).unwrap();
        assert_eq!(RESERVED.load(Ordering::Acquire), 8 * MIB);
        drop(soft);
        assert!(reserve_background_with(&RESERVED, MIB, 0, 256 * MIB,
            Some((10 * MIB, 10 * MIB)), ResourcePressureTier::Normal).is_none());

        let barrier = std::sync::Barrier::new(9);
        std::thread::scope(|scope| {
            let mut workers = Vec::new();
            for _ in 0..8 {
                let barrier = &barrier;
                workers.push(scope.spawn(move || {
                    let permit = reserve_background_with(&RESERVED, 32 * MIB, 0,
                        256 * MIB, None, ResourcePressureTier::Normal);
                    barrier.wait();
                    barrier.wait();
                    drop(permit);
                }));
            }
            barrier.wait();
            assert!(RESERVED.load(Ordering::Acquire) <= 128 * MIB);
            assert!(reserve(129 * MIB, 0, ResourcePressureTier::Normal).is_none());
            barrier.wait();
            for worker in workers { worker.join().unwrap(); }
        });
        assert_eq!(RESERVED.load(Ordering::Acquire), 0);
        let failure = std::panic::catch_unwind(|| {
            let _permit = reserve(64 * MIB, 0, ResourcePressureTier::Normal).unwrap();
            panic!("simulated worker failure");
        });
        assert!(failure.is_err());
        assert_eq!(RESERVED.load(Ordering::Acquire), 0);
        let _next = reserve(128 * MIB, 0, ResourcePressureTier::Normal).unwrap();
        assert!(reserve(1, 0, ResourcePressureTier::Normal).is_none());
    }

    #[test]
    fn overlapping_reservations_cannot_both_claim_the_same_headroom() {
        use std::sync::{Arc, Barrier};
        static RESERVED: AtomicU64 = AtomicU64::new(0);
        const MIB: u64 = 1024 * 1024;
        let barrier = Arc::new(Barrier::new(3));
        let workers: Vec<_> = (0..2).map(|_| {
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                let permit = reserve_work_with(
                    &RESERVED, 60 * MIB, 700 * MIB, 768 * MIB,
                    None, ResourcePressureTier::Normal,
                );
                let admitted = permit.is_some();
                barrier.wait();
                drop(permit);
                admitted
            })
        }).collect();
        barrier.wait();
        barrier.wait();
        let admitted = workers.into_iter().map(|worker| worker.join().unwrap() as usize).sum::<usize>();
        assert_eq!(admitted, 1);
        assert_eq!(RESERVED.load(Ordering::Acquire), 0);
    }

    #[test]
    fn foreground_and_background_share_the_work_ceiling() {
        static TOTAL: AtomicU64 = AtomicU64::new(0);
        const MIB: u64 = 1024 * 1024;
        let reserve = |bytes, tier| reserve_work_with(&TOTAL, bytes, 32 * MIB, 256 * MIB, None, tier);
        assert!(reserve(MIB, ResourcePressureTier::Critical).is_none());
        let foreground = reserve(160 * MIB, ResourcePressureTier::Normal).unwrap();
        let background = reserve(64 * MIB, ResourcePressureTier::Elevated).unwrap();
        assert_eq!(TOTAL.load(Ordering::Acquire), 224 * MIB);
        assert!(reserve(MIB, ResourcePressureTier::Normal).is_none());
        drop(foreground);
        assert_eq!(TOTAL.load(Ordering::Acquire), 64 * MIB);
        assert!(reserve_work_with(&TOTAL, MIB, 0, 256 * MIB, Some((100 * MIB, 120 * MIB)), ResourcePressureTier::Normal).is_none());
        drop(background);
        assert_eq!(TOTAL.load(Ordering::Acquire), 0);
    }

    #[test]
    fn every_tracked_subsystem_has_a_registered_reclaimer_or_a_documented_exemption() {
        // One entry per SubsystemMemory variant, no duplicates, no omissions.
        assert_eq!(RECLAIMER_POLICY.len(), 14);
        let mut seen = std::collections::HashSet::new();
        for (subsystem, policy) in RECLAIMER_POLICY {
            assert!(seen.insert(subsystem), "duplicate policy for {subsystem:?}");
            match policy {
                ReclaimerPolicy::Registered(tag) => assert!(!tag.is_empty()),
                ReclaimerPolicy::Exempt(reason) => {
                    assert!(
                        reason.len() >= 40,
                        "{subsystem:?} needs a substantive exemption reason"
                    );
                }
            }
        }
        for variant in [
            SubsystemMemory::DecoderMemo,
            SubsystemMemory::GpuTexturePool,
            SubsystemMemory::GpuHeldMedia,
            SubsystemMemory::FrameCache,
            SubsystemMemory::AudioSession,
            SubsystemMemory::ReadbackRing,
            SubsystemMemory::PreviewRing,
            SubsystemMemory::TemporalFrameCache,
            SubsystemMemory::DecodedAudioCache,
            SubsystemMemory::MatteCache,
            SubsystemMemory::ReaderQueue,
            SubsystemMemory::FrameStreamInflight,
            SubsystemMemory::PreviewTap,
            SubsystemMemory::DeliveryHeldFrame,
        ] {
            assert!(seen.contains(&variant), "missing policy for {variant:?}");
        }
    }

    /// Admission is advisory, not a reservation (Increment 2G audit): two
    /// callers can both be admitted against the same headroom before either
    /// owner publishes its bytes. This pins the production decision rule;
    /// per-owner budgets bound the in-flight overshoot, so no reservation
    /// system is warranted.
    #[test]
    fn admission_decision_is_advisory_not_reserved() {
        let hard = 1000u64;
        let first = admission_decision("a", 400, 600, hard, 0, AdmissionPriority::NonEssential);
        let second = admission_decision("b", 400, 600, hard, 0, AdmissionPriority::NonEssential);
        assert_eq!(first, AdmissionOutcome::Admitted);
        assert_eq!(second, AdmissionOutcome::Admitted);
        // Once the first owner publishes its allocation, the next request
        // for the same bytes is rejected.
        let third = admission_decision("c", 1000, 600, hard, 0, AdmissionPriority::NonEssential);
        assert!(matches!(third, AdmissionOutcome::RejectedHardCeiling { .. }));
        // Essential work is never rejected.
        let essential = admission_decision("d", 1000, 600, hard, 0, AdmissionPriority::Essential);
        assert!(matches!(
            essential,
            AdmissionOutcome::AdmittedAfterReclaim { .. }
        ));
    }

    #[test]
    fn admission_decision_rejects_non_essential_and_recovers_after_reclaim() {
        let rejected = admission_decision(
            "frame_cache_set_encoded",
            950,
            200,
            1_000,
            0,
            AdmissionPriority::NonEssential,
        );
        assert!(matches!(
            rejected,
            AdmissionOutcome::RejectedHardCeiling {
                requested_bytes: 200,
                total_bytes: 950,
                hard_ceiling_bytes: 1_000,
            }
        ));
        let recovered = admission_decision(
            "frame_cache_set_encoded",
            700,
            200,
            1_000,
            250,
            AdmissionPriority::NonEssential,
        );
        assert_eq!(
            recovered,
            AdmissionOutcome::AdmittedAfterReclaim { reclaimed_bytes: 250 }
        );
        let essential = admission_decision(
            "audio_session_prepare",
            950,
            200,
            1_000,
            0,
            AdmissionPriority::Essential,
        );
        assert_eq!(
            essential,
            AdmissionOutcome::AdmittedAfterReclaim { reclaimed_bytes: 0 }
        );
    }

    #[test]
    fn clock_anchor_is_stable_and_wall_clock_is_populated() {
        let a = clock_anchor();
        let b = clock_anchor();
        assert!(b.monotonic_ms >= a.monotonic_ms);
        assert!(a.wall_clock_ms > 1_600_000_000_000);
    }

    #[test]
    fn zeroed_bytes_helper_returns_err_not_abort_on_impossible_request() {
        let err = try_zeroed_bytes("test", usize::MAX).unwrap_err();
        assert_eq!(err.tag, "test");
        assert_eq!(err.requested_bytes, usize::MAX);
    }

    #[test]
    fn checked_rgba_bytes_rejects_overflow() {
        let err = checked_rgba_bytes("overflow_test", u32::MAX, u32::MAX).unwrap_err();
        assert_eq!(err.tag, "overflow_test");
        assert_eq!(err.requested_bytes, usize::MAX);
    }

    #[test]
    fn allocation_pressure_events_preserve_subsystem_size_and_timestamp() {
        record_allocation_pressure(AllocationPressure {
            tag: "subsystem_a",
            requested_bytes: 1024,
        });
        record_allocation_pressure(AllocationPressure {
            tag: "subsystem_b",
            requested_bytes: 2048,
        });
        let events = recent_allocation_pressure_events();
        let a = events.iter().rev().find(|e| e.tag == "subsystem_a").unwrap();
        let b = events.iter().rev().find(|e| e.tag == "subsystem_b").unwrap();
        assert_eq!(a.requested_bytes, 1024);
        assert_eq!(b.requested_bytes, 2048);
        assert!(a.timestamp_ms > 0 && b.timestamp_ms >= a.timestamp_ms);
    }

    #[test]
    fn pressure_tier_transitions_and_reclaimer_enforcement() {
        use std::sync::atomic::{AtomicU64, Ordering};
        use std::sync::Arc;

        // Save/restore default ceilings around this test.
        set_memory_ceilings(1000, 2000);
        set_subsystem_bytes(SubsystemMemory::FrameCache, 0);
        set_subsystem_bytes(SubsystemMemory::AudioSession, 0);
        assert_eq!(current_pressure_tier(), ResourcePressureTier::Normal);

        set_subsystem_bytes(SubsystemMemory::FrameCache, 1200);
        assert_eq!(current_pressure_tier(), ResourcePressureTier::Elevated);

        set_subsystem_bytes(SubsystemMemory::AudioSession, 900);
        assert_eq!(current_pressure_tier(), ResourcePressureTier::Critical);

        let reclaimed_calls = Arc::new(AtomicU64::new(0));
        let calls_clone = Arc::clone(&reclaimed_calls);
        register_reclaimer("test_pressure_reclaimer", move |tier| {
            calls_clone.fetch_add(1, Ordering::Relaxed);
            if tier == ResourcePressureTier::Critical {
                set_subsystem_bytes(SubsystemMemory::AudioSession, 0);
                900
            } else {
                0
            }
        });

        let freed = enforce_pressure_policy(true);
        assert!(freed >= 900);
        assert!(reclaimed_calls.load(Ordering::Relaxed) >= 1);
        assert_eq!(current_pressure_tier(), ResourcePressureTier::Elevated);

        let snap = global_resource_snapshot();
        assert_eq!(snap.soft_ceiling_bytes, 1000);
        assert_eq!(snap.hard_ceiling_bytes, 2000);

        // Reset ceilings & subsystem bytes so other tests aren't affected.
        set_subsystem_bytes(SubsystemMemory::FrameCache, 0);
        set_subsystem_bytes(SubsystemMemory::AudioSession, 0);
        set_memory_ceilings(DEFAULT_SOFT_CEILING_BYTES, DEFAULT_HARD_CEILING_BYTES);
    }

    #[test]
    fn subsystem_accounting_symmetry_hard_ceiling_admission_and_reclaimer_reentrancy() {
        set_memory_ceilings(500, 1000);
        set_subsystem_bytes(SubsystemMemory::ReadbackRing, 0);

        // Multiple independent owners accumulate symmetrically and return to 0 on Drop.
        {
            let a = SubsystemAccounting::new(SubsystemMemory::ReadbackRing);
            let b = SubsystemAccounting::new(SubsystemMemory::ReadbackRing);
            a.set(300);
            b.set(400);
            assert_eq!(aggregate_memory_snapshot().readback_ring_bytes, 700);
            a.set(100);
            assert_eq!(aggregate_memory_snapshot().readback_ring_bytes, 500);
        }
        assert_eq!(aggregate_memory_snapshot().readback_ring_bytes, 0);

        // Hard-ceiling admission runs safe reclamation first and rejects NonEssential when still over budget.
        let non_reclaimable = SubsystemAccounting::new(SubsystemMemory::FrameCache);
        non_reclaimable.set(950);

        // Reclaimer safely registers/unregisters inside callback without deadlocking RECLAIMERS mutex.
        let guard = register_reclaimer_guard("reentrant_safe_test", |_tier| {
            let nested_id = register_reclaimer("nested_temp", |_| 0);
            unregister_reclaimer(nested_id);
            0
        });

        let rejected = request_memory_admission("cache_alloc", 200, AdmissionPriority::NonEssential);
        assert!(matches!(
            rejected,
            AdmissionOutcome::RejectedHardCeiling {
                requested_bytes: 200,
                hard_ceiling_bytes: 1000,
                ..
            }
        ));

        let essential = request_memory_admission("essential_playback", 200, AdmissionPriority::Essential);
        assert!(matches!(essential, AdmissionOutcome::AdmittedAfterReclaim { .. }));

        drop(guard);
        drop(non_reclaimable);
        assert_eq!(aggregate_memory_snapshot().frame_cache_bytes, 0);
        set_memory_ceilings(DEFAULT_SOFT_CEILING_BYTES, DEFAULT_HARD_CEILING_BYTES);
    }
}

#[cfg(test)]
mod headroom_tests {
    //! Deterministic coverage for the machine-headroom signal.
    //!
    //! Every assertion here is a pure function of its inputs — no process
    //! globals, no clock, no OS query. That is deliberate: the tier policy must
    //! be provable without arranging for a machine to actually run out of
    //! memory, and without racing other tests over the shared atomics.

    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    fn headroom(total: u64, avail: u64, commit: u64) -> SystemHeadroom {
        SystemHeadroom {
            total_physical_bytes: total,
            available_physical_bytes: avail,
            commit_available_bytes: commit,
        }
    }

    #[test]
    fn the_documented_fractions_map_to_the_documented_tiers() {
        // 8 GiB host, commit never the limiting factor.
        let total = 8 * GIB;
        let commit = 8 * GIB;

        // 1.5 GiB of 8 GiB = 18.75% > 15% ⇒ Normal.
        assert_eq!(
            system_tier_for(headroom(total, 1536 * 1024 * 1024, commit)),
            ResourcePressureTier::Normal
        );
        // 900 MiB = 11% ⇒ Elevated.
        assert_eq!(
            system_tier_for(headroom(total, 900 * 1024 * 1024, commit)),
            ResourcePressureTier::Elevated
        );
        // 400 MiB = 5% ⇒ Critical.
        assert_eq!(
            system_tier_for(headroom(total, 400 * 1024 * 1024, commit)),
            ResourcePressureTier::Critical
        );
    }

    #[test]
    fn commit_exhaustion_raises_the_tier_even_with_physical_memory_free() {
        // 6 GiB of 8 GiB available: physical memory says Normal.
        let total = 8 * GIB;
        let avail = 6 * GIB;
        assert_eq!(
            system_tier_for(headroom(total, avail, 8 * GIB)),
            ResourcePressureTier::Normal
        );
        // But the commit limit is nearly gone — that is what aborts a small
        // allocation, and physical headroom cannot see it.
        assert_eq!(
            system_tier_for(headroom(total, avail, 700 * 1024 * 1024)),
            ResourcePressureTier::Elevated
        );
        assert_eq!(
            system_tier_for(headroom(total, avail, 300 * 1024 * 1024)),
            ResourcePressureTier::Critical
        );
    }

    #[test]
    fn an_unmeasured_machine_is_never_treated_as_constrained() {
        assert_eq!(
            system_tier_for(headroom(0, 0, 0)),
            ResourcePressureTier::Normal
        );
    }

    #[test]
    fn rising_needs_two_samples_and_falling_needs_four() {
        let mut latch = TierLatch::new();
        assert_eq!(latch.tier(), ResourcePressureTier::Normal);

        // One sample is not enough to act on: a single slow tick must not
        // restart a pipeline.
        assert_eq!(latch.observe(ResourcePressureTier::Elevated), ResourcePressureTier::Normal);
        assert_eq!(latch.observe(ResourcePressureTier::Elevated), ResourcePressureTier::Elevated);

        // Falling is slower than rising, so a momentary recovery cannot
        // re-arm full quality only to lose it again.
        for _ in 0..(TIER_FALL_SAMPLES - 1) {
            assert_eq!(latch.observe(ResourcePressureTier::Normal), ResourcePressureTier::Elevated);
        }
        assert_eq!(latch.observe(ResourcePressureTier::Normal), ResourcePressureTier::Normal);
    }

    #[test]
    fn an_intermittent_reading_cannot_accumulate_across_conditions() {
        let mut latch = TierLatch::new();
        // Elevated, Normal, Elevated, Normal … never two in a row, so the tier
        // never rises. The streak resets on every sample in the current tier.
        for _ in 0..8 {
            latch.observe(ResourcePressureTier::Elevated);
            assert_eq!(latch.observe(ResourcePressureTier::Normal), ResourcePressureTier::Normal);
        }
    }

    #[test]
    fn a_direct_jump_lands_on_the_observed_tier_not_one_rung() {
        let mut latch = TierLatch::new();
        latch.observe(ResourcePressureTier::Critical);
        assert_eq!(
            latch.observe(ResourcePressureTier::Critical),
            ResourcePressureTier::Critical
        );
    }

    #[test]
    fn memory_class_boundaries_are_by_total_ram_only() {
        assert_eq!(machine_memory_class(0), MemoryClass::Standard);
        assert_eq!(machine_memory_class(8 * GIB), MemoryClass::Constrained);
        assert_eq!(machine_memory_class(12 * GIB - 1), MemoryClass::Constrained);
        assert_eq!(machine_memory_class(12 * GIB), MemoryClass::Standard);
        assert_eq!(machine_memory_class(16 * GIB), MemoryClass::Standard);
        assert_eq!(machine_memory_class(24 * GIB - 1), MemoryClass::Standard);
        assert_eq!(machine_memory_class(24 * GIB), MemoryClass::Large);
        assert_eq!(machine_memory_class(128 * GIB), MemoryClass::Large);
    }

    #[test]
    fn scaled_ceilings_never_shrink_below_defaults_and_grow_with_ram() {
        assert_eq!(
            scaled_memory_ceilings(0),
            (DEFAULT_SOFT_CEILING_BYTES, DEFAULT_HARD_CEILING_BYTES)
        );
        let (soft8, hard8) = scaled_memory_ceilings(8 * GIB);
        assert!(hard8 >= DEFAULT_HARD_CEILING_BYTES);
        assert!(soft8 >= DEFAULT_SOFT_CEILING_BYTES && soft8 <= hard8);
        let (soft16, hard16) = scaled_memory_ceilings(16 * GIB);
        assert!(hard16 > hard8, "16 GiB must widen the hard ceiling");
        assert!(soft16 > soft8);
        let (_soft_t, hard_t) = scaled_memory_ceilings(1024 * GIB);
        assert_eq!(hard_t, 2 * GIB, "hard ceiling caps at 2 GiB");
        // Monotonic non-decreasing across the whole range.
        let mut prev = scaled_memory_ceilings(0);
        for gib in [4u64, 8, 12, 16, 24, 32, 64] {
            let cur = scaled_memory_ceilings(gib * GIB);
            assert!(cur.0 >= prev.0 && cur.1 >= prev.1, "non-monotonic at {gib} GiB");
            assert!(cur.0 <= cur.1);
            prev = cur;
        }
    }

    #[test]
    fn cpu_model_parse_reads_linux_model_name() {
        let cpuinfo = "processor\t: 0\nmodel name\t: AMD Ryzen 7 7800X3D 8-Core Processor\n";
        assert_eq!(
            parse_cpu_model_linux(cpuinfo).as_deref(),
            Some("AMD Ryzen 7 7800X3D 8-Core Processor")
        );
        assert_eq!(parse_cpu_model_linux("no model here\n"), None);
    }

    #[test]
    fn machine_profile_detect_reports_cores_and_class() {
        let profile = MachineProfile::detect();
        assert!(profile.logical_cores >= 1);
        assert_eq!(profile.memory_class, machine_memory_class(profile.total_ram_bytes));
    }
}
