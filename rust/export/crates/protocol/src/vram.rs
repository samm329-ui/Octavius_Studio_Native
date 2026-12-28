//! Process-wide VRAM admission and backpressure.
//!
//! Preview and export are separate GPU executors but they share one physical
//! VRAM budget. A per-executor cache limit cannot protect the device from the
//! *sum* of their allocations, so frame-level admission is coordinated here.
//!
//! The budget comes from DXGI's per-process `Budget` (published by the desktop
//! shell). Until a real budget is published, admission is deliberately
//! advisory: the coordinator still tracks outstanding reservations for
//! diagnostics, but it cannot enforce a limit it does not know. Once a budget
//! is published, every large frame allocation must obtain a lease.
//!
//! Only large, *incremental* GPU work is leased. Persistent caches (texture
//! pool, last-good media, readback ring) are already accounted in
//! [`crate::resource_pressure`] and are included in the same admission base;
//! they are not leased a second time.

use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use crate::resource_pressure;

/// Fraction of the published process budget that may be committed to
/// Octavius GPU resources. The remainder is headroom for driver mappings,
/// shader objects, presentation, and sampling lag.
const APP_BUDGET_NUMERATOR: u64 = 7;
const APP_BUDGET_DENOMINATOR: u64 = 8;

/// The result of a non-blocking admission attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VramDenied {
    pub requested_bytes: u64,
    pub app_budget_bytes: u64,
    pub used_bytes: u64,
    pub accounted_bytes: u64,
    pub reserved_bytes: u64,
}

impl std::fmt::Display for VramDenied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "VRAM admission denied: requested={} app_budget={} sampled_used={} gpu_accounted={} reserved={}",
            self.requested_bytes,
            self.app_budget_bytes,
            self.used_bytes,
            self.accounted_bytes,
            self.reserved_bytes
        )
    }
}

impl std::error::Error for VramDenied {}

/// Accounting snapshot for diagnostics and tests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VramSnapshot {
    pub budget_bytes: u64,
    pub used_bytes: u64,
    pub app_budget_bytes: u64,
    pub reserved_bytes: u64,
    pub rejections: u64,
    pub waits: u64,
}

#[derive(Debug, Default)]
struct State {
    /// DXGI's per-process `Budget`. Zero means "not sampled yet".
    budget_bytes: u64,
    /// DXGI's per-process `CurrentUsage`. Zero can also mean a valid empty
    /// sample, so `budget_bytes` is the availability signal.
    used_bytes: u64,
    /// Leases currently held by in-flight preview/export frames.
    reserved_bytes: u64,
    rejections: u64,
    waits: u64,
}

static STATE: Mutex<State> = Mutex::new(State {
    budget_bytes: 0,
    used_bytes: 0,
    reserved_bytes: 0,
    rejections: 0,
    waits: 0,
});
static CHANGED: Condvar = Condvar::new();

fn lock_state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn app_budget(budget: u64) -> u64 {
    budget.saturating_mul(APP_BUDGET_NUMERATOR) / APP_BUDGET_DENOMINATOR
}

/// Publish a fresh per-process VRAM sample from the platform shell.
///
/// `budget` is the amount DXGI says this process may use; `used` is this
/// process's current usage. A zero budget is treated as "unknown" rather than
/// "no memory", which keeps admission advisory on drivers that do not expose
/// a budget.
pub fn publish_device_usage(budget: u64, used: u64) {
    let mut state = lock_state();
    state.budget_bytes = budget;
    state.used_bytes = used;
    CHANGED.notify_all();
}

/// The configured admission ceiling, or `None` while no budget is available.
pub fn app_budget_bytes() -> Option<u64> {
    let budget = lock_state().budget_bytes;
    (budget > 0).then(|| app_budget(budget))
}

/// Current accounting snapshot.
pub fn snapshot() -> VramSnapshot {
    let state = lock_state();
    VramSnapshot {
        budget_bytes: state.budget_bytes,
        used_bytes: state.used_bytes,
        app_budget_bytes: app_budget(state.budget_bytes),
        reserved_bytes: state.reserved_bytes,
        rejections: state.rejections,
        waits: state.waits,
    }
}

/// Reset the coordinator. Intended for tests and for a full device reset; a
/// new device starts with no leases and an unknown budget until the monitor
/// publishes its first sample.
pub fn reset() {
    let mut state = lock_state();
    *state = State::default();
    CHANGED.notify_all();
}

/// Bytes that are already committed on this device. `used` (DXGI) can include
/// work the tracked cache counters do not know about, while the tracked
/// counters catch allocations made after the last sample. Using the larger of
/// the two avoids counting the same allocation twice.
fn committed_bytes(state: &State) -> u64 {
    state
        .used_bytes
        .max(resource_pressure::gpu_accounted_bytes())
}

fn try_admit_locked(state: &mut State, bytes: u64) -> Result<VramReservation, VramDenied> {
    // No real budget yet: admission remains advisory but still exact for
    // diagnostics. The lease keeps the counter balanced.
    if state.budget_bytes == 0 {
        state.reserved_bytes = state.reserved_bytes.saturating_add(bytes);
        return Ok(VramReservation { bytes });
    }

    let app_budget = app_budget(state.budget_bytes);
    let accounted = committed_bytes(state);
    let total = accounted
        .saturating_add(state.reserved_bytes)
        .saturating_add(bytes);
    if total <= app_budget {
        state.reserved_bytes = state.reserved_bytes.saturating_add(bytes);
        Ok(VramReservation { bytes })
    } else {
        state.rejections = state.rejections.saturating_add(1);
        Err(VramDenied {
            requested_bytes: bytes,
            app_budget_bytes: app_budget,
            used_bytes: state.used_bytes,
            accounted_bytes: accounted,
            reserved_bytes: state.reserved_bytes,
        })
    }
}

/// Reserve VRAM immediately, or fail with the accounting that caused the
/// rejection.
pub fn try_reserve(bytes: u64) -> Result<VramReservation, VramDenied> {
    let mut state = lock_state();
    try_admit_locked(&mut state, bytes)
}

/// Reserve VRAM with a bounded wait for another frame to release its lease or
/// for a fresh sample to arrive.
///
/// A wait never exceeds `timeout`. Returning the denial is part of the policy:
/// callers must not allocate past the ceiling, and preview can fall back to the
/// CPU path while export reports the refusal.
pub fn reserve(bytes: u64, timeout: Duration) -> Result<VramReservation, VramDenied> {
    let deadline = Instant::now() + timeout;
    let mut state = lock_state();
    loop {
        match try_admit_locked(&mut state, bytes) {
            Ok(lease) => return Ok(lease),
            Err(denied) => {
                let now = Instant::now();
                if now >= deadline {
                    return Err(denied);
                }
                state.waits = state.waits.saturating_add(1);
                let remaining = deadline.saturating_duration_since(now);
                let (guard, _) = CHANGED
                    .wait_timeout(state, remaining)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                state = guard;
            }
        }
    }
}

/// A reservation for one frame's incremental VRAM. Dropping it releases the
/// reservation; the allocation itself is owned by the GPU code and will be
/// picked up by the next DXGI sample or cache counter.
#[derive(Debug)]
#[must_use = "the reservation is released as soon as this lease is dropped"]
pub struct VramReservation {
    bytes: u64,
}

impl VramReservation {
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
}

impl Drop for VramReservation {
    fn drop(&mut self) {
        let mut state = lock_state();
        state.reserved_bytes = state.reserved_bytes.saturating_sub(self.bytes);
        CHANGED.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource_pressure::{set_subsystem_bytes, SubsystemMemory};

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    fn reset_with(budget: u64, used: u64) -> MutexGuard<'static, ()> {
        let guard = TEST_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        reset();
        set_subsystem_bytes(SubsystemMemory::GpuTexturePool, 0);
        set_subsystem_bytes(SubsystemMemory::GpuHeldMedia, 0);
        set_subsystem_bytes(SubsystemMemory::ReadbackRing, 0);
        publish_device_usage(budget, used);
        guard
    }

    #[test]
    fn unknown_budget_never_rejects() {
        let _guard = reset_with(0, 0);
        let first = reserve(u64::MAX, Duration::ZERO).expect("advisory admission");
        assert_eq!(first.bytes(), u64::MAX);
        drop(first);
    }

    #[test]
    fn admission_counts_the_sampled_device_usage() {
        let _guard = reset_with(1_000_000, 600_000);
        let first = try_reserve(200_000).expect("within the sampled budget");
        assert_eq!(first.bytes(), 200_000);
        let rejected = try_reserve(100_000).expect_err("only 75 KiB remains");
        assert_eq!(rejected.app_budget_bytes, 875_000);
        drop(first);

        let lease = try_reserve(275_000).expect("fits after the first lease");
        assert_eq!(lease.bytes(), 275_000);
        drop(lease);
    }

    #[test]
    fn outstanding_leases_prevent_concurrent_overcommit() {
        let _guard = reset_with(1_000_000, 0);
        let first = try_reserve(500_000).expect("first frame fits");
        let rejection = try_reserve(500_000).expect_err("second frame must wait");
        assert_eq!(rejection.requested_bytes, 500_000);
        assert!(rejection.reserved_bytes >= 500_000);
        drop(first);

        let second = try_reserve(500_000).expect("released lease is reusable");
        assert_eq!(second.bytes(), 500_000);
    }

    #[test]
    fn wait_is_bounded_and_a_release_wakes_a_waiter() {
        let _guard = reset_with(1_000_000, 0);
        let held = try_reserve(875_000).expect("fills the app budget");

        let start = Instant::now();
        let denied = reserve(1, Duration::from_millis(20)).expect_err("still held");
        assert_eq!(denied.requested_bytes, 1);
        assert!(start.elapsed() >= Duration::from_millis(15));

        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            drop(held);
        });
        let granted = reserve(1, Duration::from_secs(1)).expect("release wakes the waiter");
        assert_eq!(granted.bytes(), 1);
    }

    #[test]
    fn tracked_gpu_caches_are_part_of_the_same_ceiling() {
        let _guard = reset_with(1_000_000, 0);
        set_subsystem_bytes(SubsystemMemory::GpuHeldMedia, 800_000);
        let denied = try_reserve(100_000).expect_err("cache consumes the ceiling");
        assert_eq!(denied.accounted_bytes, 800_000);
        set_subsystem_bytes(SubsystemMemory::GpuHeldMedia, 0);
    }
}
