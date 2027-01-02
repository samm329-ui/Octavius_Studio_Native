//! GStreamer-backed preview video provider.
//!
//! Ports the Playback_EXP preview mechanism behind Octavius's existing
//! `FrameProvider` seam. GStreamer owns demux, decode, RGBA conversion and
//! scaling; Octavius's AudioSession remains the only playback clock.
//!
//! Design points that differ from the reference experiment, because Octavius
//! has two independent preview consumers and a WebView canvas:
//! - one pipeline per consumer window (max 2), never one shared seek position;
//! - `appsink` is bounded and non-dropping, with a dedicated reader that parks
//!   on backpressure so pause/resume still finds its frame;
//! - real `gst_segment_to_stream_time` is normalised into Octavius's source-ms
//!   domain (no separate origin subtraction, no constant-FPS quantisation);
//! - generation/revision identity stays at the shell's PreviewRing boundary;
//!   the internal envelope carries only consumer and epoch identity.

use anyhow::{anyhow, Result};
use gstreamer::prelude::*;
use gstreamer::{
    ClockTime, Element, ElementFactory, MessageType, Pipeline, SeekFlags, State,
};
use gstreamer_app::AppSink;
use gstreamer_video::VideoInfo;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::streaming::types::StreamPixelFormat;

use crate::{
    preview_stream_dimensions_with, DecodeStallSummary, FrameProvider, PreviewDecodeConfig,
    StreamDiagnostics, VideoFrame,
};
use ner_color::source::{ConversionBackend, DecodedColorMetadata};
use ner_protocol::resource_pressure::{
    check_memory_budget_no_reclaim, MemoryBudgetCheck,
};

const APPSINK_MAX_BUFFERS: u32 = 2;
const QUEUE_CAPACITY: usize = 8;

/// Byte budget for retained raw frames in a 16-bit window queue. 8-bit
/// windows keep their historical depth exactly; 16-bit frames are twice as
/// large, so their depth is reduced to stay inside this budget (never below
/// one frame, so acquisition can always make progress).
const GST_QUEUE_MAX_BYTES_16BIT: usize = 64 * 1024 * 1024;

/// Queue depth for a window of `frame_bytes` at `format`. Pure so the
/// memory bound is pinned without a live pipeline.
fn window_queue_capacity(frame_bytes: usize, format: StreamPixelFormat) -> usize {
    match format {
        StreamPixelFormat::Rgba8 => QUEUE_CAPACITY,
        StreamPixelFormat::Rgba16 => (GST_QUEUE_MAX_BYTES_16BIT / frame_bytes.max(1))
            .clamp(1, QUEUE_CAPACITY),
    }
}
const PULL_TIMEOUT: Duration = Duration::from_millis(100);
/// Hard ceiling on concurrent GStreamer windows; the working limit is the
/// adaptive preview-geometry limit computed in `reposition`.
const MAX_WINDOWS: usize = 4;
const STREAM_READ_TIMEOUT: Duration = Duration::from_secs(5);
const WINDOW_ADVANCE_MAX_FRAMES: f64 = 480.0;
const MEMO_BYTE_BUDGET: usize = 64 * 1024 * 1024;

static GST_INIT: OnceLock<Result<(), String>> = OnceLock::new();
/// Last stream snapshot, published by the provider itself so the shell can
/// report WHY a live preview is holding its last frame without downcasting the
/// `FrameProvider` trait object.
static LAST_DIAG: Mutex<Option<StreamDiagnostics>> = Mutex::new(None);

/// Read the last GStreamer stream snapshot, if a provider has run.
pub fn gstreamer_last_diagnostics() -> Option<StreamDiagnostics> {
    LAST_DIAG.lock().unwrap().clone()
}

impl GStreamerVideoProvider {
    fn publish_diagnostics(&self) {
        if let Some(diagnostics) = self.stream_diagnostics() {
            *LAST_DIAG.lock().unwrap() = Some(diagnostics);
        }
    }
}

/// Initialise GStreamer exactly once for the process. Called from the Tauri
/// shell before any provider can be opened.
pub fn gstreamer_init() -> Result<()> {
    let result = GST_INIT.get_or_init(|| {
        gstreamer::init().map_err(|e| e.to_string())?;
        // The operator override must be effective in EVERY process that starts
        // GStreamer, not only in the Tauri app: tests, tools and workers build
        // the same pipelines and can hit the same driver crash. Marker-based
        // policy still belongs to the app, which resolves it after init.
        let env = std::env::var(crate::decoder_policy::HW_DECODE_ENV).ok();
        if let crate::decoder_policy::HwDecodeDecision::SoftwareFallback { reason } =
            crate::decoder_policy::resolve(env.as_deref(), false)
        {
            tracing::info!(target: "ner_decoder", %reason,
                "applying software decoder fallback at GStreamer init");
            if let Err(error) = crate::decoder_policy::apply(
                &crate::decoder_policy::HwDecodeDecision::SoftwareFallback { reason },
            ) {
                // Everything recognisable was already demoted; report the
                // refusal loudly instead of letting hardware stay selectable.
                tracing::error!(target: "ner_decoder", %error,
                    "software decoder fallback could not be fully enforced");
            }
        }
        Ok(())
    });
    result
        .as_ref()
        .map_err(|e| anyhow!("GStreamer init failed: {e}"))
        .copied()
}

/// Fail-closed plugin discovery check for the exclusive preview decoder.
///
/// `gstreamer::init()` succeeds even when the decode chain is missing, so the
/// editor must verify the elements its pipeline actually uses before serving
/// any frame. A missing element is a typed startup error, never a reason to
/// select FFmpeg.
pub fn gstreamer_plugins_ready() -> Result<()> {
    gstreamer_init()?;
    for element in [
        "filesrc",
        "decodebin",
        "queue",
        "videoconvert",
        "videoscale",
        "capsfilter",
        "appsink",
    ] {
        if gstreamer::ElementFactory::find(element).is_none() {
            return Err(anyhow!(
                "required GStreamer element '{element}' is not registered; \
                 check GST_PLUGIN_PATH and the staged plugin directory"
            ));
        }
    }
    Ok(())
}

/// One decoded frame plus the identity needed *inside* this provider.
///
/// `VideoFrame` deliberately has no generation field — the shell attaches
/// generation/revision when it publishes to `PreviewRing`. This envelope is
/// never exposed downstream.
#[derive(Clone)]
struct GstFrameEnvelope {
    frame: VideoFrame,
    consumer: String,
    window_epoch: u64,
    segment_epoch: u64,
    source_ms: f64,
}

/// Opt-in diagnostics for copies of the held slot only. This excludes the
/// appsink row copy and memo copies. The identity is local to this window;
/// project generation is attached downstream by the shell.
struct HeldCloneDiagnostics {
    queue_id: u64,
    stats: Mutex<HeldCloneStats>,
}

static NEXT_HELD_DIAG_QUEUE_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct HeldCloneStats {
    checks: u64,
    accepted: u64,
    rejected: u64,
    selection_clones: u64,
    reuse_clones: u64,
    clone_bytes: u64,
    rejected_clone_bytes: u64,
    // Bucket i covers durations up to 2^i ns, with the last bucket
    // also covering all larger durations.
    duration_ns_buckets: [u64; 32],
    last_identity: Option<(u64, u64, u64)>,
    last_report_second: u64,
}

impl HeldCloneDiagnostics {
    fn record_clone(&self, frame: &GstFrameEnvelope, selection: bool, elapsed: Duration) {
        let mut stats = self.stats.lock().unwrap();
        if selection {
            stats.selection_clones += 1;
        } else {
            stats.reuse_clones += 1;
        }
        stats.clone_bytes += frame.frame.data.len() as u64;
        let ns = elapsed.as_nanos().min(u64::MAX as u128) as u64;
        let bucket = (u64::BITS - ns.saturating_sub(1).leading_zeros()).min(31) as usize;
        stats.duration_ns_buckets[bucket] += 1;
        stats.last_identity = Some((frame.window_epoch, frame.segment_epoch, frame.source_ms.to_bits()));
    }

    fn record_check(&self, accepted: bool, rejected_clone_bytes: usize) {
        let mut stats = self.stats.lock().unwrap();
        stats.checks += 1;
        if accepted {
            stats.accepted += 1;
        } else {
            stats.rejected += 1;
            stats.rejected_clone_bytes += rejected_clone_bytes as u64;
        }
    }

    fn report(&self, age: Duration) {
        let second = age.as_secs();
        let mut stats = self.stats.lock().unwrap();
        if second < 5 || second < stats.last_report_second + 5 {
            return;
        }
        stats.last_report_second = second;
        let identity = stats.last_identity.map(|(window, segment, pts)| {
            (window, segment, f64::from_bits(pts))
        });
        tracing::info!(
            target: "held_frame_diag",
            queue_id = self.queue_id,
            checks = stats.checks,
            accepted = stats.accepted,
            rejected = stats.rejected,
            selection_clones = stats.selection_clones,
            reuse_clones = stats.reuse_clones,
            rejected_reuse_clones = stats.reuse_clones.saturating_sub(stats.accepted),
            clone_bytes = stats.clone_bytes,
            rejected_clone_bytes = stats.rejected_clone_bytes,
            duration_ns_buckets = ?stats.duration_ns_buckets,
            last_window_segment_pts_ms = ?identity,
            "held-frame clone diagnostics"
        );
    }
}

/// D1: the observed gap between two decoded frames, in **milliseconds**.
///
/// Both inputs are already milliseconds. A non-positive delta (seek backwards)
/// or a pathologically large one (seek discontinuity) is ignored rather than
/// widening the selection tolerance. This is deliberately a free function so
/// the unit bug (`(delta) * 1000` microseconds in a `_ms` field) is pinned by
/// a test without a live pipeline.
fn observed_interval_ms(previous_ms: f64, current_ms: f64) -> Option<u64> {
    let delta = current_ms - previous_ms;
    (delta > 0.0 && delta <= 1000.0).then(|| delta.round() as u64)
}

/// Is `time_ms` inside the armed loop's SOURCE range `[start, end)`?
///
/// Half-open on purpose: the out-point is the first instant of the NEXT pass,
/// so retaining the frame at exactly `end` would spend budget on a frame the
/// loop never replays. An unarmed loop, an empty span, or an inverted range
/// retains nothing. Free function so the policy is pinned without a live
/// pipeline.
fn in_loop_range(range: Option<(f64, f64)>, time_ms: f64) -> bool {
    match range {
        Some((start, end)) => time_ms >= start && time_ms < end,
        None => false,
    }
}

/// A backward jump larger than this is a replay of an earlier source range
/// (clip replay, loop wrap, scrub back), not one consumer reading a slightly
/// different position than another. Retention is worthwhile only in the
/// former case.
const REPLAY_JUMP_MS: f64 = 250.0;

/// Whether `current_ms` is far enough BEHIND `previous_ms` to be a replay.
///
/// Free function so the threshold policy is pinned without a live pipeline.
fn is_replay_jump(previous_ms: f64, current_ms: f64) -> bool {
    current_ms + REPLAY_JUMP_MS < previous_ms
}

/// How long a served window may go unused before it becomes recyclable at
/// capacity (XP-1/B5). An actively serving window is never stolen; a window
/// whose consumer has gone away (clip scrolled off, snapshot rebuilt) must
/// not block the pool forever — measured: without this, every later consumer
/// on the source defers until a window happens to reach EOS.
const WINDOW_IDLE_EVICT_AFTER_MS: u64 = 2_000;

/// Recycle priority for a live window when the provider is at capacity.
///
/// An ENDED window (its reader is parked at EOS) can never produce another
/// frame at this position, and a DEAD one has already failed, so both are
/// evicted before a window that has simply not served anything yet. A window
/// that has served frames is still working for its consumer and is never
/// stolen — unless it has been IDLE past `WINDOW_IDLE_EVICT_AFTER_MS`, in
/// which case its consumer has demonstrably gone away and the window is
/// recyclable last. `None` means "keep": the request is deferred instead.
/// Free function so the policy is pinned without a live pipeline.
fn recycle_rank(ended: bool, dead: bool, served: u64, idle: bool) -> Option<u8> {
    if ended || dead {
        Some(0)
    } else if served == 0 {
        Some(1)
    } else if idle {
        Some(2)
    } else {
        None
    }
}

/// Index of the window to recycle at capacity, or `None` to defer.
///
/// Ended/dead windows first (they cannot produce again), then never-served
/// ones, then idle served ones. Ties keep the earliest index so the choice
/// is deterministic.
fn choose_window_victim(windows: &[(bool, bool, u64, bool)]) -> Option<usize> {
    windows
        .iter()
        .enumerate()
        .filter_map(|(index, &(ended, dead, served, idle))| {
            recycle_rank(ended, dead, served, idle).map(|rank| (rank, index))
        })
        .min_by_key(|&(rank, index)| (rank, index))
        .map(|(_, index)| index)
}

/// Whether an existing window may keep serving instead of being repositioned.
///
/// `covers` is the queue's range check, which deliberately treats an EMPTY
/// buffer as covered: a just-seeked live window must not trigger a restart
/// storm. An ENDED window is different - its reader is parked and an empty
/// queue can never refill, so treating it as covering starves the request
/// until the target happens to move backwards. Its buffered tail still covers
/// normally.
fn window_covers_request(ended: bool, buffer_empty: bool, covers: bool) -> bool {
    covers && !(ended && buffer_empty)
}

/// What a still-acquisition poll loop should do after a take miss. Pure so
/// the F1 timestamp contract is pinned without a live pipeline (WP2.4).
#[derive(Debug, Clone, Copy, PartialEq)]
enum StillPollAction {
    /// Keep waiting for the producer; the window covers the target.
    Wait,
    /// Serve the oldest buffered frame: the target precedes the first
    /// available stream frame, so waiting for an impossible earlier frame
    /// would deadlock. The frame keeps its actual PTS.
    ServeOldest,
    /// Serve the newest buffered frame: EOS tail hold.
    ServeNewestAtEos,
    /// The window no longer covers the target (overshoot or beyond advance):
    /// reposition (seek/rebuild) and continue.
    Reposition,
    /// Ended with nothing buffered: no frame can ever arrive.
    FailEnded,
}

fn still_decide_after_miss(
    target_ms: f64,
    frame_duration_ms: f64,
    first_ms: f64,
    oldest_ms: Option<f64>,
    covers: bool,
    buffered: usize,
    ended: bool,
) -> StillPollAction {
    if ended {
        return if buffered > 0 {
            StillPollAction::ServeNewestAtEos
        } else {
            StillPollAction::FailEnded
        };
    }
    if buffered > 0 {
        // The seek anchor (`first_ms`) can precede the first frame the
        // pipeline actually produces (measured: anchor 0, oldest 40 ms).
        // Waiting for that impossible earlier frame deadlocks the first
        // render, so serve the oldest buffered frame when the gap is a
        // start-of-stream clamp, not a raced-ahead producer. A large gap
        // keeps the Reposition path below: the window overshot the target.
        let first_available = oldest_ms.unwrap_or(first_ms);
        // Accurate seeks can start at the next frame. The normal queue take
        // only accepts frames at or before target + 0.5 ms. Accept the first
        // available frame in that gap too, including when it is less than
        // half a frame ahead. Otherwise covers() can remain true forever
        // while neither the take nor this recovery can make progress.
        if first_available > target_ms + 0.5
            && first_available - target_ms <= frame_duration_ms * 2.0
        {
            return StillPollAction::ServeOldest;
        }
    }
    if !covers {
        return StillPollAction::Reposition;
    }
    StillPollAction::Wait
}

/// Explicit lifecycle of a window's reader thread.
///
/// Ownership may only move between consumers when the reader has PROVABLY
/// stopped producing. Queue depth cannot establish that: a full queue means
/// the reader is blocked in `push` (the previous consumer may still need those
/// frames), while EOS parking means the pipeline has produced everything this
/// source position can yield and the reader is waiting on the revive gate.
/// Encoding the states explicitly makes the handover precondition a CAS, not
/// an inference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum ReaderState {
    /// Pulling from the appsink / pushing into the bounded queue.
    Producing = 0,
    /// Waiting for queue space inside `push` (backpressure, NOT parked).
    Blocked = 1,
    /// At EOS, waiting on the revive gate. The only reassignable state.
    Parked = 2,
    /// A consumer handover owns the pipeline until the seek completes.
    Handover = 3,
    /// Shutdown requested; the reader must exit.
    Closing = 4,
}

impl ReaderState {
    fn load(slot: &AtomicU8) -> Self {
        match slot.load(Ordering::Acquire) {
            0 => Self::Producing,
            1 => Self::Blocked,
            2 => Self::Parked,
            3 => Self::Handover,
            _ => Self::Closing,
        }
    }

    fn store(slot: &AtomicU8, state: Self) {
        slot.store(state as u8, Ordering::Release);
    }

    /// Move `current` to `next` only if nobody else changed it first.
    fn transition(slot: &AtomicU8, current: Self, next: Self) -> bool {
        slot.compare_exchange(
            current as u8,
            next as u8,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .is_ok()
    }

    /// Claim a parked reader for reassignment. Fails unless the reader is
    /// parked at EOS - a blocked or producing window is never stolen.
    fn try_claim_handover(slot: &AtomicU8) -> bool {
        Self::transition(slot, Self::Parked, Self::Handover)
    }
}

struct WindowQueue {
    buf: Mutex<VecDeque<GstFrameEnvelope>>,
    free: Mutex<Vec<Vec<u8>>>,
    /// Pixel format the window negotiates (RGBA8 for ≤8-bit sources,
    /// integer RGBA16 for deeper ones). Carried with the bytes so a reader
    /// can never reinterpret a 16-bit buffer as 8-bit or vice versa.
    pixel_format: StreamPixelFormat,
    /// Byte-aware queue bound (see `window_queue_capacity`): full for RGBA8,
    /// reduced for 16-bit frames so retained raw frames stay bounded.
    capacity: usize,
    /// D6: the most recently served frame. A requester whose target is still
    /// inside this frame's display interval gets it again ("show the current
    /// frame again") instead of a false underrun.
    held: Mutex<Option<GstFrameEnvelope>>,
    held_clone_diag: Option<HeldCloneDiagnostics>,
    cvar: Condvar,
    shutdown: AtomicBool,
    frame_bytes: usize,
    last_served_ms: Mutex<f64>,
    /// When the last frame was served (consumed). Produced PTS age already had
    /// a stamp; this is the consumer-side twin the supply record reports.
    last_served_at: Mutex<Option<Instant>>,
    next_synthetic_ms: Mutex<f64>,
    served_count: AtomicU64,
    dropped_stale: AtomicU64,
    high_watermark: AtomicUsize,
    produced: AtomicU64,
    /// MEASUREMENT ONLY: appsink pull wait, stride-copy duration, and
    /// the count of frames both were timed on. Atomics keep the reader
    /// lock-free; totals surface via stream diagnostics.
    pull_wait_us_total: AtomicU64,
    copy_us_total: AtomicU64,
    timed_frames: AtomicU64,
    observed_interval_ms: Arc<AtomicU64>,
    segment_epoch: Arc<AtomicU64>,
    /// Monotonic access lease. A consumer that obtained this window holds the
    /// value it read; a handover bumps it, so any handle acquired before the
    /// handover can no longer serve or mutate the queue.
    access_lease: AtomicU64,
    last_produced_ms: Mutex<Option<i64>>,
    last_produced_at: Mutex<Option<Instant>>,
    /// Exact reason the most recent `take_for` could not serve a frame.
    last_miss_detail: Mutex<String>,
    /// When this queue's window build started: the baseline for the
    /// first-frame latency recorded by [`Self::push`] (measurement only).
    created_at: Instant,
}

impl WindowQueue {
    fn clone_held_frame(&self, frame: &GstFrameEnvelope, selection: bool) -> GstFrameEnvelope {
        let Some(diag) = &self.held_clone_diag else {
            return frame.clone();
        };
        let started = Instant::now();
        let cloned = frame.clone();
        diag.record_clone(frame, selection, started.elapsed());
        cloned
    }

    fn record_held_check(&self, accepted: bool, rejected_clone_bytes: usize) {
        if let Some(diag) = &self.held_clone_diag {
            diag.record_check(accepted, rejected_clone_bytes);
        }
    }

    fn new(frame_bytes: usize, first_ms: f64, epoch: u64, pixel_format: StreamPixelFormat, capacity: usize) -> Self {
        Self {
            buf: Mutex::new(VecDeque::new()),
            free: Mutex::new(Vec::new()),
            pixel_format,
            capacity,
            held: Mutex::new(None),
            held_clone_diag: std::env::var_os("OCTAVIUS_HELD_FRAME_DIAG")
                .filter(|value| value == "1")
                .map(|_| HeldCloneDiagnostics {
                    queue_id: NEXT_HELD_DIAG_QUEUE_ID.fetch_add(1, Ordering::Relaxed),
                    stats: Mutex::new(HeldCloneStats::default()),
                }),
            cvar: Condvar::new(),
            shutdown: AtomicBool::new(false),
            frame_bytes,
            last_served_ms: Mutex::new(first_ms),
            last_served_at: Mutex::new(None),
            next_synthetic_ms: Mutex::new(first_ms),
            served_count: AtomicU64::new(0),
            dropped_stale: AtomicU64::new(0),
            high_watermark: AtomicUsize::new(0),
            produced: AtomicU64::new(0),
            pull_wait_us_total: AtomicU64::new(0),
            copy_us_total: AtomicU64::new(0),
            timed_frames: AtomicU64::new(0),
            observed_interval_ms: Arc::new(AtomicU64::new(0)),
            segment_epoch: Arc::new(AtomicU64::new(epoch)),
            access_lease: AtomicU64::new(0),
            last_produced_ms: Mutex::new(None),
            last_produced_at: Mutex::new(None),
            last_miss_detail: Mutex::new(String::new()),
            created_at: Instant::now(),
        }
    }

    /// Bounded, non-dropping backpressure: park until the reader has room or
    /// this window is shut down. The appsink fills its own two slots while we
    /// park, then blocks the streaming thread — no unbounded internal queue.
    #[cfg(test)]
    fn push(&self, envelope: GstFrameEnvelope) -> bool {
        self.push_tracked(envelope, None)
    }

    /// `push`, additionally publishing the reader's lifecycle while it waits.
    ///
    /// A full queue is backpressure, not EOS: the owner may still need those
    /// frames. Recording `Blocked` explicitly is what lets a handover refuse
    /// such a window instead of mistaking it for a parked one.
    fn push_tracked(&self, envelope: GstFrameEnvelope, state: Option<&AtomicU8>) -> bool {
        let mut buf = self.buf.lock().unwrap();
        if buf.len() >= self.capacity {
            if let Some(slot) = state {
                ReaderState::transition(slot, ReaderState::Producing, ReaderState::Blocked);
            }
        }
        while buf.len() >= self.capacity && !self.shutdown.load(Ordering::Acquire) {
            let (next, _) = self
                .cvar
                .wait_timeout(buf, PULL_TIMEOUT)
                .expect("queue mutex poisoned");
            buf = next;
        }
        if let Some(slot) = state {
            ReaderState::transition(slot, ReaderState::Blocked, ReaderState::Producing);
        }
        if self.shutdown.load(Ordering::Acquire) {
            return false;
        }
        self.high_watermark.fetch_max(buf.len() + 1, Ordering::Relaxed);
        let produced = self.produced.fetch_add(1, Ordering::Relaxed);
        let pushed_pts_ms = envelope.source_ms;
        *self.last_produced_ms.lock().unwrap() = Some((envelope.source_ms) as i64);
        *self.last_produced_at.lock().unwrap() = Some(Instant::now());
        buf.push_back(envelope);
        drop(buf);
        self.cvar.notify_one();
        if produced == 0 {
            // Measurement only: latency from window build to the first decoded
            // frame. Paired with the `window.rebuild` line it separates
            // pipeline construction cost from decode startup.
            tracing::info!(
                target: "ner_decoder",
                first_frame_ms = self.created_at.elapsed().as_millis() as u64,
                pts_ms = pushed_pts_ms,
                "window.first-frame",
            );
        }
        true
    }

    fn take_buffer(&self) -> Vec<u8> {
        let mut pool = self.free.lock().unwrap();
        match pool.pop() {
            Some(buf) if buf.len() == self.frame_bytes => buf,
            _ => {
                let mut v = Vec::new();
                if v.try_reserve_exact(self.frame_bytes).is_err() {
                    // Fallible allocation: never abort the process under memory
                    // pressure. A zero-length buffer fails the payload contract
                    // downstream and the decoder is marked dead by the caller.
                    return Vec::new();
                }
                v.resize(self.frame_bytes, 0);
                v
            }
        }
    }

    #[allow(dead_code)]
    fn recycle(&self, data: Vec<u8>) {
        if data.len() != self.frame_bytes {
            return;
        }
        let mut pool = self.free.lock().unwrap();
        if pool.len() < self.capacity {
            pool.push(data);
        }
    }

    /// How old (in ms) a queued frame may be before it is discarded as stale.
    ///
    /// This must be a FULL frame interval (nominal or the largest observed VFR
    /// gap): the frame that covers the requested time starts at most one
    /// interval before it. Using a half-interval bound here dropped the very
    /// frame the selection below would serve, so a target that fell between
    /// `target - half_frame` and the next frame boundary starved — the D1
    /// regression this bound exists to prevent.
    fn stale_age_bound(&self, frame_duration_ms: f64) -> f64 {
        let observed = self.observed_interval_ms.load(Ordering::Relaxed) as f64;
        frame_duration_ms.max(observed).max(0.0)
    }

    /// Window-scoped take. Frames from a superseded seek (`window_epoch` /
    /// `segment_epoch`) and frames older than one frame interval are discarded;
    /// the requester's alias key is recorded for diagnostics only, because one
    /// provider is one cursor shared by every alias key.
    #[cfg(test)]
    fn take_for(
        &self,
        consumer: &str,
        window_epoch: u64,
        target_ms: f64,
        frame_duration_ms: f64,
        // Only non-blocking peeks may repeat the held frame; exact callers
        // (blocking still/decode) must wait for the frame that is due.
        allow_reuse: bool,
    ) -> Option<VideoFrame> {
        self.take_for_inner(
            consumer,
            window_epoch,
            target_ms,
            frame_duration_ms,
            allow_reuse,
            None,
        )
    }

    /// `take_for` for a handle obtained from the provider, carrying the access
    /// lease it was issued with.
    ///
    /// A consumer handover bumps the lease. The check runs before touching the
    /// buffer AND again after locking it, so a handle that straddled a
    /// handover cannot serve old frames or purge the new owner's queue.
    fn take_for_leased(
        &self,
        consumer: &str,
        window_epoch: u64,
        target_ms: f64,
        frame_duration_ms: f64,
        allow_reuse: bool,
        lease: u64,
    ) -> Option<VideoFrame> {
        self.take_for_inner(
            consumer,
            window_epoch,
            target_ms,
            frame_duration_ms,
            allow_reuse,
            Some(lease),
        )
    }

    fn take_for_inner(
        &self,
        consumer: &str,
        window_epoch: u64,
        target_ms: f64,
        frame_duration_ms: f64,
        allow_reuse: bool,
        lease: Option<u64>,
    ) -> Option<VideoFrame> {
        if let Some(lease) = lease {
            if self.access_lease.load(Ordering::Acquire) != lease {
                *self.last_miss_detail.lock().unwrap() = "window-reassigned".to_string();
                return None;
            }
        }
        // Playback_EXP selection rule: present the NEWEST frame whose source
        // timestamp is at or before the requested time; if the newest buffered
        // frame is still in the future, hold (return None) and let the next tick
        // pick it up. Requiring an exact +/-half-frame match made real PTS land
        // outside the window and permanently hold the last picture (stutter).
        let age_bound = self.stale_age_bound(frame_duration_ms);
        let current_segment = self.segment_epoch.load(Ordering::Acquire);
        let mut buf = self.buf.lock().unwrap();
        if let Some(lease) = lease {
            if self.access_lease.load(Ordering::Acquire) != lease {
                *self.last_miss_detail.lock().unwrap() = "window-reassigned".to_string();
                return None;
            }
        }

        // Drop frames from a superseded seek, plus frames already older than
        // the currently-due frame could be.
        //
        // The newest owned frame must survive that age cut for a non-blocking
        // peek. A window-based decoder normally starts a little behind the
        // playhead and decodes at realtime, so it may never close the gap; a
        // transient dip (measured 280 ms behind on a 4K source) then makes
        // EVERY queued frame older than `target - age_bound`. Dropping all of
        // them empties the window and the picture holds until a seek/restart
        // re-primes it — a small lag becomes a self-sustaining freeze. Keeping
        // the newest frame turns that case into a slightly late picture, while
        // the timing rule is untouched whenever a due frame exists. Future
        // frames are still never served (the selection below requires
        // `source_ms <= target`).
        // A decoder provider is ONE cursor (one `provider_key` slot) that any
        // number of alias keys may address — every clip that shares the cursor.
        // All frames in THIS window's queue were produced by this window, so
        // `window_epoch` (seek) and `segment_epoch` (seek generation) alone
        // scope them to the current position. Requiring the requester's alias
        // to equal the key that happened to CREATE the window dropped every
        // frame for the other aliases: the buffer churned as `dropped_stale`,
        // `served_count` stayed 0, the decoder raced ahead of the requested
        // position and the preview stalled on `no-frame`. Peer consumers must
        // never destroy each other's frames.
        let newest_owned_ms = buf
            .iter()
            .filter(|envelope| {
                envelope.window_epoch == window_epoch
                    && envelope.segment_epoch == current_segment
            })
            .map(|envelope| envelope.frame.pts_ms)
            .fold(f64::NEG_INFINITY, f64::max);
        buf.retain(|envelope| {
            let owned = envelope.window_epoch == window_epoch
                && envelope.segment_epoch == current_segment;
            // Only non-blocking peeks tolerate a late frame. A blocking exact
            // request (still decode) must keep waiting for the frame that is
            // due rather than silently return an earlier picture.
            let late_fallback = allow_reuse && envelope.frame.pts_ms >= newest_owned_ms - 0.5;
            let keep =
                owned && (envelope.frame.pts_ms >= target_ms - age_bound || late_fallback);
            if !keep {
                self.dropped_stale.fetch_add(1, Ordering::Relaxed);
            }
            keep
        });
        // retain() cannot hand back removed buffers; the bounded queue keeps
        // this path from growing without limit.

        // Newest frame at or before target, with only a rounding margin. A
        // half-frame positive window would serve frames that are not due yet.
        let chosen = buf
            .iter()
            .rposition(|f| f.source_ms <= target_ms + 0.5)
            .map(|idx| (idx, buf[idx].source_ms));
        let Some((index, served_ms)) = chosen else {
            // D6: no newly-due frame. If the last frame we served still covers
            // this target (one display interval, including the 23.976-in-30
            // cadence case), repeating it is correct — not an underrun.
            // Check and clone the same held entry under its lock. A replacement
            // or seek reset cannot swap the payload between those operations.
            let held = {
                let slot = self.held.lock().unwrap();
                slot.as_ref()
                    .filter(|held| {
                        allow_reuse
                            && held.window_epoch == window_epoch
                            && held.segment_epoch == current_segment
                            && held.source_ms <= target_ms + 0.5
                            && target_ms - held.source_ms <= frame_duration_ms * 1.5
                    })
                    .map(|held| self.clone_held_frame(held, false))
            };
            if let Some(held) = held {
                self.record_held_check(true, 0);
                *self.last_served_at.lock().unwrap() = Some(Instant::now());
                return Some(held.frame);
            }
            self.record_held_check(false, 0);
            let newest = buf.back().map(|frame| frame.source_ms);
            let newest_epoch = buf.back().map(|frame| frame.window_epoch);
            // The owner tag now only explains WHAT produced the newest frame;
            // it is no longer an eligibility key (see the ownership note above).
            let newest_owner = buf.back().map(|frame| frame.consumer.as_str());
            *self.last_miss_detail.lock().unwrap() = format!(
                "no-frame consumer={consumer} owner={newest_owner:?} target={target_ms:.1} newest={newest:?} epoch={newest_epoch:?} accepted_epoch={window_epoch} segment={current_segment}"
            );
            return None;
        };
        let mut envelope: Option<GstFrameEnvelope> = None;
        // Drain everything up to and including the chosen frame.
        for _ in 0..=index {
            envelope = Some(buf.pop_front().expect("front checked"));
        }
        if let Some(frame) = envelope.as_ref() {
            *self.held.lock().unwrap() = Some(self.clone_held_frame(frame, true));
        }
        *self.last_served_ms.lock().unwrap() = served_ms;
        *self.last_served_at.lock().unwrap() = Some(Instant::now());
        self.served_count.fetch_add(1, Ordering::Relaxed);
        drop(buf);
        self.cvar.notify_all();
        envelope.map(|e| e.frame)
    }

    /// Source time of the oldest frame currently buffered for this window, or
    /// `None` when nothing is buffered (a freshly built or just-seeked window).
    fn oldest_buffered_ms(&self) -> Option<f64> {
        let buf = self.buf.lock().unwrap();
        buf.iter()
            .map(|envelope| envelope.source_ms)
            .fold(None, |acc, ms| Some(acc.map_or(ms, |a: f64| a.min(ms))))
    }

    /// Pop the oldest currently-owned envelope (dedicated still window only:
    /// destructive take is safe there because no live consumer shares it).
    /// Used for the target-before-first-frame clamp (WP2.4).
    fn take_oldest_owned(&self, window_epoch: u64) -> Option<VideoFrame> {
        let current_segment = self.segment_epoch.load(Ordering::Acquire);
        let mut buf = self.buf.lock().unwrap();
        let owned = buf.front().is_some_and(|e| {
            e.window_epoch == window_epoch && e.segment_epoch == current_segment
        });
        if owned {
            buf.pop_front().map(|e| e.frame)
        } else {
            None
        }
    }

    /// Pop the newest currently-owned envelope (dedicated still window only).
    /// Used for the EOS tail hold in still acquisition.
    fn take_newest_owned(&self, window_epoch: u64) -> Option<VideoFrame> {
        let current_segment = self.segment_epoch.load(Ordering::Acquire);
        let mut buf = self.buf.lock().unwrap();
        let owned = buf.back().is_some_and(|e| {
            e.window_epoch == window_epoch && e.segment_epoch == current_segment
        });
        if owned {
            buf.pop_back().map(|e| e.frame)
        } else {
            None
        }
    }

    /// Can this window still deliver a frame for `target_ms` by decoding
    /// FORWARD from where it is now?
    fn covers(&self, target_ms: f64, frame_duration_ms: f64, first_ms: f64) -> bool {
        let served = *self.last_served_ms.lock().unwrap();
        let diff = target_ms - served;
        if diff < -frame_duration_ms * 1.5
            || diff > frame_duration_ms * WINDOW_ADVANCE_MAX_FRAMES
        {
            return false;
        }
        if target_ms < first_ms - frame_duration_ms * 0.5 {
            return false;
        }
        // Content check. The anchor bookkeeping above can still claim coverage
        // while the decoder has already produced frames PAST `target` — the
        // producer raced ahead of a stalled (or alias-keyed) consumer, so the
        // buffer holds only FUTURE frames and `take_for` can never serve
        // `target` by decoding forward. The window must reposition instead of
        // answering `no-frame` forever (the measured 470 ms-vs-6333 ms stall).
        //
        // A buffer of only-future frames is ALSO what a healthy decoder looks
        // like immediately after it serves a frame: the due frames are consumed
        // and the producer decodes ahead. That must NOT be mistaken for
        // overshoot, so the rule only fires when the window can no longer
        // serve the target at all — i.e. the last frame it served (the held
        // frame; cleared on every seek) does not cover `target` either. An
        // EMPTY buffer is likewise not overshoot: a freshly built or just-
        // seeked window has produced nothing yet and must not be restarted on
        // every tick.
        if let Some(oldest) = self.oldest_buffered_ms() {
            if oldest > target_ms + frame_duration_ms * 1.5 {
                let held_covers = self.held.lock().unwrap().as_ref().is_some_and(|held| {
                    held.source_ms <= target_ms + 0.5
                        && target_ms - held.source_ms <= frame_duration_ms * 1.5
                });
                if !held_covers {
                    return false;
                }
            }
        }
        true
    }

    fn shutdown(&self) {
        self.shutdown.store(true, Ordering::Release);
        self.cvar.notify_all();
    }

    /// Drop frames and re-anchor the source-time window after an in-place seek.
    fn reset_for_seek(&self, target_ms: f64, epoch: u64) {
        let drained: Vec<Vec<u8>> = self
            .buf
            .lock()
            .unwrap()
            .drain(..)
            .map(|envelope| envelope.frame.data)
            .collect();
        for data in drained {
            self.recycle(data);
        }
        *self.last_served_ms.lock().unwrap() = target_ms;
        *self.next_synthetic_ms.lock().unwrap() = target_ms;
        // A held frame belongs to the pre-seek position; it must never be
        // repeated across a seek.
        *self.held.lock().unwrap() = None;
        self.segment_epoch.store(epoch, Ordering::Release);
        self.cvar.notify_all();
    }
}

/// True when a pipeline negotiated at `have` cannot satisfy `want`.
///
/// The rule is deliberately asymmetric:
///
///   - **Any insufficient axis triggers a rebuild.** An open pipeline keeps its
///     negotiated caps until it is replaced, so it would upscale stale pixels
///     for the rest of the session. This covers both the measured 486→1920
///     startup placeholder and genuine upscales such as 1920→2560 or
///     2560→3840.
///   - **A larger existing output is retained on downscale.** Decoding above
///     the target and scaling down costs a little more bandwidth but preserves
///     quality and avoids a preroll mid-playback.
///   - Equality retains the window.
///
/// `want` must be the FITTED output size (what `preview_dims` returns), not the
/// raw requested box: a source whose aspect differs from the box would
/// otherwise look permanently insufficient in one axis and rebuild forever.
///
/// Split out from `GstWindow` so the decision is a pure, testable function.
fn output_is_insufficient(have_w: u32, have_h: u32, want_w: u32, want_h: u32) -> bool {
    want_w > have_w || want_h > have_h
}

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

struct GstWindow {
    /// Ownership label. Mutable because a parked window may be handed to the
    /// consumer that needs it, under the handover protocol below.
    consumer: Arc<Mutex<String>>,
    /// Explicit reader lifecycle; handover is claimed from `Parked` only.
    reader_state: Arc<AtomicU8>,
    pipeline: Pipeline,
    video_sink: AppSink,
    decodebin: Element,
    pad_handler: Mutex<Option<gstreamer::glib::SignalHandlerId>>,
    queue: Arc<WindowQueue>,
    /// XP-1/B5: wall-clock millis of the last successful serve/ensure for
    /// this window. Idle eviction reads it; serving touches it.
    last_served_at_ms: AtomicU64,
    reader: Mutex<Option<JoinHandle<()>>>,
    shutdown: Arc<AtomicBool>,
    dead: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
    error: Arc<Mutex<String>>,
    epoch: Arc<AtomicU64>,
    first_ms: Mutex<f64>,
    /// The preview geometry this pipeline was NEGOTIATED at.
    ///
    /// The capsfilter fixes the size at spawn, and `set_decode_config` only
    /// writes a mutex — an open pipeline keeps its caps until the next spawn.
    /// Without this field the window cannot know it has gone stale, and the
    /// preview silently upscales a frame decoded at whatever size the first
    /// `configure` happened to carry. That is exactly how a 1920×1080 monitor
    /// ended up decoding 486×272 for the life of the session.
    width: u32,
    height: u32,
    /// EOS hold: the reader parks here when the pipeline reaches EOS instead
    /// of exiting, so a flushing seek can resume the SAME pipeline. The mutex
    /// is the wake gate (seek/close notify under it, the reader waits on it),
    /// which is what makes the revive race-free.
    resume: Arc<(Mutex<()>, Condvar)>,
    /// Aggregate-admission hold for this window (Phase 4.2). Released by
    /// `close`; the guard's own `Drop` backstops every other exit path.
    window_guard: crate::streaming::types::GlobalWindowGuard,
}

impl GstWindow {
    /// Record a successful serve/ensure: this window is in active use now.
    fn touch_last_served(&self) {
        self.last_served_at_ms
            .store(now_unix_ms(), Ordering::Relaxed);
    }

    /// True when this window has not served since the idle-eviction horizon.
    fn idle_for_eviction(&self, now_ms: u64) -> bool {
        let last = self.last_served_at_ms.load(Ordering::Relaxed);
        now_ms.saturating_sub(last) >= WINDOW_IDLE_EVICT_AFTER_MS
    }

    /// True when this negotiated output cannot satisfy the requested size.
    ///
    /// See [`output_is_insufficient`] for the full contract. In short: upscales
    /// rebuild, downscales and equal requests retain the existing pipeline.
    fn output_is_insufficient(&self, requested: (u32, u32)) -> bool {
        output_is_insufficient(self.width, self.height, requested.0, requested.1)
    }

    /// Seek this window's existing pipeline in place instead of destroying and
    /// rebuilding it. This is what Playback_EXP does; recreating on every
    /// reposition caused multi-hundred-millisecond stalls during scrubbing.
    fn seek(&self, target_ms: f64, epoch: u64) -> Result<()> {
        self.video_sink.seek_simple(
            // D7: an accurate seek must not also request KEY_UNIT — the
            // keyframe-then-decode region delivered pre-target frames that the
            // old tolerance then treated as current. Scrubbing keeps one seek
            // in flight and replaces it with the newest, so the extra decode
            // is bounded.
            SeekFlags::FLUSH | SeekFlags::ACCURATE,
            ClockTime::from_mseconds(target_ms.max(0.0) as u64),
        )?;
        self.epoch.store(epoch, Ordering::Release);
        *self.first_ms.lock().unwrap() = target_ms;
        self.queue.reset_for_seek(target_ms, epoch);
        // Revive a reader parked at EOS: the flushing seek above resets the
        // pipeline, so the same pipeline can produce again. Under the gate
        // mutex so a reader about to wait cannot miss the wake.
        {
            let _gate = self.resume.0.lock().unwrap();
            self.ended.store(false, Ordering::Release);
            self.resume.1.notify_all();
        }
        Ok(())
    }

    fn close(&self) {
        self.shutdown.store(true, Ordering::Release);
        self.queue.shutdown();
        // Wake a reader parked at EOS - or waiting on a handover - so it
        // observes shutdown and joins. `Closing` wins over any transitional
        // state, so the reader can never mistake shutdown for a revive.
        {
            let _gate = self.resume.0.lock().unwrap();
            ReaderState::store(&self.reader_state, ReaderState::Closing);
            self.resume.1.notify_all();
        }
        // Join the reader BEFORE tearing the pipeline down: it may still be in
        // `try_pull_sample` and holds Appsink/Pad references. The pull is bounded,
        // so this cannot hang. Disconnect the pad-added handler before Null as
        // well, so it cannot fire while elements are being finalised.
        if let Some(handle) = self.reader.lock().unwrap().take() {
            let _ = handle.join();
        }
        if let Some(handler) = self.pad_handler.lock().unwrap().take() {
            self.decodebin.disconnect(handler);
        }
        let _ = self.pipeline.set_state(State::Null);
        // `set_state` is ASYNCHRONOUS: it returns before the streaming threads
        // (and with them the D3D11 decoder's device resources) have unwound.
        // Dropping the pipeline mid-transition races the driver's teardown -
        // the documented hardware-decoder crash family. Wait for the
        // transition to actually settle first. Bounded, so a stuck transition
        // can never hang shutdown, and a timeout is reported, not panicked.
        if let Err(error) = wait_for_state(&self.pipeline, State::Null, Duration::from_secs(3)) {
            tracing::warn!(
                target: "ner_decoder",
                "pipeline did not reach NULL during teardown: {error}"
            );
        }
        // Pipeline is down: return the aggregate window slot (the guard's
        // Drop remains the backstop for windows dropped without `close`).
        self.window_guard.release();
    }
}

struct ReaderCounters {
    observed_interval_ms: Arc<AtomicU64>,
}

/// Releases a pipeline that is being abandoned by a failed window build.
///
/// Dropping a live pipeline leaves the decoder's device resources to unwind
/// asynchronously; the next build can then race the driver teardown (the
/// documented hardware-decoder crash family) and memory stays held past the
/// failure. This guard performs the bounded NULL transition instead. On a
/// successful build `disarm` releases the guard without touching the
/// pipeline.
struct PipelineTeardown {
    pipeline: Option<Pipeline>,
}

impl PipelineTeardown {
    fn new(pipeline: &Pipeline) -> Self {
        Self { pipeline: Some(pipeline.clone()) }
    }

    fn disarm(mut self) {
        self.pipeline.take();
    }
}

impl Drop for PipelineTeardown {
    fn drop(&mut self) {
        if let Some(pipeline) = self.pipeline.take() {
            let _ = pipeline.set_state(State::Null);
            if let Err(error) = wait_for_state(&pipeline, State::Null, Duration::from_secs(3)) {
                tracing::warn!(
                    target: "ner_decoder",
                    "pipeline did not reach NULL after a failed window build: {error}"
                );
            }
        }
    }
}

/// Wait, with a bounded deadline, for an asynchronous state change to settle.
/// `seek_simple` fails on a pipeline that has not prerolled yet.
fn wait_for_state(pipeline: &Pipeline, target: State, timeout: Duration) -> Result<()> {
    wait_for_state_cancel(pipeline, target, timeout, None)
}

fn wait_for_state_cancel(pipeline: &Pipeline, target: State, timeout: Duration, cancel: Option<&AtomicBool>) -> Result<()> {
    let deadline = Instant::now() + timeout;
    while pipeline.current_state() != target {
        check_still_cancel(cancel)?;
        if Instant::now() >= deadline {
            // Both states, so a failed transition (pipeline stuck in READY
            // because a decoder could not allocate) is distinguishable from a
            // slow one instead of surfacing as a bare timeout.
            return Err(anyhow!(
                "timeout waiting for GStreamer {target:?} state (current {:?}, pending {:?})",
                pipeline.current_state(),
                pipeline.pending_state()
            ));
        }
        thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

/// Aggregate admission for one new GStreamer window (Phase 4.2), sharing the
/// FFmpeg streaming gate in `streaming::types`. Essential windows (the
/// dedicated still window) are counted but never denied; live windows defer
/// with the typed capacity error. The returned guard moves into the built
/// `GstWindow` and releases on build failure (via `Drop`), `close`, or drop.
fn acquire_gst_window_guard(essential: bool) -> Result<crate::streaming::types::GlobalWindowGuard> {
    use crate::streaming::types::{
        global_live_stream_ceiling, GlobalWindowGuard, GLOBAL_WINDOW_LIMITER,
    };
    if essential {
        return Ok(GlobalWindowGuard::counted(&GLOBAL_WINDOW_LIMITER));
    }
    let ceiling =
        global_live_stream_ceiling(ner_protocol::resource_pressure::current_pressure_tier());
    GlobalWindowGuard::try_acquire(&GLOBAL_WINDOW_LIMITER, ceiling).ok_or_else(|| {
        anyhow!(
            "decoder-cursor-capacity-exhausted: global live-window ceiling ({ceiling}) \
             reached across providers; request was DEFERRED"
        )
    })
}

/// Build a video-only pipeline for one consumer window, seeked to `start_ms`.
///
/// Prefers the Direct3D11 convert path. If that pipeline cannot be built (no
/// plugin, or a format the D3D11 uploader cannot take), the portable software
/// path is used instead, so a source that needs it is never left without a
/// preview.
///
/// `OCTAVIUS_PREVIEW_CONVERT=software` forces the portable path. That lever
/// exists so the fallback can be measured under the real application pipeline
/// rather than only in an isolated gst-launch; unset or any other value keeps
/// the default GPU-first selection, so normal behaviour is unchanged.
fn check_still_cancel(cancel: Option<&AtomicBool>) -> Result<()> {
    if cancel.is_some_and(|flag| flag.load(Ordering::Acquire)) {
        return Err(crate::preview_cancel_error());
    }
    Ok(())
}

fn build_window(
    path: &Path,
    width: u32,
    height: u32,
    start_ms: f64,
    consumer: &str,
    epoch: u64,
    fps: f64,
    format: StreamPixelFormat,
    essential: bool,
    diagnostics: Option<&crate::DecodeTimeline>,
    cancel: Option<&AtomicBool>,
) -> Result<GstWindow> {
    check_still_cancel(cancel)?;
    let forced_software = std::env::var("OCTAVIUS_PREVIEW_CONVERT")
        .map(|value| value.eq_ignore_ascii_case("software"))
        .unwrap_or(false);
    // The D3D11 conversion chain is RGBA8-only; 16-bit windows take the
    // software convert path rather than risking a negotiation failure.
    let gpu_available = format == StreamPixelFormat::Rgba8
        && !forced_software
        && ElementFactory::find("d3d11upload").is_some()
        && ElementFactory::find("d3d11convert").is_some()
        && ElementFactory::find("d3d11download").is_some();
    if gpu_available {
        let guard = acquire_gst_window_guard(essential)?;
        match build_window_path(path, width, height, start_ms, consumer, epoch, true, fps, format, guard, diagnostics, cancel) {
            Ok(window) => return Ok(window),
            Err(error) => {
                check_still_cancel(cancel)?;
                tracing::warn!(
                    target: "ner_decoder",
                    consumer,
                    error = %error,
                    "GPU preview conversion failed to build; falling back to software"
                );
            }
        }
    }
    let guard = acquire_gst_window_guard(essential)?;
    check_still_cancel(cancel)?;
    build_window_path(path, width, height, start_ms, consumer, epoch, false, fps, format, guard, diagnostics, cancel)
}

#[allow(clippy::too_many_arguments)]
fn build_window_path(
    path: &Path,
    width: u32,
    height: u32,
    start_ms: f64,
    consumer: &str,
    epoch: u64,
    use_gpu: bool,
    fps: f64,
    format: StreamPixelFormat,
    window_guard: crate::streaming::types::GlobalWindowGuard,
    diagnostics: Option<&crate::DecodeTimeline>,
    cancel: Option<&AtomicBool>,
) -> Result<GstWindow> {
    check_still_cancel(cancel)?;
    let mark = |stage| {
        if let Some(timeline) = diagnostics { timeline.mark(stage, || None); }
    };
    let caps = gstreamer::Caps::builder("video/x-raw")
        .field(
            "format",
            match format {
                StreamPixelFormat::Rgba8 => "RGBA",
                StreamPixelFormat::Rgba16 => "RGBA64_LE",
            },
        )
        .field("width", width as i32)
        .field("height", height as i32)
        .build();

    // Octavius's AudioSession is the master A/V clock. GStreamer only supplies
    // decoded frames; appsink must NOT gate them on GStreamer's own clock or
    // the first frame after a seek is held for seconds. Bounded appsink
    // backpressure plus the newest-at-or-before selection rule preserve pacing.
    let appsink: AppSink = AppSink::builder()
        .caps(&caps)
        .sync(false)
        .async_(false)
        .max_buffers(APPSINK_MAX_BUFFERS)
        .build();

    let pipeline = Pipeline::new();
    // Every `?` below abandons the build; the guard makes that abandonment
    // release the decoder's device resources with a bounded NULL transition.
    let teardown = PipelineTeardown::new(&pipeline);
    let source = ElementFactory::make("filesrc")
        .property("location", path.to_string_lossy().as_ref())
        .build()?;
    let decodebin = ElementFactory::make("decodebin").build()?;
    let video_queue = ElementFactory::make("queue").build()?;
    // Final caps are system-memory RGBA at the preview size: that is the buffer
    // the reader copies into the window queue, whichever path produced it.
    let capsfilter = ElementFactory::make("capsfilter")
        .property("caps", &caps)
        .build()?;

    // ── Conversion path ─────────────────────────────────────────────────
    // A 4K source has to reach RGBA at the preview size faster than the
    // timeline advances, or the producer falls behind the playhead and every
    // frame is rejected as stale. Converting at the SOURCE resolution and
    // scaling afterwards measured 11.5 fps at 1920 on a 4-core laptop (the
    // timeline needs 25), so the element order matters. Direct3D11 scales and
    // colour-converts together on the GPU and downloads only the final frame:
    // measured 35 fps at 1920. The software path keeps the cheaper order,
    // scale first and convert after, for formats the uploader cannot take.
    let mut tail: Vec<Element> = Vec::new();
    if use_gpu {
        let gpu_caps: gstreamer::Caps = format!(
            "video/x-raw(memory:D3D11Memory),format=RGBA,width={width},height={height}"
        )
        .parse()?;
        let gpu_filter = ElementFactory::make("capsfilter")
            .property("caps", &gpu_caps)
            .build()?;
        tail.push(ElementFactory::make("d3d11upload").build()?);
        tail.push(ElementFactory::make("d3d11convert").build()?);
        tail.push(gpu_filter);
        tail.push(ElementFactory::make("d3d11download").build()?);
    } else {
        // Constrain the size between scale and convert, or negotiation may
        // leave the convert at the source resolution.
        let scaled_caps: gstreamer::Caps =
            format!("video/x-raw,width={width},height={height}").parse()?;
        let scaled_filter = ElementFactory::make("capsfilter")
            .property("caps", &scaled_caps)
            .build()?;
        tail.push(ElementFactory::make("videoscale").build()?);
        tail.push(scaled_filter);
        tail.push(ElementFactory::make("videoconvert").build()?);
    }
    tail.push(capsfilter);

    // Audio is deliberately routed to a silent sink: Octavius's AudioSession
    // owns sound and the clock. This also avoids an unlinked-pad error.
    let fakesink = ElementFactory::make("fakesink")
        .property("sync", false)
        .property("async", false)
        .build()?;

    pipeline.add_many(&[&source, &decodebin, &video_queue, appsink.upcast_ref(), &fakesink])?;
    for element in &tail {
        pipeline.add(element)?;
    }

    Element::link_many(&[&source, &decodebin])?;
    let mut chain: Vec<&Element> = vec![&video_queue];
    chain.extend(tail.iter());
    chain.push(appsink.upcast_ref());
    Element::link_many(chain)?;

    let video_sink_pad = video_queue
        .static_pad("sink")
        .ok_or_else(|| anyhow!("video queue has no sink pad"))?;
    let audio_sink_pad = fakesink
        .static_pad("sink")
        .ok_or_else(|| anyhow!("fakesink has no sink pad"))?;

    let pad_handler = decodebin.connect_pad_added(move |_, pad| {
        let caps_text = pad.query_caps(None).to_string().to_ascii_lowercase();
        if caps_text.contains("video/") {
            let _ = pad.link(&video_sink_pad);
        } else if caps_text.contains("audio/") {
            let _ = pad.link(&audio_sink_pad);
        }
    });

    let frame_bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|v| v.checked_mul(format.bytes_per_pixel()))
        .ok_or_else(|| anyhow!("preview frame size overflow"))?;
    let queue = Arc::new(WindowQueue::new(
        frame_bytes,
        start_ms,
        epoch,
        format,
        window_queue_capacity(frame_bytes, format),
    ));
    let shutdown = Arc::new(AtomicBool::new(false));
    let dead = Arc::new(AtomicBool::new(false));
    let ended = Arc::new(AtomicBool::new(false));
    let error = Arc::new(Mutex::new(String::new()));

    mark("preroll_begin");
    mark("state_paused_begin");
    pipeline.set_state(State::Paused)?;
    wait_for_state_cancel(&pipeline, State::Paused, Duration::from_secs(3), cancel)?;
    check_still_cancel(cancel)?;
    mark("state_paused_end");

    // Record which decoder decodebin actually selected. Hardware decode is
    // never assumed: `d3d11*` means hardware, `avdec_*` means software.
    let mut selected = Vec::new();
    for item in pipeline.iterate_recurse() {
        match item {
            Ok(element) => {
                if let Some(factory) = element.factory() {
                    let name = factory.name().to_string();
                    if name.contains("dec") {
                        selected.push(name);
                    }
                }
            }
            Err(_) => break,
        }
    }
    tracing::info!(
        target: "ner_decoder",
        consumer,
        "GStreamer decoder elements: {:?} (d3d11*=hardware, avdec_*=software)",
        selected
    );
    tracing::info!(
        target: "ner_decoder",
        consumer,
        path = if use_gpu { "d3d11" } else { "software" },
        width,
        height,
        "GStreamer preview convert path"
    );

    if start_ms > 0.0 {
        // appsink async=false lets the pipeline report Paused before decodebin
        // has linked its dynamic video pad. A state alone is not preroll.
        // Wait for a real video preroll before issuing the initial seek.
        mark("preroll_pull_begin");
        let deadline = Instant::now() + Duration::from_secs(3);
        let preroll = loop {
            check_still_cancel(cancel)?;
            if let Some(sample) = appsink.try_pull_preroll(Some(ClockTime::from_mseconds(50))) {
                break Some(sample);
            }
            if Instant::now() >= deadline { break None; }
        };
        mark("preroll_pull_end");
        check_still_cancel(cancel)?;
        if preroll.is_none() {
            return Err(anyhow!("video preroll unavailable before initial seek"));
        }
        drop(preroll);
        mark("initial_seek_begin");
        mark("initial_seek_call_begin");
        appsink.seek_simple(
            SeekFlags::FLUSH | SeekFlags::ACCURATE,
            ClockTime::from_mseconds(start_ms.max(0.0) as u64),
        ).map_err(|error| anyhow!("initial seek failed: {error}; state={:?}, pending={:?}, gpu={use_gpu}",
            pipeline.current_state(), pipeline.pending_state()))?;
        mark("initial_seek_call_end");
        check_still_cancel(cancel)?;
        mark("initial_seek_state_begin");
        wait_for_state_cancel(&pipeline, State::Paused, Duration::from_secs(3), cancel)?;
        check_still_cancel(cancel)?;
        mark("initial_seek_state_end");
        mark("initial_seek_end");
    }
    mark("preroll_end");
    check_still_cancel(cancel)?;
    pipeline.set_state(State::Playing)?;

    let reader_queue = Arc::clone(&queue);
    let reader_shutdown = Arc::clone(&shutdown);
    let reader_dead = Arc::clone(&dead);
    let reader_ended = Arc::clone(&ended);
    let reader_error = Arc::clone(&error);
    let reader_pipeline = pipeline.clone();
    let reader_sink = appsink.clone();
    let epoch_shared = Arc::new(AtomicU64::new(epoch));
    let reader_epoch = Arc::clone(&epoch_shared);
    // The ownership label and reader state are SHARED with the window, not
    // copied: after a handover the reader must stamp frames with the new
    // owner, and the provider must be able to claim a parked reader.
    let consumer_label = Arc::new(Mutex::new(consumer.to_string()));
    let reader_consumer = Arc::clone(&consumer_label);
    let reader_state = Arc::new(AtomicU8::new(ReaderState::Producing as u8));
    let reader_state_slot = Arc::clone(&reader_state);
    let reader_counters = ReaderCounters {
        observed_interval_ms: Arc::clone(&queue.observed_interval_ms),
    };
    let resume = Arc::new((Mutex::new(()), Condvar::new()));
    let reader_resume = Arc::clone(&resume);

    let reader = thread::Builder::new()
        .name(format!("gst-reader-{consumer}"))
        .spawn(move || {
            preview_reader_loop(
                reader_pipeline,
                reader_sink,
                reader_queue,
                reader_shutdown,
                reader_dead,
                reader_ended,
                reader_error,
                reader_epoch,
                reader_consumer,
                reader_state_slot,
                reader_counters,
                reader_resume,
                (width, height),
                fps,
            );
        })?;

    teardown.disarm();
    Ok(GstWindow {
        consumer: consumer_label,
        reader_state,
        pipeline,
        video_sink: appsink,
        decodebin,
        pad_handler: Mutex::new(Some(pad_handler)),
        queue,
        last_served_at_ms: AtomicU64::new(now_unix_ms()),
        reader: Mutex::new(Some(reader)),
        shutdown,
        dead,
        ended,
        error,
        epoch: epoch_shared,
        first_ms: Mutex::new(start_ms),
        width,
        height,
        resume,
        window_guard,
    })
}

#[allow(clippy::too_many_arguments)]
fn preview_reader_loop(
    pipeline: Pipeline,
    sink: AppSink,
    queue: Arc<WindowQueue>,
    shutdown: Arc<AtomicBool>,
    dead: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
    error: Arc<Mutex<String>>,
    window_epoch: Arc<AtomicU64>,
    consumer: Arc<Mutex<String>>,
    reader_state: Arc<AtomicU8>,
    counters: ReaderCounters,
    resume: Arc<(Mutex<()>, Condvar)>,
    requested: (u32, u32),
    fps: f64,
) {
    let bus = pipeline.bus();
    let mut previous_source_ms: Option<f64> = None;
    // Negotiation is reported ONCE per window, not per frame. The capsfilter
    // asks for `requested`; this line states what GStreamer actually delivered,
    // which is the only number that can settle a size dispute. A per-frame log
    // here would cost more than the copy it describes.
    let mut reported_negotiation = false;

    loop {
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        if let Some(bus) = &bus {
            while let Some(message) = bus.timed_pop(ClockTime::from_mseconds(0)) {
                match message.type_() {
                    MessageType::Error => {
                        *error.lock().unwrap() = format!("GStreamer bus error: {message:?}");
                        dead.store(true, Ordering::Release);
                        queue.shutdown();
                        return;
                    }
                    // EOS is observed at the appsink pull below, where
                    // `sink.is_eos()` is authoritative for the CURRENT
                    // position. Handling the bus message here would let a
                    // stale EOS (posted before a flushing seek) mark a
                    // resumed pipeline ended again.
                    _ => {}
                }
            }
        }

        // Bounded pull: no reader can block indefinitely. EOS and shutdown
        // are observed on every empty timeout.
        let epoch_before_pull = queue.segment_epoch.load(Ordering::Acquire);
        let pull_t0 = Instant::now();
        let sample = sink.try_pull_sample(Some(ClockTime::from_mseconds(
            PULL_TIMEOUT.as_millis() as u64,
        )));
        let Some(sample) = sample else {
            if shutdown.load(Ordering::Acquire) || dead.load(Ordering::Acquire) {
                ReaderState::store(&reader_state, ReaderState::Closing);
                break;
            }
            if sink.is_eos() {
                // Hold instead of exiting: a flushing seek on this same
                // pipeline can resume production. Publish `Parked` BEFORE
                // waiting so a handover can only be claimed from a reader that
                // has provably stopped producing, then wait on the revive gate
                // until `seek` clears `ended` (or the window closes).
                ended.store(true, Ordering::Release);
                ReaderState::transition(
                    &reader_state,
                    ReaderState::Producing,
                    ReaderState::Parked,
                );
                let mut gate = resume.0.lock().unwrap();
                loop {
                    if shutdown.load(Ordering::Acquire) || dead.load(Ordering::Acquire) {
                        break;
                    }
                    if ReaderState::load(&reader_state) == ReaderState::Handover {
                        // A consumer handover owns the pipeline until its
                        // seek + ownership transfer completes.
                        let (next, _) = resume.1.wait_timeout(gate, PULL_TIMEOUT).unwrap();
                        gate = next;
                        continue;
                    }
                    if !ended.load(Ordering::Acquire) {
                        break;
                    }
                    let (next, _) = resume.1.wait_timeout(gate, PULL_TIMEOUT).unwrap();
                    gate = next;
                }
                // Leaving the park without a handover means the seek revived
                // US: we own the state again. A claimed handover is finished by
                // the provider (it stores `Producing` after the seek).
                if ReaderState::load(&reader_state) == ReaderState::Parked {
                    ReaderState::store(&reader_state, ReaderState::Producing);
                }
                drop(gate);
            }
            continue;
        };
        queue.pull_wait_us_total.fetch_add(
            pull_t0.elapsed().as_micros() as u64,
            Ordering::Relaxed,
        );
        // A seek landed while this sample was in flight: it belongs to the
        // superseded position, so dropping it is correct. Without this the
        // frame would be stamped with the NEW epoch and accepted as current
        // despite showing pre-seek pixels.
        if queue.segment_epoch.load(Ordering::Acquire) != epoch_before_pull {
            continue;
        }
        {
                let buffer = match sample.buffer() {
                    Some(buffer) => buffer,
                    None => continue,
                };
                let caps = match sample.caps() {
                    Some(caps) => caps,
                    None => continue,
                };
                let info = match VideoInfo::from_caps(caps) {
                    Ok(info) => info,
                    Err(_) => continue,
                };
                let negotiated_format = caps
                    .structure(0)
                    .and_then(|s| s.get::<&str>("format").ok())
                    .unwrap_or("");
                let expected_format = match queue.pixel_format {
                    StreamPixelFormat::Rgba8 => "RGBA",
                    StreamPixelFormat::Rgba16 => "RGBA64_LE",
                };
                if negotiated_format != expected_format {
                    // The capsfilter requests the window's format; anything
                    // else is a negotiation failure, reported rather than
                    // mis-copied (an 8-bit buffer must never be read as 16-bit
                    // or vice versa). Compared by caps string because the
                    // binding's Rgba64Le variant is version-feature gated.
                    *error.lock().unwrap() =
                        format!("unexpected format: {negotiated_format}");
                    dead.store(true, Ordering::Release);
                    queue.shutdown();
                    return;
                }

                // D2: stamp each frame with the window's current seek epoch.
                // `reset_for_seek` advances that counter and drains the queue,
                // so a seek to the SAME position still invalidates pre-seek
                // frames. Inferring the epoch from a changed `segment.start`
                // failed exactly there (the segment does not change), and the
                // reader kept tagging new frames with the stale epoch, so
                // `take_for` rejected all of them.
                let frame_segment_epoch = queue.segment_epoch.load(Ordering::Acquire);

                let source_ms = match (sample.segment(), buffer.pts()) {
                    (Some(segment), Some(pts))
                        if segment.format() == gstreamer::Format::Time =>
                    {
                        // Real gst_segment_to_stream_time: this handles segment
                        // start/time after a seek and the playback rate; no
                        // separate origin is subtracted (STREAM_START is only
                        // a stream id, not a timestamp).
                        let stream_time = segment.to_stream_time(pts);
                        (stream_time.value() as f64) / 1_000_000.0
                    }
                    _ => {
                        let mut next = queue.next_synthetic_ms.lock().unwrap();
                        let value = *next;
                        *next += 1000.0 / 30.0;
                        value
                    }
                };

                if let Some(previous) = previous_source_ms {
                    // D1: both sides are milliseconds, so the interval is
                    // milliseconds. The old `* 1000` stored microseconds in a
                    // field named `_ms`, which drove the selection tolerance
                    // straight to its two-frame cap and let a not-yet-due
                    // future frame be served as "current".
                    if let Some(interval) = observed_interval_ms(previous, source_ms) {
                        counters
                            .observed_interval_ms
                            .fetch_max(interval, Ordering::Relaxed);
                    }
                }
                previous_source_ms = Some(source_ms);

                let w = info.width() as usize;
                let h = info.height() as usize;
                let row_bytes = w * queue.pixel_format.bytes_per_pixel();
                let stride = info
                    .stride()
                    .first()
                    .copied()
                    .unwrap_or(row_bytes as i32)
                    .max(0) as usize;
                if !reported_negotiation {
                    reported_negotiation = true;
                    let owner = consumer.lock().unwrap().clone();
                    tracing::info!(
                        target: "ner_decoder",
                        consumer = owner.as_str(),
                        requested_w = requested.0,
                        requested_h = requested.1,
                        negotiated_w = w,
                        negotiated_h = h,
                        stride,
                        format = ?info.format(),
                        "GStreamer preview output caps (negotiated)"
                    );
                }
                let expected = row_bytes
                    .checked_mul(h)
                    .unwrap_or(0);
                let map = match buffer.map_readable() {
                    Ok(map) => map,
                    Err(_) => continue,
                };
                let copy_t0 = Instant::now();
                let mut data = queue.take_buffer();
                if data.len() != expected {
                    // Allocation failure or a malformed buffer: mark the
                    // window dead instead of aborting the process. The
                    // reason is recorded so a dead window is diagnosable.
                    *error.lock().unwrap() = format!(
                        "window buffer {} bytes, expected {expected}",
                        data.len()
                    );
                    dead.store(true, Ordering::Release);
                    queue.shutdown();
                    return;
                }
                let bytes = map.as_slice();
                for row in 0..h {
                    let src = row * stride;
                    let dst = row * row_bytes;
                    if src + row_bytes <= bytes.len() {
                        data[dst..dst + row_bytes]
                            .copy_from_slice(&bytes[src..src + row_bytes]);
                    } else {
                        data[dst..dst + row_bytes].fill(0);
                    }
                }
                drop(map);
                queue.copy_us_total.fetch_add(
                    copy_t0.elapsed().as_micros() as u64,
                    Ordering::Relaxed,
                );
                queue.timed_frames.fetch_add(1, Ordering::Relaxed);

                let frame = VideoFrame {
                    width: w as u32,
                    height: h as u32,
                    data,
                    pts_ms: source_ms,
                    synthetic: false,
                };
                let envelope = GstFrameEnvelope {
                    frame,
                    consumer: consumer.lock().unwrap().clone(),
                    window_epoch: window_epoch.load(Ordering::Acquire),
                    segment_epoch: frame_segment_epoch,
                    source_ms,
                };
            if !queue.push_tracked(envelope, Some(&reader_state)) {
                break;
            }
            // MEASUREMENT ONLY. This stamp marks the frame crossing the
            // decode → bounded-window-queue boundary after the stride-aware
            // RGBA copy. It is NOT a hardware decode-completion timestamp:
            // no appsink callback establishes that stronger guarantee.
            // PRA-09 Gate 1: keyed by this frame's own index (derived from
            // its source timestamp at the file fps) so eval joins consume
            // exactly one stamp per frame — never another frame's.
            if fps > 0.0 {
                let fi = (source_ms / 1000.0 * fps).round().max(0.0) as u64;
                ner_protocol::perf::note_decode_complete_for(
                    fi,
                    ner_protocol::perf::FrameSource::GstLive,
                );
            }
        }
    }
}

/// GStreamer implementation of `FrameProvider`.
pub struct GStreamerVideoProvider {
    path: PathBuf,
    /// Content-derived identity (R0-B2 source scope); memo keys include it
    /// so identical content at different paths agrees and an in-place edit
    /// anywhere in the file cannot reuse stale frames.
    source_identity: Mutex<crate::media_identity::SourceIdentity>,
    width: u32,
    height: u32,
    duration_ms: f64,
    fps: f64,
    last_pts_ms: f64,
    /// Source colour metadata captured at probe time plus the measured
    /// GStreamer conversion record (EO08 increment 2b). GStreamer's output
    /// caps carry no colour tags, so the metadata comes from the same ffprobe
    /// header query the FFmpeg providers use.
    color: DecodedColorMetadata,
    /// Bit depth of the probed source. The GStreamer pipeline forces 8-bit
    /// `RGBA` caps, so only sources at or below 8 bits are qualified for the
    /// precision-aware path; deeper sources are rejected instead of being
    /// silently down-converted.
    source_bit_depth: u8,
    source_alpha: ner_color::frame::AlphaMode,
    /// Probe `codec_name` captured at open (same ffprobe header query as
    /// `source_bit_depth`). Feeds the codec-aware window cap in
    /// `reposition`; empty when the probe reported none.
    source_codec: String,
    decode_config: Mutex<PreviewDecodeConfig>,
    /// Still-path-only decode geometry, installed by the still wrapper via
    /// `set_still_decode_config`. Separate from `decode_config` so a still's
    /// Full-edge raster never renegotiates the live stream (WP2.2).
    still_decode_config: Mutex<Option<PreviewDecodeConfig>>,
    /// The ONE dedicated still-acquisition window (WP2.1). Deliberately NOT
    /// part of `windows`: still acquisition owns this session outright and
    /// must never consume, recycle or reposition a live playback window.
    /// Bounded by construction — exactly one window per provider, reused
    /// across stills and closed on provider drop.
    still_window: Mutex<Option<Arc<GstWindow>>>,
    /// Still-only frame memo (separate from the live `memo`): repeated still
    /// acquisition at the same source time is served from here, never from
    /// live-peek retention, so stills cannot pollute live playback state and
    /// vice versa. Keyed by frame index; cleared when the still geometry
    /// changes. Byte-bounded by `MEMO_BYTE_BUDGET`.
    still_memo: Mutex<HashMap<(crate::media_identity::MediaContentId, i64), VideoFrame>>,
    still_memo_bytes: AtomicUsize,
    /// Byte accounting for `still_memo` (Increment 2D). Same `DecoderMemo`
    /// category as the live memo: both are provider-owned memoized decoded
    /// frames evicted by their owner, and the entries are disjoint (separate
    /// maps, deep clones), so the two instances sum without double counting.
    /// Previously the still memo was NOT accounted at all.
    still_memo_accounting: std::sync::Arc<ner_protocol::resource_pressure::SubsystemAccounting>,
    /// Slots reserved by in-flight two-phase window builds (WP2.3): a build
    /// that released the windows lock still counts against `MAX_WINDOWS`
    /// until it publishes or abandons its reservation.
    windows_reserved: AtomicUsize,
    /// Source-time loop range revealed by the shell. Frames inside it may be
    /// retained from the peek path so a wrap is served from memory instead of
    /// a backward seek. `None` = no loop armed.
    loop_range_ms: Mutex<Option<(f64, f64)>>,
    windows: Mutex<Vec<Arc<GstWindow>>>,
    pending_seek: Mutex<HashMap<String, f64>>,
    cancel_flag: Mutex<Option<Weak<AtomicBool>>>,
    memo: Mutex<HashMap<(crate::media_identity::MediaContentId, i64), VideoFrame>>,
    memo_bytes: AtomicUsize,
    memo_accounting: ner_protocol::resource_pressure::SubsystemAccounting,
    next_epoch: AtomicU64,
    capacity_deferrals: AtomicU64,
    recycled_windows: AtomicU64,
    /// Windows handed to a new consumer by the parked-reader handover.
    reassigned_windows: AtomicU64,
    try_hits: AtomicU64,
    try_misses: AtomicU64,
    last_miss_reason: Mutex<String>,
    frame_index: AtomicU64,
    live_tick: AtomicU64,
    restarts: AtomicU64,
    /// Last source time this provider was asked for (any consumer): the
    /// baseline for detecting a replay jump (measurement-free heuristic).
    last_peek_ms: Mutex<f64>,    /// Sticky: a replay jump was observed, so served frames are retained in
    /// the bounded memo even without an armed loop range.
    retain_repeats: AtomicBool,
}

impl GStreamerVideoProvider {
    pub fn open_blocking_with_timeout(path: &Path, timeout: Duration) -> Result<Self> {
        gstreamer_init()?;
        let info = crate::ffmpeg::probe_video_sync_with_timeout(path, timeout)?;
        let source_bit_depth = info.decode_info().bit_depth;
        let source_codec = info.decode_info().codec;
        let source_identity = crate::media_identity::SourceIdentity::open(path);
        Ok(Self {
            path: path.to_path_buf(),
            source_identity: Mutex::new(source_identity),
            width: info.width,
            height: info.height,
            duration_ms: info.duration_ms,
            fps: info.fps,
            last_pts_ms: info.last_pts_ms.unwrap_or(0.0),
            color: info.decoded_color(ConversionBackend::GStreamerConvert),
            source_bit_depth,
            source_alpha: crate::frame::source_rgba8_alpha(info.pixel_format.as_deref()),
            source_codec,
            decode_config: Mutex::new(crate::preview_decode_config()),
            still_decode_config: Mutex::new(None),
            still_window: Mutex::new(None),
            still_memo: Mutex::new(HashMap::new()),
            still_memo_bytes: AtomicUsize::new(0),
            still_memo_accounting: std::sync::Arc::new(
                ner_protocol::resource_pressure::SubsystemAccounting::new(
                    ner_protocol::resource_pressure::SubsystemMemory::DecoderMemo,
                ),
            ),
            windows_reserved: AtomicUsize::new(0),
            loop_range_ms: Mutex::new(None),
            windows: Mutex::new(Vec::new()),
            pending_seek: Mutex::new(HashMap::new()),
            cancel_flag: Mutex::new(None),
            memo: Mutex::new(HashMap::new()),
            memo_bytes: AtomicUsize::new(0),
            memo_accounting: ner_protocol::resource_pressure::SubsystemAccounting::new(
                ner_protocol::resource_pressure::SubsystemMemory::DecoderMemo,
            ),
            next_epoch: AtomicU64::new(1),
            capacity_deferrals: AtomicU64::new(0),
            recycled_windows: AtomicU64::new(0),
            reassigned_windows: AtomicU64::new(0),
            try_hits: AtomicU64::new(0),
            try_misses: AtomicU64::new(0),
            last_miss_reason: Mutex::new(String::new()),
            frame_index: AtomicU64::new(0),
            live_tick: AtomicU64::new(0),
            restarts: AtomicU64::new(0),
            last_peek_ms: Mutex::new(f64::NEG_INFINITY),
            retain_repeats: AtomicBool::new(false),
        })
    }

    fn frame_duration_ms(&self) -> f64 {
        if self.fps > 0.0 {
            1000.0 / self.fps
        } else {
            1000.0 / 30.0
        }
    }

    fn preview_dims(&self) -> (u32, u32) {
        preview_stream_dimensions_with(self.width, self.height, self.decode_config())
    }

    /// Caps format for windows opened by this provider: 8-bit transport for
    /// ≤8-bit sources (unchanged), integer 16-bit for deeper ones so source
    /// precision is never silently down-converted. The reader VALIDATES the
    /// negotiated format against this expectation.
    fn preview_format(&self) -> StreamPixelFormat {
        if self.source_bit_depth <= 8 {
            StreamPixelFormat::Rgba8
        } else {
            StreamPixelFormat::Rgba16
        }
    }

    /// Geometry for the dedicated still window: the still-scoped config when
    /// the still wrapper installed one, else the provider's current live
    /// config (a still with no explicit geometry request).
    fn preview_dims_still(&self) -> (u32, u32) {
        let config = self
            .still_decode_config
            .lock()
            .unwrap()
            .unwrap_or_else(|| self.decode_config());
        preview_stream_dimensions_with(self.width, self.height, config)
    }

    /// Current content identity, refreshing and clearing the memos when the
    /// file changed since the last observation (R0-B2 source scope).
    fn current_source_identity(&self) -> crate::media_identity::MediaContentId {
        let mut identity = self
            .source_identity
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if identity.refresh(&self.path) {
            self.clear_memo();
            self.clear_still_memo();
        }
        identity.id
    }

    fn memo_key(&self, time_ms: f64) -> (crate::media_identity::MediaContentId, i64) {
        (self.current_source_identity(), self.frame_index_ms(time_ms))
    }

    fn still_memo_get(&self, time_ms: f64) -> Option<VideoFrame> {
        let key = self.memo_key(time_ms);
        self.still_memo.lock().unwrap().get(&key).cloned()
    }

    /// Bytes retained by the still memo: the ACTUAL allocation
    /// (`data.capacity()`) of every stored entry.
    fn still_memo_retained_bytes(&self) -> usize {
        self.still_memo
            .lock()
            .unwrap()
            .values()
            .map(|f| f.data.capacity())
            .sum()
    }

    fn still_memoize(&self, time_ms: f64, frame: &VideoFrame) {
        let key = self.memo_key(time_ms);
        // Build the stored representation ONCE: its allocation (not the
        // caller's len) is what the budget and the accounting describe.
        let stored = frame.clone();
        let bytes = stored.data.capacity();
        if self.still_memo_bytes.load(Ordering::Relaxed) + bytes > MEMO_BYTE_BUDGET {
            return;
        }
        // Cache retention must not reclaim globally from a decode path.
        if matches!(check_memory_budget_no_reclaim(bytes as u64), MemoryBudgetCheck::OverBudget { .. }) {
            return;
        }
        let mut map = self.still_memo.lock().unwrap();
        if map.contains_key(&key) {
            // Existing entry wins; the prepared clone is dropped unaccounted.
            return;
        }
        map.insert(key, stored);
        let total = self.still_memo_bytes.fetch_add(bytes, Ordering::Relaxed) + bytes;
        self.still_memo_accounting.set(total as u64);
    }

    fn clear_still_memo(&self) {
        self.still_memo.lock().unwrap().clear();
        self.still_memo_bytes.store(0, Ordering::Relaxed);
        // Invalidation (source identity change, still geometry change)
        // must release the accounting with the frames.
        self.still_memo_accounting.set(0);
    }

    fn frame_index_ms(&self, time_ms: f64) -> i64 {
        if self.fps > 0.0 {
            (time_ms * self.fps / 1000.0).round() as i64
        } else {
            time_ms.round() as i64
        }
    }

    // Distinct requests must not alias a rounded nominal frame index.
    fn live_memo_key(&self, time_ms: f64) -> (crate::media_identity::MediaContentId, i64) {
        (self.current_source_identity(), time_ms.to_bits() as i64)
    }

    fn memo_get(&self, time_ms: f64) -> Option<VideoFrame> {
        if !time_ms.is_finite() {
            return None;
        }
        let key = self.live_memo_key(time_ms);
        self.memo.lock().unwrap().get(&key).cloned()
    }

    /// Drop retained frames. The memo never evicts on its own, so a changed
    /// loop range returns the budget it needs for the new span; a previous
    /// range must not crowd it out permanently.
    fn clear_memo(&self) {
        let mut map = self.memo.lock().unwrap();
        map.clear();
        self.memo_bytes.store(0, Ordering::Relaxed);
        self.memo_accounting.set(0);
    }

    /// True when a peek-served frame at `time_ms` belongs to the armed loop
    /// and is therefore guaranteed to be requested again after the wrap.
    /// True when a peek-served frame should be retained in the bounded memo.
    ///
    /// Retention used to require an armed loop range because only a loop
    /// guaranteed the frame would be requested again. A backward jump is the
    /// same guarantee for ordinary playback: the source range is being
    /// replayed (clip replay, loop wrap, scrub back), so retaining what fits
    /// the existing byte budget turns those requests into memo hits instead of
    /// pipeline rebuilds. Monotonic playback keeps the old behaviour (no
    /// retention), so the copy cost is not paid where reuse cannot happen.
    fn peek_should_memoize(&self, time_ms: f64) -> bool {
        let previous = {
            let mut slot = self.last_peek_ms.lock().unwrap();
            let previous = *slot;
            *slot = time_ms;
            previous
        };
        if is_replay_jump(previous, time_ms) {
            self.retain_repeats.store(true, Ordering::Relaxed);
        }
        in_loop_range(*self.loop_range_ms.lock().unwrap(), time_ms)
            || self.retain_repeats.load(Ordering::Relaxed)
    }

    /// Retain `frame` for `time_ms` if the bounded memo has room.
    ///
    /// Takes a reference and clones only AFTER the admission checks: the old
    /// by-value signature forced every caller to copy the RGBA payload even
    /// when the frame could never be admitted.
    fn memoize(&self, time_ms: f64, frame: &VideoFrame) {
        // Live peeks may return a late fallback. Keep only timestamp-matched
        // frames in the exact memo; other frames can still be served live.
        if !time_ms.is_finite() || !frame.pts_ms.is_finite()
            || (frame.pts_ms - time_ms).abs() > 0.5 || frame.synthetic
        {
            return;
        }
        let key = self.live_memo_key(time_ms);
        let bytes = frame.data.len();
        let mut map = self.memo.lock().unwrap();
        if map.contains_key(&key) {
            return;
        }
        if self.memo_bytes.load(Ordering::Relaxed) + bytes > MEMO_BYTE_BUDGET {
            return;
        }
        if matches!(check_memory_budget_no_reclaim(bytes as u64), MemoryBudgetCheck::OverBudget { .. }) {
            return;
        }
        map.insert(key, frame.clone());
        let total = self.memo_bytes.fetch_add(bytes, Ordering::Relaxed) + bytes;
        self.memo_accounting.set(total as u64);
    }

    fn cancel_requested(&self) -> bool {
        self.cancel_flag
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|weak| weak.upgrade())
            .is_some_and(|flag| flag.load(Ordering::Acquire))
    }

    /// The window this consumer may use, plus the access lease it was issued
    /// under. A handover bumps the lease, so a handle obtained before it can
    /// no longer serve or mutate the queue.
    fn window_for(&self, consumer: &str) -> Option<(Arc<GstWindow>, u64)> {
        let windows = self.windows.lock().unwrap();
        let owned_exists = !consumer.is_empty()
            && windows
                .iter()
                .any(|window| *window.consumer.lock().unwrap() == consumer);
        windows
            .iter()
            .filter(|window| {
                !owned_exists || *window.consumer.lock().unwrap() == consumer
            })
            .find(|window| !window.dead.load(Ordering::Acquire))
            .map(|window| {
                (
                    Arc::clone(window),
                    window.queue.access_lease.load(Ordering::Acquire),
                )
            })
    }

    fn reposition(&self, consumer: &str, target_ms: f64) -> Result<()> {
        let target_ms = target_ms.max(0.0);
        let (width, height) = self.preview_dims();
        let window_limit = crate::streaming::types::adaptive_live_stream_limit(
            width,
            height,
            self.source_bit_depth,
            crate::video_provider::cpu_decode_threads(),
            None,
            ner_protocol::resource_pressure::current_pressure_tier(),
        )
        // Codec term (Phase 4.2): heavy software-decode codecs (AV1/VP9, from
        // the existing probe codec captured at open) hold one window.
        .min(crate::streaming::types::codec_window_cap(
            &self.source_codec,
        ));
        // Measurement only: per-rebuild cost attribution. `close_us` is the
        // teardown of a recycled window, `build_us` the new pipeline's
        // construction/startup; both are reported with the prior window state
        // so a rebuild is never inferred from producer age alone.
        let mut close_us: u64 = 0;
        let mut prior_ended = false;
        let mut prior_dead = false;
        let mut prior_insufficient = false;
        let mut victim_index: Option<usize> = None;

        let mut windows = self.windows.lock().unwrap();
        let owned = windows
            .iter()
            .position(|window| *window.consumer.lock().unwrap() == consumer);
        // Playback_EXP seeks the existing pipeline. Recreating it on every
        // reposition was the source of the multi-hundred-millisecond stalls.
        if let Some(index) = owned {
            let window = Arc::clone(&windows[index]);
            let insufficient = window.output_is_insufficient((width, height));
            let ended = window.ended.load(Ordering::Acquire);
            // An ENDED window is no longer rebuilt: its reader parks at EOS
            // and a flushing seek on the same pipeline revives it (the seek
            // clears `ended` under the revive gate). Only a dead pipeline or
            // one negotiated below the requested size needs a new one.
            let must_rebuild = window.dead.load(Ordering::Acquire) || insufficient;
            if !must_rebuild {
                drop(windows);
                window.touch_last_served();
                let epoch = self.next_epoch.fetch_add(1, Ordering::Relaxed);
                window.seek(target_ms, epoch)?;
                self.restarts.fetch_add(1, Ordering::Relaxed);
                if ended {
                    tracing::info!(
                        target: "ner_decoder",
                        consumer = consumer,
                        target_ms = target_ms,
                        "window.resumed-after-eos",
                    );
                }
                return Ok(());
            }
            prior_ended = ended;
            prior_dead = window.dead.load(Ordering::Acquire);
            prior_insufficient = insufficient;
            // D5: EOS ends the reader thread, so an in-place seek cannot
            // resume frame delivery. Replace the session instead of seeking a
            // pipeline that will never produce another frame.
            if insufficient {
                tracing::info!(
                    target: "ner_decoder",
                    consumer = consumer,
                    from_w = window.width,
                    from_h = window.height,
                    to_w = width,
                    to_h = height,
                    "decoder negotiated output insufficient for the requested size; rebuilding"
                );
            }
            windows.remove(index);
            drop(windows);
            let close_t0 = Instant::now();
            window.close();
            close_us = close_us.saturating_add(close_t0.elapsed().as_micros() as u64);
            self.recycled_windows.fetch_add(1, Ordering::Relaxed);
            windows = self.windows.lock().unwrap();
        }
        let mut victim = None;
        // Capacity counts published windows PLUS in-flight two-phase builds
        // (WP2.3): a builder that released the lock still owns its slot.
        if windows.len() + self.windows_reserved.load(Ordering::Relaxed) < window_limit {
            // No victim needed; a new window will be appended.
        } else {
            // At capacity. An ended/dead window can never produce again, so it
            // is recycled ahead of a never-served one, and an IDLE served
            // window (consumer gone quiet past the eviction horizon) is
            // recycled ahead of deferring; only when every window is live,
            // served AND recently used is the request deferred (stealing a
            // working cursor would starve its consumer instead).
            let now_ms = now_unix_ms();
            let states: Vec<(bool, bool, u64, bool)> = windows
                .iter()
                .map(|window| {
                    (
                        window.ended.load(Ordering::Acquire),
                        window.dead.load(Ordering::Acquire),
                        window.queue.served_count.load(Ordering::Relaxed),
                        window.idle_for_eviction(now_ms),
                    )
                })
                .collect();
            match choose_window_victim(&states) {
                Some(index) => victim = Some(index),
                None => {
                    self.capacity_deferrals.fetch_add(1, Ordering::Relaxed);
                    return Err(anyhow!(
                        "decoder-cursor-capacity-exhausted: {window_limit} live source windows are open; request for {target_ms:.1} ms was DEFERRED"
                    ));
                }
            }
        }
        if let Some(index) = victim {
            victim_index = Some(index);
            let window = Arc::clone(&windows[index]);
            let ended = window.ended.load(Ordering::Acquire);
            let dead = window.dead.load(Ordering::Acquire);
            let insufficient = window.output_is_insufficient((width, height));
            // Consumer-changing handover. Only a reader PROVABLY parked at EOS
            // may change owner (CAS from `Parked`): a full queue means the
            // reader is blocked, and the previous consumer may still need those
            // frames. The queue must also be drained so no tail frame outlives
            // its owner. `windows` is held for the whole handover, so no
            // consumer can obtain this window concurrently, and the lease bump
            // invalidates handles obtained before it.
            if !dead
                && ended
                && window.queue.oldest_buffered_ms().is_none()
                && ReaderState::try_claim_handover(&window.reader_state)
            {
                let epoch = self.next_epoch.fetch_add(1, Ordering::Relaxed);
                *window.consumer.lock().unwrap() = consumer.to_string();
                window.queue.access_lease.fetch_add(1, Ordering::AcqRel);
                match window.seek(target_ms, epoch) {
                    Ok(()) => {
                        window.touch_last_served();
                        // The seek reset epoch, buffers and EOS; release the
                        // reader only after the pipeline is the new owner's.
                        {
                            let _gate = window.resume.0.lock().unwrap();
                            ReaderState::store(&window.reader_state, ReaderState::Producing);
                            window.resume.1.notify_all();
                        }
                        self.restarts.fetch_add(1, Ordering::Relaxed);
                        self.reassigned_windows.fetch_add(1, Ordering::Relaxed);
                        tracing::info!(
                            target: "ner_decoder",
                            consumer = consumer,
                            target_ms = target_ms,
                            prior_owner_ended = ended,
                            "window.reassigned",
                        );
                        return Ok(());
                    }
                    Err(error) => {
                        // Failed repositioning falls back to the proven rebuild
                        // path; the window is never left in limbo.
                        tracing::warn!(
                            target: "ner_decoder",
                            consumer = consumer,
                            error = %error,
                            "reassigned window seek failed; rebuilding",
                        );
                        ReaderState::store(&window.reader_state, ReaderState::Closing);
                        windows.remove(index);
                        drop(windows);
                        let close_t0 = Instant::now();
                        window.close();
                        close_us = close_us.saturating_add(close_t0.elapsed().as_micros() as u64);
                        self.recycled_windows.fetch_add(1, Ordering::Relaxed);
                        prior_ended = ended;
                        prior_dead = dead;
                        prior_insufficient = insufficient;
                        windows = self.windows.lock().unwrap();
                    }
                }
            } else {
                windows.remove(index);
                prior_ended = ended;
                prior_dead = dead;
                prior_insufficient = insufficient;
                drop(windows);
                let close_t0 = Instant::now();
                window.close();
                close_us = close_us.saturating_add(close_t0.elapsed().as_micros() as u64);
                self.recycled_windows.fetch_add(1, Ordering::Relaxed);
                windows = self.windows.lock().unwrap();
            }
        }

        // WP2.3 two-phase publish: reserve the slot under the lock, build
        // the pipeline WITHOUT holding it (construction waits on pipeline
        // state and must never block live peeks), then re-acquire, validate
        // capacity/ownership, and publish. A stale build whose slot or
        // consumer was claimed meanwhile is closed and dropped; the caller
        // re-evaluates on its next ensure.
        self.windows_reserved.fetch_add(1, Ordering::Relaxed);
        drop(windows);
        let epoch = self.next_epoch.fetch_add(1, Ordering::Relaxed);
        let build_t0 = Instant::now();
        let built = build_window(
            &self.path,
            width,
            height,
            target_ms,
            consumer,
            epoch,
            self.fps,
            self.preview_format(),
            false,
            None,
            None,
        );
        let build_us = build_t0.elapsed().as_micros() as u64;
        let window = match built {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.windows_reserved.fetch_sub(1, Ordering::Relaxed);
                return Err(e);
            }
        };
        self.restarts.fetch_add(1, Ordering::Relaxed);
        let mut windows = self.windows.lock().unwrap();
        self.windows_reserved.fetch_sub(1, Ordering::Relaxed);
        let consumer_has_window = windows.iter().any(|w| {
            *w.consumer.lock().unwrap() == consumer && !w.dead.load(Ordering::Acquire)
        });
        if windows.len() >= window_limit || consumer_has_window {
            drop(windows);
            window.close();
            tracing::info!(
                target: "ner_decoder",
                consumer = consumer,
                target_ms = target_ms,
                "window.build-superseded (slot claimed during build; rebuilt window discarded)",
            );
            return Ok(());
        }
        windows.push(window);
        tracing::info!(
            target: "ner_decoder",
            consumer = consumer,
            target_ms = target_ms,
            prior_ended = prior_ended,
            prior_dead = prior_dead,
            prior_insufficient = prior_insufficient,
            victim = ?victim_index,
            close_us = close_us,
            build_us = build_us,
            "window.rebuild",
        );
        Ok(())
    }

    fn ensure_window(&self, consumer: &str, target_ms: f64) -> Result<()> {
        let fd = self.frame_duration_ms();
        let requested = self.preview_dims();
        if let Some((window, _)) = self.window_for(consumer) {
            if !window.dead.load(Ordering::Acquire)
                // A window that covers the target but decodes far below the
                // requested geometry is NOT good enough: serving it would
                // upscale a stale frame for the rest of the session.
                && !window.output_is_insufficient(requested)
                // An ended window with an empty queue can never produce
                // again; `covers` alone would keep it (empty is not
                // overshoot) and the request would starve until the target
                // moved backwards.
                && window_covers_request(
                    window.ended.load(Ordering::Acquire),
                    window.queue.oldest_buffered_ms().is_none(),
                    window
                        .queue
                        .covers(target_ms, fd, *window.first_ms.lock().unwrap()),
                )
            {
                window.touch_last_served();
                return Ok(());
            }
            // Observability for the cold-start positioning defect: the window
            // exists but cannot serve the target. When the buffer is entirely
            // AHEAD of the request the decoder has raced past it, so record
            // the overshoot before the reposition below.
            if let Some(oldest) = window.queue.oldest_buffered_ms() {
                if oldest > target_ms + fd * 1.5 {
                    tracing::debug!(
                        target: "ner_decoder",
                        consumer = consumer,
                        target_ms = target_ms,
                        oldest_buffered_ms = oldest,
                        "decoder window is AHEAD of the requested position; repositioning",
                    );
                }
            }
        }
        // Coalescing: the newest target replaces any older pending seek.
        self.pending_seek
            .lock()
            .unwrap()
            .insert(consumer.to_string(), target_ms);
        let target = self
            .pending_seek
            .lock()
            .unwrap()
            .remove(consumer)
            .unwrap_or(target_ms);
        self.reposition(consumer, target)
    }
}

/// Consumer label owned by the dedicated still window. It never enters the
/// live `windows` pool, so live window selection can never observe it.
const STILL_CONSUMER: &str = "__still__";

impl GStreamerVideoProvider {
    /// Canonical acquisition with an explicit cancellation token.
    ///
    /// `<= 8-bit` keeps the existing RGBA8 transport. `> 8-bit` decodes through
    /// the dedicated still window with the caller's token, so a superseded
    /// still stops instead of decoding to its timeout.
    fn canonical_frame_with_cancel(
        &self,
        time_ms: f64,
        cancel: Arc<AtomicBool>,
    ) -> Result<ner_color::frame::CanonicalFrame> {
        if self.source_bit_depth <= 8 {
            let frame = self.get_frame(time_ms)?;
            if frame.synthetic {
                anyhow::bail!("synthetic decoder frame cannot enter precision-aware renderer");
            }
            return crate::frame::video_frame_to_canonical_with_alpha(
                &frame,
                &self.decoded_color(),
                self.source_alpha,
            )
            .map_err(Into::into);
        }
        // >8-bit: the dedicated still window owns acquisition (never the live
        // pointer), and the caller is the bounded still executor.
        const STILL_CANONICAL_TIMEOUT: Duration = Duration::from_secs(5);
        let frame = self.decode_still_for(
            STILL_CONSUMER,
            time_ms,
            cancel,
            Arc::new(crate::DecodeTimeline::default()),
            STILL_CANONICAL_TIMEOUT,
        )?;
        crate::frame::video_frame_into_canonical_rgba16_with_color(
            frame,
            &self.decoded_color(),
        )
        .map_err(Into::into)
    }

    /// Return the dedicated still window positioned to cover `target_ms`,
    /// seeking in place when it merely needs repositioning and (re)building
    /// only when absent, dead, or negotiated below the still geometry.
    ///
    /// Two-phase (WP2.3): the still-window slot is inspected under its lock,
    /// expensive close/build work happens outside any lock, and the result
    /// is published under the lock. Still acquisition is serialized by the
    /// single still-executor worker, so publication cannot race a second
    /// builder; the slot check on publish keeps that invariant explicit.
    fn ensure_still_window(
        &self,
        target_ms: f64,
        force_reposition: bool,
        timeline: &crate::DecodeTimeline,
        cancel: &AtomicBool,
    ) -> Result<(Arc<GstWindow>, u64)> {
        check_still_cancel(Some(cancel))?;
        let (width, height) = self.preview_dims_still();
        let fd = self.frame_duration_ms();
        let existing = self.still_window.lock().unwrap().clone();
        if let Some(window) = existing.clone() {
            let lease = window.queue.access_lease.load(Ordering::Acquire);
            if !window.dead.load(Ordering::Acquire)
                && !window.output_is_insufficient((width, height))
            {
                let covers = window_covers_request(
                    window.ended.load(Ordering::Acquire),
                    window.queue.oldest_buffered_ms().is_none(),
                    window
                        .queue
                        .covers(target_ms, fd, *window.first_ms.lock().unwrap()),
                );
                if covers && !force_reposition {
                    check_still_cancel(Some(cancel))?;
                    timeline.mark("window_reuse", || None);
                    window.touch_last_served();
                    return Ok((window.clone(), lease));
                }
                // In-place seek: same pipeline, new epoch. `seek` resets the
                // queue/held frame and revives an EOS-parked reader.
                let epoch = self.next_epoch.fetch_add(1, Ordering::Relaxed);
                timeline.mark("seek_begin", || None);
                let seek = window.seek(target_ms, epoch);
                timeline.mark("seek_end", || seek.as_ref().err().map(|e| format!("{e:#}")));
                match seek {
                    Ok(()) => {
                        check_still_cancel(Some(cancel))?;
                        let lease = window.queue.access_lease.load(Ordering::Acquire);
                        return Ok((window, lease));
                    }
                    Err(error) => {
                        // A window whose pipeline can no longer seek (preroll
                        // timeout, allocation failure, error state) will fail
                        // every later seek too. Retire it once and rebuild
                        // below; the rebuild itself is the single bounded
                        // retry, and its failure is propagated.
                        let pipeline_error = window.error.lock().unwrap().clone();
                        if !cancel.load(Ordering::Acquire) {
                            timeline.mark("seek_failed_rebuild", || Some(format!("{error:#}; {pipeline_error}")));
                            tracing::warn!(
                                target: "ner_decoder",
                                target_ms = target_ms,
                                error = %error,
                                pipeline_error = %pipeline_error,
                                "still window seek failed; retiring it and rebuilding once",
                            );
                        }
                        let taken = {
                            let mut slot = self.still_window.lock().unwrap();
                            if slot.as_ref().is_some_and(|w| Arc::ptr_eq(w, &window)) {
                                slot.take()
                            } else {
                                None
                            }
                        };
                        if taken.is_some() {
                            window.close();
                        }
                        check_still_cancel(Some(cancel))?;
                    }
                }
            }
            // Dead or insufficient geometry: retire it outside the lock.
            timeline.mark("window_retire_begin", || None);
            let taken = {
                let mut slot = self.still_window.lock().unwrap();
                if slot.as_ref().is_some_and(|w| Arc::ptr_eq(w, &window)) {
                    slot.take()
                } else {
                    None
                }
            };
            if taken.is_some() {
                window.close();
            }
            timeline.mark("window_retire_end", || None);
        }
        let epoch = self.next_epoch.fetch_add(1, Ordering::Relaxed);
        check_still_cancel(Some(cancel))?;
        timeline.mark("window_build_begin", || None);
        let built = build_window(
            &self.path,
            width,
            height,
            target_ms,
            STILL_CONSUMER,
            epoch,
            self.fps,
            self.preview_format(),
            true,
            Some(timeline),
            Some(cancel),
        );
        timeline.mark("window_build_end", || built.as_ref().err().map(|e| format!("{e:#}")));
        let window = Arc::new(built?);
        if cancel.load(Ordering::Acquire) {
            window.close();
            return Err(crate::preview_cancel_error());
        }
        let lease = window.queue.access_lease.load(Ordering::Acquire);
        let mut slot = self.still_window.lock().unwrap();
        if slot.is_none() {
            *slot = Some(Arc::clone(&window));
            Ok((window, lease))
        } else {
            // Another builder published first (defensive; the still executor
            // serializes builders). Ours is closed and the published window
            // is repositioned on the next poll iteration via force.
            drop(slot);
            window.close();
            let published = self.still_window.lock().unwrap().clone()
                .ok_or_else(|| anyhow!("GStreamer still window unavailable"))?;
            let published_lease = published.queue.access_lease.load(Ordering::Acquire);
            Ok((published, published_lease))
        }
    }
}

impl FrameProvider for GStreamerVideoProvider {
    fn dimensions(&self) -> (u32, u32) {
        // Source/display geometry, never preview caps — export validation,
        // mask tracking and transform sampling all depend on this.
        (self.width, self.height)
    }

    fn set_decode_config(&self, config: PreviewDecodeConfig) {
        // Matches the existing FFmpeg contract: the pipelines read this under
        // a mutex, and already-open pipelines keep their negotiated caps until
        // the next spawn. The memo is different: its identity includes the
        // output size, so frames decoded for the old preview geometry must
        // never be served for the new one.
        let changed = {
            let mut slot = self.decode_config.lock().unwrap();
            if *slot == config {
                false
            } else {
                *slot = config;
                true
            }
        };
        if changed {
            self.clear_memo();
        }
    }

    fn decode_config(&self) -> PreviewDecodeConfig {
        *self.decode_config.lock().unwrap()
    }

    fn set_loop_range(&self, range: Option<(f64, f64)>) {
        let changed = {
            let mut slot = self.loop_range_ms.lock().unwrap();
            if *slot == range {
                false
            } else {
                *slot = range;
                true
            }
        };
        if changed {
            // A different loop (or none) reuses the same budget; drop the old
            // span so the new one can be admitted.
            self.clear_memo();
        }
    }

    fn duration_ms(&self) -> f64 {
        self.duration_ms
    }

    fn fps(&self) -> f64 {
        self.fps
    }

    fn rgba8_alpha_mode(&self) -> ner_color::frame::AlphaMode { self.source_alpha }

    fn decoded_color(&self) -> DecodedColorMetadata {
        self.color.clone()
    }

    /// GStreamer forces 8-bit `RGBA` output caps, so an 8-bit source is
    /// delivered at its native precision and is qualified. A deeper source
    /// would be down-converted by the caps negotiation and is therefore not
    /// qualified (`None` → explicit rejection by FP16 execution).
    fn canonical_source_bits(&self) -> Option<u8> {
        // What this provider can DELIVER: the windows request 8-bit RGBA for
        // ≤8-bit sources and integer 16-bit for deeper ones, so the delivered
        // container is at least the source depth up to 16 bits. The reader
        // validates the negotiated format; a mismatch kills the window rather
        // than mis-reporting precision.
        match self.source_bit_depth {
            0..=8 => Some(8),
            b if b <= 16 => Some(b),
            _ => None,
        }
    }

    fn get_canonical_frame(
        &self,
        time_ms: f64,
    ) -> Result<ner_color::frame::CanonicalFrame> {
        // Backwards-compatible entry point: no caller token, so the one-shot
        // still decode is uncancellable exactly as before.
        self.canonical_frame_with_cancel(time_ms, Arc::new(AtomicBool::new(false)))
    }

    fn get_canonical_frame_cancellable(
        &self,
        time_ms: f64,
        cancel: Arc<AtomicBool>,
    ) -> Result<ner_color::frame::CanonicalFrame> {
        self.canonical_frame_with_cancel(time_ms, cancel)
    }

    fn get_frame(&self, time_ms: f64) -> Result<VideoFrame> {
        if self.cancel_requested() {
            return Err(crate::preview_cancel_error());
        }
        if let Some(frame) = self.memo_get(time_ms) {
            return Ok(frame);
        }
        self.ensure_window("", time_ms)?;
        let (window, lease) = self
            .window_for("")
            .ok_or_else(|| anyhow!("no GStreamer window available"))?;
        let fd = self.frame_duration_ms();
        let deadline = Instant::now() + STREAM_READ_TIMEOUT;
        loop {
            if self.cancel_requested() {
                return Err(crate::preview_cancel_error());
            }
            if window.dead.load(Ordering::Acquire) {
                return Err(anyhow!(window.error.lock().unwrap().clone()));
            }
            if let Some(frame) = window
                .queue
                .take_for_leased("", window.epoch.load(Ordering::Acquire), time_ms, fd, false, lease)
            {
                window.touch_last_served();
                self.memoize(time_ms, &frame);
                return Ok(frame);
            }
            if Instant::now() >= deadline {
                return Err(anyhow!("GStreamer stream read timed out"));
            }
            if window.ended.load(Ordering::Acquire) {
                // EOS: no more frames will arrive; hold-last belongs to the
                // shell, so report honestly instead of fabricating pixels.
                return Err(anyhow!("GStreamer stream ended before target frame"));
            }
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn try_get_frame(&self, time_ms: f64) -> Option<VideoFrame> {
        self.try_get_frame_for("", time_ms)
    }

    fn try_get_frame_for(&self, consumer: &str, time_ms: f64) -> Option<VideoFrame> {
        if let Some(frame) = self.memo_get(time_ms) {
            // A memo hit is still USE of the consumer's window: without this
            // touch a memo-heavy consumer looks idle and its window becomes
            // evictable under an actively playing clip.
            if let Some((window, _)) = self.window_for(consumer) {
                window.touch_last_served();
            }
            self.try_hits.fetch_add(1, Ordering::Relaxed);
            return Some(frame);
        }
        let (window, lease) = match self.window_for(consumer) {
            Some(handle) => handle,
            None => {
                *self.last_miss_reason.lock().unwrap() = "no-window".to_string();
                self.try_misses.fetch_add(1, Ordering::Relaxed);
                return None;
            }
        };
        let frame = window.queue.take_for_leased(
            consumer,
            window.epoch.load(Ordering::Acquire),
            time_ms,
            self.frame_duration_ms(),
            true,
            lease,
        );
        let detail = window.queue.last_miss_detail.lock().unwrap().clone();
        if frame.is_none() && !detail.is_empty() {
            *self.last_miss_reason.lock().unwrap() = detail;
        }
        if let Some(frame) = &frame {
            window.touch_last_served();
            // Retain only timestamp-matched frames. Late fallbacks remain
            // usable for the live peek without entering the exact memo.
            if self.peek_should_memoize(time_ms) {
                self.memoize(time_ms, frame);
            }
            self.try_hits.fetch_add(1, Ordering::Relaxed);
        } else {
            if self.last_miss_reason.lock().unwrap().is_empty() {
                *self.last_miss_reason.lock().unwrap() = "buffer-empty".to_string();
            }
            self.try_misses.fetch_add(1, Ordering::Relaxed);
        }
        self.publish_diagnostics();
        frame
    }

    fn prime_for(&self, time_ms: f64) {
        let _ = self.ensure_window("", time_ms);
    }

    fn prime_for_consumer(&self, consumer: &str, time_ms: f64) {
        let key = self.live_memo_key(time_ms);
        if self.memo.lock().unwrap().contains_key(&key) {
            return;
        }
        if time_ms >= (self.duration_ms - self.frame_duration_ms() * 3.0).max(0.0) {
            // Dead tail: the existing still/fallback path owns this region.
            return;
        }
        if let Err(error) = self.ensure_window(consumer, time_ms) {
            eprintln!("GStreamer prime failed for {consumer} @ {time_ms:.1} ms: {error:#}");
        }
    }

    fn frame_context(&self) -> Option<u64> {
        Some(self.frame_index.load(Ordering::Relaxed))
    }

    fn note_frame_index(&self, frame_index: u64) {
        self.frame_index.store(frame_index, Ordering::Relaxed);
    }

    fn note_live_tick(&self, tick: u64) {
        self.live_tick.store(tick, Ordering::Relaxed);
    }

    fn set_cancel_flag(&self, cancel: Option<Arc<AtomicBool>>) {
        *self.cancel_flag.lock().unwrap() = cancel.map(|flag| Arc::downgrade(&flag));
    }

    fn stall_summary(&self) -> Option<DecodeStallSummary> {
        Some(DecodeStallSummary {
            respawns: self.restarts.load(Ordering::Relaxed),
            ..Default::default()
        })
    }

    fn stream_diagnostics(&self) -> Option<StreamDiagnostics> {
        let windows = self.windows.lock().unwrap();
        let mut depth = 0usize;
        let mut capacity = 0usize;
        let mut high = 0usize;
        let mut pushed = 0u64;
        let mut consumed = 0u64;
        let mut last_produced = None;
        let mut last_produced_at = None;
        let mut last_consumed: Option<i64> = None;
        let mut last_consumed_at: Option<Instant> = None;
        let mut parked_windows = 0usize;
        let mut blocked_windows = 0usize;
        let mut pull_wait_us_total = 0u64;
        let mut copy_us_total = 0u64;
        let mut timed_frames = 0u64;
        for window in windows.iter() {
            if let Some(diag) = &window.queue.held_clone_diag {
                diag.report(window.queue.created_at.elapsed());
            }
            match ReaderState::load(&window.reader_state) {
                ReaderState::Parked => parked_windows += 1,
                ReaderState::Blocked => blocked_windows += 1,
                _ => {}
            }
            depth += window.queue.buf.lock().unwrap().len();
            capacity += QUEUE_CAPACITY;
            high = high.max(window.queue.high_watermark.load(Ordering::Relaxed));
            pushed += window.queue.produced.load(Ordering::Relaxed);
            let served = window.queue.served_count.load(Ordering::Relaxed);
            consumed += served;
            pull_wait_us_total += window.queue.pull_wait_us_total.load(Ordering::Relaxed);
            copy_us_total += window.queue.copy_us_total.load(Ordering::Relaxed);
            timed_frames += window.queue.timed_frames.load(Ordering::Relaxed);
            if let Some(value) = *window.queue.last_produced_ms.lock().unwrap() {
                last_produced = Some(value);
            }
            if let Some(value) = *window.queue.last_produced_at.lock().unwrap() {
                last_produced_at = Some(value);
            }
            if served > 0 {
                last_consumed = Some(*window.queue.last_served_ms.lock().unwrap() as i64);
                if let Some(value) = *window.queue.last_served_at.lock().unwrap() {
                    last_consumed_at = Some(value);
                }
            }
        }
        let ms_since_last_produce = last_produced_at.map(|at| at.elapsed().as_millis() as u64);
        let ms_since_last_consume = last_consumed_at.map(|at| at.elapsed().as_millis() as u64);
        let dead_windows = windows.iter().filter(|w| w.dead.load(Ordering::Acquire)).count();
        let window_error = windows
            .iter()
            .find_map(|w| {
                let message = w.error.lock().unwrap().clone();
                (!message.is_empty()).then_some(message)
            })
            .unwrap_or_default();
        let diagnostics = StreamDiagnostics {
            live_windows: windows.len(),
            capacity_deferrals: self.capacity_deferrals.load(Ordering::Relaxed),
            recycled_windows: self.recycled_windows.load(Ordering::Relaxed),
            restarts: self.restarts.load(Ordering::Relaxed),
            try_hits: self.try_hits.load(Ordering::Relaxed),
            try_misses: self.try_misses.load(Ordering::Relaxed),
            last_miss_reason: self.last_miss_reason.lock().unwrap().clone(),
            frames_pushed: pushed,
            frames_consumed: consumed,
            buffer_depth: depth,
            buffer_capacity: capacity,
            buffer_high_watermark: high,
            last_produced_pts_ms: last_produced,
            ms_since_last_produce,
            last_consumed_pts_ms: last_consumed,
            ms_since_last_consume,
            dropped_stale: windows
                .iter()
                .map(|w| w.queue.dropped_stale.load(Ordering::Relaxed))
                .sum(),
            dead_windows,
            window_error,
            reassigned_windows: self.reassigned_windows.load(Ordering::Relaxed),
            parked_windows,
            blocked_windows,
            pull_wait_us_total,
            copy_us_total,
            timed_frames,
            ..Default::default()
        };
        *LAST_DIAG.lock().unwrap() = Some(diagnostics.clone());
        Some(diagnostics)
    }

    fn decode_still_for(
        &self,
        _consumer: &str,
        source_ms: f64,
        cancel: Arc<AtomicBool>,
        timeline: Arc<crate::DecodeTimeline>,
        timeout: Duration,
    ) -> Result<VideoFrame> {
        // Dedicated still acquisition (WP2.1/WP2.4): served exclusively by
        // the provider-owned still window + still memo. The live playback
        // window pool, its queues, its memo and its consumer leases are
        // never touched. Cancellation is the request-scoped parameter only;
        // the shared provider's installable cancel flag is never consulted.
        if cancel.load(Ordering::Acquire) {
            return Err(crate::preview_cancel_error());
        }
        if let Some(frame) = self.still_memo_get(source_ms) {
            check_still_cancel(Some(&cancel))?;
            timeline.mark("memo_hit", || None);
            return Ok(frame);
        }
        timeline.mark("memo_miss", || None);
        let frame_duration = self.frame_duration_ms();
        let deadline = Instant::now() + timeout;
        let mut force_reposition = false;
        let mut poll_sleeps = 0u64;
        let mut sleep_us = 0u64;
        loop {
            if cancel.load(Ordering::Acquire) {
                return Err(crate::preview_cancel_error());
            }
            let (window, lease) = self.ensure_still_window(source_ms, force_reposition, &timeline, &cancel)?;
            force_reposition = false;
            if window.dead.load(Ordering::Acquire) {
                return Err(anyhow!(window.error.lock().unwrap().clone()));
            }
            let window_epoch = window.epoch.load(Ordering::Acquire);
            if let Some(frame) = window.queue.take_for_leased(
                STILL_CONSUMER,
                window_epoch,
                source_ms,
                frame_duration,
                false,
                lease,
            ) {
                check_still_cancel(Some(&cancel))?;
                // Frame pts may differ from the request at stream start
                // (the clamp below); memoize under the REQUESTED index so a
                // repeated still at this target is served identically.
                self.still_memoize(source_ms, &frame);
                timeline.mark("queue_poll_summary", || Some(format!("sleeps={poll_sleeps};sleep_us={sleep_us}")));
                timeline.mark("frame_available", || None);
                return Ok(frame);
            }
            if cancel.load(Ordering::Acquire) {
                return Err(crate::preview_cancel_error());
            }
            let buffered = window.queue.buf.lock().unwrap().len();
            let first_ms = *window.first_ms.lock().unwrap();
            let covers = window.queue.covers(source_ms, frame_duration, first_ms);
            let ended = window.ended.load(Ordering::Acquire);
            match still_decide_after_miss(
                source_ms,
                frame_duration,
                first_ms,
                window.queue.oldest_buffered_ms(),
                covers,
                buffered,
                ended,
            ) {
                StillPollAction::ServeOldest => {
                    if let Some(frame) = window.queue.take_oldest_owned(window_epoch) {
                        check_still_cancel(Some(&cancel))?;
                        self.still_memoize(source_ms, &frame);
                        return Ok(frame);
                    }
                }
                StillPollAction::ServeNewestAtEos => {
                    if let Some(frame) = window.queue.take_newest_owned(window_epoch) {
                        check_still_cancel(Some(&cancel))?;
                        self.still_memoize(source_ms, &frame);
                        return Ok(frame);
                    }
                }
                StillPollAction::Reposition => {
                    force_reposition = true;
                }
                StillPollAction::FailEnded => {
                    return Err(anyhow!("GStreamer stream ended before still frame"));
                }
                StillPollAction::Wait => {}
            }
            if Instant::now() >= deadline {
                let miss = window.queue.last_miss_detail.lock().unwrap().clone();
                let (buffered_n, newest_ms) = {
                    let buf = window.queue.buf.lock().unwrap();
                    (
                        buf.len(),
                        buf.iter()
                            .map(|envelope| envelope.frame.pts_ms)
                            .fold(f64::NEG_INFINITY, f64::max),
                    )
                };
                tracing::warn!(
                    target: "native_preview",
                    subsystem = "still_diag",
                    consumer = STILL_CONSUMER,
                    source_ms,
                    frame_duration,
                    window_epoch,
                    lease,
                    buffered = buffered_n,
                    oldest_ms = ?window.queue.oldest_buffered_ms(),
                    newest_ms,
                    miss = %miss,
                    wait_ms = timeout.as_millis() as u64,
                    "GStreamer still decode timed out"
                );
                return Err(anyhow!("GStreamer still decode timed out"));
            }
            let sleep_start = timeline.diagnostics_enabled().then(Instant::now);
            thread::sleep(Duration::from_millis(2));
            if let Some(start) = sleep_start {
                sleep_us = sleep_us.saturating_add(start.elapsed().as_micros() as u64);
                poll_sleeps += 1;
            }
        }
    }

    fn set_still_decode_config(&self, config: PreviewDecodeConfig) {
        let mut slot = self.still_decode_config.lock().unwrap();
        if *slot != Some(config) {
            *slot = Some(config);
            drop(slot);
            // The still window negotiated under the old geometry cannot
            // serve the new one; the next still rebuilds it. The memo is
            // geometry-keyed by clearing, mirroring the live memo policy.
            self.clear_still_memo();
        }
    }

    fn try_get_canonical_frame_for(
        &self,
        consumer: &str,
        time_ms: f64,
    ) -> Result<crate::CanonicalFetch> {
        // Non-blocking in every arm: a live canonical peek may only read an
        // already-decoded window frame; anything missing is NotReady so the
        // renderer holds its last frame (RGBA8 semantics unchanged).
        let Some(frame) = self.try_get_frame_for(consumer, time_ms) else {
            return Ok(crate::CanonicalFetch::NotReady);
        };
        if frame.synthetic {
            anyhow::bail!("synthetic decoder frame cannot enter precision-aware renderer");
        }
        let canonical: ner_color::frame::CanonicalFrame = match self.preview_format() {
            StreamPixelFormat::Rgba8 => crate::frame::video_frame_into_canonical_with_alpha(
                frame,
                &self.decoded_color(),
                self.source_alpha,
            )
            .map_err(anyhow::Error::from)?,
            StreamPixelFormat::Rgba16 => crate::frame::video_frame_into_canonical_rgba16_with_color(
                frame,
                &self.decoded_color(),
            )
            .map_err(anyhow::Error::from)?,
        };
        Ok(crate::CanonicalFetch::Frame(canonical))
    }
}

impl Drop for GStreamerVideoProvider {
    fn drop(&mut self) {
        // The dedicated still window dies with the provider, outside the
        // live pool: close it here so its reader thread never outlives us.
        if let Some(window) = self.still_window.lock().unwrap().take() {
            window.close();
        }
        let windows: Vec<Arc<GstWindow>> = self.windows.lock().unwrap().drain(..).collect();
        for window in windows {
            window.close();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires OCTAVIUS_TEST_GST_RGB8 and D3D11 GStreamer elements"]
    fn rgb8_full_range_d3d11_preserves_channels() {
        use super::*;
        gstreamer::init().unwrap();
        let path = std::env::var_os("OCTAVIUS_TEST_GST_RGB8").expect("RGB8 fixture path");
        let guard = acquire_gst_window_guard(true).unwrap();
        let window = build_window_path(Path::new(&path), 64, 64, 0.0, "rgb8-gpu", 1,
            true, 24.0, StreamPixelFormat::Rgba8, guard, None, None)
            .expect("explicit D3D11 conversion pipeline");
        let deadline = Instant::now() + Duration::from_secs(10);
        let frame = loop {
            if let Some(frame) = window.queue.take_for("rgb8-gpu", 1, 0.0, 1000.0 / 24.0, false) {
                break Some(frame);
            }
            if Instant::now() >= deadline || window.dead.load(Ordering::Acquire) {
                break None;
            }
            thread::sleep(Duration::from_millis(10));
        };
        window.close();
        let frame = frame.expect("D3D11 frame");
        for pixel in frame.data.chunks_exact(4) {
            assert!(pixel[0].abs_diff(21) <= 1 && pixel[1].abs_diff(93) <= 1
                && pixel[2].abs_diff(201) <= 1, "unexpected D3D11 RGB pixel {pixel:?}");
        }
    }

    #[test]
    #[ignore = "requires OCTAVIUS_TEST_GST_RGB8 and a working GStreamer installation"]
    fn rgb8_full_range_reaches_canonical_frame() {
        use super::*;
        use crate::FrameProvider;
        let path = std::env::var_os("OCTAVIUS_TEST_GST_RGB8").expect("RGB8 fixture path");
        let provider = GStreamerVideoProvider::open_blocking_with_timeout(
            Path::new(&path), Duration::from_secs(15)).unwrap();
        let raw = provider.get_frame(0.0).unwrap();
        assert!(!raw.synthetic);
        for pixel in raw.data.chunks_exact(4) {
            assert!(pixel[0].abs_diff(21) <= 1 && pixel[1].abs_diff(93) <= 1
                && pixel[2].abs_diff(201) <= 1, "unexpected RGB pixel {pixel:?}");
        }
        let color = provider.decoded_color();
        assert_eq!(crate::frame::unsupported_source_matrix(&color), None);
        provider.get_canonical_frame(0.0).expect("RGB8 canonical conversion");
    }

    #[test]
    #[ignore = "requires OCTAVIUS_TEST_GST_MEDIA and a working GStreamer installation"]
    fn repeated_still_cancellation_then_success() {
        use super::*;
        use crate::FrameProvider;
        let path = std::env::var_os("OCTAVIUS_TEST_GST_MEDIA").expect("fixture path");
        let provider = GStreamerVideoProvider::open_blocking_with_timeout(
            Path::new(&path), Duration::from_secs(5)).unwrap();
        for i in 0..6 {
            let cancel = Arc::new(AtomicBool::new(false));
            let setter = Arc::clone(&cancel);
            let trigger = thread::spawn(move || {
                thread::sleep(Duration::from_millis(5));
                setter.store(true, Ordering::Release);
            });
            let result = provider.decode_still_for("cancel-regression", 1000.0 + i as f64 * 400.0,
                cancel, Arc::new(crate::DecodeTimeline::default()), Duration::from_secs(5));
            trigger.join().unwrap();
            let error = result.expect_err("cold acquisition should observe cancellation");
            assert!(crate::is_preview_cancel_error(&error), "{error:#}");
        }
        let frame = provider.decode_still_for("cancel-regression", 3000.0,
            Arc::new(AtomicBool::new(false)), Arc::new(crate::DecodeTimeline::default()),
            Duration::from_secs(5)).unwrap();
        assert!((frame.pts_ms - 3000.0).abs() < 100.0);
    }

    #[test]
    fn still_cancellation_checkpoint_preserves_typed_error() {
        use super::*;
        let cancel = AtomicBool::new(false);
        assert!(check_still_cancel(Some(&cancel)).is_ok());
        cancel.store(true, Ordering::Release);
        let error = check_still_cancel(Some(&cancel)).unwrap_err();
        assert!(crate::is_preview_cancel_error(&error));
        assert!(check_still_cancel(None).is_ok());
    }
    use super::*;

    fn envelope(consumer: &str, window_epoch: u64, segment: u64, source_ms: f64) -> GstFrameEnvelope {
        GstFrameEnvelope {
            frame: VideoFrame {
                width: 1,
                height: 1,
                data: vec![0u8; 4],
                pts_ms: source_ms,
                synthetic: false,
            },
            consumer: consumer.to_string(),
            window_epoch,
            segment_epoch: segment,
            source_ms,
        }
    }

    #[test]
    fn held_clone_diagnostics_skip_rejected_payloads() {
        let mut queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        queue.held_clone_diag = Some(HeldCloneDiagnostics {
            queue_id: 0,
            stats: Mutex::new(HeldCloneStats::default()),
        });
        assert!(queue.push(envelope("clip", 1, 1, 0.0)));
        assert_eq!(queue.take_for("clip", 1, 0.0, 40.0, true).unwrap().data, vec![0; 4]);
        assert!(queue.take_for("clip", 1, 10.0, 40.0, true).is_some());
        assert!(queue.take_for("clip", 1, 100.0, 40.0, true).is_none());
        queue.reset_for_seek(100.0, 2);
        assert!(queue.take_for("clip", 1, 100.0, 40.0, true).is_none());
        let stats = queue.held_clone_diag.as_ref().unwrap().stats.lock().unwrap();
        assert_eq!((stats.checks, stats.accepted, stats.rejected), (3, 1, 2));
        assert_eq!((stats.selection_clones, stats.reuse_clones, stats.clone_bytes), (1, 1, 8));
        assert_eq!(stats.rejected_clone_bytes, 0);
        assert_eq!(stats.duration_ns_buckets.iter().sum::<u64>(), 2);
        assert_eq!(stats.last_identity, Some((1, 1, 0.0f64.to_bits())));
    }

    #[test]
    fn held_reuse_preserves_owned_pixels_and_rejects_wrong_epochs() {
        let queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        let mut original = envelope("clip", 1, 1, 0.0);
        original.frame.data = vec![1, 2, 3, 4];
        assert!(queue.push(original));
        let mut first = queue.take_for("clip", 1, 0.0, 40.0, true).unwrap();
        first.data[0] = 99;
        let repeated = queue.take_for("clip", 1, 10.0, 40.0, true).unwrap();
        assert_eq!(repeated.data, vec![1, 2, 3, 4]);
        assert_eq!(repeated.pts_ms, 0.0);
        assert!(queue.take_for("clip", 2, 10.0, 40.0, true).is_none());
        assert!(queue.take_for("clip", 1, 10.0, 40.0, false).is_none());
        queue.reset_for_seek(10.0, 2);
        assert!(queue.take_for("clip", 1, 10.0, 40.0, true).is_none());
    }

    #[test]
    fn held_replacement_cannot_swap_payload_after_eligibility_check() {
        let queue = Arc::new(WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY));
        let mut valid = envelope("clip", 1, 1, 0.0);
        valid.frame.data = vec![1; 4];
        let mut invalid = envelope("clip", 1, 2, 0.0);
        invalid.frame.data = vec![2; 4];
        let writer = Arc::clone(&queue);
        let thread = std::thread::spawn(move || {
            for _ in 0..2000 {
                *writer.held.lock().unwrap() = Some(invalid.clone());
                *writer.held.lock().unwrap() = Some(valid.clone());
            }
        });
        for _ in 0..2000 {
            if let Some(frame) = queue.take_for("clip", 1, 10.0, 40.0, true) {
                assert_eq!(frame.data, vec![1; 4]);
            }
        }
        thread.join().unwrap();
    }

    // ── WP2.4: still poll decision — the F1 timestamp contract ────────────    #[test]
    fn window_queue_capacity_is_byte_bounded_for_16bit_only() {
        let f8 = 1920 * 1080 * 4;
        let f16 = 1920 * 1080 * 8;
        // RGBA8 depth is byte-for-byte unchanged.
        assert_eq!(window_queue_capacity(f8, StreamPixelFormat::Rgba8), QUEUE_CAPACITY);
        // 16-bit frames are bounded by bytes, never zero.
        let expected = (GST_QUEUE_MAX_BYTES_16BIT / f16).clamp(1, QUEUE_CAPACITY);
        assert_eq!(window_queue_capacity(f16, StreamPixelFormat::Rgba16), expected);
        assert_eq!(window_queue_capacity(7680 * 4320 * 8, StreamPixelFormat::Rgba16), 1);
    }

    #[test]
    fn still_decide_covers_all_timestamp_cases() {
        // Production scrub regression at 24 fps: an accurate seek may start
        // at 1875 ms for a 1855 ms request. The at-or-before queue take
        // cannot serve it, even though the gap is less than half a frame.
        assert_eq!(
            still_decide_after_miss(1855.0, 1000.0 / 24.0, 1855.0, Some(1875.0), true, 4, false),
            StillPollAction::ServeOldest
        );
        assert_eq!(
            still_decide_after_miss(1760.0, 1000.0 / 24.0, 1760.0, Some(1791.67), true, 4, false),
            StillPollAction::ServeOldest
        );
        // Target before the first stream frame (40 ms container start),
        // buffer already producing: serve the first frame, never wait for
        // the impossible pts=0.
        assert_eq!(
            still_decide_after_miss(0.0, 40.0, 40.0, Some(40.0), false, 8, false),
            StillPollAction::ServeOldest
        );
        // The measured cold-start case: the seek anchor is 0 but the first
        // buffered frame is 40 ms. The anchor alone must not keep the target
        // waiting forever.
        assert_eq!(
            still_decide_after_miss(0.0, 40.0, 0.0, Some(40.0), true, 8, false),
            StillPollAction::ServeOldest
        );
        // Inside a covering window: wait for the producer.
        assert_eq!(
            still_decide_after_miss(1_000.0, 40.0, 0.0, Some(1_000.0), true, 4, false),
            StillPollAction::Wait
        );
        // Beyond the window / producer overshot the target: reposition.
        assert_eq!(
            still_decide_after_miss(60_000.0, 40.0, 0.0, Some(60_000.0), false, 8, false),
            StillPollAction::Reposition
        );
        // A raced-ahead producer (target 470 ms, buffered from 6100 ms) must
        // reposition, not serve the far-future oldest frame.
        assert_eq!(
            still_decide_after_miss(470.0, 33.3333, 0.0, Some(6_100.0), false, 8, false),
            StillPollAction::Reposition
        );
        // EOS with a buffered tail: hold the newest buffered frame.
        assert_eq!(
            still_decide_after_miss(9_000.0, 40.0, 0.0, Some(9_000.0), false, 3, true),
            StillPollAction::ServeNewestAtEos
        );
        // EOS with nothing buffered: terminal failure, not a hang.
        assert_eq!(
            still_decide_after_miss(9_000.0, 40.0, 0.0, None, false, 0, true),
            StillPollAction::FailEnded
        );
        // Target before first frame but nothing buffered yet: wait for the
        // producer (still_decide requires buffered>0 for the clamp).
        assert_eq!(
            still_decide_after_miss(0.0, 40.0, 40.0, None, false, 0, false),
            StillPollAction::Reposition
        );
    }

    #[test]
    fn still_queue_take_oldest_and_newest_are_epoch_scoped() {
        let queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        assert!(queue.push(envelope("clip", 1, 1, 40.0)));
        assert!(queue.push(envelope("clip", 1, 1, 80.0)));
        assert!(queue.push(envelope("clip", 1, 1, 120.0)));
        // Wrong epoch: nothing is served.
        assert!(queue.take_oldest_owned(99).is_none());
        assert!(queue.take_newest_owned(99).is_none());
        // Before-first clamp serves the OLDEST buffered frame with its
        // actual PTS; EOS tail hold serves the NEWEST.
        assert_eq!(queue.take_oldest_owned(1).map(|f| f.pts_ms), Some(40.0));
        assert_eq!(queue.take_newest_owned(1).map(|f| f.pts_ms), Some(120.0));
        assert_eq!(queue.take_newest_owned(1).map(|f| f.pts_ms), Some(80.0));
    }

    // Negotiated-output reconfiguration. These tests encode the asymmetry:
    // any insufficient axis rebuilds, a downscale or equal request does not.

    #[test]
    fn a_fitted_non_sixteen_by_nine_output_does_not_rebuild_forever() {
        // The reconfiguration check MUST compare the FITTED output, never the
        // raw requested box. `preview_dims()` already returns fitted dims, but
        // this test pins the composition of the two functions so a future
        // caller cannot regress to comparing the raw box.
        let cfg = PreviewDecodeConfig::with_output_box(1920, 1080);

        // A 4:3 source fitted into a 16:9 box is 1440x1080. Comparing THAT
        // against the raw 1920x1080 box would report a deficiency forever.
        let fitted = preview_stream_dimensions_with(3840, 2880, cfg);
        assert_eq!(fitted, (1440, 1080));
        assert!(
            output_is_insufficient(fitted.0, fitted.1, 1920, 1080),
            "the raw box WOULD loop — documents why fitted dims are required"
        );
        assert!(
            !output_is_insufficient(fitted.0, fitted.1, fitted.0, fitted.1),
            "fitted vs fitted must be sufficient"
        );

        // The measured non-standard aspect: fit is not exactly 1080 high, and
        // still must not trigger a second rebuild.
        let fitted = preview_stream_dimensions_with(3840, 2160, cfg);
        assert_eq!(fitted, (1920, 1080));
        let odd_cfg = PreviewDecodeConfig::with_output_box(486, 272);
        let odd = preview_stream_dimensions_with(3840, 2160, odd_cfg);
        assert!(odd.0 <= 486 && odd.1 <= 272);
        assert!(!output_is_insufficient(odd.0, odd.1, odd.0, odd.1));
    }

    #[test]
    fn an_upscale_of_fitted_output_triggers_one_reconfiguration() {
        let have = preview_stream_dimensions_with(
            3840, 2160, PreviewDecodeConfig::with_output_box(1920, 1080),
        );
        let want = preview_stream_dimensions_with(
            3840, 2160, PreviewDecodeConfig::with_output_box(2560, 1440),
        );
        assert_eq!(have, (1920, 1080));
        assert_eq!(want, (2560, 1440));
        assert!(output_is_insufficient(have.0, have.1, want.0, want.1));
        // Once rebuilt, fitted == fitted and the loop stops.
        assert!(!output_is_insufficient(want.0, want.1, want.0, want.1));
    }

    #[test]
    fn a_placeholder_geometry_is_replaced_by_the_real_transport_size() {
        // The measured failure: the monitor asks for 1920x1080, but the first
        // `configure` carried the pre-layout box, so the pipeline negotiated
        // 486x272 and kept it for the life of the window.
        assert!(output_is_insufficient(486, 272, 1920, 1080));
        // The other placeholder actually observed: the 640x360 default,
        // arriving as a portrait 360x640.
        assert!(output_is_insufficient(360, 640, 1920, 1080));
    }

    #[test]
    fn a_governor_step_never_rebuilds_the_pipeline() {
        // Measured raster steps while playing: 1920 -> 1440 -> 1056 -> 768.
        // Every one is a quality trade, not a stale negotiation, and rebuilding
        // on them would cost a ~250 ms preroll mid-playback.
        for want in [(1440, 810), (1056, 594), (768, 432), (960, 540)] {
            assert!(
                !output_is_insufficient(1920, 1080, want.0, want.1),
                "1920x1080 must not be replaced for {want:?}"
            );
        }
    }

    #[test]
    fn an_upscale_request_rebuilds_even_when_it_is_less_than_two_times() {
        // The old `have*2 <= want` rule missed these: 1920*2 > 2560. The new
        // rule rebuilds on ANY insufficient axis, which is what makes 1440p
        // and 4K preview targets reachable without a manual restart.
        assert!(output_is_insufficient(1920, 1080, 2560, 1440));
        assert!(output_is_insufficient(2560, 1440, 3840, 2160));
        // One pixel of deficiency on either axis is enough.
        assert!(output_is_insufficient(1920, 1080, 1921, 1080));
        assert!(output_is_insufficient(1920, 1080, 1920, 1081));
    }

    #[test]
    fn a_downscale_or_equal_request_keeps_the_larger_window() {
        assert!(!output_is_insufficient(3840, 2160, 1920, 1080));
        assert!(!output_is_insufficient(2560, 1440, 1920, 1080));
        assert!(!output_is_insufficient(1920, 1080, 1920, 1080));
        // Keeping the larger output preserves quality and avoids a preroll.
    }

    #[test]
    fn a_mixed_request_is_judged_per_axis() {
        // Width fits but height does not: still insufficient.
        assert!(output_is_insufficient(2560, 1080, 1920, 1440));
        // Height fits but width does not: still insufficient.
        assert!(output_is_insufficient(1920, 1440, 2560, 1080));
    }

    // ── D1: observed interval is milliseconds, not microseconds ───────────
    #[test]
    fn observed_interval_is_milliseconds_and_ignores_seek_gaps() {
        assert_eq!(observed_interval_ms(0.0, 40.0), Some(40));
        assert_eq!(observed_interval_ms(40.0, 73.0), Some(33));
        assert_eq!(observed_interval_ms(0.0, 0.0), None, "no forward delta");
        assert_eq!(observed_interval_ms(1_000.0, 0.0), None, "backwards seek");
        assert_eq!(observed_interval_ms(0.0, 5_000.0), None, "seek discontinuity");
    }

    // ── D1: the stale-age bound is a FULL frame interval, not half ────────
    #[test]
    fn stale_age_bound_is_a_full_frame_interval() {
        let queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        // Nominal only: one full 40ms interval.
        assert!((queue.stale_age_bound(40.0) - 40.0).abs() < 1e-9);
        // A measured VFR gap widens it to the full observed gap.
        queue.observed_interval_ms.store(100, Ordering::Relaxed);
        assert!((queue.stale_age_bound(40.0) - 100.0).abs() < 1e-9);
    }

    // ── Replay detection: a large backward jump arms retention, jitter does
    //    not, and a forward move never does.
    #[test]
    fn replay_jump_detects_replays_not_consumer_jitter() {
        assert!(is_replay_jump(2_000.0, 0.0), "clip replay is a replay");
        assert!(is_replay_jump(2_000.0, 1_600.0), "400 ms back is a replay");
        assert!(!is_replay_jump(1_600.0, 2_000.0), "forward is not a replay");
        assert!(!is_replay_jump(500.0, 400.0), "100 ms back is inter-consumer jitter");
        assert!(!is_replay_jump(0.0, 0.0), "no movement is not a replay");
    }

    // ── Loop-boundary retention: the armed SOURCE range is half-open ─────
    #[test]
    fn loop_range_retention_is_half_open_and_ignores_unarmed_ranges() {
        let range = Some((1_000.0, 1_400.0));
        assert!(in_loop_range(range, 1_000.0), "the loop head is retained");
        assert!(
            in_loop_range(range, 1_399.9),
            "the last frame before the out-point is retained"
        );
        assert!(
            !in_loop_range(range, 1_400.0),
            "the out-point is the next pass's first instant"
        );
        assert!(!in_loop_range(range, 999.9), "before the loop head");
        assert!(!in_loop_range(range, 1_500.0), "past the loop out");
        assert!(!in_loop_range(None, 1_000.0), "no loop armed retains nothing");
        assert!(
            !in_loop_range(Some((1_400.0, 1_000.0)), 1_100.0),
            "an inverted range is not a span"
        );
        assert!(
            !in_loop_range(Some((1_000.0, 1_000.0)), 1_000.0),
            "an empty span retains nothing"
        );
    }

    // ── D1 regression: the frame covering the target must not be retained-out
    //    before selection can serve it. A target just below a frame boundary
    //    (999ms with 30fps frames at 966.7 and 1000) must still be served. ──
    #[test]
    fn take_for_serves_the_covering_frame_just_before_a_boundary() {
        let queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        assert!(queue.push(envelope("clip", 1, 1, 966.6667)));
        assert!(queue.push(envelope("clip", 1, 1, 1000.0)));
        // 999ms is covered by the 966.7ms frame; the 1000ms frame is not due.
        assert_eq!(
            queue.take_for("clip", 1, 999.0, 33.3333, true).map(|f| f.pts_ms),
            Some(966.6667)
        );
    }

    // ── D1/D2: newest DUE frame only; a future frame is not served ────────
    #[test]
    fn take_for_serves_the_newest_due_frame_and_never_a_future_one() {
        let queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        assert!(queue.push(envelope("clip", 1, 1, 0.0)));
        assert!(queue.push(envelope("clip", 1, 1, 40.0)));

        // Target 10ms: the 40ms frame is in the future and must not be served
        // as if it were current (the old wide tolerance let it through).
        assert_eq!(
            queue.take_for("clip", 1, 10.0, 40.0, true).map(|f| f.pts_ms),
            Some(0.0)
        );
        // A target at the frame time serves it.
        assert_eq!(
            queue.take_for("clip", 1, 40.0, 40.0, true).map(|f| f.pts_ms),
            Some(40.0)
        );
    }

    // ── F4 regression: a late producer must not empty the window ──────────
    #[test]
    fn take_for_serves_the_newest_frame_when_the_producer_runs_late() {
        let queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        assert!(queue.push(envelope("clip", 1, 1, 0.0)));
        assert!(queue.push(envelope("clip", 1, 1, 40.0)));
        // Target 400 ms with 40 ms frames: both frames are far behind the age
        // bound. An exact caller keeps waiting (it must not silently return an
        // earlier picture)...
        assert!(queue.take_for("clip", 1, 400.0, 40.0, false).is_none());
        // ...but a non-blocking preview peek must serve the newest frame late
        // instead of holding the picture until a restart.
        assert!(queue.push(envelope("clip", 1, 1, 80.0)));
        assert!(queue.push(envelope("clip", 1, 1, 120.0)));
        assert_eq!(
            queue.take_for("clip", 1, 400.0, 40.0, true).map(|f| f.pts_ms),
            Some(120.0)
        );
    }

    // A frame that is still in the future is never served early, even though
    // it survives the age cut as the newest owned frame.
    #[test]
    fn take_for_still_holds_when_only_future_frames_are_queued() {
        let queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        assert!(queue.push(envelope("clip", 1, 1, 300.0)));
        assert!(queue.take_for("clip", 1, 100.0, 40.0, true).is_none());
    }

    // ── D6: repeat the held frame for peeks, never for exact callers ──────
    #[test]
    fn held_frame_is_reused_only_for_peeks_and_cleared_on_seek() {
        let queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        assert!(queue.push(envelope("clip", 1, 1, 0.0)));
        assert_eq!(
            queue.take_for("clip", 1, 0.0, 40.0, false).map(|f| f.pts_ms),
            Some(0.0)
        );
        // No newly-due frame: a non-blocking peek may repeat the held one.
        assert_eq!(
            queue.take_for("clip", 1, 10.0, 40.0, true).map(|f| f.pts_ms),
            Some(0.0)
        );
        // An exact caller (still decode) must wait, not receive a repeat.
        assert!(queue.take_for("clip", 1, 10.0, 40.0, false).is_none());
        // A seek invalidates the held frame.
        queue.reset_for_seek(10.0, 2);
        assert!(queue.take_for("clip", 1, 10.0, 40.0, true).is_none());
    }

    // ── D2: frames from a superseded seek epoch are rejected ──────────────
    #[test]
    fn take_for_rejects_frames_from_a_stale_segment_epoch() {
        let queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        queue.reset_for_seek(0.0, 2); // current epoch is now 2
        // A frame stamped under the pre-seek epoch must never be served.
        assert!(queue.push(envelope("clip", 1, 1, 0.0)));
        assert!(queue.take_for("clip", 1, 0.0, 40.0, true).is_none());
        // A frame under the current epoch is served.
        assert!(queue.push(envelope("clip", 1, 2, 0.0)));
        assert_eq!(
            queue.take_for("clip", 1, 0.0, 40.0, true).map(|f| f.pts_ms),
            Some(0.0)
        );
    }

    // ── D5: a large backward jump is not "covered" by the old window ──────
    #[test]
    fn covers_rejects_a_backwards_jump_beyond_one_frame() {
        let queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        *queue.last_served_ms.lock().unwrap() = 100.0;
        assert!(queue.covers(90.0, 33.0, 0.0), "within one frame stays covered");
        assert!(!queue.covers(0.0, 33.0, 0.0), "a real seek must rebuild");
    }

    // ── Positioning: a window whose buffer is entirely AHEAD of the request
    //    can never serve it by decoding forward, so it must NOT be "covered".
    //    This is the exact runtime stall: target 470 ms, buffered 6100..6333.
    #[test]
    fn covers_rejects_when_the_buffered_window_is_ahead_of_the_target() {
        let queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        for source_ms in [6100.0, 6133.333, 6166.667, 6200.0, 6333.333] {
            assert!(queue.push(envelope("clip", 1, 1, source_ms)));
        }
        // The anchor bookkeeping (built/seeked at 0) still claims the target
        // is within the forward window — but every buffered frame is newer.
        assert!(
            !queue.covers(470.0, 33.3333, 0.0),
            "a window that raced past the target must be repositioned"
        );
        // A target INSIDE the buffered span is still served from this window.
        assert!(
            queue.covers(6300.0, 33.3333, 0.0),
            "a target inside the buffered range stays covered"
        );
    }

    // A HEALTHY decoder decodes ahead: right after it serves the due frame the
    // buffer holds only future frames. That must not be mistaken for overshoot
    // as long as the held frame still covers the (just-advanced) target.
    #[test]
    fn covers_keeps_a_decoding_ahead_window_after_a_serve() {
        let queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        assert!(queue.push(envelope("clip", 1, 1, 0.0)));
        assert_eq!(
            queue.take_for("clip", 1, 0.0, 33.3333, true).map(|f| f.pts_ms),
            Some(0.0)
        );
        // The producer has raced well ahead of the playhead.
        assert!(queue.push(envelope("clip", 1, 1, 200.0)));
        assert!(queue.push(envelope("clip", 1, 1, 233.3333)));
        // Target 10ms is still inside the held frame's display interval, so the
        // window is working and must NOT be repositioned.
        assert!(
            queue.covers(10.0, 33.3333, 0.0),
            "a decoding-ahead window whose held frame covers the target stays covered"
        );
        // But a target the held frame cannot cover and that sits behind the
        // buffered range (a real stall) IS overshoot.
        assert!(
            !queue.covers(100.0, 33.3333, 0.0),
            "a target behind both the held frame and the buffer is overshoot"
        );
    }

    // The other direction: a request far AHEAD of the window is not covered
    // either (it needs a forward reposition), and the existing advance ceiling
    // is preserved.
    #[test]
    fn covers_rejects_a_request_far_ahead_of_the_window() {
        let queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        // 30 fps, `WINDOW_ADVANCE_MAX_FRAMES` = 480 frames (~16 s).
        assert!(queue.covers(10_000.0, 33.3333, 0.0), "inside the advance window");
        assert!(!queue.covers(30_000.0, 33.3333, 0.0), "far ahead must reposition");
    }

    // The overshoot rule must not fire on an empty buffer, or a freshly
    // built/just-seeked window would be restarted on every tick.
    #[test]
    fn covers_keeps_an_empty_or_just_seeked_window_covered() {
        let queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        assert!(queue.covers(470.0, 33.3333, 0.0), "empty buffer is not overshoot");
        // A seek drains the buffer and re-anchors; the very next tick must not
        // trigger another reposition (no restart storm).
        queue.reset_for_seek(470.0, 2);
        assert!(
            queue.covers(470.0, 33.3333, 470.0),
            "a just-seeked empty window stays covered"
        );
        assert!(queue.oldest_buffered_ms().is_none());
    }

    // ── Window recycling at capacity: an ended/dead window can never produce
    //    again and must be recycled before a working cursor is touched.
    #[test]
    fn capacity_recycles_an_ended_window_before_a_never_served_one() {
        // The ended window HAS served (rank 0) and still wins over a live
        // window that never served (rank 1): the ended one cannot produce.
        let windows = [(false, false, 0, false), (true, false, 40, false)];
        assert_eq!(choose_window_victim(&windows), Some(1));
    }

    #[test]
    fn capacity_recycles_a_never_served_window_before_a_serving_one() {
        let windows = [(false, false, 12, false), (false, false, 0, false)];
        assert_eq!(choose_window_victim(&windows), Some(1));
    }

    #[test]
    fn capacity_defers_when_every_window_is_live_and_has_served() {
        let windows = [(false, false, 5, false), (false, false, 9, false)];
        assert_eq!(
            choose_window_victim(&windows),
            None,
            "stealing a working cursor would starve its consumer; defer instead"
        );
    }

    #[test]
    fn capacity_recycles_an_idle_served_window_before_deferring() {
        // XP-1/B5: a served window whose consumer went quiet is recyclable
        // (rank 2) instead of blocking the pool forever.
        let windows = [(false, false, 40, true), (false, false, 9, false)];
        assert_eq!(choose_window_victim(&windows), Some(0));
        // But a never-served window (rank 1) still wins over an idle one.
        let windows = [(false, false, 40, true), (false, false, 0, false)];
        assert_eq!(choose_window_victim(&windows), Some(1));
        // And an ended window (rank 0) still wins over both.
        let windows = [(false, false, 40, true), (true, false, 3, false)];
        assert_eq!(choose_window_victim(&windows), Some(1));
    }

    #[test]
    fn capacity_recycles_a_dead_window_first_and_is_deterministic() {
        let windows = [(false, false, 0, false), (false, true, 3, false)];
        assert_eq!(choose_window_victim(&windows), Some(1));
        // Equal ranks keep the earliest index.
        assert_eq!(
            choose_window_victim(&[(true, false, 1, false), (true, false, 2, false)]),
            Some(0)
        );
        assert_eq!(choose_window_victim(&[]), None);
    }

    // ── Ended-window coverage: an ended EMPTY window can never refill, so it
    //    must be repositioned instead of being treated as covering.
    #[test]
    fn an_ended_empty_window_is_never_covering() {
        assert!(
            window_covers_request(false, true, true),
            "a just-seeked live window stays covered (no restart storm)"
        );
        assert!(
            !window_covers_request(true, true, true),
            "an ended window with an empty queue can never produce again"
        );
        assert!(
            window_covers_request(true, false, true),
            "the ended window's buffered tail still covers"
        );
        assert!(
            !window_covers_request(false, false, false),
            "a range miss repositions regardless"
        );
    }

    // ── Reader lifecycle: a handover is claimed from PARKED only. A full
    //    queue is backpressure (the owner may still need those frames) and a
    //    producing reader is never stolen.
    #[test]
    fn handover_is_claimed_only_from_a_parked_reader() {
        let slot = AtomicU8::new(ReaderState::Producing as u8);
        assert!(
            !ReaderState::try_claim_handover(&slot),
            "a producing reader is never stolen"
        );
        ReaderState::store(&slot, ReaderState::Blocked);
        assert!(
            !ReaderState::try_claim_handover(&slot),
            "a full queue is backpressure, not parking"
        );
        ReaderState::store(&slot, ReaderState::Parked);
        assert!(ReaderState::try_claim_handover(&slot));
        assert_eq!(ReaderState::load(&slot), ReaderState::Handover);
        assert!(
            !ReaderState::try_claim_handover(&slot),
            "one handover at a time"
        );
    }

    #[test]
    fn a_full_queue_publishes_blocked_not_parked() {
        let queue = Arc::new(WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY));
        for i in 0..QUEUE_CAPACITY {
            assert!(queue.push(envelope("clip", 1, 1, i as f64 * 40.0)));
        }
        let state = Arc::new(AtomicU8::new(ReaderState::Producing as u8));
        let producer_queue = Arc::clone(&queue);
        let producer_state = Arc::clone(&state);
        let producer = std::thread::spawn(move || {
            producer_queue.push_tracked(envelope("clip", 1, 1, 999.0), Some(&producer_state))
        });
        let deadline = Instant::now() + Duration::from_secs(2);
        while ReaderState::load(&state) != ReaderState::Blocked && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            ReaderState::load(&state),
            ReaderState::Blocked,
            "a reader waiting for queue space must say so"
        );
        assert!(
            !ReaderState::try_claim_handover(&state),
            "a blocked window must never be handed over"
        );
        // Making room lets the producer finish and resume `Producing`.
        assert!(queue.take_for("clip", 1, 1000.0, 40.0, true).is_some());
        assert!(producer.join().unwrap());
        assert_eq!(ReaderState::load(&state), ReaderState::Producing);
    }

    #[test]
    fn a_stale_lease_cannot_take_or_purge_after_a_handover() {
        let queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        assert!(queue.push(envelope("clip-a", 1, 1, 0.0)));
        let lease = queue.access_lease.load(Ordering::Acquire);
        // Handover: the lease advances and the queue is reset to a new segment.
        queue.access_lease.fetch_add(1, Ordering::AcqRel);
        queue.reset_for_seek(0.0, 2);
        assert!(queue.push(envelope("clip-b", 2, 2, 0.0)));
        assert!(
            queue
                .take_for_leased("clip-a", 1, 0.0, 40.0, true, lease)
                .is_none(),
            "a pre-handover handle must not serve"
        );
        assert_eq!(
            queue.buf.lock().unwrap().len(),
            1,
            "a pre-handover handle must not purge the new owner's buffer"
        );
        let new_lease = queue.access_lease.load(Ordering::Acquire);
        assert_eq!(
            queue
                .take_for_leased("clip-b", 2, 0.0, 40.0, true, new_lease)
                .map(|f| f.pts_ms),
            Some(0.0)
        );
    }

    // ── Peer alias keys: one provider is one cursor, registered under every
    //    clip key that shares it. A peek through ANY alias must consume the
    //    window's frames instead of dropping them (the pre-fix behaviour drove
    //    `served_count` to 0 while `dropped_stale` grew without bound).
    #[test]
    fn take_for_serves_frames_to_every_alias_key_of_the_cursor() {
        let queue = WindowQueue::new(4, 0.0, 1, StreamPixelFormat::Rgba8, QUEUE_CAPACITY);
        // Frames were produced while the window's owner key was "clip-a".
        assert!(queue.push(envelope("clip-a", 1, 1, 0.0)));
        assert!(queue.push(envelope("clip-a", 1, 1, 40.0)));
        // A peer clip that shares the cursor peeks under its own key.
        assert_eq!(
            queue.take_for("clip-b", 1, 40.0, 40.0, true).map(|f| f.pts_ms),
            Some(40.0),
            "a peer alias must be served, not dropped"
        );
        assert_eq!(
            queue.dropped_stale.load(Ordering::Relaxed),
            0,
            "no frame is destroyed merely for belonging to the owning key"
        );
    }

    /// Diagnostic-only timing probe for the startup investigation. It is
    /// ignored so the normal suite stays fast; run it with `--ignored
    /// --nocapture` and an explicit `OCTAVIUS_GST_REGISTRY_TEST` path to
    /// compare a fresh registry scan against a reused registry file.
    #[test]
    #[ignore = "diagnostic: measures GStreamer plugin registry init; run with --ignored --nocapture"]
    fn diagnostic_plugin_registry_init_timing() {
        let root = std::env::var("OCTAVIUS_GST_ROOT").unwrap_or_else(|_| {
            r"C:\Users\jishu\AppData\Local\Programs\gstreamer\1.0\msvc_x86_64".to_string()
        });
        let root = PathBuf::from(root);
        let bin = root.join("bin");
        let mut path_parts: Vec<std::ffi::OsString> = vec![bin.into_os_string()];
        if let Some(current) = std::env::var_os("PATH") {
            path_parts.push(current);
        }
        if let Ok(joined) = std::env::join_paths(path_parts) {
            std::env::set_var("PATH", joined);
        }
        std::env::set_var(
            "GST_PLUGIN_PATH",
            root.join("lib").join("gstreamer-1.0"),
        );
        std::env::set_var(
            "GST_PLUGIN_SCANNER_1_0",
            root.join("libexec")
                .join("gstreamer-1.0")
                .join("gst-plugin-scanner.exe"),
        );
        if let Ok(registry) = std::env::var("OCTAVIUS_GST_REGISTRY_TEST") {
            if let Some(parent) = Path::new(&registry).parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::env::set_var("GST_REGISTRY", &registry);
        }

        let t0 = Instant::now();
        gstreamer_plugins_ready().expect("required GStreamer preview plugins");
        eprintln!(
            "[gst-init-diagnostic] elapsed_ms={} registry={:?}",
            t0.elapsed().as_millis(),
            std::env::var("OCTAVIUS_GST_REGISTRY_TEST").ok()
        );
    }

    /// Diagnostic-only sustained preview throughput probe. It drives the real
    /// provider with the real pipeline (decode -> D3D11 convert -> RGBA queue)
    /// at the requested wall-clock frame rate and reports delivered frames,
    /// misses, first-frame latency and stream diagnostics.
    #[test]
    #[ignore = "diagnostic: measures sustained preview throughput against a real media file"]
    fn diagnostic_sustained_preview_throughput() {
        let path = match std::env::var("OCTAVIUS_PLAYBACK_MEDIA") {
            Ok(path) => PathBuf::from(path),
            Err(_) => {
                eprintln!("[playback-diagnostic] OCTAVIUS_PLAYBACK_MEDIA not set; skipped");
                return;
            }
        };
        let width: u32 = std::env::var("OCTAVIUS_PLAYBACK_W")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(724);
        let height: u32 = std::env::var("OCTAVIUS_PLAYBACK_H")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(408);
        let seconds: f64 = std::env::var("OCTAVIUS_PLAYBACK_SECONDS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(10.0);

        let provider = GStreamerVideoProvider::open_blocking_with_timeout(
            &path,
            Duration::from_secs(30),
        )
        .expect("open media");
        provider.set_decode_config(PreviewDecodeConfig::with_output_box(width, height));
        let prime_t0 = Instant::now();
        // Frames are tagged with this consumer; priming with the default
        // consumer would make every diagnostic take a consumer mismatch.
        provider.prime_for_consumer("diagnostic", 0.0);
        let fps = provider.fps();
        let frame_interval = Duration::from_secs_f64(1.0 / fps.max(1.0));

        let mut first_frame_ms: Option<u128> = None;
        let mut delivered = 0u64;
        let mut missed = 0u64;
        let loop_t0 = Instant::now();
        while loop_t0.elapsed().as_secs_f64() < seconds {
            let target_ms = loop_t0.elapsed().as_secs_f64() * 1000.0;
            if provider.try_get_frame_for("diagnostic", target_ms).is_some() {
                delivered += 1;
                if first_frame_ms.is_none() {
                    first_frame_ms = Some(prime_t0.elapsed().as_millis());
                }
            } else {
                missed += 1;
            }
            std::thread::sleep(frame_interval);
        }
        let elapsed = loop_t0.elapsed().as_secs_f64();
        let diag = provider.stream_diagnostics();
        eprintln!(
            "[playback-diagnostic] file={} source_fps={} output={}x{} seconds={:.2} delivered_fps={:.2} misses={} first_frame_ms={:?} diagnostics={:?}",
            path.file_name().and_then(|s| s.to_str()).unwrap_or("?"),
            fps,
            width,
            height,
            elapsed,
            delivered as f64 / elapsed,
            missed,
            first_frame_ms,
            diag
        );
    }
}

#[cfg(test)]
mod still_memo_accounting_tests {
    use super::*;
    use ner_protocol::resource_pressure::{
        set_memory_ceilings, DEFAULT_HARD_CEILING_BYTES, DEFAULT_SOFT_CEILING_BYTES,
    };

    /// Provider with no GStreamer objects (every window slot empty), so the
    /// still memo is exercised without a pipeline or media file.
    fn unopened_provider(path: PathBuf) -> GStreamerVideoProvider {
        GStreamerVideoProvider {
            source_identity: Mutex::new(crate::media_identity::SourceIdentity::open(&path)),
            path,
            width: 1920,
            height: 1080,
            duration_ms: 10_000.0,
            fps: 30.0,
            last_pts_ms: 0.0,
            color: ner_color::source::DecodedColorMetadata::transport_default(),
            source_bit_depth: 8,
            source_alpha: ner_color::frame::AlphaMode::Opaque,
            source_codec: String::new(),
            decode_config: Mutex::new(crate::preview_decode_config()),
            still_decode_config: Mutex::new(None),
            still_window: Mutex::new(None),
            still_memo: Mutex::new(HashMap::new()),
            still_memo_bytes: AtomicUsize::new(0),
            still_memo_accounting: std::sync::Arc::new(
                ner_protocol::resource_pressure::SubsystemAccounting::new(
                    ner_protocol::resource_pressure::SubsystemMemory::DecoderMemo,
                ),
            ),
            windows_reserved: AtomicUsize::new(0),
            loop_range_ms: Mutex::new(None),
            windows: Mutex::new(Vec::new()),
            pending_seek: Mutex::new(HashMap::new()),
            cancel_flag: Mutex::new(None),
            memo: Mutex::new(HashMap::new()),
            memo_bytes: AtomicUsize::new(0),
            memo_accounting: ner_protocol::resource_pressure::SubsystemAccounting::new(
                ner_protocol::resource_pressure::SubsystemMemory::DecoderMemo,
            ),
            next_epoch: AtomicU64::new(1),
            capacity_deferrals: AtomicU64::new(0),
            recycled_windows: AtomicU64::new(0),
            reassigned_windows: AtomicU64::new(0),
            try_hits: AtomicU64::new(0),
            try_misses: AtomicU64::new(0),
            last_miss_reason: Mutex::new(String::new()),
            frame_index: AtomicU64::new(0),
            live_tick: AtomicU64::new(0),
            restarts: AtomicU64::new(0),
            last_peek_ms: Mutex::new(f64::NEG_INFINITY),
            retain_repeats: AtomicBool::new(false),
        }
    }

    fn frame(capacity: usize) -> VideoFrame {
        let mut data = Vec::with_capacity(capacity);
        data.resize(capacity, 3u8);
        VideoFrame {
            width: 64,
            height: 36,
            data,
            pts_ms: 0.0,
            synthetic: false,
        }
    }

    /// Independent expectation: the actual allocation of every stored entry.
    fn stored_sum(p: &GStreamerVideoProvider) -> usize {
        p.still_memo
            .lock()
            .unwrap()
            .values()
            .map(|f| f.data.capacity())
            .sum()
    }

    fn serial_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
        LOCK.get_or_init(|| std::sync::Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn empty_still_memo_accounts_zero() {
        let p = unopened_provider(PathBuf::from("x.mp4"));
        assert_eq!(p.still_memo_retained_bytes(), 0);
        assert_eq!(p.still_memo_accounting.get(), 0);
    }

    #[test]
    fn single_still_memoize_accounts_stored_allocation() {
        let p = unopened_provider(PathBuf::from("x.mp4"));
        p.still_memoize(0.0, &frame(1000));
        assert_eq!(p.still_memo_retained_bytes(), stored_sum(&p));
        assert_eq!(p.still_memo_accounting.get() as usize, stored_sum(&p));
        assert!(stored_sum(&p) > 0);
    }

    #[test]
    fn multiple_entries_sum_exactly() {
        let p = unopened_provider(PathBuf::from("x.mp4"));
        for (i, size) in [100usize, 2500, 40].into_iter().enumerate() {
            p.still_memoize(i as f64 * 100.0, &frame(size));
        }
        assert_eq!(p.still_memo_accounting.get() as usize, stored_sum(&p));
        assert_eq!(p.still_memo_retained_bytes(), stored_sum(&p));
    }

    #[test]
    fn replacement_is_counted_once() {
        let p = unopened_provider(PathBuf::from("x.mp4"));
        p.still_memoize(0.0, &frame(1000));
        let first = p.still_memo_accounting.get();
        p.still_memoize(0.0, &frame(2000));
        assert_eq!(p.still_memo.lock().unwrap().len(), 1);
        assert_eq!(
            p.still_memo_accounting.get(),
            first,
            "an existing key is never re-inserted, so it is counted once"
        );
        assert_eq!(p.still_memo_accounting.get() as usize, stored_sum(&p));
    }

    #[test]
    fn budget_refusal_leaves_accounting_intact() {
        let p = unopened_provider(PathBuf::from("x.mp4"));
        p.still_memoize(0.0, &frame(100));
        let before = p.still_memo_accounting.get();
        p.still_memo_bytes.store(MEMO_BYTE_BUDGET, Ordering::Relaxed);
        p.still_memoize(33.0, &frame(100));
        assert_eq!(p.still_memo.lock().unwrap().len(), 1);
        assert_eq!(p.still_memo_accounting.get(), before);
    }

    #[test]
    fn clear_releases_accounting() {
        let p = unopened_provider(PathBuf::from("x.mp4"));
        p.still_memoize(0.0, &frame(100));
        p.still_memoize(100.0, &frame(200));
        assert!(p.still_memo_accounting.get() > 0);
        p.clear_still_memo();
        assert!(p.still_memo.lock().unwrap().is_empty());
        assert_eq!(p.still_memo_accounting.get(), 0);
    }

    #[test]
    fn source_identity_change_invalidates_and_releases() {
        let path = std::env::temp_dir().join(format!(
            "octavius-gst-still-memo-{}.mp4",
            std::process::id()
        ));
        std::fs::write(&path, vec![1u8; 4096]).unwrap();
        let p = unopened_provider(path.clone());
        let first = p.current_source_identity();
        p.still_memoize(0.0, &frame(100));
        assert!(p.still_memo_accounting.get() > 0);
        // A changed size guarantees a stat change (mtime resolution may be coarse).
        std::fs::write(&path, vec![2u8; 8192]).unwrap();
        let second = p.current_source_identity();
        assert_ne!(first, second);
        assert!(p.still_memo.lock().unwrap().is_empty());
        assert_eq!(p.still_memo_accounting.get(), 0);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn still_geometry_change_invalidates_and_releases() {
        let p = unopened_provider(PathBuf::from("x.mp4"));
        p.still_memoize(0.0, &frame(100));
        assert!(p.still_memo_accounting.get() > 0);
        p.set_still_decode_config(crate::PreviewDecodeConfig::with_output_box(640, 360));
        assert_eq!(p.still_memo_accounting.get(), 0);
        assert!(p.still_memo.lock().unwrap().is_empty());
    }

    #[test]
    fn accounting_drops_with_the_provider() {
        let p = unopened_provider(PathBuf::from("x.mp4"));
        let weak = std::sync::Arc::downgrade(&p.still_memo_accounting);
        p.still_memoize(0.0, &frame(100));
        assert!(weak.upgrade().unwrap().get() > 0);
        drop(p);
        assert!(
            weak.upgrade().is_none(),
            "accounting drops with the provider, running its zeroing Drop"
        );
    }

    #[test]
    fn lookup_returns_a_deep_clone_not_a_shared_allocation() {
        let p = unopened_provider(PathBuf::from("x.mp4"));
        p.still_memoize(0.0, &frame(100));
        let key = p.memo_key(0.0);
        let hit = p.still_memo_get(0.0).expect("hit");
        let cached_ptr = p.still_memo.lock().unwrap()[&key].data.as_ptr();
        assert_ne!(hit.data.as_ptr(), cached_ptr);
        assert_eq!(p.still_memo_accounting.get() as usize, stored_sum(&p));
    }

    #[test]
    fn admission_rejection_preserves_existing() {
        let _lock = serial_lock();
        let p = unopened_provider(PathBuf::from("x.mp4"));
        p.still_memoize(0.0, &frame(100));
        let before = p.still_memo_accounting.get();
        set_memory_ceilings(1, 1);
        p.still_memoize(33.0, &frame(100));
        set_memory_ceilings(DEFAULT_SOFT_CEILING_BYTES, DEFAULT_HARD_CEILING_BYTES);
        assert_eq!(p.still_memo.lock().unwrap().len(), 1);
        assert_eq!(p.still_memo_accounting.get(), before);
    }

    #[test]
    fn concurrent_memoize_and_lookup_reconcile() {
        let p = std::sync::Arc::new(unopened_provider(PathBuf::from("x.mp4")));
        let mut handles = Vec::new();
        for t in 0..4u64 {
            let p = std::sync::Arc::clone(&p);
            handles.push(std::thread::spawn(move || {
                for i in 0..40u64 {
                    let time = t as f64 * 1000.0 + i as f64 * 34.0;
                    p.still_memoize(time, &frame(200));
                    let _ = p.still_memo_get(time);
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(p.still_memo_accounting.get() as usize, stored_sum(&p));
        assert_eq!(p.still_memo_retained_bytes(), stored_sum(&p));
    }

    #[test]
    fn late_live_frame_cannot_poison_exact_request_memo() {
        let p = unopened_provider(PathBuf::from("x.mp4"));
        let mut late = frame(100);
        late.pts_ms = 233.333;
        p.memoize(3000.0, &late);
        assert!(p.memo_get(3000.0).is_none());
        let mut exact = frame(200);
        exact.pts_ms = 3000.0;
        p.memoize(3000.0, &exact);
        assert_eq!(p.memo_get(3000.0).unwrap().pts_ms, 3000.0);
        assert!(p.memo_get(3000.1).is_none(), "distinct requests must not alias");
        exact.synthetic = true;
        exact.pts_ms = 3001.0;
        p.memoize(3001.0, &exact);
        assert!(p.memo_get(3001.0).is_none());
    }

    #[test]
    fn live_and_still_memos_do_not_double_count() {
        let p = unopened_provider(PathBuf::from("x.mp4"));
        p.still_memoize(0.0, &frame(100));
        p.memoize(0.0, &frame(300));
        let live: usize = p.memo.lock().unwrap().values().map(|f| f.data.capacity()).sum();
        let still = stored_sum(&p);
        assert!(live > 0 && still > 0, "both caches populated");
        assert_eq!(p.memo_accounting.get() as usize, live);
        assert_eq!(p.still_memo_accounting.get() as usize, still);
    }
}
