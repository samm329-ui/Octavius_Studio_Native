//! Streaming decoded preview frames to the frontend WebGPU canvas.
//!
//! THE ONE AND ONLY frame-delivery path on the desktop:
//!
//! ```text
//! Timeline → Timeline Evaluation → Media Decode → GPU Composition
//!   → this module → Tauri IPC channel → <canvas> + WebGPU (navigator.gpu)
//! ```
//!
//! There is no native child window, no swapchain, no surface attachment and
//! no HWND anywhere in this path — the pixels land in an HTML canvas
//! element that belongs to the React panel, so CSS transforms, stacking and
//! animations apply to the preview exactly as they do to every other DOM
//! node.
//!
//! Wire format is the ORPV v2 header (`preview_identity.rs`, 72 bytes) plus
//! RGBA8 pixels. Every frame carries its producing context, generation,
//! revision, monotonic publication sequence and exact timeline position, so
//! the canvas can reject a frame that is no longer allowed to be shown.
//!
//! Backpressure is self-limiting: the delivery loop takes the NEWEST ring
//! frame (coalescing older ones), and the JavaScript side consumes with a
//! memcpy into a GPU texture. The IPC channel's internal data queue only
//! grows when the page is slower than the producer — bounded in practice by
//! the Half-quality render policy during playback; an `OCTAVIUS_PREVIEW_*`
//! budget knob remains the lever if a machine cannot hold up.
//!
//! IN-FLIGHT BOUND (2026-12-10 retention fix): Tauri's channel holds each
//! large payload in `ChannelDataIpcQueue` until the JS side fetches it;
//! nothing bounds that map. This stream therefore tracks sent-but-unacked
//! (sequence, bytes) entries and refuses new sends once outstanding bytes
//! exceed `MAX_INFLIGHT_BYTES_SOFT` (64 MiB), forgiving entries older than
//! 500 ms (fetched-but-rejected frames never ack) up to a cumulative
//! `MAX_FORGIVEN_BYTES` budget, and hard-stopping new admissions at
//! `MAX_INFLIGHT_BYTES_HARD` (256 MiB) of accounting bytes. Acks arrive via
//! `octavius_preview_ack` after JS upload; `octavius_preview_fetched`
//! releases accounting at fetch receipt for rejected frames too.
//! Forgiveness releases only OUR accounting — the Tauri entry lives until
//! JS fetch — hence the cumulative budget.
//! Detached-context orphans in
//! the Tauri queue remain bounded by the same caps until process exit.

use parking_lot::Mutex;
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tauri::ipc::{InvokeResponseBody, JavaScriptChannelId};
use tauri::Webview;

use crate::preview_identity::{
    next_context_id, write_header, FLAG_GPU_READBACK, FramePublishIdentity, HEADER_LEN,
};
use crate::preview_pipeline::RenderedFrame;

/// Outcome of one attempted frame delivery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamSend {
    /// The frame was handed to the channel.
    Sent,
    /// No stream is attached (or the stream was disabled); nothing left.
    NotAttached,
    /// In-flight byte budget exhausted: the consumer has not fetched/acked
    /// enough recent frames. The caller drops this frame (preview-only;
    /// newest-wins coalescing covers) and retries on a later frame.
    Backpressured,
    /// The channel rejected the payload or is gone; the stream was torn
    /// down so the next attempt reports `NotAttached`.
    Dead,
}

/// Soft cap on sent-but-unacked ORPV bytes retained in the Tauri channel
/// queue. Above this, new sends are refused until acks (or forgiveness of
/// aged entries) free budget.
pub const MAX_INFLIGHT_BYTES_SOFT: usize = 64 * 1024 * 1024;
/// Absolute cap: no forgiveness ever admits beyond this, so a dead
/// consumer bounds retention to ~256 MiB plus one frame.
pub const MAX_INFLIGHT_BYTES_HARD: usize = 256 * 1024 * 1024;
/// Age after which an unacked entry is presumed fetched-but-rejected
/// (JS rejects stale frames without acking) and may be forgiven.
const UNACKED_FORGIVE_AFTER: Duration = Duration::from_millis(500);
/// Cumulative forgiven bytes per attachment. Forgiveness releases only
/// OUR accounting — the Tauri queue entry lives until JS fetch — so a
/// dead consumer could otherwise trickle-admit forever. Capping total
/// forgiven bytes bounds worst-case retention to
/// soft cap + this budget + one frame. Fetched-acks
/// (`octavius_preview_fetched`) release accounting truthfully on fetch
/// completion, so normal reject-heavy sessions never spend this budget.
pub const MAX_FORGIVEN_BYTES: usize = 64 * 1024 * 1024;

/// Monotonic process clock for diagnostic timestamp correlation
/// (Track B, docs/29). Origin is first use; durations and cross-domain
/// calibration both derive from this single origin.
static PROCESS_CLOCK_START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// Microseconds since the process clock origin (first call). Monotonic.
pub fn process_clock_micros() -> u64 {
    PROCESS_CLOCK_START
        .get_or_init(Instant::now)
        .elapsed()
        .as_micros() as u64
}

/// Which frontend acknowledgement released in-flight entries. The release
/// semantics are identical; only the diagnostic age statistics differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AckKind {
    /// `octavius_preview_fetched`: JS fetched the payload from the Tauri
    /// queue (dispatch-to-callback proxy).
    Fetched,
    /// `octavius_preview_ack`: JS completed texture upload enqueue.
    Upload,
}

/// Ack-age statistic ring capacity (diagnostics only).
const ACK_AGE_RING_CAPACITY: usize = 120;

fn push_age(ring: &mut VecDeque<u64>, age_us: u64) {
    if ring.len() >= ACK_AGE_RING_CAPACITY {
        ring.pop_front();
    }
    ring.push_back(age_us);
}

/// Nearest-rank percentile over a copied sorted slice (empty → 0).
fn percentile_us(sorted: &[u64], pct: u64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    // Nearest-rank: index = ceil(pct/100 * n) - 1, clamped.
    let idx = ((pct as usize * sorted.len()).saturating_add(99) / 100)
        .saturating_sub(1)
        .min(sorted.len() - 1);
    sorted[idx]
}

/// Sent-but-unacked accounting: (sequence, wire bytes, sent micros)
/// oldest-first. Sent micros is stamped at channel.send return; 0 means
/// not yet stamped (send in flight).
#[derive(Default)]
struct InflightState {
    queue: VecDeque<(u64, usize, u64)>,
    bytes: usize,
    oldest_at: Option<Instant>,
    forgiven_bytes: usize,
    retired: HashMap<(u64, u64), usize>,
    fetched_ages_us: VecDeque<u64>,
    upload_ages_us: VecDeque<u64>,
}

pub struct FrameStream {
    inner: Mutex<Option<tauri::ipc::Channel<InvokeResponseBody>>>,
    /// Frames handed to the channel since attach (for diagnostics).
    sent: AtomicU64,
    /// Frames delivered to the channel since boot (lifetime).
    lifetime_sent: AtomicU64,
    /// Identity of the currently attached context (1 = canonical live).
    context_id: AtomicU64,
    /// Monotonic publication sequence for this attachment. Reset on attach,
    /// NEVER on generation change: sequence ordering survives supersession.
    sequence: AtomicU64,
    /// Sent-but-unacked (sequence, bytes) accounting for the in-flight bound.
    inflight: Mutex<InflightState>,
    /// Entries forgiven after `UNACKED_FORGIVE_AFTER` (diagnostics).
    inflight_forgiven: AtomicU64,
    /// OAMR per-instance accounting of bytes still potentially retained by
    /// the Tauri IPC queue (`st.bytes + st.forgiven_bytes`). Converted
    /// `forgiven_bytes` on detach remain charged; `Drop` zeroes the instance.
    inflight_accounting: ner_protocol::resource_pressure::SubsystemAccounting,
}

impl Default for FrameStream {
    fn default() -> Self {
        Self {
            inner: Mutex::new(None),
            sent: AtomicU64::new(0),
            lifetime_sent: AtomicU64::new(0),
            context_id: AtomicU64::new(0),
            sequence: AtomicU64::new(0),
            inflight: Mutex::new(InflightState::default()),
            inflight_forgiven: AtomicU64::new(0),
            inflight_accounting: ner_protocol::resource_pressure::SubsystemAccounting::new(
                ner_protocol::resource_pressure::SubsystemMemory::FrameStreamInflight,
            ),
        }
    }
}

impl FrameStream {
    pub fn new() -> Self {
        Self::default()
    }

    /// Attach a JavaScript channel (`"__CHANNEL__:N"`, the wire id the
    /// frontend registers with `transformCallback`). Replaces any attached
    /// channel — attach is idempotent and the newest wins, exactly one
    /// pipeline is ever live.
    pub fn attach(&self, webview: Webview, channel_id: JavaScriptChannelId) -> u64 {
        let channel = channel_id.channel_on(webview);
        let context_id = next_context_id();
        let mut guard = self.inner.lock();
        *guard = Some(channel);
        self.reset_inflight();
        self.sent.store(0, Ordering::Relaxed);
        self.sequence.store(0, Ordering::Release);
        self.context_id.store(context_id, Ordering::Release);
        tracing::info!(
            context_id,
            "[FRAME-STREAM] stream attached — one authoritative preview pipeline is live"
        );
        context_id
    }

    /// Attach a raw channel (the test/integration seam). Installing a
    /// channel directly exercises the exact same delivery path the frontend
    /// drives over IPC — no webview required.
    #[cfg(test)]
    pub fn attach_channel(&self, channel: tauri::ipc::Channel<InvokeResponseBody>) -> u64 {
        let context_id = next_context_id();
        let mut guard = self.inner.lock();
        *guard = Some(channel);
        self.reset_inflight();
        self.sent.store(0, Ordering::Relaxed);
        self.sequence.store(0, Ordering::Release);
        self.context_id.store(context_id, Ordering::Release);
        context_id
    }

    /// The context id of the current attachment. Producers stamp it into
    /// every frame so a frame from a detached attachment cannot be presented.
    /// Sequence assigned by the most recent `send_rgba`. Used to register the
    /// Phase 5 sidecar entry atomically-adjacent to publication.
    pub fn last_sequence(&self) -> u64 {
        self.sequence.load(Ordering::Relaxed)
    }

    pub fn context_id(&self) -> u64 {
        self.context_id.load(Ordering::Acquire)
    }

    /// Detach the channel (app shutdown, preview hard-off). No frame ever
    /// reaches a detached stream again.
    pub fn detach(&self) {
        let mut guard = self.inner.lock();
        *guard = None;
        self.reset_inflight();
        tracing::info!("[FRAME-STREAM] stream detached");
    }

    /// R12: detach only if `context_id` is still the live attachment. A canvas
    /// unmounting must not tear down a newer canvas's stream; without this
    /// guard a remount/compare view could detach another context's frames.
    pub fn detach_if_context(&self, context_id: u64) -> bool {
        let mut guard = self.inner.lock();
        if guard.is_none() || self.context_id.load(Ordering::Acquire) != context_id {
            return false;
        }
        *guard = None;
        self.reset_inflight();
        tracing::info!(
            context_id,
            "[FRAME-STREAM] stream detached for its own context"
        );
        true
    }

    /// True while a channel is attached and the JS side is the live consumer.
    pub fn is_attached(&self) -> bool {
        self.inner.lock().is_some()
    }

    /// Frames handed to the channel for the current attachment.
    pub fn sent(&self) -> u64 {
        self.sent.load(Ordering::Relaxed)
    }

    /// Lifetime frame count (diagnostics).
    pub fn lifetime_sent(&self) -> u64 {
        self.lifetime_sent.load(Ordering::Relaxed)
    }

    fn reset_inflight(&self) {
        let mut st = self.inflight.lock();
        // Outstanding queue bytes become "forgiven" accounting: their
        // payloads may still sit in the Tauri queue (dead context entries
        // are never fetched), so they must keep counting against the hard
        // cap across detach/attach cycles. Only acks release hard budget.
        let context = self.context_id.load(Ordering::Acquire);
        while let Some((sequence, bytes, _)) = st.queue.pop_front() {
            st.retired.insert((context, sequence), bytes);
            st.forgiven_bytes = st.forgiven_bytes.saturating_add(bytes);
        }
        st.bytes = 0;
        st.oldest_at = None;
        st.fetched_ages_us.clear();
        st.upload_ages_us.clear();
        self.sync_inflight_accounting(&st);
    }

    fn sync_inflight_accounting(&self, st: &InflightState) {
        // Only acks release budget; detach and forgive merely move bytes
        // between `bytes` and `forgiven_bytes`, leaving the retained total
        // unchanged because Tauri may still hold the message payloads.
        self.inflight_accounting
            .set((st.bytes + st.forgiven_bytes) as u64);
    }

    /// Record a frontend acknowledgement (`octavius_preview_ack`): release
    /// only the matching frame in its attachment context.
    /// Unknown/duplicate acks are harmless (no matching entries).
    pub fn note_ack(&self, context_id: u64, sequence: u64) {
        self.note_ack_kind(context_id, sequence, AckKind::Upload);
    }

    /// Fetch-receipt acknowledgement (`octavius_preview_fetched`): same
    /// release semantics as `note_ack`, recorded in the fetched-age ring.
    pub fn note_ack_fetched(&self, context_id: u64, sequence: u64) {
        self.note_ack_kind(context_id, sequence, AckKind::Fetched);
    }

    /// Release semantics shared by both ack kinds (diagnostic Track B):
    /// identical budget release, separate age statistics per kind. Ages
    /// sample stamped entries only; duplicate acks find no entries and
    /// therefore record nothing.
    pub fn note_ack_kind(&self, context_id: u64, sequence: u64, kind: AckKind) {
        // Serialize context changes with accounting. Acknowledgements only
        // release the exact frame received, including retired attachments.
        let _channel = self.inner.lock();
        let now = process_clock_micros();
        let mut st = self.inflight.lock();
        let mut released = 0u64;
        if let Some(bytes) = st.retired.remove(&(context_id, sequence)) {
            st.forgiven_bytes = st.forgiven_bytes.saturating_sub(bytes);
            released += 1;
        } else if context_id == self.context_id.load(Ordering::Acquire) {
            if let Some(pos) = st.queue.iter().position(|entry| entry.0 == sequence) {
                let (_, bytes, sent_micros) = st.queue.remove(pos).expect("position checked");
                released += 1;
                st.bytes = st.bytes.saturating_sub(bytes);
                if sent_micros > 0 {
                    let age = now.saturating_sub(sent_micros);
                    match kind {
                        AckKind::Fetched => push_age(&mut st.fetched_ages_us, age),
                        AckKind::Upload => push_age(&mut st.upload_ages_us, age),
                    }
                }
            }
        }
        if st.queue.is_empty() {
            st.oldest_at = None;
        }
        self.sync_inflight_accounting(&st);
        if released > 0 {
            let kind_label = match kind {
                AckKind::Fetched => "fetched",
                AckKind::Upload => "upload",
            };
            crate::mds::on_frame_stream_ack(kind_label, sequence, released, st.queue.len() as u64);
        }
    }

    /// Stamp the send-return time for a tracked sequence (diagnostics).
    /// Called after a successful channel.send; a racing ack that arrives
    /// first simply records no age sample for that entry.
    fn inflight_stamp_sent(&self, sequence: u64) {
        // max(1): elapsed can round to 0 at first init; 0 means unstamped.
        let now = process_clock_micros().max(1);
        let mut st = self.inflight.lock();
        if let Some(entry) = st.queue.iter_mut().find(|e| e.0 == sequence) {
            entry.2 = now;
        }
    }

    /// Ack-age percentiles (p50, p95) and count for one ack kind.
    pub fn ack_age_stats(&self, kind: AckKind) -> (u64, u64, u64, u64) {
        let st = self.inflight.lock();
        let ring = match kind {
            AckKind::Fetched => &st.fetched_ages_us,
            AckKind::Upload => &st.upload_ages_us,
        };
        if ring.is_empty() {
            return (0, 0, 0, 0);
        }
        let mut sorted: Vec<u64> = ring.iter().copied().collect();
        sorted.sort_unstable();
        (
            percentile_us(&sorted, 50),
            percentile_us(&sorted, 95),
            sorted[sorted.len() - 1],
            ring.len() as u64,
        )
    }

    /// Tracked sent-but-unacked entry count (diagnostics).
    pub fn inflight_count(&self) -> u64 {
        self.inflight.lock().queue.len() as u64
    }

    /// Sent-but-unacked ORPV bytes currently accounted (diagnostics +
    /// delivery pre-check). Channel-retained memory tracks this closely:
    /// entries leave the Tauri queue at JS fetch, acks follow upload.
    pub fn inflight_bytes(&self) -> usize {
        self.inflight.lock().bytes
    }

    /// Entries forgiven after `UNACKED_FORGIVE_AFTER` (diagnostics).
    pub fn inflight_forgiven(&self) -> u64 {
        self.inflight_forgiven.load(Ordering::Relaxed)
    }

    /// Read-only congestion check for the delivery loop (skip the tap copy
    /// when the channel backlog is already at the soft cap). The send
    /// path re-checks authoritatively under the channel guard.
    pub fn inflight_full(&self, frame_bytes: usize) -> bool {
        self.inflight.lock().bytes + frame_bytes > MAX_INFLIGHT_BYTES_SOFT
    }

    /// Admit one outbound frame of `frame_bytes` under sequence `sequence`.
    /// Forgives aged entries (fetched-but-rejected frames never ack) until
    /// the frame fits the soft cap; refuses beyond the hard cap always.
    fn inflight_admit(&self, sequence: u64, frame_bytes: usize) -> bool {
        let mut st = self.inflight.lock();
        while st.bytes + frame_bytes > MAX_INFLIGHT_BYTES_SOFT {
            let aged = st
                .oldest_at
                .map(|t| t.elapsed() >= UNACKED_FORGIVE_AFTER)
                .unwrap_or(false);
            if !aged {
                break;
            }
            let Some((seq, bytes, _)) = st.queue.front().copied() else {
                break;
            };
            if st.forgiven_bytes + bytes > MAX_FORGIVEN_BYTES {
                break;
            }
            st.queue.pop_front();
            st.bytes = st.bytes.saturating_sub(bytes);
            st.forgiven_bytes += bytes;
            st.retired.insert((self.context_id.load(Ordering::Acquire), seq), bytes);
            self.inflight_forgiven.fetch_add(1, Ordering::Relaxed);
            if st.queue.is_empty() {
                st.oldest_at = None;
                break;
            }
        }
        if st.bytes + st.forgiven_bytes + frame_bytes > MAX_INFLIGHT_BYTES_HARD {
            return false;
        }
        if st.bytes > 0 && st.bytes + frame_bytes > MAX_INFLIGHT_BYTES_SOFT {
            return false;
        }
        if st.oldest_at.is_none() {
            st.oldest_at = Some(Instant::now());
        }
        st.queue.push_back((sequence, frame_bytes, 0));
        st.bytes += frame_bytes;
        self.sync_inflight_accounting(&st);
        true
    }

    /// Undo an admission whose send failed after the gate (allocation
    /// refusal, dead channel): remove the tracked entry if still present.
    fn inflight_retract(&self, sequence: u64) {
        let mut st = self.inflight.lock();
        if let Some(pos) = st.queue.iter().position(|&(seq, _, _)| seq == sequence) {
            let (_, bytes, _) = st.queue.remove(pos).expect("position checked");
            st.bytes = st.bytes.saturating_sub(bytes);
            if st.queue.is_empty() {
                st.oldest_at = None;
            }
            self.sync_inflight_accounting(&st);
        }
    }

    /// Hand one frame to the frontend.
    ///
    /// `pixels` is RGBA8, exactly `width * height * 4` bytes — the caller
    /// provides it from the CPU readback; a GPU-only frame carries
    /// `rendered.texture` this function cannot ship over IPC and reports
    /// `NotAttached`-adjacent failure via the zero-length return.
    pub fn send_rgba(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
        identity: &FramePublishIdentity,
    ) -> StreamSend {
        self.send_rgba_inner(width, height, pixels, identity, |_, _| {}).0
    }

    /// Variant of `send_rgba` that atomically captures the assigned stream
    /// sequence when `StreamSend::Sent` succeeds, enabling exact ack correlation.
    pub fn send_rgba_sequenced(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
        identity: &FramePublishIdentity,
    ) -> (StreamSend, Option<u64>) {
        let (outcome, seq) = self.send_rgba_inner(width, height, pixels, identity, |_, _| {});
        let seq = if outcome == StreamSend::Sent { Some(seq) } else { None };
        (outcome, seq)
    }

    /// Phase 5: atomically assign the ORPV sequence, register the sidecar
    /// composition identity under that SAME sequence, and send. Passing the
    /// sequence into the registration closure removes the read-after-send race
    /// between a still and a concurrent live frame.
    pub fn send_rgba_with_composition(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
        identity: &FramePublishIdentity,
        sidecar: &crate::monitor_presentation::PresentationSidecar,
        mut composition: crate::monitor_presentation::CompositionIdentity,
    ) -> (StreamSend, u64) {
        self.send_rgba_inner(width, height, pixels, identity, |sequence, sent| {
            if sent {
                composition.sequence = sequence;
                sidecar.register(identity.context_id, sequence, composition);
            }
        })
    }

    fn send_rgba_inner<F>(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
        identity: &FramePublishIdentity,
        on_sequence: F,
    ) -> (StreamSend, u64)
    where
        F: FnOnce(u64, bool),
    {
        debug_assert_eq!(
            pixels.len(),
            (width as usize) * (height as usize) * 4,
            "RGBA buffer must be exactly width*height*4"
        );
        // Hold the channel guard across the send. The old take/send/reinsert
        // pattern let a concurrent attach install a new channel that was then
        // overwritten by the old one being reinserted — a stale attachment
        // could silently replace a newer one. One guard makes ownership
        // atomic for the whole delivery; attach/detach simply wait.
        let mut guard = self.inner.lock();
        let Some(channel) = guard.as_ref() else {
            return (StreamSend::NotAttached, 0);
        };
        let sequence = self.sequence.fetch_add(1, Ordering::AcqRel) + 1;
        // In-flight bound: refuse BEFORE allocating/copying when the
        // channel backlog (sent-but-unacked bytes) is at budget. The
        // caller drops this preview frame; the next take gets the newest.
        if !self.inflight_admit(sequence, HEADER_LEN + pixels.len()) {
            return (StreamSend::Backpressured, 0);
        }
        // MEASUREMENT ONLY: copy timing starts before allocation so the
        // reserve cost is attributed to ipc_copy, not lost between phases.
        let copy_started = std::time::Instant::now();
        let mut message = Vec::new();
        if let Err(err) = message.try_reserve_exact(HEADER_LEN + pixels.len()) {
            self.inflight_retract(sequence);
            ner_protocol::resource_pressure::record_allocation_pressure(
                ner_protocol::resource_pressure::AllocationPressure {
                    tag: "frame_stream_orpv",
                    requested_bytes: HEADER_LEN + pixels.len(),
                },
            );
            tracing::error!(
                target: "native_preview",
                subsystem = "frame_stream",
                requested_bytes = HEADER_LEN + pixels.len(),
                width = width,
                height = height,
                purpose = "orpv_frame_delivery",
                error = %err,
                "[FRAME-STREAM] failed to allocate ORPV frame; dropping"
            );
            return (StreamSend::NotAttached, 0);
        }
        write_header(
            &mut message,
            width,
            height,
            FLAG_GPU_READBACK,
            identity,
            sequence,
        );
        // MEASUREMENT ONLY: full-frame copy and channel-send are timed
        // separately so the accumulator can attribute IPC cost correctly.
        message.extend_from_slice(pixels);
        let copy_us = copy_started.elapsed().as_micros() as u64;

        // Stage D: the real ORPV wire byte count, measured at the send site.
        let wire_bytes = message.len() as u64;
        let send_started = std::time::Instant::now();
        let sent = matches!(channel.send(InvokeResponseBody::Raw(message)), Ok(()));
        let send_us = send_started.elapsed().as_micros() as u64;
        ner_protocol::perf::note_ipc(copy_us, send_us);
        let outcome = if sent {
            self.inflight_stamp_sent(sequence);
            ner_protocol::perf::perf().orpv_payload(wire_bytes);
            self.sent.fetch_add(1, Ordering::Relaxed);
            self.lifetime_sent.fetch_add(1, Ordering::Relaxed);
            StreamSend::Sent
        } else {
            self.inflight_retract(sequence);
            tracing::warn!("[FRAME-STREAM] channel rejected the frame; detaching stream");
            *guard = None;
            StreamSend::Dead
        };
        on_sequence(sequence, sent);
        crate::mds::on_frame_stream_send(
            width,
            height,
            wire_bytes,
            copy_us,
            send_us,
            sequence,
            identity,
            if sent {
                octavius_mds::schema::Outcome::Ok
            } else {
                octavius_mds::schema::Outcome::Error
            },
            if sent {
                octavius_mds::schema::ErrorClass::None
            } else {
                octavius_mds::schema::ErrorClass::Ipc
            },
        );
        (outcome, sequence)
    }

    /// Push one rendered frame's CPU pixels to the frontend.
    pub fn send_frame(&self, frame: &RenderedFrame, identity: &FramePublishIdentity) -> StreamSend {
        if frame.rgba.is_empty() {
            // GPU-only frames are not streamable — the live context asks
            // for readback while the stream is attached, so reaching here
            // always carries pixels.
            return StreamSend::NotAttached;
        }
        self.send_rgba(frame.width, frame.height, &frame.rgba, identity)
    }

    /// Phase 5 live path: atomic sequence assignment + sidecar registration.
    pub fn send_frame_with_composition(
        &self,
        frame: &RenderedFrame,
        identity: &FramePublishIdentity,
        sidecar: &crate::monitor_presentation::PresentationSidecar,
        composition: crate::monitor_presentation::CompositionIdentity,
    ) -> (StreamSend, u64) {
        if frame.rgba.is_empty() {
            return (StreamSend::NotAttached, 0);
        }
        self.send_rgba_with_composition(frame.width, frame.height, &frame.rgba, identity, sidecar, composition)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview_identity::{
        PreviewContextKind, FRAME_MAGIC, FRAME_VERSION,
    };
    use std::sync::{Arc, Mutex};

    #[test]
    fn phase5_sidecar_registration_uses_the_wire_sequence() {
        use crate::monitor_presentation::{CompositionIdentity, PresentationSidecar};
        let (channel, captured) = capturing_channel();
        let stream = FrameStream::new();
        let context_id = stream.attach_channel(channel);
        let sidecar = PresentationSidecar::default();
        let composition = CompositionIdentity {
            kind: identity().kind.as_u32(), context_id, generation: 1, revision: 1,
            frame_index: 7, timestamp_us: 30_000, sequence: 0, structure: vec![],
            frame_position: Default::default(),
        };
        let mut wire_identity = identity();
        wire_identity.context_id = context_id; // global next_context_id is shared across tests
        let (outcome, sequence) = stream.send_rgba_with_composition(
            2, 1, &[1, 2, 3, 4, 5, 6, 7, 8], &wire_identity, &sidecar, composition,
        );
        assert_eq!(outcome, StreamSend::Sent);
        assert_eq!(sequence, 1, "first frame after attach is sequence 1");
        assert!(sidecar.lookup(context_id, sequence).is_some(), "registered under the WIRE sequence");
        assert!(sidecar.lookup(context_id, 0).is_none(), "never registered under 0");
        // The header carries the same sequence the sidecar used.
        let bytes = captured.lock().unwrap();
        let header_seq = u64::from_le_bytes(bytes[0][48..56].try_into().unwrap());
        assert_eq!(header_seq, sequence, "wire and sidecar sequence must agree");
    }

    fn identity() -> FramePublishIdentity {
        FramePublishIdentity {
            kind: PreviewContextKind::Live,
            context_id: 1,
            generation: 1,
            revision: 1,
            frame_index: 1,
            timestamp_us: 33_333,
        }
    }

    fn capturing_channel() -> (
        tauri::ipc::Channel<InvokeResponseBody>,
        Arc<Mutex<Vec<Vec<u8>>>>,
    ) {
        let captured = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
        let sink = captured.clone();
        let channel = tauri::ipc::Channel::new(move |body| {
            match body {
                InvokeResponseBody::Raw(bytes) => {
                    sink.lock().expect("captured sink poisoned").push(bytes);
                }
                InvokeResponseBody::Json(_) => {
                    panic!("frame stream must send raw bytes, not JSON")
                }
            }
            Ok(())
        });
        (channel, captured)
    }

    /// The frame stream must deliver exactly one "ORPV" message per frame,
    /// with the exact pixel payload, in attach order.
    #[test]
    fn send_rgba_delivers_one_message_per_frame() {
        let stream = FrameStream::new();
        let (channel, captured) = capturing_channel();
        stream.attach_channel(channel);

        let rgba = vec![0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
        assert_eq!(StreamSend::Sent, stream.send_rgba(2, 1, &rgba, &identity()));
        assert_eq!(StreamSend::Sent, stream.send_rgba(2, 1, &rgba, &identity()));
        assert_eq!(2, stream.sent());
        assert!(stream.is_attached());

        let messages = captured.lock().unwrap();
        assert_eq!(2, messages.len());
        for msg in messages.iter() {
            assert_eq!(HEADER_LEN + 8, msg.len());
            assert_eq!(&FRAME_MAGIC.to_le_bytes(), &msg[0..4]);
            assert_eq!(FRAME_VERSION, u32::from_le_bytes(msg[4..8].try_into().unwrap()));
            assert_eq!(2, u32::from_le_bytes(msg[8..12].try_into().unwrap()));
            assert_eq!(1, u32::from_le_bytes(msg[12..16].try_into().unwrap()));
            assert_eq!(rgba, msg[HEADER_LEN..]);
        }
    }

    /// In-flight bound: sends refuse with Backpressured once sent-but-unacked
    /// bytes exceed the soft cap, and an ack frees budget again. Guards the
    /// 2026-12-10 retention fix (unbounded ChannelDataIpcQueue growth).
    #[test]
    fn inflight_gate_blocks_at_soft_cap_and_ack_releases() {
        let stream = FrameStream::new();
        let (channel, _captured) = capturing_channel();
        let context_id = stream.attach_channel(channel);
        // 8 MiB frames: soft cap 64 MiB admits exactly 7 without acks
        // (7 × (8 MiB + 72 B header) fits; the 8th crosses the cap).
        let rgba = vec![7u8; 2048 * 1024 * 4];
        for i in 0..7 {
            assert_eq!(
                StreamSend::Sent,
                stream.send_rgba(2048, 1024, &rgba, &identity()),
                "send {i} must fit the soft cap"
            );
        }
        assert_eq!(
            StreamSend::Backpressured,
            stream.send_rgba(2048, 1024, &rgba, &identity())
        );
        assert!(stream.inflight_full(rgba.len()));
        // Ack the first two sequences: one more frame fits.
        stream.note_ack(context_id, 1);
        stream.note_ack(context_id, 2);
        assert_eq!(
            StreamSend::Sent,
            stream.send_rgba(2048, 1024, &rgba, &identity())
        );
        // Wrong-context ack must not release budget.
        let before = stream.inflight_bytes();
        stream.note_ack(context_id + 999, 9);
        assert_eq!(before, stream.inflight_bytes());
    }

    /// Track B diagnostics: fetched and upload ack ages land in separate
    /// rings; duplicate acks record nothing; gauges track releases.
    #[test]
    fn ack_ages_separate_by_kind_and_duplicates_record_nothing() {
        let stream = FrameStream::new();
        let (channel, _captured) = capturing_channel();
        let context_id = stream.attach_channel(channel);
        let rgba = vec![7u8; 64 * 64 * 4];
        for _ in 0..3 {
            assert_eq!(
                StreamSend::Sent,
                stream.send_rgba(64, 64, &rgba, &identity())
            );
        }
        assert_eq!(stream.inflight_count(), 3);
        stream.note_ack_fetched(context_id, 1);
        let (f_p50, _f95, _fmax, f_count) = stream.ack_age_stats(AckKind::Fetched);
        assert_eq!(f_count, 1);
        assert!(f_p50 < 5_000_000, "fetched age sane: {f_p50}");
        assert_eq!(stream.ack_age_stats(AckKind::Upload).3, 0);
        // Duplicate fetched ack: no new sample, no underflow.
        stream.note_ack_fetched(context_id, 1);
        assert_eq!(stream.ack_age_stats(AckKind::Fetched).3, 1);
        // Each upload ack releases its own frame into the upload ring.
        stream.note_ack(context_id, 2);
        stream.note_ack(context_id, 3);
        assert_eq!(stream.ack_age_stats(AckKind::Upload).3, 2);
        assert_eq!(stream.inflight_count(), 0);
        assert_eq!(stream.inflight_bytes(), 0);
    }

    #[test]
    fn retired_ack_cannot_release_a_new_attachment_frame() {
        let stream = FrameStream::new();
        let (channel, _) = capturing_channel();
        let old = stream.attach_channel(channel);
        let rgba = vec![7u8; 64 * 64 * 4];
        assert_eq!(stream.send_rgba(64, 64, &rgba, &identity()), StreamSend::Sent);
        let (channel, _) = capturing_channel();
        let current = stream.attach_channel(channel);
        assert_ne!(old, current);
        assert_eq!(stream.send_rgba(64, 64, &rgba, &identity()), StreamSend::Sent);
        let current_bytes = stream.inflight_bytes();
        stream.note_ack_fetched(old, 1);
        stream.note_ack_fetched(old, 1);
        assert_eq!(stream.inflight_bytes(), current_bytes);
        assert_eq!(stream.inflight.lock().forgiven_bytes, 0);
        stream.note_ack_fetched(current, 1);
        assert_eq!(stream.inflight_bytes(), 0);
    }

    /// Percentile helper matches nearest-rank hand computation.
    #[test]
    fn ack_age_percentile_matches_hand_computation() {
        let sorted = [10u64, 20, 30, 40];
        assert_eq!(percentile_us(&sorted, 50), 20);
        assert_eq!(percentile_us(&sorted, 95), 40);
        assert_eq!(percentile_us(&[], 50), 0);
    }

    /// Detach clears age rings with the inflight reset (Track B test 6).
    #[test]
    fn ack_age_rings_clear_on_detach() {
        let stream = FrameStream::new();
        let (channel, _captured) = capturing_channel();
        let context_id = stream.attach_channel(channel);
        let rgba = vec![7u8; 64 * 64 * 4];
        assert_eq!(
            StreamSend::Sent,
            stream.send_rgba(64, 64, &rgba, &identity())
        );
        stream.note_ack(context_id, 1);
        assert_eq!(stream.ack_age_stats(AckKind::Upload).3, 1);
        stream.detach();
        assert_eq!(stream.ack_age_stats(AckKind::Upload).3, 0);
        assert_eq!(stream.ack_age_stats(AckKind::Fetched).3, 0);
    }

    /// Forgiveness releases budget without recording ack-age samples:
    /// forgiven entries were never acked, so no age may be invented.
    #[test]
    fn forgiveness_records_no_ack_age_samples() {
        let stream = FrameStream::new();
        let (channel, _captured) = capturing_channel();
        let _ctx = stream.attach_channel(channel);
        let rgba = vec![7u8; 2048 * 1024 * 4];
        for _ in 0..7 {
            assert_eq!(
                StreamSend::Sent,
                stream.send_rgba(2048, 1024, &rgba, &identity())
            );
        }
        {
            let mut st = stream.inflight.lock();
            st.oldest_at = Some(
                std::time::Instant::now() - std::time::Duration::from_secs(5),
            );
        }
        assert_eq!(
            StreamSend::Sent,
            stream.send_rgba(2048, 1024, &rgba, &identity())
        );
        assert_eq!(stream.inflight_forgiven(), 1);
        assert_eq!(stream.ack_age_stats(AckKind::Upload).3, 0);
        assert_eq!(stream.ack_age_stats(AckKind::Fetched).3, 0);
    }

    /// Forgiveness is cumulative-budgeted: aged entries free accounting so
    /// fetched-but-rejected frames cannot stall delivery, but a dead
    /// consumer cannot trickle-admit forever — once the cumulative
    /// forgiven budget is spent the gate stays closed without acks.
    #[test]
    fn inflight_forgiveness_is_cumulative_budgeted() {
        let stream = FrameStream::new();
        let (channel, _captured) = capturing_channel();
        let _ctx = stream.attach_channel(channel);
        let rgba = vec![7u8; 2048 * 1024 * 4];
        for _ in 0..7 {
            assert_eq!(
                StreamSend::Sent,
                stream.send_rgba(2048, 1024, &rgba, &identity())
            );
        }
        // Age the oldest entry, then each send forgives exactly one entry
        // (8 MiB + header) until the 64 MiB cumulative budget is spent:
        // 7 full forgives fit (8th would cross by the 72 B header).
        for round in 0..7 {
            {
                let mut st = stream.inflight.lock();
                st.oldest_at = Some(
                    std::time::Instant::now() - std::time::Duration::from_secs(5),
                );
            }
            assert_eq!(
                StreamSend::Sent,
                stream.send_rgba(2048, 1024, &rgba, &identity()),
                "forgive round {round} must admit"
            );
        }
        assert_eq!(7, stream.inflight_forgiven());
        // Budget spent: aging the oldest no longer admits.
        {
            let mut st = stream.inflight.lock();
            st.oldest_at = Some(std::time::Instant::now() - std::time::Duration::from_secs(5));
        }
        assert_eq!(
            StreamSend::Backpressured,
            stream.send_rgba(2048, 1024, &rgba, &identity())
        );
    }

    /// The hard bound is process-lifetime: detach/attach cycles cannot
    /// launder unacked bytes back into fresh budget. Orphaned Tauri-queue
    /// payloads from dead contexts keep counting against the hard cap.
    #[test]
    fn inflight_hard_cap_survives_reattach() {
        let stream = FrameStream::new();
        let (channel, _captured) = capturing_channel();
        stream.attach_channel(channel);
        let rgba = vec![7u8; 2048 * 1024 * 4];
        for _ in 0..7 {
            assert_eq!(
                StreamSend::Sent,
                stream.send_rgba(2048, 1024, &rgba, &identity())
            );
        }
        // Simulate a session that already forgave most of its hard budget.
        {
            let mut st = stream.inflight.lock();
            st.forgiven_bytes = MAX_INFLIGHT_BYTES_HARD - 16 * 1024 * 1024;
        }
        // Remount: queue bytes (7 frames) fold into forgiven accounting,
        // pushing hard outstanding past the cap.
        let (channel2, _c2) = capturing_channel();
        stream.attach_channel(channel2);
        assert_eq!(
            StreamSend::Backpressured,
            stream.send_rgba(2048, 1024, &rgba, &identity())
        );
        // Detach + reattach again: still refused (no laundering).
        stream.detach();
        let (channel3, _c3) = capturing_channel();
        stream.attach_channel(channel3);
        assert_eq!(
            StreamSend::Backpressured,
            stream.send_rgba(2048, 1024, &rgba, &identity())
        );
    }

    /// Two attaches in a row: the second channel receives frames, the first
    /// receives nothing further — exactly one pipeline is ever live.
    #[test]
    fn reattach_replaces_the_stream() {
        let stream = FrameStream::new();
        let (first, first_captured) = capturing_channel();
        let (second, second_captured) = capturing_channel();
        stream.attach_channel(first);
        stream.send_rgba(1, 1, &[1, 2, 3, 4], &identity());
        stream.attach_channel(second);
        assert_eq!(StreamSend::Sent, stream.send_rgba(1, 1, &[5, 6, 7, 8], &identity()));

        assert_eq!(1, first_captured.lock().unwrap().len());
        assert_eq!(1, second_captured.lock().unwrap().len());
    }

    /// Publication sequence is monotonic across generation changes within one
    /// attachment; a new attachment gets a fresh context id and sequence.
    #[test]
    fn sequence_survives_generations_and_reattach_starts_new_context() {
        let stream = FrameStream::new();
        let (first, first_captured) = capturing_channel();
        let context_id = stream.attach_channel(first);
        let mut id = identity();
        id.context_id = context_id;
        stream.send_rgba(1, 1, &[1, 2, 3, 4], &id);
        id.generation = 99;
        stream.send_rgba(1, 1, &[5, 6, 7, 8], &id);

        let (second, second_captured) = capturing_channel();
        let new_context_id = stream.attach_channel(second);
        assert_ne!(context_id, new_context_id);
        id.context_id = new_context_id;
        id.generation = 1;
        stream.send_rgba(1, 1, &[9, 9, 9, 9], &id);

        let first_msgs = first_captured.lock().unwrap();
        assert_eq!(2, first_msgs.len());
        assert_eq!(1, u64::from_le_bytes(first_msgs[0][48..56].try_into().unwrap()));
        assert_eq!(2, u64::from_le_bytes(first_msgs[1][48..56].try_into().unwrap()));
        assert_eq!(
            context_id,
            u64::from_le_bytes(first_msgs[0][24..32].try_into().unwrap())
        );
        drop(first_msgs);

        let second_msgs = second_captured.lock().unwrap();
        assert_eq!(1, second_msgs.len());
        assert_eq!(1, u64::from_le_bytes(second_msgs[0][48..56].try_into().unwrap()));
        assert_eq!(
            new_context_id,
            u64::from_le_bytes(second_msgs[0][24..32].try_into().unwrap())
        );
    }

    /// A detached stream refuses frames until re-attached.
    #[test]
    fn detached_stream_delivers_nothing() {
        let stream = FrameStream::new();
        let (channel, captured) = capturing_channel();
        stream.attach_channel(channel);
        stream.detach();
        assert_eq!(StreamSend::NotAttached, stream.send_rgba(1, 1, &[1, 2, 3, 4], &identity()));
        assert!(captured.lock().unwrap().is_empty());
        assert!(!stream.is_attached());

        let (again, again_captured) = capturing_channel();
        stream.attach_channel(again);
        assert_eq!(StreamSend::Sent, stream.send_rgba(1, 1, &[9, 9, 9, 9], &identity()));
        assert_eq!(1, again_captured.lock().unwrap().len());
    }

    /// A channel whose handler errors tears the stream down to `Dead` — the
    /// next call reports `NotAttached`, and the frame is reported lost.
    #[test]
    fn failing_channel_tears_the_stream_down() {
        let stream = FrameStream::new();
        let failing = tauri::ipc::Channel::new(|_body| -> tauri::Result<()> {
            Err(tauri::Error::InvalidArgs("frame_stream", "frame", serde_json::Error::io(
                std::io::Error::other("boom"),
            )))
        });
        stream.attach_channel(failing);
        assert_eq!(StreamSend::Dead, stream.send_rgba(1, 1, &[1, 2, 3, 4], &identity()));
        assert!(!stream.is_attached());
        assert_eq!(StreamSend::NotAttached, stream.send_rgba(1, 1, &[1, 2, 3, 4], &identity()));
    }

    #[test]
    fn oamr_charge_tracks_bytes_plus_forgiven_and_survives_detach() {
        use ner_protocol::resource_pressure::{aggregate_memory_snapshot, SubsystemMemory};
        let stream = FrameStream::new();
        let (channel, _captured) = capturing_channel();
        let context_id = stream.attach_channel(channel);
        let rgba = vec![0x5Au8; 64 * 1024];
        let sent = stream.send_rgba(128, 128, &rgba, &identity());
        assert_eq!(sent, StreamSend::Sent);
        let expected_local = stream.inflight_bytes() as u64;
        assert!(expected_local > 0);
        assert_eq!(stream.inflight_accounting.get(), expected_local);
        assert!(aggregate_memory_snapshot().frame_stream_inflight_bytes >= expected_local);

        // Detach moves outstanding bytes to forgiven_bytes (retained by Tauri);
        // OAMR charge must NOT drop to zero while forgiven_bytes remains.
        stream.detach();
        assert_eq!(stream.inflight_bytes(), 0);
        assert_eq!(stream.inflight_accounting.get(), expected_local);

        // Re-attach: forgiven charge persists across reset_inflight.
        let (channel2, _c2) = capturing_channel();
        let ctx2 = stream.attach_channel(channel2);
        assert_eq!(stream.inflight_accounting.get(), expected_local);
        assert_eq!(stream.inflight.lock().forgiven_bytes, expected_local as usize);
        let _ = ctx2;
        let _ = SubsystemMemory::FrameStreamInflight;
    }
}
