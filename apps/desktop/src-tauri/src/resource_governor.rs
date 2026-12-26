//! The wire between the machine and the resource-pressure policy.
//!
//! WHY THIS EXISTS
//! ---------------
//! `resource_pressure` could already answer "how much has Octavius allocated",
//! and could already reclaim when that number crossed a ceiling. What it could
//! not answer was "does this machine have room", because nothing ever told it.
//! The sensors (`resource_telemetry`) sampled RAM, CPU and GPU into a report
//! ring; the actuators (`ResourcePressureTier`, `enforce_pressure_policy`) read
//! only the editor's own bookkeeping.
//!
//! Measured consequence on an 8 GB host: with ~1.5 GB free and Memory
//! Compression at 1.17 GB, the editor reported `Normal` for an entire run and
//! published 210 frames instead of 1249 — on a binary that had just done 1249.
//!
//! WHAT THIS DOES
//! --------------
//! One thread, one tick, three responsibilities, in this order:
//!
//!   1. read the machine — one `GlobalMemoryStatusEx`, no PDH, no child walk;
//!   2. publish it, which latches the system tier with dwell;
//!   3. act only when the effective tier CHANGES, so reclamation never runs on
//!      a cadence and never blocks the sampler.
//!
//! It is deliberately not a per-frame hook. Nothing here is on the playback
//! path, and every reader of the tier is a lock-free atomic load.
//!
//! WHY NOT PUT THIS INSIDE THE SAMPLER
//! -----------------------------------
//! The sampler is opt-in (it exists to produce reports) and its job is to
//! capture, not to decide. Reclaimers take locks inside the decoder, the GPU
//! pool and the audio cache; running them from the capture thread would put
//! arbitrary subsystem work inside a measurement loop. Sensors and actuators
//! stay separate processes-in-miniature, joined by one published number.
//!
//! THE TEST LEVER
//! --------------
//! `OCTAVIUS_FORCE_PRESSURE_TIER` exists so the three states can be exercised
//! on a healthy machine instead of by actually starving it. It is guarded three
//! ways, because a lever that can silently change production behaviour is worse
//! than no lever at all:
//!
//!   1. it needs a SECOND key, `OCTAVIUS_ALLOW_TEST_LEVERS=1`;
//!   2. it is compiled out of any build without debug assertions;
//!   3. it announces itself on every launch where it is honoured.
//!
//! It overrides the OBSERVATION, not the latch — see
//! `resource_pressure::publish_system_headroom_with`. A forced tier must still
//! earn its dwell samples, so the test measures the policy the product runs.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ner_protocol::resource_pressure::{self, ResourcePressureTier};

/// Same cadence as the report sampler: fast enough to catch a browser tab
/// allocating a gigabyte, slow enough that the syscall is free.
const TICK: Duration = Duration::from_millis(500);

/// While at or above `Elevated`, re-run reclamation at most this often.
///
/// A tier that STAYS elevated must keep shedding — a decoder window that
/// reopens pushes it straight back up — but re-running the reclaimer set every
/// 500 ms would thrash it against the very allocations it just freed.
const RE_ENFORCE: Duration = Duration::from_secs(4);

/// Second key required before [`LEVER_TIER`] is honoured.
const LEVER_ENABLE: &str = "OCTAVIUS_ALLOW_TEST_LEVERS";
/// The tier to force: `normal` | `elevated` | `critical`.
const LEVER_TIER: &str = "OCTAVIUS_FORCE_PRESSURE_TIER";
/// Optional: release the override after this many ms, so ONE launch can prove
/// both the rise and the recovery without restarting the process.
const LEVER_HOLD_MS: &str = "OCTAVIUS_FORCE_PRESSURE_HOLD_MS";

static STARTED: AtomicBool = AtomicBool::new(false);

/// Start the governor. Idempotent; the second call is a no-op.
pub fn start() {
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::Builder::new()
        .name("octavius-resource-governor".into())
        .spawn(run)
        .expect("resource governor thread");
}

/// A test-only forced tier, with an optional expiry.
struct ForceLever {
    tier: ResourcePressureTier,
    release_at: Option<Instant>,
}

impl ForceLever {
    fn active(&self) -> bool {
        self.release_at
            .map(|at| Instant::now() < at)
            .unwrap_or(true)
    }

    /// Build the lever from the environment, or explain in the log why not.
    ///
    /// Every rejection is logged: a lever that quietly does nothing is how a
    /// "passing" test measures nothing at all.
    fn from_env(started: Instant) -> Option<Self> {
        let requested = std::env::var(LEVER_TIER).ok()?;
        let enabled = std::env::var(LEVER_ENABLE)
            .map(|value| value.trim() == "1")
            .unwrap_or(false);
        if !enabled {
            tracing::warn!(
                target: "resource_governor",
                "{LEVER_TIER} is set but {LEVER_ENABLE} is not 1; the test lever is IGNORED"
            );
            return None;
        }
        if !cfg!(debug_assertions) {
            tracing::warn!(
                target: "resource_governor",
                "test lever IGNORED: this build has debug assertions disabled"
            );
            return None;
        }
        let Some(tier) = parse_tier(&requested) else {
            tracing::warn!(
                target: "resource_governor",
                value = %requested,
                "test lever IGNORED: unknown tier (expected normal|elevated|critical)"
            );
            return None;
        };
        let hold_ms = std::env::var(LEVER_HOLD_MS)
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok())
            .filter(|ms| *ms > 0);
        tracing::warn!(
            target: "resource_governor",
            forced = ?tier,
            hold_ms = hold_ms.unwrap_or(0),
            "TEST LEVER ACTIVE: the resource-pressure tier is FORCED. This must never appear in a production launch."
        );
        Some(Self {
            tier,
            release_at: hold_ms.map(|ms| started + Duration::from_millis(ms)),
        })
    }
}

fn parse_tier(raw: &str) -> Option<ResourcePressureTier> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "normal" => Some(ResourcePressureTier::Normal),
        "elevated" => Some(ResourcePressureTier::Elevated),
        "critical" => Some(ResourcePressureTier::Critical),
        _ => None,
    }
}

fn run() {
    let started = Instant::now();
    let lever = ForceLever::from_env(started);
    let mut lever_released = lever
        .as_ref()
        .map(|l| l.release_at.is_none())
        .unwrap_or(true);
    let mut last = ResourcePressureTier::Normal;
    let mut last_enforce = Instant::now();
    let mut applied_total: u64 = 0;
    let mut last_process_sample: Option<Instant> = None;
    loop {
        // Process enumeration stays off playback and admission threads.
        if last_process_sample.map(|t| t.elapsed() >= Duration::from_secs(5)).unwrap_or(true) {
            resource_pressure::publish_process_tree_private_bytes(
                crate::resource_telemetry::process_tree_private_bytes(),
            );
            last_process_sample = Some(Instant::now());
        }
        if let Some(headroom) = crate::resource_telemetry::system_headroom() {
            let forced = lever.as_ref().filter(|l| l.active()).map(|l| l.tier);
            if !lever_released && forced.is_none() {
                lever_released = true;
                tracing::warn!(
                    target: "resource_governor",
                    "TEST LEVER RELEASED: the tier now follows the machine again"
                );
            }
            let tier = resource_pressure::publish_system_headroom_with(headroom, forced);
            // Phase 7: scale tracked-memory ceilings to detected RAM once
            // per distinct total (never below the proven defaults).
            if headroom.total_physical_bytes > 0 && headroom.total_physical_bytes != applied_total {
                applied_total = headroom.total_physical_bytes;
                let (soft, hard) = resource_pressure::scaled_memory_ceilings(applied_total);
                resource_pressure::set_memory_ceilings(soft, hard);
                tracing::info!(
                    target: "resource_governor",
                    class = ?resource_pressure::machine_memory_class(applied_total),
                    total_mib = applied_total / (1024 * 1024),
                    soft_mib = soft / (1024 * 1024),
                    hard_mib = hard / (1024 * 1024),
                    "[RESOURCE] tracked-memory ceilings scaled to machine"
                );
            }
            if tier != last {
                // One line per TRANSITION, never per sample. The tier is
                // latched upstream, so this fires at most once per rise or
                // fall — a reader can reconstruct the whole history from it.
                let tracked = resource_pressure::aggregate_memory_snapshot().total_bytes;
                tracing::info!(
                    target: "resource_governor",
                    from = ?last,
                    to = ?tier,
                    forced = forced.is_some(),
                    total_mib = headroom.total_physical_bytes / (1024 * 1024),
                    available_mib = headroom.available_physical_bytes / (1024 * 1024),
                    commit_available_mib = headroom.commit_available_bytes / (1024 * 1024),
                    tracked_mib = tracked / (1024 * 1024),
                    "[RESOURCE] pressure tier changed"
                );
                // TEMP DIAGNOSTIC: the tier line above shows the machine and the
                // editor's tracked caches only. This adds the process-level view
                // (own working set/private commit, decoder children) at each
                // transition, so a Critical window can be attributed to a
                // process instead of guessed at.
                {
                    let sample = crate::resource_telemetry::capture_fresh();
                    let children_ws: u64 =
                        sample.children.iter().map(|c| c.working_set_bytes).sum();
                    let child_detail: Vec<(String, u64)> = sample
                        .children
                        .iter()
                        .map(|c| (c.name.clone(), c.working_set_bytes / (1024 * 1024)))
                        .collect();
                    tracing::info!(
                        target: "resource_governor",
                        subsystem = "memory_diag",
                        tier = ?tier,
                        process_working_set_mib = sample.memory.process_working_set_bytes / (1024 * 1024),
                        process_private_mib = sample.memory.process_private_bytes / (1024 * 1024),
                        process_peak_working_set_mib = sample.memory.process_peak_working_set_bytes / (1024 * 1024),
                        available_physical_mib = sample.memory.available_physical_bytes / (1024 * 1024),
                        commit_available_mib = sample.memory.system_commit_available_bytes / (1024 * 1024),
                        children = sample.children.len(),
                        children_working_set_mib = children_ws / (1024 * 1024),
                        child_detail = ?child_detail,
                        "[DIAG] memory at pressure transition"
                    );
                }
                last = tier;
                if tier != ResourcePressureTier::Normal {
                    reclaim(tier);
                    last_enforce = Instant::now();
                }
            } else if tier != ResourcePressureTier::Normal && last_enforce.elapsed() >= RE_ENFORCE
            {
                reclaim(tier);
                last_enforce = Instant::now();
            }
        }
        std::thread::sleep(TICK);
    }
}

/// Run the registered reclaimer set and report what it bought.
///
/// `enforce_pressure_policy(false)` re-reads the effective tier itself, so it
/// stays a no-op if the machine recovered between the decision and this call.
/// A reclaimer that has nothing left to free returns 0, which is why the
/// repeated re-enforcement at Elevated+ does not produce a line per attempt.
fn reclaim(tier: ResourcePressureTier) {
    let before = resource_pressure::aggregate_memory_snapshot().total_bytes;
    let reclaimed = resource_pressure::enforce_pressure_policy(false);
    if reclaimed > 0 {
        let after = resource_pressure::aggregate_memory_snapshot().total_bytes;
        tracing::info!(
            target: "resource_governor",
            tier = ?tier,
            reclaimed_mib = reclaimed / (1024 * 1024),
            tracked_before_mib = before / (1024 * 1024),
            tracked_after_mib = after / (1024 * 1024),
            "[RESOURCE] reclaimed under pressure"
        );
    }
}
