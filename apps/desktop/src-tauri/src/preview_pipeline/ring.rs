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
}

impl FrameControl {
    pub fn new(sequence: u64, timestamp_us: i64, generation: u64, revision: u64) -> Self {
        Self {
            sequence,
            timestamp_us,
            generation,
            revision,
        }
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
    pub(crate) pixel_source: PreviewPixelSource,
    pub(crate) slot: u32,
    pub(crate) received_at: std::time::Instant,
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
    inner: Mutex<RingInner>,
    cvar: Condvar,
    capacity: usize,
    published: AtomicU64,
    dropped: AtomicU64,
}

impl PreviewRing {
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_PREVIEW_RING_CAPACITY)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        let capacity = capacity.clamp(1, MAX_PREVIEW_RING_CAPACITY);
        Self {
            inner: Mutex::new(RingInner {
                slots: (0..capacity)
                    .map(|_| PreviewSlot {
                        state: PreviewSlotState::Free,
                        frame: None,
                        descriptor: None,
                    })
                    .collect(),
                ready: VecDeque::with_capacity(capacity),
                newest_generation: 0,
                newest_revision: 0,
            }),
            cvar: Condvar::new(),
            capacity,
            published: AtomicU64::new(0),
            dropped: AtomicU64::new(0),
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
        let pixel_source = if frame.encoded_png.is_some() {
            PreviewPixelSource::EncodedPng
        } else if frame.texture.is_some() {
            PreviewPixelSource::GpuTexture
        } else {
            PreviewPixelSource::Rgba
        };
        let stride = match pixel_source {
            PreviewPixelSource::EncodedPng => 0,
            PreviewPixelSource::GpuTexture => 0,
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
                pixel_source,
                slot: slot_id,
                // The frame ENTERS the presentation queue here. This stamp
                // travels with the frame so the sink can measure THIS frame's
                // age (receipt → presentation) in one monotonic clock domain.
                received_at: std::time::Instant::now(),
            };
            inner.slots[slot].state = PreviewSlotState::Ready;
            inner.slots[slot].frame = Some(frame);
            inner.slots[slot].descriptor = Some(descriptor);
            inner.ready.push_back(slot);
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
        self.cvar.notify_one();
        Ok(descriptor)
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

