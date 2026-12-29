//! Bounded admission for live preview only. Export never uses this budget.
//! A permit follows a rendered frame through the delivery ring. On release it
//! remains charged until the GPU queue reports completion of submitted work.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use ner_gpu::GpuDevice;
use ner_renderer::SharedGpuDevice;
use parking_lot::Mutex;

const MAX_FLIGHTS: usize = 3;

fn configured_limit(value: Option<&str>) -> usize {
    value.and_then(|v| v.parse::<usize>().ok())
        .filter(|n| (1..=MAX_FLIGHTS).contains(n))
        .unwrap_or(MAX_FLIGHTS)
}

struct Flight {
    done: Arc<AtomicBool>,
    released: AtomicBool,
    device: Mutex<Option<GpuDevice>>,
}

pub(crate) struct PreviewGpuBudget {
    limit: usize,
    flights: Vec<Arc<Flight>>,
    logged_generation: Option<u64>,
    last_report: std::time::Instant,
    admitted: u64,
    deferred: u64,
    peak: usize,
}

pub(crate) struct PreviewGpuPermit {
    flight: Arc<Flight>,
    shared: SharedGpuDevice,
}

impl PreviewGpuBudget {
    pub(crate) fn new() -> Self {
        Self {
            limit: configured_limit(std::env::var("OCTAVIUS_PREVIEW_MAX_IN_FLIGHT").ok().as_deref()),
            flights: Vec::with_capacity(MAX_FLIGHTS),
            logged_generation: None,
            last_report: std::time::Instant::now(),
            admitted: 0,
            deferred: 0,
            peak: 0,
        }
    }

    /// Nonblocking admission. The live worker samples the current transport
    /// target again on its next tick when full, so no obsolete request is queued.
    pub(crate) fn try_acquire(&mut self, shared: &SharedGpuDevice) -> Option<PreviewGpuPermit> {
        for flight in &self.flights {
            if !flight.released.load(Ordering::Acquire) {
                continue;
            }
            let device = flight.device.lock().clone();
            if let Some(device) = device {
                if device.is_lost() {
                    flight.done.store(true, Ordering::Release);
                } else if !flight.done.load(Ordering::Acquire) {
                    device.device.poll(wgpu::Maintain::Poll);
                }
            }
        }
        self.flights.retain(|f| !f.done.load(Ordering::Acquire));
        if self.last_report.elapsed() >= std::time::Duration::from_secs(1) {
            crate::preview_production_diag::event("preview_gpu_budget", || serde_json::json!({
                "limit": self.limit, "in_flight": self.flights.len(), "peak": self.peak,
                "admitted": self.admitted, "deferred": self.deferred
            }));
            self.last_report = std::time::Instant::now();
        }
        if self.flights.len() >= self.limit {
            self.deferred = self.deferred.saturating_add(1);
            return None;
        }
        let device = shared.get();
        if let Some(ref device) = device {
            let generation = device.generation();
            if self.logged_generation != Some(generation) {
                self.logged_generation = Some(generation);
                crate::preview_production_diag::event("preview_gpu_device", || serde_json::json!({
                    "device_generation": generation,
                    "adapter": device.adapter_info.name,
                    "backend": format!("{:?}", device.adapter_info.backend),
                    "device_type": format!("{:?}", device.adapter_info.device_type),
                    "timestamp_query": device.device.features().contains(wgpu::Features::TIMESTAMP_QUERY),
                    "max_in_flight": self.limit
                }));
            }
        }
        let flight = Arc::new(Flight {
            done: Arc::new(AtomicBool::new(false)),
            released: AtomicBool::new(false),
            device: Mutex::new(device),
        });
        self.flights.push(flight.clone());
        self.admitted = self.admitted.saturating_add(1);
        self.peak = self.peak.max(self.flights.len());
        Some(PreviewGpuPermit { flight, shared: shared.clone() })
    }
}

impl Drop for PreviewGpuPermit {
    fn drop(&mut self) {
        // Cold initialization can publish the device after admission.
        let original = self.flight.device.lock().clone();
        let device = match original {
            Some(device) if !device.is_lost() => Some(device),
            _ => self.shared.get(),
        };
        *self.flight.device.lock() = device.clone();
        match device {
            Some(device) if !device.is_lost() => {
                let done = self.flight.done.clone();
                device.queue.on_submitted_work_done(move || done.store(true, Ordering::Release));
            }
            _ => self.flight.done.store(true, Ordering::Release),
        }
        self.flight.released.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limit_is_bounded() {
        assert_eq!(configured_limit(None), 3);
        assert_eq!(configured_limit(Some("0")), 3);
        assert_eq!(configured_limit(Some("999")), 3);
        assert_eq!(configured_limit(Some("2")), 2);
    }

    #[test]
    fn released_work_stays_charged_until_completion() {
        let shared = SharedGpuDevice::default();
        let mut budget = PreviewGpuBudget::new();
        budget.limit = 1;
        let permit = budget.try_acquire(&shared).unwrap();
        // Simulate the queue-completion observation without a GPU.
        let flight = permit.flight.clone();
        drop(permit);
        flight.done.store(false, Ordering::Release);
        assert!(budget.try_acquire(&shared).is_none());
        flight.done.store(true, Ordering::Release);
        assert!(budget.try_acquire(&shared).is_some());
    }

    #[test]
    fn default_budget_admits_only_three_frames() {
        let shared = SharedGpuDevice::default();
        let mut budget = PreviewGpuBudget::new();
        budget.limit = configured_limit(None);
        let permits: Vec<_> = (0..3).map(|_| budget.try_acquire(&shared).unwrap()).collect();
        assert!(budget.try_acquire(&shared).is_none());
        drop(permits);
        assert!(budget.try_acquire(&shared).is_some());
    }

    #[test]
    fn lost_device_does_not_release_a_still_owned_permit() {
        let Some(device) = tauri::async_runtime::block_on(GpuDevice::new()).unwrap() else {
            eprintln!("SKIP preview budget device loss: no GPU adapter");
            return;
        };
        let shared = SharedGpuDevice::default();
        assert!(shared.publish(device.clone()));
        let mut budget = PreviewGpuBudget::new();
        budget.limit = 1;
        let permit = budget.try_acquire(&shared).unwrap();
        device.mark_lost();
        assert!(shared.retire_if_lost());
        assert!(budget.try_acquire(&shared).is_none());
        drop(permit);
        assert!(budget.try_acquire(&shared).is_some());
    }

    #[test]
    fn ring_releases_permits_on_consumption_and_rejection() {
        use crate::preview_pipeline::{FrameControl, PreviewFrameKey, PreviewRing, RenderedFrame};
        let shared = SharedGpuDevice::default();
        let mut budget = PreviewGpuBudget::new();
        budget.limit = 1;
        let ring = PreviewRing::new();
        let frame = || RenderedFrame {
            key: PreviewFrameKey { frame_index: 1, width: 2, height: 2 },
            time_ms: 40.0, width: 2, height: 2, rgba: vec![0; 16],
            texture: None, before_texture: None, device_generation: None,
            encoded_png: None, skipped_sources: Vec::new(),
        };
        let permit = budget.try_acquire(&shared).unwrap();
        ring.publish_with_permit(frame(), FrameControl::new(1, 0, 5, 1), 1, Some(permit)).unwrap();
        assert!(budget.try_acquire(&shared).is_none());
        let (_, descriptor, _) = ring.take_latest().unwrap();
        assert!(budget.try_acquire(&shared).is_none());
        assert!(ring.release(descriptor.slot()));
        let permit = budget.try_acquire(&shared).unwrap();
        assert!(ring.publish_with_permit(frame(), FrameControl::new(2, 0, 4, 1), 1, Some(permit)).is_err());
        assert!(budget.try_acquire(&shared).is_some());
    }

    #[test]
    fn held_permits_block_admission_until_released() {
        let shared = SharedGpuDevice::default();
        let mut budget = PreviewGpuBudget::new();
        budget.limit = 2;
        let a = budget.try_acquire(&shared).unwrap();
        let _b = budget.try_acquire(&shared).unwrap();
        assert!(budget.try_acquire(&shared).is_none());
        drop(a);
        assert!(budget.try_acquire(&shared).is_some());
    }
}
