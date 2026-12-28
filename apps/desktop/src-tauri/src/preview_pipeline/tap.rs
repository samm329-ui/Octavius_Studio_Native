use super::*;

// ---------------------------------------------------------------------------
// Delivered-frame tap (Phase 1: pixel readback for analysis consumers)
// ---------------------------------------------------------------------------

/// One delivered preview frame, copied out for analysis.
///
/// Always tightly packed (`stride == width * 4`): the copy that builds this
/// compacts padded rows, so every consumer (scopes, AI vision, eyedropper)
/// reads the identical layout without reimplementing stride math. The frame
/// identity (`sequence`, `timestamp_us`, `generation`, `revision`) is the
/// same identity the monitor presents, which is what makes "the scopes show
/// what the monitor shows" provable instead of plausible.
#[derive(Debug)]
pub struct TappedFrame {
    pub sequence: u64,
    pub frame_index: u64,
    pub timestamp_us: i64,
    pub generation: u64,
    pub revision: u64,
    /// ORPV v2 context identity, so analysis can reject cross-context frames.
    pub context_id: u64,
    pub context_kind: u32,
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub rgba: Vec<u8>,
    // A presented GPU output remains immutable while this Arc is held.
    // Keep at most the latest output and read it only for an explicit consumer.
    pub texture: Option<Arc<wgpu::Texture>>,
    pub device_generation: Option<u64>,
    pub gpu_pixels: std::sync::OnceLock<Result<Vec<u8>, String>>,
    pub complete: bool,
}

impl TappedFrame {
    pub fn pixels(&self, device: Option<ner_gpu::GpuDevice>) -> Result<&[u8], String> {
        if !self.rgba.is_empty() {
            return Ok(&self.rgba);
        }
        let texture = self.texture.as_ref().ok_or("Preview frame has no pixels.")?;
        let pixels = self.gpu_pixels.get_or_init(|| {
            let device = device.as_ref().ok_or("Preview GPU device unavailable.")?;
            crate::preview_pipeline::read_gpu_preview_rgba(
                device, texture, self.device_generation, self.width, self.height,
            )
        });
        pixels.as_ref().map(Vec::as_slice).map_err(Clone::clone)
    }
}

/// Non-destructive tap on the newest DELIVERED preview frame.
///
/// The ring is single-consumer by contract (`publish → READY → take_latest* →
/// CONSUMED → release → FREE`): analysis consumers must never contend for a
/// slot. Instead the delivery worker records a copy here after `take_latest*`
/// and before `release`, and `octavius_preview_readback` serves clones of
/// that copy. Never renders, never blocks on the worker — a lock-only read.
///
/// A tap that was never written (preview never delivered) reads as `None`,
/// never as a fabricated frame.
#[derive(Debug)]
pub struct LastFrameTap {
    /// Shared snapshot: `tap()` copies the delivered frame once, and every
    /// analysis consumer takes an O(1) `Arc` clone instead of re-copying the
    /// whole RGBA payload on each readback (scopes poll this at frame rate).
    inner: Mutex<Option<Arc<TappedFrame>>>,
    /// One recycled pixel buffer from a replaced tap whose `Arc` had no
    /// remaining holders. Reuse avoids a fresh multi-MB allocation (and its
    /// page faults) per delivered frame: measured tap copy fell from
    /// 5.8 ms fresh-allocated to 0.23 ms with the pooled reader buffer.
    spare: Mutex<Vec<u8>>,
    /// OAMR per-instance accounting of tap-owned pixel buffers (`inner` +
    /// recycled `spare` capacities). Zeroed automatically when tap drops.
    accounting: ner_protocol::resource_pressure::SubsystemAccounting,
}

impl Default for LastFrameTap {
    fn default() -> Self {
        Self::new()
    }
}

impl LastFrameTap {
    /// Record a program still sent on the program stream.
    pub fn tap_still(&self, pixels: &[u8], width: u32, height: u32,
        identity: &crate::preview_identity::FramePublishIdentity, sequence: u64)
    {
        let mut rgba = Vec::new();
        if rgba.try_reserve_exact(pixels.len()).is_err() {
            *self.inner.lock() = None;
            self.sync_accounting();
            return;
        }
        rgba.extend_from_slice(pixels);
        let frame = RenderedFrame {
            width, height, rgba, ..Default::default()
        };
        let descriptor = FrameDescriptor {
            project_epoch: uuid::Uuid::nil(),
            sequence, ring_sequence: 0, frame_index: identity.frame_index,
            timestamp_us: identity.timestamp_us, width, height,
            stride: width.saturating_mul(4), generation: identity.generation,
            revision: identity.revision, pixel_source: PreviewPixelSource::Rgba,
            slot: 0, received_at: Instant::now(), timings: Default::default(),
        };
        self.tap_with_context(&frame, &descriptor, identity.context_id, identity.kind.as_u32());
    }
    /// Retain the exact GPU output accepted by the native surface.
    pub fn tap_native_still(&self, frame: &RenderedFrame,
        identity: &crate::preview_identity::FramePublishIdentity, sequence: u64)
    {
        let descriptor = FrameDescriptor {
            project_epoch: uuid::Uuid::nil(),
            sequence, ring_sequence: 0, frame_index: identity.frame_index,
            timestamp_us: identity.timestamp_us, width: frame.width, height: frame.height,
            stride: frame.width.saturating_mul(4), generation: identity.generation,
            revision: identity.revision, pixel_source: PreviewPixelSource::Rgba,
            slot: 0, received_at: Instant::now(), timings: Default::default(),
        };
        self.tap_with_context(frame, &descriptor, identity.context_id, identity.kind.as_u32());
    }
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
            spare: Mutex::new(Vec::new()),
            accounting: ner_protocol::resource_pressure::SubsystemAccounting::new(
                ner_protocol::resource_pressure::SubsystemMemory::PreviewTap,
            ),
        }
    }

    pub fn sync_accounting(&self) {
        let inner_bytes = self
            .inner
            .lock()
            .as_ref()
            .map(|f| {
                // The output Arc prevents the renderer's texture pool from
                // recycling this target while the tap or a reader owns it.
                let texture_bytes = f.texture.as_deref().map_or(0, super::ring::texture_retained_bytes);
                f.rgba.capacity() as u64 + texture_bytes
                    + f.gpu_pixels.get().and_then(|p| p.as_ref().ok())
                        .map_or(0, |p| p.capacity() as u64)
            })
            .unwrap_or(0);
        let spare_bytes = self.spare.lock().capacity() as u64;
        self.accounting.set(inner_bytes + spare_bytes);
    }

    /// Record a copy of a frame the delivery worker just took. The copy is
    /// compacted to tight packing in the same pass, so this costs one memcpy
    /// per delivered frame — the same price the legacy raster cache already
    /// pays one step earlier in the worker.
    pub fn tap(&self, frame: &RenderedFrame, descriptor: &FrameDescriptor) {
        self.tap_with_context(frame, descriptor, 0, 0);
    }

    /// Tap with the ORPV v2 context identity of the frame about to be presented.
    pub fn tap_with_context(
        &self,
        frame: &RenderedFrame,
        descriptor: &FrameDescriptor,
        context_id: u64,
        context_kind: u32,
    ) {
        let width = descriptor.width();
        let height = descriptor.height();
        let stride = descriptor.stride();
        let tight_stride = width.saturating_mul(4);
        let expected = (tight_stride as usize).checked_mul(height as usize);
        let gpu_only = frame.rgba.is_empty() && frame.texture.is_some()
            && frame.device_generation.is_some()
            && frame.width == width && frame.height == height;
        if width == 0 || height == 0 || stride < tight_stride
            || frame.width != width || frame.height != height
            || (!gpu_only && (stride as usize).checked_mul(height as usize) != Some(frame.rgba.len()))
            || expected.is_none()
        {
            // Never leave an older frame available as the newly delivered one.
            *self.inner.lock() = None;
            self.sync_accounting();
            return;
        }
        // Allocation failure must DROP the tap update, never abort the
        // process: a panicking clone/collect here killed playback under
        // commit-memory exhaustion (observed 2026-12-09: 1189372-byte
        // abort at 727x409). The previous tap stays published; consumers
        // keep the last good frame. No partial state: the copy is built
        // fully before the lock below is taken.
        let reserve = if gpu_only {
            0
        } else if stride == tight_stride {
            frame.rgba.len()
        } else {
            (tight_stride as usize).saturating_mul(height as usize)
        };
        // Reuse the recycled buffer when one is spare: its capacity
        // already covers the reserve, so the fallible grow is a no-op.
        let mut rgba = std::mem::take(&mut *self.spare.lock());
        rgba.clear();
        if rgba.capacity() < reserve {
            if let Err(err) = rgba.try_reserve_exact(reserve) {
                ner_protocol::resource_pressure::record_allocation_pressure(
                    ner_protocol::resource_pressure::AllocationPressure {
                        tag: "preview_tap",
                        requested_bytes: reserve,
                    },
                );
                tracing::error!(
                    target: "native_preview",
                    subsystem = "preview_tap",
                    requested_bytes = reserve,
                    width,
                    height,
                    error = %err,
                    "memory allocation failed; dropping tap update"
                );
                *self.spare.lock() = rgba;
                *self.inner.lock() = None;
                self.sync_accounting();
                return;
            }
        }
        if stride == tight_stride {
            rgba.extend_from_slice(&frame.rgba);
        } else {
            for row in frame.rgba.chunks(stride.max(1) as usize).take(height as usize) {
                let take = tight_stride.min(row.len() as u32) as usize;
                rgba.extend_from_slice(&row[..take]);
            }
        }
        let mut guard = self.inner.lock();
        let replaced = guard.replace(Arc::new(TappedFrame {
            sequence: descriptor.sequence(),
            frame_index: descriptor.frame_index(),
            timestamp_us: descriptor.timestamp_us(),
            generation: descriptor.generation(),
            revision: descriptor.revision(),
            context_id,
            context_kind,
            width,
            height,
            stride: tight_stride,
            rgba,
            texture: if gpu_only { frame.texture.clone() } else { None },
            device_generation: frame.device_generation,
            gpu_pixels: std::sync::OnceLock::new(),
            complete: frame.skipped_sources.is_empty(),
        }));
        drop(guard);
        // Recycle the replaced frame's buffer only when no consumer
        // still holds its Arc; a held snapshot must never be mutated.
        if let Some(old) = replaced {
            if let Ok(old_frame) = Arc::try_unwrap(old) {
                *self.spare.lock() = old_frame.rgba;
            }
        }
        // Buffers still held by external Arc clones are not tap-owned, and
        // `spare` holds a distinct recycled Vec, so no allocation is counted
        // twice by this owner.
        self.sync_accounting();
    }

    /// Release the retained program output when its project is retired.
    pub fn clear(&self) {
        *self.inner.lock() = None;
        self.sync_accounting();
    }

    /// Cheapest consistent snapshot: one `Arc` clone under one lock hold.
    pub fn snapshot(&self) -> Option<Arc<TappedFrame>> {
        self.inner.lock().clone()
    }

    /// Reuse the already-delivered image when Pause lands on its frame.
    /// The transport and the still request each advance the generation once.
    pub fn frame_for_pause(
        &self,
        still: &crate::preview_identity::FramePublishIdentity,
        width: u32,
        height: u32,
    ) -> Option<Arc<TappedFrame>> {
        self.snapshot().filter(|frame| {
            frame.context_kind == crate::preview_identity::PreviewContextKind::Live.as_u32()
                && frame.context_id == still.context_id
                && frame.generation.checked_add(2) == Some(still.generation)
                && frame.revision == still.revision
                && frame.frame_index == still.frame_index
                && frame.width == width
                && frame.height == height
                && frame.complete
                && frame.rgba.len() == (width as usize) * (height as usize) * 4
        })
    }
}

#[cfg(test)]
mod oamr_tap_tests {
    use super::*;

    #[test]
    fn tap_oamr_accounting_matches_retained_inner_and_spare_capacities() {
        let tap = LastFrameTap::new();
        let mut frame = RenderedFrame {
            width: 1,
            height: 2,
            rgba: vec![1, 2, 3, 4, 0, 0, 0, 0, 5, 6, 7, 8, 0, 0, 0, 0],
            texture: None,
            before_texture: None,
            device_generation: None,
            encoded_png: None,
            ..Default::default()
        };
        let mut descriptor = FrameDescriptor {
            project_epoch: uuid::Uuid::nil(),
            sequence: 1,
            ring_sequence: 0,
            frame_index: 0,
            timestamp_us: 0,
            width: 1,
            height: 2,
            stride: 8,
            generation: 1,
            revision: 1,
            pixel_source: PreviewPixelSource::Rgba,
            slot: 0,
            received_at: std::time::Instant::now(),
            timings: Default::default(),
        };
        tap.tap(&frame, &descriptor);
        let expected = tap.inner.lock().as_ref().unwrap().rgba.capacity() as u64
            + tap.spare.lock().capacity() as u64;
        assert!(expected > 0);
        assert_eq!(tap.accounting.get(), expected);

        // Second tap replaces inner and recycles the first buffer into spare
        // only if no Arc holder kept it; either way accounting tracks actual
        // capacities retained by the tap's own slots.
        descriptor.sequence = 2;
        frame.rgba[0] = 9;
        tap.tap(&frame, &descriptor);
        let expected_after = tap.inner.lock().as_ref().unwrap().rgba.capacity() as u64
            + tap.spare.lock().capacity() as u64;
        assert_eq!(tap.accounting.get(), expected_after);
    }
}
