use super::*;

// ---------------------------------------------------------------------------
// Bounded preview ring
// ---------------------------------------------------------------------------

/// Default number of completed-frame slots.
///
/// Four slots cover the blueprint’s READY/RENDERING/FREE lifecycle with one
/// spare: the renderer can publish while presentation consumes the newest
/// frame and obsolete frames wait to be coalesced. The ring never grows.
const DEFAULT_PREVIEW_RING_CAPACITY: usize = 4;
/// Hard upper bound for the ring. Preview RGBA is `width × height × 4` bytes,
/// so even this small bound needs an explicit ceiling.
const MAX_PREVIEW_RING_CAPACITY: usize = 8;

/// Which pixel representation a ring slot carries.
///
/// Fresh renders carry RGBA for a future zero-copy/shared presentation plane.
/// Cache-hit frames may carry already-encoded PNG bytes for the compatibility
/// PNG fallback; those frames must never be mistaken for raw pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewPixelSource {
    Rgba,
    EncodedPng,
    /// GPU-composited frame whose pixels live in the owning device's
    /// texture, not in CPU memory. `rgba` is empty BY CONTRACT for this
    /// source; `texture` is REQUIRED and must be `Some`. The delivery lane
    /// must never copy it, never PNG-encode it, and must present it via
    /// the device that produced it (see `FrameDescriptor`/`RenderedFrame`).
    GpuTexture,
}

/// Control-plane identity for one completed frame.
///
/// The scheduler/transport owns these values; the ring only preserves them
/// alongside the pixels so presentation can synchronize without asking React
/// or re-reading the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameControl {
    pub(crate) sequence: u64,
    pub(crate) timestamp_us: i64,
    pub(crate) generation: u64,
    pub(crate) revision: u64,
    pub(crate) project_epoch: uuid::Uuid,
}

impl FrameControl {
    pub fn new(sequence: u64, timestamp_us: i64, generation: u64, revision: u64) -> Self {
        Self {
            sequence,
            timestamp_us,
            generation,
            revision,
            project_epoch: uuid::Uuid::nil(),
        }
    }

    pub fn with_project_epoch(mut self, epoch: uuid::Uuid) -> Self {
        self.project_epoch = epoch;
        self
    }

    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    pub fn timestamp_us(&self) -> i64 {
        self.timestamp_us
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }
}

/// Pixel-plane descriptor for a published frame.
///
/// A future presentation bridge can transfer this small metadata record while
/// pixels stay in the ring/shared surface. `slot` identifies the ring slot the
/// frame occupies until the consumer releases it.
///
/// `received_at` is the MONOTONIC instant the frame entered the presentation
/// queue (the ring). It travels WITH the frame, so a coalesced or queued frame
/// can never be attributed another frame's timestamp: the value is a property
/// of this frame, not of "the frame currently being presented".
///
/// WHY A MONOTONIC INSTANT AND NOT THE MEDIA TIMESTAMP
/// ----------------------------------------------------
/// `timestamp_us` is the frame's position in the MEDIA timeline. Subtracting
/// it from a wall clock mixes two unrelated clock domains: media time starts
/// at the clip, monotonic time starts at process boot, so the difference
/// reads as app uptime and grows with neither latency nor age. `Instant` is
/// process-wide monotonic, so `presented_at - received_at` is a real
/// interval between two events on the same frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameDescriptor {
    pub(crate) sequence: u64,
    pub(crate) ring_sequence: u64,
    pub(crate) frame_index: u64,
    pub(crate) timestamp_us: i64,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) stride: u32,
    pub(crate) generation: u64,
    pub(crate) revision: u64,
    pub(crate) project_epoch: uuid::Uuid,
    pub(crate) pixel_source: PreviewPixelSource,
    pub(crate) slot: u32,
    pub(crate) received_at: std::time::Instant,
    /// Measurement-only stage stamps carried with this frame. No decision
    /// reads these fields; the deadline gate uses `received_at` unchanged.
    pub(crate) timings: ner_protocol::perf::FrameTimings,
}

impl FrameDescriptor {
    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    pub fn ring_sequence(&self) -> u64 {
        self.ring_sequence
    }

    pub fn frame_index(&self) -> u64 {
        self.frame_index
    }

    pub fn timestamp_us(&self) -> i64 {
        self.timestamp_us
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn stride(&self) -> u32 {
        self.stride
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn pixel_source(&self) -> PreviewPixelSource {
        self.pixel_source
    }

    pub fn slot(&self) -> u32 {
        self.slot
    }

    /// The monotonic instant this frame entered the presentation queue.
    ///
    /// Travels with the frame so the presentation path can measure THIS
    /// frame's age (receipt → presentation) without ever borrowing another
    /// frame's timestamp. See the struct docs for why the media timestamp
    /// cannot be used for this.
    pub fn received_at(&self) -> std::time::Instant {
        self.received_at
    }
}

/// Typed failure for a frame that cannot enter the ring.
///
/// The ring has fixed capacity and fixed pixel contracts; invalid input is
/// rejected instead of growing memory or poisoning presentation.
#[derive(thiserror::Error, Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewRingError {
    #[error("preview frame has invalid dimensions {width}x{height}")]
    InvalidDimensions { width: u32, height: u32 },
    #[error("preview RGBA length {actual} does not match {width}x{height}")]
    InvalidPixels {
        width: u32,
        height: u32,
        actual: usize,
    },
    #[error("no preview ring slot is available")]
    NoFreeSlot,
    /// The frame's transport generation is older than the newest generation
    /// already published: a superseded render reached the final publication
    /// step (e.g. it passed an earlier currency check, then a seek bumped
    /// the generation before it finished). Rejected so an obsolete frame can
    /// never overwrite a newer seek or transition frame at presentation.
    #[error("preview frame generation {generation} is stale (newest published is {current})")]
    StaleGeneration { generation: u64, current: u64 },
    /// The frame's content revision is older than the newest revision already
    /// published WITHIN THE SAME generation: an edit moved the snapshot
    /// revision without a generation change (the era named by
    /// `cache_insert_is_current_rejects_frames_of_a_past_era`), a pre-edit
    /// render finished after the post-edit frame published. Presentation
    /// takes the newest ready frame with no further identity gate, so this
    /// straggler must never become newest.
    #[error("preview frame revision {revision} is stale (newest published is {current})")]
    StaleRevision { revision: u64, current: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PreviewSlotState {
    Free,
    Ready,
    Consumed,
}

struct PreviewSlot {
    state: PreviewSlotState,
    frame: Option<RenderedFrame>,
    descriptor: Option<FrameDescriptor>,
    permit: Option<super::gpu_flight::PreviewGpuPermit>,
}

struct RingInner {
    slots: Vec<PreviewSlot>,
    ready: VecDeque<usize>,
    /// Newest transport generation published so far. Frames from an older
    /// generation are rejected at publish (see `StaleGeneration`): the
    /// pre-publish currency check and the actual publish are two separate
    /// steps, and a seek between them must not let the older frame through.
    newest_generation: u64,
    /// Newest content revision published within `newest_generation`.
    /// Same-generation frames from an earlier revision are rejected at
    /// publish (see `StaleRevision`) so pre-edit pixels can never displace
    /// post-edit pixels at presentation.
    newest_revision: u64,
    /// Bounded diagnostic ring of the most recent ACCEPTED publications.
    /// Instrumentation only: never read by `publish` or delivery admission.
    publish_records: VecDeque<PublishRecord>,
}

/// Number of recent accepted publications retained for diagnostics.
pub const PUBLISH_RECORD_CAPACITY: usize = 256;

/// Diagnostic snapshot of one accepted ring publication. Never used to gate
/// publication or delivery; collected so ordering defects can be diagnosed
/// against `desired_frame_index` instead of guessed from frame indices alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublishRecord {
    pub generation: u64,
    pub revision: u64,
    pub frame_index: u64,
    pub publish_sequence: u64,
    pub desired_frame_index: u64,
    pub timestamp_ns: u64,
}

fn publish_mono_ns() -> u64 {
    static ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    ORIGIN.get_or_init(std::time::Instant::now).elapsed().as_nanos() as u64
}

/// Loop-wrap-aware classification of two consecutive accepted publications.
///
/// Why naive `curr.frame_index >= prev.frame_index` is WRONG here:
/// - Loop wrap folds the playhead from `loop_out` back to `loop_in` WITHOUT
///   bumping `preview_generation`, so a legitimate loop frame has a smaller
///   `frame_index` in the SAME generation.
/// - The live worker renders a LEADED target ahead of scheduler desired (e.g.
///   frame 12 while desired is 10), so a reader frame arriving just after it
///   (frame 10 while desired is still 10) has a smaller `frame_index` but is
///   the exact desired frame — NOT a stale frame and NOT a loop wrap.
///
/// Pure diagnostic function: does NOT change ring or delivery admission.
pub fn classify_publish_pair(
    prev: &PublishRecord,
    curr: &PublishRecord,
    loop_range_frames: Option<(u64, u64)>,
) -> PublishOrderClass {
    if curr.generation < prev.generation {
        return PublishOrderClass::StaleGeneration;
    }
    if curr.generation > prev.generation {
        return PublishOrderClass::EraTransition;
    }
    if curr.frame_index == prev.frame_index {
        return PublishOrderClass::StillFrame;
    }
    if curr.frame_index > prev.frame_index {
        return PublishOrderClass::ForwardProgress;
    }
    // Same generation, frame_index went backward. Only loop wrap (or a
    // backward discontinuity) moves scheduler desired backward; a reader
    // catching up to current desired holds desired steady or advancing.
    if curr.desired_frame_index >= prev.desired_frame_index {
        return PublishOrderClass::ReaderCatchup;
    }
    match loop_range_frames {
        Some((loop_in, loop_out)) if loop_in < loop_out => {
            let in_loop = |f: u64| f >= loop_in && f < loop_out;
            if in_loop(curr.frame_index)
                && in_loop(curr.desired_frame_index)
                && in_loop(prev.desired_frame_index)
            {
                PublishOrderClass::LoopWrap
            } else {
                PublishOrderClass::BackwardDiscontinuity
            }
        }
        _ => {
            // No loop bounds supplied: rely on the scheduler's backward
            // desired-index transition landing at/below the published frame.
            if curr.desired_frame_index <= curr.frame_index {
                PublishOrderClass::LoopWrap
            } else {
                PublishOrderClass::BackwardDiscontinuity
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublishOrderClass {
    ForwardProgress,
    StillFrame,
    EraTransition,
    StaleGeneration,
    ReaderCatchup,
    LoopWrap,
    BackwardDiscontinuity,
}

/// Bounded newest-wins ring between the render worker and presentation.
///
/// The renderer publishes completed frames; the consumer always takes the
/// newest ready frame. Older ready frames are coalesced rather than queued,
/// so a slow presentation path lowers the delivered frame rate instead of
/// accumulating latency. Capacity is fixed at construction.
///
/// Explicit slot lifecycle:
///
/// `publish` → `READY` → `take_latest*` → `CONSUMED` → `release` → `FREE`
pub struct PreviewRing {
    inner: Arc<Mutex<RingInner>>,
    cvar: Condvar,
    capacity: usize,
    published: AtomicU64,
    dropped: Arc<AtomicU64>,
    accounting: Arc<ner_protocol::resource_pressure::SubsystemAccounting>,
    _reclaimer: ner_protocol::resource_pressure::ReclaimerGuard,
}

fn texture_format_bpp(format: wgpu::TextureFormat) -> u64 {
    u64::from(format.block_copy_size(None).unwrap_or(4))
}

pub(super) fn texture_retained_bytes(texture: &wgpu::Texture) -> u64 {
    let s = texture.size();
    (s.width as u64)
        .saturating_mul(s.height as u64)
        .saturating_mul(texture_format_bpp(texture.format()))
}

/// Bytes retained by one ring frame: its CPU `rgba` and `encoded_png` Vecs plus
/// any GPU textures estimated by their actual `TextureFormat` byte size (e.g.
/// `Rgba16Float` is 8 bpp, not 4; `Rgba32Float` is 16 bpp).
pub(crate) fn frame_retained_bytes(frame: &RenderedFrame) -> u64 {
    let rgba = frame.rgba.len() as u64;
    let png = frame.encoded_png.as_ref().map_or(0, |p| p.len() as u64);
    let tex = frame.texture.as_deref().map_or(0, texture_retained_bytes);
    let before_tex = frame
        .before_texture
        .as_deref()
        .map_or(0, texture_retained_bytes);
    rgba.saturating_add(png).saturating_add(tex).saturating_add(before_tex)
}

fn ring_retained_bytes(slots: &[PreviewSlot]) -> u64 {
    slots
        .iter()
        .filter_map(|s| s.frame.as_ref())
        .map(frame_retained_bytes)
        .sum()
}

impl PreviewRing {
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_PREVIEW_RING_CAPACITY)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        let capacity = capacity.clamp(1, MAX_PREVIEW_RING_CAPACITY);
        let inner = Arc::new(Mutex::new(RingInner {
            slots: (0..capacity)
                .map(|_| PreviewSlot {
                    state: PreviewSlotState::Free,
                    frame: None,
                    permit: None,
                    descriptor: None,
                })
                .collect(),
            ready: VecDeque::with_capacity(capacity),
            newest_generation: 0,
            newest_revision: 0,
            publish_records: VecDeque::with_capacity(PUBLISH_RECORD_CAPACITY),
        }));
        let dropped = Arc::new(AtomicU64::new(0));
        let accounting = Arc::new(ner_protocol::resource_pressure::SubsystemAccounting::new(
            ner_protocol::resource_pressure::SubsystemMemory::PreviewRing,
        ));
        let inner_weak = Arc::downgrade(&inner);
        let dropped_weak = Arc::downgrade(&dropped);
        let acct_weak = Arc::downgrade(&accounting);
        let reclaimer = ner_protocol::resource_pressure::register_reclaimer_guard(
            "preview_ring",
            move |tier| {
                if tier == ner_protocol::resource_pressure::ResourcePressureTier::Normal {
                    return 0;
                }
                let (Some(inner_arc), Some(acct_arc)) = (inner_weak.upgrade(), acct_weak.upgrade())
                else {
                    return 0;
                };
                let mut inner = inner_arc.lock();
                let mut freed = 0u64;
                // Keep at least the newest ready frame so active preview is never invalidated.
                while inner.ready.len() > 1 {
                    let Some(obsolete) = inner.ready.pop_front() else {
                        break;
                    };
                    if let Some(frame) = inner.slots[obsolete].frame.take() {
                        freed = freed.saturating_add(frame_retained_bytes(&frame));
                    }
                    inner.slots[obsolete].state = PreviewSlotState::Free;
                    inner.slots[obsolete].descriptor = None;
                    inner.slots[obsolete].permit = None;
                    if let Some(d) = dropped_weak.upgrade() {
                        d.fetch_add(1, Ordering::Relaxed);
                    }
                }
                acct_arc.set(ring_retained_bytes(&inner.slots));
                freed
            },
        );
        Self {
            inner,
            cvar: Condvar::new(),
            capacity,
            published: AtomicU64::new(0),
            dropped,
            accounting,
            _reclaimer: reclaimer,
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Frames currently waiting for consumption. Newest-wins consumption
    /// normally keeps this at zero or one; a larger value means presentation
    /// is behind rendering.
    pub fn ready_len(&self) -> usize {
        self.inner.lock().ready.len()
    }

    /// Completed frames ever published, including coalesced ones.
    pub fn published_count(&self) -> u64 {
        self.published.load(Ordering::Relaxed)
    }

    /// Published frames discarded before consumption, either by ring
    /// backpressure or by newest-wins consumption.
    pub fn dropped_count(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Publish a completed frame and return its pixel-plane descriptor.
    ///
    /// RGBA frames are validated against their dimensions. Cache-hit frames
    /// carrying `encoded_png` keep the PNG-fallback contract and carry no RGBA
    /// stride. When every slot is occupied, the oldest ready frame is evicted;
    /// the consumer therefore always sees the newest completed frame.
    pub fn publish(
        &self,
        frame: RenderedFrame,
        control: FrameControl,
    ) -> Result<FrameDescriptor, PreviewRingError> {
        let desired_frame_index = frame.key.frame_index;
        self.publish_with_desired(frame, control, desired_frame_index)
    }

    /// Same publication contract as [`Self::publish`], additionally stamping
    /// `desired_frame_index` into the bounded diagnostic `PublishRecord` log.
    pub fn publish_with_desired(
        &self,
        frame: RenderedFrame,
        control: FrameControl,
        desired_frame_index: u64,
    ) -> Result<FrameDescriptor, PreviewRingError> {
        self.publish_with_permit(frame, control, desired_frame_index, None)
    }

    pub(crate) fn publish_with_permit(
        &self,
        frame: RenderedFrame,
        control: FrameControl,
        desired_frame_index: u64,
        permit: Option<super::gpu_flight::PreviewGpuPermit>,
    ) -> Result<FrameDescriptor, PreviewRingError> {
        let pixel_source = if frame.encoded_png.is_some() {
            PreviewPixelSource::EncodedPng
        } else if frame.texture.is_some() {
            PreviewPixelSource::GpuTexture
        } else {
            PreviewPixelSource::Rgba
        };
        let stride = match pixel_source {
            PreviewPixelSource::EncodedPng => 0,
            PreviewPixelSource::GpuTexture => {
                // R8: a texture frame may ALSO carry CPU pixels. Reporting
                // stride 0 then made the tap slice about one byte per row.
                // Only a zero-readback frame (empty `rgba` by contract) has no
                // CPU stride.
                if frame.rgba.is_empty() {
                    0
                } else {
                    frame
                        .width
                        .checked_mul(4)
                        .ok_or(PreviewRingError::InvalidDimensions {
                            width: frame.width,
                            height: frame.height,
                        })?
                }
            }
            PreviewPixelSource::Rgba => {
                if frame.width == 0 || frame.height == 0 {
                    return Err(PreviewRingError::InvalidDimensions {
                        width: frame.width,
                        height: frame.height,
                    });
                }
                let expected = (frame.width as usize)
                    .checked_mul(frame.height as usize)
                    .and_then(|pixels| pixels.checked_mul(4))
                    .ok_or(PreviewRingError::InvalidDimensions {
                        width: frame.width,
                        height: frame.height,
                    })?;
                if frame.rgba.len() != expected {
                    return Err(PreviewRingError::InvalidPixels {
                        width: frame.width,
                        height: frame.height,
                        actual: frame.rgba.len(),
                    });
                }
                frame
                    .width
                    .checked_mul(4)
                    .ok_or(PreviewRingError::InvalidDimensions {
                        width: frame.width,
                        height: frame.height,
                    })?
            }
        };
        // A GpuTexture frame must actually carry its texture (and, when the
        // producer recorded one, a device generation so the presenter can
        // refuse an incompatible device). A texture-less "GpuTexture" frame
        // is not a valid frame at all.
        if pixel_source == PreviewPixelSource::GpuTexture {
            if frame.width == 0 || frame.height == 0 {
                return Err(PreviewRingError::InvalidDimensions {
                    width: frame.width,
                    height: frame.height,
                });
            }
            if frame.texture.as_ref().is_none() {
                return Err(PreviewRingError::InvalidPixels {
                    width: frame.width,
                    height: frame.height,
                    actual: 0,
                });
            }
        }

        let incoming_bytes = frame_retained_bytes(&frame);
        let _ = ner_protocol::resource_pressure::request_memory_admission(
            "preview_ring_publish",
            incoming_bytes,
            ner_protocol::resource_pressure::AdmissionPriority::Essential,
        );
        let descriptor = {
            let mut inner = self.inner.lock();
            // Final publication gate: generation AND request identity are
            // checked here, at the last step before a frame becomes
            // presentable — not just at the earlier pre-publish check. A
            // render that was current when it started but superseded while
            // in flight (seek/transition bumped the generation mid-render)
            // is dropped instead of overwriting the newer frame.
            // Same-generation frames always pass: steady playback holds the
            // generation constant, so this gate is a no-op outside seeks.
            let frame_generation = control.generation();
            if frame_generation < inner.newest_generation {
                self.dropped.fetch_add(1, Ordering::Relaxed);
                tracing::debug!(
                    target: "native_preview",
                    stale_generation = frame_generation,
                    newest_generation = inner.newest_generation,
                    dropped = self.dropped_count(),
                    "preview_ring.publish-stale-generation-dropped",
                );
                return Err(PreviewRingError::StaleGeneration {
                    generation: frame_generation,
                    current: inner.newest_generation,
                });
            }
            let new_era = frame_generation > inner.newest_generation;
            if new_era {
                inner.newest_generation = frame_generation;
            }
            // Content fence WITHIN the era: a render of pre-edit pixels that
            // finished after a newer-revision frame already published (the
            // revision moved while the generation did not — the exact case
            // `cache_insert_is_current_rejects_frames_of_a_past_era` names)
            // must not become the newest ready frame. `take_latest` serves
            // whatever is newest with no further identity gate, so without
            // this the presentation path alone could show pre-edit pixels
            // while the caches and the preroll arm correctly refuse them.
            // A NEW generation (seek/play/pause boundary) supersedes
            // regardless of revision, so the fence applies within an era.
            let frame_revision = control.revision();
            if !new_era && frame_revision < inner.newest_revision {
                self.dropped.fetch_add(1, Ordering::Relaxed);
                tracing::debug!(
                    target: "native_preview",
                    stale_revision = frame_revision,
                    newest_revision = inner.newest_revision,
                    dropped = self.dropped_count(),
                    "preview_ring.publish-stale-revision-dropped",
                );
                return Err(PreviewRingError::StaleRevision {
                    revision: frame_revision,
                    current: inner.newest_revision,
                });
            }
            if frame_revision > inner.newest_revision {
                inner.newest_revision = frame_revision;
            }
            let ring_sequence = self.published.fetch_add(1, Ordering::Relaxed);
            let slot = self.acquire_slot(&mut inner)?;
            let slot_id = u32::try_from(slot).map_err(|_| PreviewRingError::NoFreeSlot)?;
            // MEASUREMENT ONLY: take the decode/eval/readback stamps for this
            // frame index and stamp the publication boundary in the same
            // monotonic clock domain as `received_at`.
            let mut timings =
                ner_protocol::perf::take_frame_timings(frame.key.frame_index, control.generation());
            let published_at = std::time::Instant::now();
            timings.ring_publish_at = Some(published_at);
            let descriptor = FrameDescriptor {
                sequence: control.sequence(),
                ring_sequence,
                frame_index: frame.key.frame_index,
                timestamp_us: control.timestamp_us(),
                width: frame.width,
                height: frame.height,
                stride,
                generation: control.generation(),
                revision: control.revision(),
                project_epoch: control.project_epoch,
                pixel_source,
                slot: slot_id,
                // The frame ENTERS the presentation queue here. This stamp
                // travels with the frame so the sink can measure THIS frame's
                // age (receipt → presentation) in one monotonic clock domain.
                received_at: published_at,
                timings,
            };
            inner.slots[slot].state = PreviewSlotState::Ready;
            inner.slots[slot].frame = Some(frame);
            inner.slots[slot].permit = permit;
            inner.slots[slot].descriptor = Some(descriptor);
            inner.ready.push_back(slot);
            self.accounting.set(ring_retained_bytes(&inner.slots));
            if inner.publish_records.len() == PUBLISH_RECORD_CAPACITY {
                inner.publish_records.pop_front();
            }
            inner.publish_records.push_back(PublishRecord {
                generation: control.generation(),
                revision: control.revision(),
                frame_index: descriptor.frame_index,
                publish_sequence: ring_sequence,
                desired_frame_index,
                timestamp_ns: publish_mono_ns(),
            });
            tracing::debug!(
                target: "native_preview",
                published_frame = descriptor.frame_index,
                timestamp_us = descriptor.timestamp_us,
                slot = descriptor.slot,
                pixel_source = ?descriptor.pixel_source,
                ready = inner.ready.len(),
                dropped = self.dropped_count(),
                "preview_ring.publish",
            );
            descriptor
        };
        // MDS: frame-lifecycle observation only (no scheduling/ownership
        // change). No-op unless a diagnostic session is recording.
        crate::mds::on_ring_publish(&descriptor);
        self.cvar.notify_one();
        Ok(descriptor)
    }

    /// Most recent accepted `PublishRecord` entries (oldest first, bounded by
    /// `PUBLISH_RECORD_CAPACITY`). Diagnostic only; zero admission impact.
    pub fn publish_records(&self) -> Vec<PublishRecord> {
        self.inner
            .lock()
            .publish_records
            .iter()
            .copied()
            .collect()
    }

    /// Non-destructive peek at the NEWEST ready frame's descriptor.
    ///
    /// The preroll gate must answer "is there a renderable frame of the
    /// current identity in the ring?" without consuming it: the delivery
    /// worker is the only consumer by contract, and a preroll that took the
    /// frame would steal the very pixels it was waiting for. Slots are not
    /// touched; a later `take_latest` behaves exactly as if the peek had
    /// never happened.
    pub fn newest_ready_descriptor(&self) -> Option<FrameDescriptor> {
        let inner = self.inner.lock();
        let slot = *inner.ready.back()?;
        inner.slots[slot].descriptor.clone()
    }

    /// Take the newest ready frame, coalescing older ones. Returns the frame,
    /// its descriptor, and the number of older ready frames discarded.
    pub fn take_latest(&self) -> Option<(RenderedFrame, FrameDescriptor, u64)> {
        let mut inner = self.inner.lock();
        let newest = inner.ready.pop_back()?;
        let skipped = inner.ready.len() as u64;
        while let Some(obsolete) = inner.ready.pop_front() {
            inner.slots[obsolete].state = PreviewSlotState::Free;
            inner.slots[obsolete].frame = None;
            inner.slots[obsolete].permit = None;
            inner.slots[obsolete].descriptor = None;
        }
        if skipped > 0 {
            self.dropped.fetch_add(skipped, Ordering::Relaxed);
        }
        let slot = &mut inner.slots[newest];
        slot.state = PreviewSlotState::Consumed;
        let frame = slot.frame.take().expect("ready slot holds a frame");
        let descriptor = slot
            .descriptor
            .take()
            .expect("ready slot holds a descriptor");
        self.accounting.set(ring_retained_bytes(&inner.slots));
        Some((frame, descriptor, skipped))
    }

    /// Block until a frame is available, then take the newest ready frame.
    /// Never spins: the thread parks inside the condvar until `publish` wakes
    /// it. Spurious wakeups re-check the queue under the same lock.
    pub fn take_latest_blocking(&self) -> (RenderedFrame, FrameDescriptor, u64) {
        let mut inner = self.inner.lock();
        while inner.ready.is_empty() {
            self.cvar.wait(&mut inner);
        }
        let newest = inner.ready.pop_back().expect("ready queue is nonempty");
        let skipped = inner.ready.len() as u64;
        while let Some(obsolete) = inner.ready.pop_front() {
            inner.slots[obsolete].state = PreviewSlotState::Free;
            inner.slots[obsolete].frame = None;
            inner.slots[obsolete].permit = None;
            inner.slots[obsolete].descriptor = None;
        }
        if skipped > 0 {
            self.dropped.fetch_add(skipped, Ordering::Relaxed);
        }
        let slot = &mut inner.slots[newest];
        slot.state = PreviewSlotState::Consumed;
        let frame = slot.frame.take().expect("ready slot holds a frame");
        let descriptor = slot
            .descriptor
            .take()
            .expect("ready slot holds a descriptor");
        self.accounting.set(ring_retained_bytes(&inner.slots));
        (frame, descriptor, skipped)
    }

    /// Take the newest ready frame and immediately release its slot. This is
    /// the compatibility path for consumers that copy pixels out synchronously.
    pub fn take_frame(&self) -> Option<RenderedFrame> {
        let (frame, descriptor, _) = self.take_latest()?;
        self.release(descriptor.slot());
        Some(frame)
    }

    /// Block until a frame is available, take the newest, and release its slot.
    pub fn take_frame_blocking(&self) -> RenderedFrame {
        let (frame, descriptor, _) = self.take_latest_blocking();
        self.release(descriptor.slot());
        frame
    }

    /// Release a consumed slot. Returns `false` for an unknown slot or a slot
    /// that was not consumed, so a double release cannot silently corrupt the
    /// ring.
    pub fn release(&self, slot: u32) -> bool {
        let Ok(index) = usize::try_from(slot) else {
            return false;
        };
        let mut inner = self.inner.lock();
        let Some(entry) = inner.slots.get_mut(index) else {
            return false;
        };
        if entry.state != PreviewSlotState::Consumed {
            return false;
        }
        entry.state = PreviewSlotState::Free;
        let permit = entry.permit.take();
        drop(inner);
        drop(permit);
        true
    }

    fn acquire_slot(&self, inner: &mut RingInner) -> Result<usize, PreviewRingError> {
        if let Some(slot) = inner
            .slots
            .iter()
            .position(|entry| entry.state == PreviewSlotState::Free)
        {
            return Ok(slot);
        }
        let Some(oldest) = inner.ready.pop_front() else {
            return Err(PreviewRingError::NoFreeSlot);
        };
        inner.slots[oldest].state = PreviewSlotState::Free;
        inner.slots[oldest].frame = None;
        inner.slots[oldest].permit = None;
        inner.slots[oldest].descriptor = None;
        self.dropped.fetch_add(1, Ordering::Relaxed);
        Ok(oldest)
    }
}

impl Default for PreviewRing {
    fn default() -> Self {
        Self::new()
    }
}

/// PREROLL READINESS DECISION.
///
/// True exactly when the delivery ring holds a published frame whose identity
/// is the one a play is about to start on:
///
/// * `generation` — the frame was rendered for the transport state the play
///   asserts (a seek/pause/project replacement since arming produces frames
///   under a newer generation, which these pixels are not),
/// * `revision` — the frame came from the project content the play starts on
///   (an edit during preroll moves it; the pixels do not),
/// * timestamp within `frame_window_ms` of the start playhead — a frame from a
///   neighboring frame position would show the user content the play does not
///   actually begin with.
///
/// The equality (not ≥) on generation is deliberate: the armed request is
/// fenced to the generation it was bumped to, so any later transition makes
/// the whole request stale and the caller abandons it. The decision is pure
/// over ring state so the preroll loop, the fallback deadline, and the tests
/// all evaluate the same predicate.
pub fn preroll_frame_ready(
    ring: &PreviewRing,
    generation: u64,
    revision: u64,
    time_ms: f64,
    frame_window_ms: f64,
) -> bool {
    let frame_window_us = (frame_window_ms.max(0.0) * 1000.0).round() as i64;
    let target_us = (time_ms.max(0.0) * 1000.0).round() as i64;
    ring.newest_ready_descriptor().is_some_and(|d| {
        d.generation() == generation
            && d.revision() == revision
            && (d.timestamp_us() - target_us).abs() <= frame_window_us
    })
}

#[cfg(test)]
mod oamr_byte_estimate_tests {
    use super::*;

    #[test]
    fn texture_format_bpp_matches_actual_texture_format() {
        assert_eq!(texture_format_bpp(wgpu::TextureFormat::Rgba8Unorm), 4);
        assert_eq!(texture_format_bpp(wgpu::TextureFormat::Rgba16Float), 8);
        assert_eq!(texture_format_bpp(wgpu::TextureFormat::Rgba32Float), 16);
    }

    #[test]
    fn frame_retained_bytes_counts_cpu_and_png_buffers() {
        let mut frame = RenderedFrame {
            rgba: vec![0u8; 16],
            encoded_png: Some(vec![0u8; 32]),
            ..Default::default()
        };
        assert_eq!(frame_retained_bytes(&frame), 48);
        frame.rgba = vec![0u8; 128];
        assert_eq!(frame_retained_bytes(&frame), 160);
    }
}

#[cfg(test)]
mod publish_instrumentation_tests {
    use super::*;

    fn cpu_frame(index: u64) -> RenderedFrame {
        RenderedFrame {
            key: PreviewFrameKey {
                frame_index: index,
                width: 2,
                height: 2,
            },
            time_ms: index as f64 * 40.0,
            width: 2,
            height: 2,
            rgba: vec![index as u8; 16],
            texture: None,
            before_texture: None,
            device_generation: None,
            encoded_png: None,
            skipped_sources: Vec::new(),
        }
    }

    fn rec(gen: u64, frame: u64, seq: u64, desired: u64) -> PublishRecord {
        PublishRecord {
            generation: gen,
            revision: 1,
            frame_index: frame,
            publish_sequence: seq,
            desired_frame_index: desired,
            timestamp_ns: seq * 1_000,
        }
    }

    fn naive_monotonic_accepts(prev: &PublishRecord, curr: &PublishRecord) -> bool {
        curr.frame_index >= prev.frame_index
    }

    #[test]
    fn scenario_1_normal_forward_playback() {
        let ring = PreviewRing::new();
        let loop_range = Some((0, 60));
        let pairs = [(10, 10), (11, 11), (12, 12), (13, 12)];
        let mut prev: Option<PublishRecord> = None;
        for (frame, desired) in pairs {
            ring.publish_with_desired(cpu_frame(frame), FrameControl::new(0, 0, 1, 1), desired)
                .expect("forward frame must publish");
            let records = ring.publish_records();
            let curr = *records.last().unwrap();
            if let Some(p) = prev {
                assert_eq!(
                    classify_publish_pair(&p, &curr, loop_range),
                    PublishOrderClass::ForwardProgress
                );
                assert!(naive_monotonic_accepts(&p, &curr));
            }
            prev = Some(curr);
        }
        assert_eq!(ring.publish_records().len(), 4);
        for (idx, r) in ring.publish_records().iter().enumerate() {
            assert_eq!(r.frame_index, 10 + idx as u64);
            assert!(r.timestamp_ns >= 1);
        }
        let (_, d, _) = ring.take_latest().expect("frame ready");
        assert_eq!(d.frame_index(), 13);
    }

    #[test]
    fn scenario_2_reader_frame_arriving_after_live_worker_lead_frame() {
        // Live worker renders leaded target 12 while scheduler desired is 10.
        // Reader then publishes its ahead-queue head (frame 10) when desired
        // is still 10. Frame index drops 12 -> 10 in the SAME generation.
        let ring = PreviewRing::new();
        ring.publish_with_desired(cpu_frame(12), FrameControl::new(7, 0, 1, 1), 10)
            .expect("live lead frame publishes");
        ring.publish_with_desired(cpu_frame(10), FrameControl::new(8, 0, 1, 1), 10)
            .expect("reader desired frame publishes");

        let records = ring.publish_records();
        let class = classify_publish_pair(&records[0], &records[1], Some((0, 60)));
        assert_eq!(class, PublishOrderClass::ReaderCatchup);
        // The naive monotonic rule would FALSELY reject the exact desired frame.
        assert!(!naive_monotonic_accepts(&records[0], &records[1]));
        // Existing ring admits both (instrumentation finds NO ring defect here).
        let (f, _, coalesced) = ring.take_latest().expect("newest frame delivered");
        assert_eq!(f.key.frame_index, 10);
        assert_eq!(coalesced, 1);
    }

    #[test]
    fn scenario_3_backward_seek_uses_generation_era_not_frame_monotonicity() {
        let ring = PreviewRing::new();
        ring.publish_with_desired(cpu_frame(50), FrameControl::new(1, 0, 3, 1), 50)
            .unwrap();
        // Backward seek bumps preview_generation (repo contract).
        ring.publish_with_desired(cpu_frame(5), FrameControl::new(2, 0, 4, 1), 5)
            .unwrap();
        let records = ring.publish_records();
        assert_eq!(
            classify_publish_pair(&records[0], &records[1], Some((0, 60))),
            PublishOrderClass::EraTransition
        );
        assert!(!naive_monotonic_accepts(&records[0], &records[1]));
        let (f, d, _) = ring.take_latest().unwrap();
        assert_eq!(f.key.frame_index, 5);
        assert_eq!(d.generation(), 4);

        // A backward jump WITHIN the same generation that lands outside loop
        // bounds is classified as a discontinuity, never mistaken for wrap.
        let prev = rec(1, 200, 10, 200);
        let curr = rec(1, 15, 11, 15);
        assert_eq!(
            classify_publish_pair(&prev, &curr, Some((30, 90))),
            PublishOrderClass::BackwardDiscontinuity
        );
    }

    #[test]
    fn scenario_4_still_frame_publication() {
        let ring = PreviewRing::new();
        ring.publish_with_desired(cpu_frame(20), FrameControl::new(1, 0, 5, 2), 20)
            .unwrap();
        // Re-publishing the same still frame index in the same generation.
        ring.publish_with_desired(cpu_frame(20), FrameControl::new(2, 0, 5, 2), 20)
            .unwrap();
        let records = ring.publish_records();
        assert_eq!(
            classify_publish_pair(&records[0], &records[1], None),
            PublishOrderClass::StillFrame
        );
        // A still request that bumps generation also remains legal.
        ring.publish_with_desired(cpu_frame(20), FrameControl::new(3, 0, 6, 2), 20)
            .unwrap();
        let records = ring.publish_records();
        assert_eq!(records.len(), 3);
        assert_eq!(
            classify_publish_pair(&records[1], &records[2], None),
            PublishOrderClass::EraTransition
        );
        let (_, d, _) = ring.take_latest().unwrap();
        assert_eq!(d.generation(), 6);
    }

    #[test]
    fn scenario_5_loop_wrap_same_generation_is_allowed_and_not_stale() {
        // Playback range 0..60 frames; loop wrap folds playhead to frame 0
        // without incrementing preview_generation.
        let ring = PreviewRing::new();
        let loop_range = Some((0, 60));
        ring.publish_with_desired(cpu_frame(58), FrameControl::new(50, 0, 9, 1), 58)
            .unwrap();
        ring.publish_with_desired(cpu_frame(59), FrameControl::new(51, 0, 9, 1), 59)
            .unwrap();
        ring.publish_with_desired(cpu_frame(0), FrameControl::new(52, 0, 9, 1), 0)
            .unwrap();
        ring.publish_with_desired(cpu_frame(1), FrameControl::new(53, 0, 9, 1), 1)
            .unwrap();

        let records = ring.publish_records();
        assert_eq!(
            classify_publish_pair(&records[1], &records[2], loop_range),
            PublishOrderClass::LoopWrap
        );
        assert!(!naive_monotonic_accepts(&records[1], &records[2]));
        assert_eq!(
            classify_publish_pair(&records[2], &records[3], loop_range),
            PublishOrderClass::ForwardProgress
        );
        // Existing ring admitted the wrap frame and delivers newest (frame 1).
        let (f, d, _) = ring.take_latest().unwrap();
        assert_eq!(f.key.frame_index, 1);
        assert_eq!(d.generation(), 9);

        // Also with loop bounds absent, scheduler backward desired transition
        // still identifies the wrap (desired 59 -> 0 at frame 0).
        assert_eq!(
            classify_publish_pair(&rec(9, 59, 1, 59), &rec(9, 0, 2, 0), None),
            PublishOrderClass::LoopWrap
        );
    }

    #[test]
    fn scenario_6_stale_earlier_generation_is_distinguished_and_rejected_by_ring() {
        let ring = PreviewRing::new();
        ring.publish_with_desired(cpu_frame(5), FrameControl::new(1, 0, 5, 1), 5)
            .unwrap();
        let stale = ring.publish_with_desired(cpu_frame(6), FrameControl::new(2, 0, 4, 1), 6);
        assert!(matches!(stale, Err(PreviewRingError::StaleGeneration { .. })));

        let prev = rec(5, 5, 1, 5);
        let stale_record = rec(4, 6, 2, 6);
        assert_eq!(
            classify_publish_pair(&prev, &stale_record, Some((0, 60))),
            PublishOrderClass::StaleGeneration
        );
        // Stale generation must NOT be confused with LoopWrap even when its
        // frame_index is lower than a later current-generation publication.
        let after_wrap = rec(5, 0, 3, 0);
        assert_eq!(
            classify_publish_pair(&prev, &after_wrap, Some((0, 60))),
            PublishOrderClass::LoopWrap
        );
        // Only the generation-5 publication was accepted into diagnostics.
        assert_eq!(ring.publish_records().len(), 1);
        let (f, _, _) = ring.take_latest().unwrap();
        assert_eq!(f.key.frame_index, 5);
    }

    #[test]
    fn publish_records_buffer_is_bounded_and_does_not_change_admission() {
        let ring = PreviewRing::with_capacity(2);
        for i in 0..(PUBLISH_RECORD_CAPACITY as u64 + 25) {
            ring.publish_with_desired(cpu_frame(i), FrameControl::new(i, 0, 1, 1), i)
                .unwrap();
        }
        let records = ring.publish_records();
        assert_eq!(records.len(), PUBLISH_RECORD_CAPACITY);
        assert!(records.windows(2).all(|w| w[0].publish_sequence < w[1].publish_sequence));
        // Ring capacity/coalescing behavior is unchanged.
        assert!(ring.ready_len() <= 2);
        assert_eq!(ring.published_count(), PUBLISH_RECORD_CAPACITY as u64 + 25);
    }
}
