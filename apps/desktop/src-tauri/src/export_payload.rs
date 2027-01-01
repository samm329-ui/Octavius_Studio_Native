//! Lifetime diagnostics for the frozen project owned by each export request.
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use octavius_core::model::Project;

#[derive(Default)]
struct Counters {
    queued: AtomicU64,
    running: AtomicU64,
    queued_bytes: AtomicU64,
    running_bytes: AtomicU64,
}
fn counters() -> &'static Counters {
    static COUNTERS: OnceLock<Counters> = OnceLock::new();
    COUNTERS.get_or_init(Counters::default)
}
fn estimates_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("OCTAVIUS_EXPORT_MEMORY_DIAGNOSTICS").as_deref() == Ok("1"))
}

#[derive(Debug)]
pub(crate) struct ExportPayloadLease { bytes: u64, running: bool }
impl ExportPayloadLease {
    pub(crate) fn new(project: &Project) -> Self {
        let bytes = if estimates_enabled() {
            crate::preview_pipeline::snapshot_memory::known_payload_bytes(project) as u64
        } else { 0 };
        counters().queued.fetch_add(1, Ordering::AcqRel);
        counters().queued_bytes.fetch_add(bytes, Ordering::AcqRel);
        Self { bytes, running: false }
    }
    pub(crate) fn claim(&mut self) {
        if self.running { return; }
        counters().queued.fetch_sub(1, Ordering::AcqRel);
        counters().queued_bytes.fetch_sub(self.bytes, Ordering::AcqRel);
        counters().running.fetch_add(1, Ordering::AcqRel);
        counters().running_bytes.fetch_add(self.bytes, Ordering::AcqRel);
        self.running = true;
    }
}
impl Drop for ExportPayloadLease {
    fn drop(&mut self) {
        let (count, bytes) = if self.running {
            (&counters().running, &counters().running_bytes)
        } else { (&counters().queued, &counters().queued_bytes) };
        count.fetch_sub(1, Ordering::AcqRel);
        bytes.fetch_sub(self.bytes, Ordering::AcqRel);
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(crate) struct ExportPayloadUsage {
    pub estimates_enabled: bool,
    pub queued: u64,
    pub running: u64,
    pub queued_known_payload_bytes: u64,
    pub running_known_payload_bytes: u64,
}
pub(crate) fn usage() -> ExportPayloadUsage {
    ExportPayloadUsage {
        estimates_enabled: estimates_enabled(),
        queued: counters().queued.load(Ordering::Acquire),
        running: counters().running.load(Ordering::Acquire),
        queued_known_payload_bytes: counters().queued_bytes.load(Ordering::Acquire),
        running_known_payload_bytes: counters().running_bytes.load(Ordering::Acquire),
    }
}
