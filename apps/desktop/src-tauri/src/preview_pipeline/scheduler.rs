use super::*;

// ---------------------------------------------------------------------------
// Frame scheduler
// ---------------------------------------------------------------------------

/// Newest-frame-wins target. Index reads remain lock-free, while full-key
/// publication and validation use a short lock for coherent raster identity.
///
/// Both the playback clock and the render loop touch this. The render worker
/// samples the latest index before each render pass and delivers the newest
/// completed frame; superseded frames are coalesced by the newest-wins
/// preview ring (which only drops a frame a newer one replaces), never by
/// dropping a just-rendered frame into a vacuum — that starved delivery
/// whenever a render outlived its frame window.
pub struct FrameScheduler {
    desired: AtomicU64,
    desired_key: std::sync::Mutex<Option<PreviewFrameKey>>,
}

const EMPTY_KEY: u64 = u64::MAX;

impl FrameScheduler {
    pub fn new() -> Self {
        Self {
            desired: AtomicU64::new(EMPTY_KEY),
            desired_key: std::sync::Mutex::new(None),
        }
    }

    /// Publish the newest desired frame. Called by the playback clock and by
    /// direct scrub/seek commands so the renderer always targets the right key.
    ///
    /// Raster dimensions participate in the identity, including on a resize
    /// that leaves the playhead on the same frame.
    pub fn publish(&self, key: PreviewFrameKey) {
        let mut desired = self.desired_key.lock().unwrap_or_else(|p| p.into_inner());
        *desired = Some(key);
        self.desired.store(key.frame_index, Ordering::Release);
    }

    /// Read the current desired frame index (atomic load).
    pub fn desired_index(&self) -> Option<u64> {
        let v = self.desired.load(Ordering::Acquire);
        if v == EMPTY_KEY {
            None
        } else {
            Some(v)
        }
    }

    /// True when the rendered `key` still matches the current desired frame.
    pub fn is_current(&self, key: PreviewFrameKey) -> bool {
        if self.desired.load(Ordering::Acquire) != key.frame_index {
            return false;
        }
        *self.desired_key.lock().unwrap_or_else(|p| p.into_inner()) == Some(key)
    }
}

impl Default for FrameScheduler {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod identity_tests {
    use super::*;

    #[test]
    fn resize_supersedes_same_frame() {
        let scheduler = FrameScheduler::new();
        let old = PreviewFrameKey { frame_index: 42, width: 640, height: 360 };
        let new = PreviewFrameKey { width: 1280, height: 720, ..old };
        scheduler.publish(old);
        scheduler.publish(new);
        assert_eq!(scheduler.desired_index(), Some(42));
        assert!(!scheduler.is_current(old));
        assert!(scheduler.is_current(new));
    }
}

