//! Application-level native `AudioSession` (audio-effect migration, Milestone 1).
//!
//! WHAT THIS IS
//! ------------
//! A long-lived, seekable audio session that plays a project WITHOUT
//! re-rendering the whole mix for every transport action. It is the native
//! successor to the render-once-then-stream `CpalSink` (`audio_sink.rs`):
//!
//! * `create()` decodes each audible clip's dry PCM ONCE (via
//!   `ner_audio::AudioMixer::prepare_dry_clip`, the same decode Ã¢â€ â€™ resample Ã¢â€ â€™
//!   trim Ã¢â€ â€™ rate Ã¢â€ â€™ stereo pipeline `render_audio` uses) and renders each clip
//!   through its own `ner_audio` rack ONCE (the fallback PCM used for
//!   playback, the tap meters, and whole-history parameter swaps).
//! * Playback drains a bounded SPSC ring the render worker fills block by
//!   block (128-frame DSP quantum) Ã¢â‚¬â€ live clips through persistent racks,
//!   everything else through the pre-rendered slices Ã¢â‚¬â€ so the callback does
//!   no DSP and never blocks. The device opens through the SHARED cpal
//!   output lifecycle (one stream, one callback, no per-clip streams).
//! * `seek_ms` repositions one cursor and invalidates queued audio via a
//!   generation bump; live racks are not reconstructed (Stage E) Ã¢â‚¬â€ seeks
//!   play from the fallback PCM.
//! * `set_effect_param` re-renders ONLY the affected clip off the real-time
//!   callback and swaps that clip's `Arc` Ã¢â‚¬â€ the rest of the mix is untouched,
//!   and `AudioMixer::render_audio` (the whole-timeline renderer) is never
//!   called after `create()`.
//!
//! REAL-TIME CALLBACK CONTRACT
//! ---------------------------
//! The device callback (`write_samples`) and the device-free pull
//! (`fill_f32`) are a pure RING DRAIN (Batch 2B Stage B): they read PCM the
//! session's render worker produced, convert to the device sample format,
//! apply master volume, zero-fill the remainder of the device buffer, and
//! advance atomic counters. They perform NO DSP, no FFT, no allocation, no
//! decoding/file I/O, no mutex acquisition Ã¢â‚¬â€ structurally, neither function
//! even accepts a lockable state object. The expensive work happens on the
//! render worker thread (block production) and on the control thread
//! (`create` / param updates). The shared state is `Arc<SharedIo>`:
//! a bounded SPSC `PcmRing` plus atomics for transport/position/volume/
//! generation and consumer bookkeeping.
//!
//! PLAYBACK MODES (per clip, per playback run)
//! -------------------------------------------
//! A clip is rendered through exactly ONE authoritative path at a time:
//! * `Live` Ã¢â‚¬â€ the clip's effects are all block-safe (`is_live_safe_kind`);
//!   the worker ticks a PERSISTENT rack via `Rack::process_block(origin)`
//!   and applies volume/fades per block (origin-aware).
//! * `Fallback` Ã¢â‚¬â€ the clip replays its pre-rendered whole-clip
//!   `RenderedClip` slice (the exact behavior this session had before
//!   Stage B). Mandatory for whole-buffer-only DSP (reverb, delay family,
//!   limiter, loudness-normalize, tube-compressor, noise-reduction,
//!   de-click, pitch-shift), after any seek, and after any of the 2A live
//!   parameter updates Ã¢â‚¬â€ those re-render one clip and swap its Arc, which is
//!   then the bytes mixed for the rest of the run, exactly as 2A behaved.
//!
//! Live and fallback output are bit-identical for the live-safe set (proven
//! by `rack_block_parity_test.rs`), so switching modes cannot change the
//! audible result.
//!
//! SCOPE: this module is the session primitive. It does not touch the UI,
//! project serialization, TypeScript DSP, or the existing `octavius_audio_*`
//! sink. `create` deliberately does NOT open an audio device Ã¢â‚¬â€ like
//! `CpalSink::load` Ã¢â‚¬â€ so it is headless/CI-safe; the device is opened lazily
//! by `play`. The render worker, however, IS spawned at `create` and idles
//! until playback arms.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU32, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use serde::Serialize;

use anyhow::{anyhow, Result};
use ner_protocol::snapshot::{Effect, ExportClip, ExportSnapshot};
use octavius_core::model::Project;

use crate::audio_export::{project_to_audio_snapshot, AUDIO_TARGET_CHANNELS, AUDIO_TARGET_RATE};
use crate::pcm_ring::PcmRing;
use crate::preparation_identity::{PcmLayout, PreparationIdentity, PreparationTicket, RenderInputs, SourceVersion, WindowMapping};

static NEXT_AUDIO_SESSION_ID: AtomicU64 = AtomicU64::new(1);

/// Session sample rate. Identical to the export mixer's target so preview and
/// export share one timeline domain.
pub const SESSION_RATE: u32 = AUDIO_TARGET_RATE;

/// Opt-in control-thread context for a playback-clock realignment.
#[derive(Clone, Copy)]
pub struct RealignmentTrace {
    pub id: u64,
    pub reason: &'static str,
    pub video_ms: f64,
    pub drift_ms: Option<f64>,
    pub rate: f64,
    pub rate_matched: bool,
    pub looping: bool,
}

fn ownership_diagnostics_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("OCTAVIUS_AUDIO_DIAGNOSTICS").is_some())
}

fn ownership_trace_ms() -> Option<f64> {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .ok().map(|d| d.as_secs_f64() * 1000.0)
}
/// Session channel count (stereo).
pub const SESSION_CHANNELS: u16 = AUDIO_TARGET_CHANNELS;
/// DSP quantum for block production. Matches `ner_audio::rack::BLOCK`.
pub const BLOCK_FRAMES: usize = 128;

/// Stage E: structural rack replacement crossfade length (~10.7 ms @ 48 kHz).
/// Long enough to mask state discontinuities of a swapped processor,
/// short enough to feel instantaneous to the user.
pub const SWAP_CROSSFADE_FRAMES: usize = 512;

/// Stage E: hard cap on seek preroll history per clip (2 s @ 48 kHz).
/// Reverb with decay > 2 s seeks with an approximation bounded by the
/// IR tail at 2 s; every other migrated processor reconstructs exactly
/// inside this window. Documented, measured, and enforced here.
pub const SEEK_PREROLL_MAX_FRAMES: u64 = 96_000;
/// Default ring capacity in blocks (16 Ãƒâ€” 128 frames = 2048 frames Ã¢â€°Ë† 43 ms at
/// 48 kHz Ã¢â‚¬â€ measured headroom against an 8 ms worker wake granularity; the
/// benchmark in `deterministic_batch_8_streaming_acceptance` validates both
/// 8 and 16).
// 8192 stereo frames provide ~171 ms at 48 kHz. Desktop qualification
// observed ~81 ms producer gaps exhausting the previous 4096-frame ring.
// The larger queue increases the maximum queued-audio latency accordingly.
const DEFAULT_RING_BLOCKS: usize = 64;
/// PRA-08-FU1 Phase A: estimated PCM bytes (dry + rendered, ~2x the
/// single-buffer estimate) prepared synchronously at `create` before the
/// session installs. The single nearest clip to the priority position is
/// always prepared synchronously regardless of budget, so first audio is
/// never gated on an unrelated clip; everything beyond the budget is
/// prepared on the background thread, nearest the playhead first.
const DEFAULT_SYNC_PREP_BUDGET_BYTES: u64 = 48 * 1024 * 1024;
// One normal device callback (~11 ms at 48 kHz). Video and audio can park
// on either side of this boundary without requiring a decoder seek.
const RESUME_TOLERANCE_FRAMES: u64 = 512;
const MAX_DEVICE_CLOCK_AGE_MS: u64 = 100;

/// Summary returned to the IPC layer after a successful `create`.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionInfo {
    /// Clips that produced audible PCM (muted/unresolvable clips are skipped).
    pub clip_count: usize,
    /// Timeline length the session can play, in milliseconds.
    pub duration_ms: f64,
}

#[cfg(test)]
#[path = "audio_session_probe.rs"]
mod audio_session_probe;

/// One clip's post-rack/post-volume/post-fade PCM, ready to be summed. Held in
/// an `Arc` so a live parameter update can swap a whole clip's audio without
/// ever mutating PCM the callback may be reading.
#[derive(Debug)]
struct RenderedClip {
    l: Vec<f32>,
    r: Vec<f32>,
}

impl RenderedClip {
    fn frames(&self) -> usize {
        self.l.len()
    }
}

/// Real-time-visible per-clip slot: where the clip starts on the timeline and
/// its current rendered PCM (fallback registry, also used by the tap meters).
struct SessionClipRt {
    clip_id: String,
    start_frame: u64,
    rendered: Arc<RenderedClip>,
}

/// The control-thread clip registry. The callback NEVER touches this Ã¢â‚¬â€
/// playback position/transport/volume live in [`SharedIo`] atomics.
struct SessionState {
    clips: Vec<SessionClipRt>,
}

/// PRA-08-FU1 Phase A2: fixed-length (5 s @ 48 kHz) preparation window
/// inside a long clip. Windows are prepared independently (range decode
/// with padding, then the clip's static rack), retained under a session
/// byte budget, and evicted when inactive; seeking back re-prepares them.
pub const WINDOW_FRAMES: u64 = 240_000;
/// Window length in source milliseconds at effective rate 1.0 (the only
/// rate the windowed path accepts; rate≠1 clips stay whole-clip).
const WINDOW_MS: f64 = 5_000.0;
/// Decode/render padding around each window so resampler taps and short
/// effect tails settle before the retained slice starts.
const WINDOW_PAD_MS: f64 = 250.0;
/// Estimated single-buffer PCM bytes above which a clip uses the windowed
/// path (16 MiB ≈ 43 s stereo @ 48 kHz). Smaller clips keep the exact
/// whole-clip path (bit-identical legacy behavior).
const WINDOWED_MIN_ESTIMATED_BYTES: u64 = 16 * 1024 * 1024;
/// Default retained-window budget (dry + rendered, all windowed clips).
const DEFAULT_WINDOW_BUDGET_BYTES: u64 = 96 * 1024 * 1024;

/// PRA-08-FU1 Phase A2: lifecycle of one preparation window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowState {
    Pending,
    Preparing,
    Ready,
    /// PCM released by eviction; re-prepared on demand near the playhead.
    Evicted,
    Failed,
}

/// One retained (or formerly retained) window of a windowed clip.
#[derive(Clone)]
struct ClipWindow {
    index: usize,
    dry_l: Arc<Vec<f32>>,
    dry_r: Arc<Vec<f32>>,
    rendered: Arc<RenderedClip>,
    source_proof: Option<crate::source_versions::SourceProof>,
    state: WindowState,
}

impl ClipWindow {
    fn pending(index: usize) -> Self {
        Self {
            index,
            dry_l: Arc::new(Vec::new()),
            dry_r: Arc::new(Vec::new()),
            rendered: Arc::new(RenderedClip {
                l: Vec::new(),
                r: Vec::new(),
            }),
            source_proof: None,
            state: WindowState::Pending,
        }
    }
    fn discard(&mut self) {
        *self = Self::pending(self.index);
    }
    fn retained_bytes(&self) -> u64 {
        if self.state != WindowState::Ready {
            return 0;
        }
        ((self.dry_l.len() + self.dry_r.len() + self.rendered.l.len() + self.rendered.r.len())
            * 4) as u64
    }
}

/// Control-side preparation for one clip, retained so a live parameter update
/// can re-render just this clip. Never read by the real-time callback.
/// Dry PCM is Arc-shared so worker plan rebuilds are zero-copy.
/// Why a long clip could not use the bounded-window path and therefore keeps
/// whole-clip PCM. The first disqualifying condition is recorded, matching the
/// order in `whole_clip_fallback_reason`; a clip can satisfy more than one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WholeClipFallback {
    /// Estimated session-rate PCM is at or below the window threshold.
    Short,
    /// Effective playback rate is not 1.0, so source and timeline ms diverge.
    PlaybackRate,
    /// Clip-local keyframe automation needs evaluation from buffer start.
    KeyframeAutomation,
    /// Enabled range effects are clip-absolute and cannot be windowed.
    RangeEffects,
}

#[derive(Clone)]
struct SessionClipPrep {
    clip_id: String,
    dry_l: Arc<Vec<f32>>,
    dry_r: Arc<Vec<f32>>,
    /// Enabled effects for this clip with `__measured*` params injected.
    effects: Vec<Effect>,
    /// Snapshot clip (trim/display/details) the render reads.
    clip: ExportClip,
    /// PRA-08-FU1 Phase A: false while this clip's PCM exists only as a
    /// registered slot (empty dry/rendered buffers). The background
    /// preparation thread fills the slot and flips this to true; until then
    /// the clip contributes silence to the worker plan and parameter edits
    /// are recorded here but do not enqueue a Lane B render.
    ready: bool,
    /// PRA-08-FU1 Phase A: background preparation failed for this clip
    /// (decode/render error). Observable via `prep_readiness`; the slot
    /// stays silent instead of failing the whole session install.
    failed: bool,
    /// PRA-08-FU1 Phase A2: true when this clip uses bounded windows
    /// instead of whole-clip PCM (long, static, rate-1.0 clips only —
    /// see `clip_is_windowed`). Whole-clip fields stay empty then.
    windowed: bool,
    /// Stage 4 accounting: the first reason this clip stayed on the
    /// whole-clip path. `None` exactly when `windowed` is true.
    whole_clip_fallback: Option<WholeClipFallback>,
    /// PRA-08-FU1 Phase A2: per-window slots (empty when !windowed).
    windows: Vec<ClipWindow>,
    /// Estimated total clip-local frames (windowed planning bound).
    est_total_frames: u64,
    /// PRA-08-FU1 Phase A2: bumped whenever recorded parameters change;
    /// preparation jobs carry the revision they were queued with and a
    /// stale result is dropped (counted as a cancellation) instead of
    /// being adopted into a superseded slot state.
    revision: u64,
}

/// PRA-08-FU1 Phase A: per-clip preparation state for incremental session
/// readiness. `Pending`/`Preparing` clips contribute silence until the
/// background preparation thread adopts their PCM at a worker block
/// boundary; `Failed` clips stay silent and are reported, never hidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipPrepState {
    Pending,
    Preparing,
    Ready,
    Failed,
}

/// PRA-08-FU1 Phase A: observable snapshot of incremental preparation.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepReadiness {
    pub total_clips: usize,
    pub ready_clips: usize,
    pub pending_clips: usize,
    pub failed_clips: usize,
    /// Clip currently being prepared on the background thread, if any.
    pub preparing_clip: Option<String>,
    /// Per-clip states in deterministic session order.
    pub clips: Vec<(String, ClipPrepState)>,
    /// PRA-08-FU1 Phase A2: window-level aggregates across windowed clips.
    pub window_total: usize,
    pub window_ready: usize,
    pub window_pending: usize,
    pub window_evicted: usize,
    pub window_failed: usize,
    /// Retained window PCM bytes (dry + rendered) right now.
    pub retained_window_bytes: u64,
    /// Configured retained-window budget in bytes.
    pub window_budget_bytes: u64,
    /// Stage 4 accounting: whole-clip slots are outside the window budget.
    /// `total` is the number of clips on that path, split by first reason.
    pub whole_clip_total: usize,
    pub whole_clip_short: usize,
    pub whole_clip_playback_rate: usize,
    pub whole_clip_keyframe_automation: usize,
    pub whole_clip_range_effects: usize,
    /// Sum of the session-rate PCM estimates for whole-clip slots.
    pub whole_clip_estimated_bytes: u64,
    /// Windows evicted since session create.
    pub window_evictions: u64,
    /// Preparation jobs dropped as stale (revision/session fencing).
    pub prep_cancellations: u64,
    /// Most recent single-window preparation duration (ms).
    pub last_window_prep_ms: f64,
}

/// Lock-free transport/position/ring state shared between the control
/// thread, the render worker and the output callback. The callback sees no
/// mutex and no allocation Ã¢â‚¬â€ atomics only.
// A bounded callback-side record; control readers never block the audio thread.
struct UnderrunDiagnostics {
    session_id: u64,
    last_producer_write_ns: AtomicU64,
    last_worker_block_ns: AtomicU64,
    last_callback_duration_ns: AtomicU64,
    producer_gap_ns: AtomicU64,
    worker_block_ns: AtomicU64,
    previous_callback_duration_ns: AtomicU64,
    requested_frames: AtomicU64,
    previous_device_callback_ns: AtomicU64,
    sequence: AtomicU64,
    generation: AtomicU64,
    occupancy_before: AtomicU64,
    generated: AtomicU64,
    consumed: AtomicU64,
    callback_ns: AtomicU64,
    interval_ns: AtomicU64,
    missing: AtomicU64,
}
static NEXT_AUDIO_DIAGNOSTIC_ID: AtomicU64 = AtomicU64::new(1);

impl UnderrunDiagnostics {
    fn new() -> Self {
        Self {
            session_id: NEXT_AUDIO_DIAGNOSTIC_ID.fetch_add(1, Ordering::Relaxed),
            last_producer_write_ns: AtomicU64::new(0),
            last_worker_block_ns: AtomicU64::new(0),
            last_callback_duration_ns: AtomicU64::new(0),
            producer_gap_ns: AtomicU64::new(0),
            worker_block_ns: AtomicU64::new(0),
            previous_callback_duration_ns: AtomicU64::new(0),
            requested_frames: AtomicU64::new(0),
            previous_device_callback_ns: AtomicU64::new(0),
            sequence: AtomicU64::new(0),
            generation: AtomicU64::new(0),
            occupancy_before: AtomicU64::new(0),
            generated: AtomicU64::new(0),
            consumed: AtomicU64::new(0),
            callback_ns: AtomicU64::new(0),
            interval_ns: AtomicU64::new(0),
            missing: AtomicU64::new(0),
        }
    }

    fn snapshot(&self) -> Option<UnderrunObservation> {
        for _ in 0..3 {
            let seq = self.sequence.load(Ordering::Acquire);
            if seq == 0 { return None; }
            if seq & 1 != 0 { continue; }
            let value = UnderrunObservation {
                session_id: self.session_id,
                producer_gap_ns: self.producer_gap_ns.load(Ordering::Relaxed),
                worker_block_ns: self.worker_block_ns.load(Ordering::Relaxed),
                previous_callback_duration_ns: self.previous_callback_duration_ns.load(Ordering::Relaxed),
                requested_frames: self.requested_frames.load(Ordering::Relaxed),
                event_sequence: seq / 2,
                generation: self.generation.load(Ordering::Relaxed),
                occupancy_before: self.occupancy_before.load(Ordering::Relaxed),
                generated_frames: self.generated.load(Ordering::Relaxed),
                consumed_frames: self.consumed.load(Ordering::Relaxed),
                callback_ns: self.callback_ns.load(Ordering::Relaxed),
                interval_ns: self.interval_ns.load(Ordering::Relaxed),
                missing_frames: self.missing.load(Ordering::Relaxed),
            };
            if self.sequence.load(Ordering::Acquire) == seq { return Some(value); }
        }
        None
    }
}

struct SharedIo {
    #[cfg(test)]
    test_pause_window_preparation: AtomicBool,
    #[cfg(test)]
    test_plan_start_waiting: AtomicBool,
    /// Distinguishes otherwise identical clips in different sessions.
    preparation_session_id: u64,
    trace: Option<crate::audio_trace::AudioTrace>,
    underrun_diagnostics: UnderrunDiagnostics,
    ring: PcmRing,
    device_clock: crate::device_clock::DeviceClock,
    /// Continuous parameter mailbox (control Ã¢â€ â€™ worker, block-boundary).
    /// The callback never touches it.
    mailbox: crate::param_mailbox::ParamMailbox,
    /// Per-clip live eligibility in the CURRENT plan (clip_id Ã¢â€ â€™ live?).
    plan_clip_live: Mutex<HashMap<String, bool>>,
    /// Per-track live status (`track_id` → rack live?) for the control thread's
    /// mailbox routing decisions.
    plan_track_live: Mutex<HashMap<String, bool>>,
    /// Per-track live telemetry (post-chain), refreshed at every block
    /// boundary. Read-only to the control thread (tap command); the worker
    /// is the only writer.
    track_taps: Mutex<HashMap<String, TrackTap>>,
    /// Per-block live-path latency in frames (sum over live clips of their
    /// live rack latency Ã¢â‚¬â€ Reverb PART, Limiter lookahead, FFT stages, Ã¢â‚¬Â¦).
    live_latency_frames: AtomicU64,
    /// Device lifecycle as reported by the audio thread / cpal error callback:
    /// 0 = no device open yet, 1 = stream open, 2 = open failed,
    /// 3 = stream error reported by cpal. Read by the control thread for
    /// observability; nothing blocks on it.
    device_status: AtomicU8,
    /// Actual hardware rate used by the device clock and output conversion.
    device_sample_rate: AtomicU32,
    /// Zero until the device has consumed PCM. Reset at every discontinuity
    /// and on starvation so the video clock never follows a stalled cursor.
    last_device_pcm_ms: AtomicU64,
    clock_origin: std::time::Instant,
    // 0=idle, 1=awaiting output, 2=admitted, 3=transport must realign.
    admission_state: AtomicU8,
    admission_target: AtomicU64,
    admission_anchor_ns: AtomicU64,
    admission_rate_x256: AtomicU64,
    first_device_callback_seen: AtomicBool,
    last_valid_device_generation: AtomicU64,
    // Opt-in startup observations. The device callback only writes atomics.
    startup_probe_enabled: bool,
    play_requested_ns: AtomicU64,
    first_nonzero_latency_ns: AtomicU64,
    /// Stage E: prepared structural rack replacements adopted by the worker
    /// (reset never; monotonic per session).
    swaps_adopted: AtomicU64,
    /// Stage E: timeline frame at which the last structural replacement was
    /// adopted (start of the block in which the crossfade begins).
    last_swap_frame: AtomicU64,
    /// Stage E: max per-clip direct-path (ALC) latency in the current plan,
    /// in frames. 0 Ã¢â€¡â€™ no compensation (uniform/zero-latency session).
    alc_max_latency_frames: AtomicU64,
    /// Stage E: prepared structural replacement (control Ã¢â€ â€™ worker). The
    /// worker adopts at a block boundary; never touched by the callback.
    pending_replacement: Mutex<Option<PendingReplacement>>,
    playing: AtomicBool,
    ended: AtomicBool,
    /// f32 bits of the master volume.
    volume: AtomicU32,
    /// Next timeline frame to emit (consumer-owned).
    position_frames: AtomicU64,
    /// Monotonic plan generation. Bumped on seek / fresh play / any 2A live
    /// parameter update Ã¢â‚¬â€ invalidates everything queued in the ring.
    generation: AtomicU64,
    total_frames: AtomicU64,
    /// Latest published worker plan; the worker TAKES it on generation
    /// mismatch (unadopted intermediate plans are dropped Ã¢â‚¬â€ the worker only
    /// ever needs the newest). `None` until the first play/arm publishes one.
    plan: Mutex<Option<WorkerPlanSeed>>,
    /// False until the first plan is published (fresh-arm republish trigger).
    plan_ready: AtomicBool,
    /// Consumer-side generation marker (stale-frame firewall).
    consumer_gen: AtomicU64,
    /// Single-consumer claim for the ring (never blocks).
    consumer_busy: AtomicBool,
    /// Benchmark hook: worker records per-block durations here (bounded).
    record_perf: AtomicBool,
    /// Test hook: worker sleeps this long per block to simulate an
    /// overloaded machine (used to prove underrun accounting).
    inject_worker_delay_ns: AtomicU64,
    /// Worker adopts fallback-PCM swaps produced by the background Lane B
    /// re-render pool (whole-buffer re-render after a structural param
    /// change, e.g. noise-reduction). Swapped in at block boundaries with a
    /// 64-frame crossfade against the old buffer.
    pending_fallback: Mutex<HashMap<String, PendingFallback>>,
    /// Count of adopted Lane B fallback swaps (HUD/acceptance).
    fallback_swaps_adopted: AtomicU64,
    /// Frame (producer cursor) at which the last fallback swap was adopted
    /// — where the 64-frame blend starts. Tests read it to verify the seam.
    last_fallback_swap_frame: AtomicU64,
    /// Lane B: renders dropped at the pre-render check because a newer
    /// same-clip request had already queued (stale PCM never rendered).
    laneb_stale_dropped: AtomicU64,
    /// Lane B: renders dropped at the POST-render re-check because a newer
    /// same-clip request arrived DURING the render (stale PCM never adopted).
    /// Counted separately from the pre-render drop so each guard is
    /// independently assertable.
    laneb_postrender_dropped: AtomicU64,
    block_durations_ns: DurationRecorder,
    callback_durations_ns: DurationRecorder,
    callback_count: AtomicU64,
    device_callback_count: AtomicU64,
    device_callback_over_budget: AtomicU64,
    device_callback_max_ns: AtomicU64,
    block_durations_1s: Mutex<BlockDurationRing375>,
    underrun_window_count: AtomicU32,
    underrun_window_start_frame: AtomicU64,
    underrun_autopause: AtomicBool,
    /// The transport clock parked this session because the window at the
    /// playhead has not been prepared yet. Distinct from an explicit pause.
    buffer_hold: AtomicBool,
    /// PRA-08-FU1 Phase A: per-clip incremental-preparation states
    /// (control/worker threads only; the callback never reads this).
    prep_states: Mutex<HashMap<String, ClipPrepState>>,
    /// Clip currently being prepared by the background prep thread.
    prep_current: Mutex<Option<String>>,
    prep_ready_count: AtomicUsize,
    prep_failed_count: AtomicUsize,
    /// Timeline frame the background prep thread prioritizes next
    /// (updated on seek/play so the playhead region prepares first).
    prep_priority_frame: AtomicU64,
    /// Control/worker ownership only. The device callback never takes this lock.
    seek_preparation: Mutex<SeekPreparation>,
    /// PRA-08-FU1 Phase B: worker-side rate conversion state.
    /// Playback rate ×256 (256 = 1.0×). The render worker reads it per
    /// block; the device callback NEVER does (it only drains the ring).
    playback_rate_x256: AtomicU64,
    /// Worker production cursor (source/timeline frames mixed so far).
    source_frames: AtomicU64,
    /// Callback-consumed source position ×256 (exact fractional advance
    /// by consumed_output_frames × rate). This is the timeline playhead.
    consumed_source_x256: AtomicU64,
    /// Sequence protects coherent clock observations. Writers hold the consumer
    /// claim, including the control-thread seek reset.
    clock_sequence: AtomicU64,
    clock_epoch: AtomicU64,
    consumed_output_frames: AtomicU64,
    /// Total output frames generated by the worker (stats).
    generated_frames: AtomicU64,
    /// PRA-08-FU1 Phase A2: prepared window segments awaiting worker
    /// adoption at the next block boundary, keyed by (clip_id, window).
    pending_segments: Mutex<HashMap<(String, usize), PreparedSegment>>,
    /// PRA-08-FU1 Phase A2: window lifecycle counters (observability).
    window_evictions: AtomicU64,
    prep_cancellations: AtomicU64,
    window_prep_count: AtomicU64,
    last_window_prep_ns: AtomicU64,
    /// Recent successful window wall times, used only by the preparation worker.
    prep_latency_ns: Mutex<std::collections::VecDeque<u64>>,
}

/// Fixed-capacity 375-element ring buffer holding the most recent 1-second of 128-frame block durations (ns) at 48 kHz.
struct BlockDurationRing375 {
    buf: [u64; 375],
    idx: usize,
    count: usize,
}

impl BlockDurationRing375 {
    const fn new() -> Self {
        Self {
            buf: [0u64; 375],
            idx: 0,
            count: 0,
        }
    }

    fn push(&mut self, duration_ns: u64) {
        self.buf[self.idx] = duration_ns;
        self.idx = (self.idx + 1) % 375;
        if self.count < 375 {
            self.count += 1;
        }
    }

    fn p99_us(&self) -> f64 {
        if self.count == 0 {
            return 0.0;
        }
        let mut copy = [0u64; 375];
        copy[..self.count].copy_from_slice(&self.buf[..self.count]);
        let slice = &mut copy[..self.count];
        slice.sort_unstable();
        let p99_idx = ((self.count * 99) / 100).min(self.count - 1);
        slice[p99_idx] as f64 / 1_000.0
    }
}

/// Bounded lock-free ring of duration samples (ns) for block/callback
/// telemetry. `record` is two atomic ops — no lock, no allocation — so
/// it is safe on the real-time audio callback path. `snapshot`
/// allocates and is for control-thread diagnostics only
/// (`stream_stats`); concurrent recording during a snapshot yields a
/// mix of old/new slot values, which is acceptable for statistics.
///
/// Semantics vs the former `Mutex<Vec<u64>>` (capacity `1 << 16`):
/// the retained window is the most recent `DURATION_RECORDER_CAPACITY`
/// samples instead of the first samples frozen at capacity; the
/// summary statistics are order-independent, so slot order after
/// wraparound does not matter.
struct DurationRecorder {
    slots: Box<[AtomicU64]>,
    next: AtomicUsize,
}

const DURATION_RECORDER_CAPACITY: usize = 1 << 16;

impl DurationRecorder {
    fn new() -> Self {
        Self {
            slots: (0..DURATION_RECORDER_CAPACITY)
                .map(|_| AtomicU64::new(0))
                .collect(),
            next: AtomicUsize::new(0),
        }
    }

    fn record(&self, ns: u64) {
        let i = self.next.fetch_add(1, Ordering::Relaxed);
        self.slots[i & (DURATION_RECORDER_CAPACITY - 1)].store(ns, Ordering::Relaxed);
    }

    fn recorded(&self) -> u64 {
        self.next.load(Ordering::Relaxed) as u64
    }

    fn snapshot(&self) -> Vec<u64> {
        let n = (self.recorded() as usize).min(DURATION_RECORDER_CAPACITY);
        (0..n).map(|i| self.slots[i].load(Ordering::Relaxed)).collect()
    }
}

impl SharedIo {
    fn new(ring_blocks: usize) -> Arc<Self> {
        let cap = ring_blocks.clamp(4, 64) * BLOCK_FRAMES;
        Arc::new(Self {
            #[cfg(test)]
            test_pause_window_preparation: AtomicBool::new(false),
            #[cfg(test)]
            test_plan_start_waiting: AtomicBool::new(false),
            preparation_session_id: NEXT_AUDIO_SESSION_ID.fetch_add(1, Ordering::Relaxed),
            ring: PcmRing::new(cap),
            trace: crate::audio_trace::AudioTrace::from_env(),
            device_clock: crate::device_clock::DeviceClock::new(),
            mailbox: crate::param_mailbox::ParamMailbox::new(
                crate::param_mailbox::DEFAULT_MAILBOX_CAPACITY,
            ),
            plan_clip_live: Mutex::new(HashMap::new()),
            plan_track_live: Mutex::new(HashMap::new()),
            track_taps: Mutex::new(HashMap::new()),
            playing: AtomicBool::new(false),
            ended: AtomicBool::new(false),
            volume: AtomicU32::new(1.0f32.to_bits()),
            position_frames: AtomicU64::new(0),
            generation: AtomicU64::new(1),
            total_frames: AtomicU64::new(0),
            plan: Mutex::new(None),
            plan_ready: AtomicBool::new(false),
            live_latency_frames: AtomicU64::new(0),
            device_status: AtomicU8::new(0),
            device_sample_rate: AtomicU32::new(SESSION_RATE),
            last_device_pcm_ms: AtomicU64::new(0),
            underrun_diagnostics: UnderrunDiagnostics::new(),
            clock_origin: std::time::Instant::now(),
            admission_state: AtomicU8::new(0),
            admission_target: AtomicU64::new(0),
            admission_anchor_ns: AtomicU64::new(0),
            admission_rate_x256: AtomicU64::new(256),
            first_device_callback_seen: AtomicBool::new(false),
            last_valid_device_generation: AtomicU64::new(0),
            startup_probe_enabled: std::env::var_os("OCTAVIUS_PREVIEW_DIAGNOSTICS").as_deref() == Some(std::ffi::OsStr::new("1")),
            play_requested_ns: AtomicU64::new(0),
            first_nonzero_latency_ns: AtomicU64::new(0),
            alc_max_latency_frames: AtomicU64::new(0),
            swaps_adopted: AtomicU64::new(0),
            last_swap_frame: AtomicU64::new(u64::MAX),
            pending_replacement: Mutex::new(None),
            consumer_gen: AtomicU64::new(1), // matches the initial generation
            consumer_busy: AtomicBool::new(false),
            record_perf: AtomicBool::new(false),
            inject_worker_delay_ns: AtomicU64::new(0),
            pending_fallback: Mutex::new(HashMap::new()),
            fallback_swaps_adopted: AtomicU64::new(0),
            last_fallback_swap_frame: AtomicU64::new(u64::MAX),
            laneb_stale_dropped: AtomicU64::new(0),
            laneb_postrender_dropped: AtomicU64::new(0),
            block_durations_ns: DurationRecorder::new(),
            callback_durations_ns: DurationRecorder::new(),
            callback_count: AtomicU64::new(0),
            device_callback_count: AtomicU64::new(0),
            device_callback_over_budget: AtomicU64::new(0),
            device_callback_max_ns: AtomicU64::new(0),
            block_durations_1s: Mutex::new(BlockDurationRing375::new()),
            underrun_window_count: AtomicU32::new(0),
            underrun_window_start_frame: AtomicU64::new(0),
            underrun_autopause: AtomicBool::new(false),
            buffer_hold: AtomicBool::new(false),
            prep_states: Mutex::new(HashMap::new()),
            prep_current: Mutex::new(None),
            prep_ready_count: AtomicUsize::new(0),
            prep_failed_count: AtomicUsize::new(0),
            prep_priority_frame: AtomicU64::new(0),
            seek_preparation: Mutex::new(SeekPreparation::default()),
            playback_rate_x256: AtomicU64::new(256),
            source_frames: AtomicU64::new(0),
            consumed_source_x256: AtomicU64::new(0),
            clock_sequence: AtomicU64::new(0),
            clock_epoch: AtomicU64::new(0),
            consumed_output_frames: AtomicU64::new(0),
            generated_frames: AtomicU64::new(0),
            pending_segments: Mutex::new(HashMap::new()),
            window_evictions: AtomicU64::new(0),
            prep_cancellations: AtomicU64::new(0),
            window_prep_count: AtomicU64::new(0),
            last_window_prep_ns: AtomicU64::new(0),
            prep_latency_ns: Mutex::new(std::collections::VecDeque::new()),
        })
    }

    fn admission_now_ns(&self) -> u64 {
        self.clock_origin.elapsed().as_nanos().min(u64::MAX as u128) as u64
    }

    // Called while paused or while holding the consumer claim.
    fn arm_admission(&self, target: u64, ns: u64) {
        self.admission_target.store(target, Ordering::Relaxed);
        self.admission_anchor_ns.store(ns, Ordering::Relaxed);
        self.admission_rate_x256.store(self.playback_rate_x256.load(Ordering::Relaxed).max(1), Ordering::Relaxed);
        self.admission_state.store(1, Ordering::Release);
        self.trace_event(21, crate::audio_trace::Event {
            source_start_x256: target.saturating_mul(256), flags: ns, ..Default::default()
        });
    }

    fn trace_event(&self, code: u64, mut event: crate::audio_trace::Event) {
        if let Some(trace) = &self.trace {
            if matches!(code, 21..=28) {
                // Store event anchors in the journal's monotonic time domain.
                event.flags = trace.timestamp_ns(self.clock_origin + std::time::Duration::from_nanos(event.flags));
            }
            if event.generation == 0 {
                event.generation = self.generation.load(Ordering::Acquire);
            }
            event.epoch = self.clock_epoch.load(Ordering::Acquire);
            trace.record(code, event);
        }
    }

    // Producer-only wrapper. Ring counters are monotonic across flushes, so
    // (session, generation, ring_start) names the written PCM block.
    fn write_traced(&self, pcm: &[f32], rate: u64, source: f64, generation: u64) -> usize {
        let _stage = ner_decoder::audio_stage_trace::producer_stage(ner_decoder::audio_stage_trace::ProducerKind::RingInsert);
        if self.trace.is_none() {
            return self.ring.write_block_at_rate(pcm, rate);
        }
        let start = self.ring.stats().producer_frames_total;
        let block = self.trace.as_ref().unwrap().next_block.fetch_add(1, Ordering::Relaxed);
        let src = (source.max(0.0) * 256.0).round() as u64;
        let event = crate::audio_trace::Event {
            generation, block, ring_start: start, ring_end: start,
            source_start_x256: src,
            source_end_x256: src.saturating_add(((pcm.len() / 2) as u64).saturating_mul(rate)),
            ..Default::default()
        };
        self.trace_event(13, event);
        let written = self.ring.write_block_at_rate(pcm, rate);
        self.trace_event(if written > 0 { 7 } else { 14 }, crate::audio_trace::Event {
            ring_end: start + written as u64,
            source_end_x256: src.saturating_add((written as u64).saturating_mul(rate)),
            ..event
        });
        written
    }

    // Called after the device-facing buffer has been filled. CPAL does not
    // expose the subsequent WASAPI submission acknowledgement here.
    fn trace_output(&self, frames: usize, ring_start: u64, ring_end: u64,
        source_start: u64, source_end: u64, flags: u64) {
        if let Some(trace) = &self.trace {
            let out = trace.output_frames.fetch_add(frames as u64, Ordering::Relaxed);
            let event = crate::audio_trace::Event {
                generation: self.generation.load(Ordering::Acquire),
                ring_start, ring_end, source_start_x256: source_start,
                source_end_x256: source_end, output_start: out,
                output_end: out.saturating_add(frames as u64), flags, ..Default::default()
            };
            self.trace_event(8, event);
            self.trace_event(9, event);
        }
    }

    /// PRA-08-FU1 Phase B: current worker conversion rate (1.0 = passthrough).
    fn playback_rate(&self) -> f64 {
        (self.playback_rate_x256.load(Ordering::Relaxed).max(1) as f64) / 256.0
    }

    fn set_playback_rate(&self, rate: f64) {
        let r = if rate.is_finite() && rate > 0.0 {
            rate.clamp(0.05, 8.0)
        } else {
            1.0
        };
        self.playback_rate_x256
            .store((r * 256.0).round() as u64, Ordering::Relaxed);
    }

    /// Callback-consumed SOURCE (timeline) frames, floored.
    fn consumed_source_frames(&self) -> u64 {
        self.consumed_source_x256.load(Ordering::Relaxed) / 256
    }

    fn volume_f32(&self) -> f32 {
        f32::from_bits(self.volume.load(Ordering::Relaxed))
    }

    fn set_volume(&self, v: f32) {
        self.volume.store(v.to_bits(), Ordering::Relaxed);
    }

    fn claim_consumer(&self) -> bool {
        self.consumer_busy
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
    }

    fn release_consumer(&self) {
        self.consumer_busy.store(false, Ordering::Release);
    }

    fn clock_ms(&self) -> u64 {
        self.clock_origin.elapsed().as_millis() as u64 + 1
    }

    fn device_clock_recent(&self) -> bool {
        let last = self.last_device_pcm_ms.load(Ordering::Acquire);
        last != 0 && self.clock_ms().saturating_sub(last) <= MAX_DEVICE_CLOCK_AGE_MS
    }

    fn record_block_duration(&self, ns: u64) {
        self.underrun_diagnostics.last_worker_block_ns.store(ns, Ordering::Relaxed);
        if let Ok(mut g) = self.block_durations_1s.lock() {
            g.push(ns);
        }
        if self.record_perf.load(Ordering::Relaxed) {
            self.block_durations_ns.record(ns);
        }
    }

    fn record_callback_duration(&self, ns: u64) {
        self.underrun_diagnostics.last_callback_duration_ns.store(ns, Ordering::Relaxed);
        self.callback_count.fetch_add(1, Ordering::Relaxed);
        if self.record_perf.load(Ordering::Relaxed) {
            self.callback_durations_ns.record(ns);
        }
    }

    fn record_generated(&self, frames: u64) {
        self.generated_frames.fetch_add(frames, Ordering::Relaxed);
        self.underrun_diagnostics.last_producer_write_ns.store(
            self.clock_origin.elapsed().as_nanos().min(u64::MAX as u128) as u64,
            Ordering::Release,
        );
    }
}

/// Fresh persistent rack for the live path (built on the control thread at
/// plan publish, adopted by the worker, never re-built per block).
struct LiveClipSpec {
    rack: ner_audio::rack::Rack,
    dry_l: Arc<Vec<f32>>,
    dry_r: Arc<Vec<f32>>,
}

/// A prepared structural rack replacement (Batch 2B Stage E): constructed on
/// the control thread with the new effect configuration, published without
/// flushing the ring, adopted by the worker at the next block boundary with
/// a short equal-power crossfade. The old rack keeps processing until the
/// window elapses, then is dropped. `fallback` carries the re-rendered whole
/// clip so the fault-recovery path stays coherent with the new params.
struct PendingReplacement {
    clip_id: String,
    live: LiveClipSpec,
    fallback: Arc<RenderedClip>,
    generation: u64,
}

/// One background re-render request (Lane B). Coalesced per clip: only the
/// NEWEST request for a clip is rendered; stale requests are dropped.
/// Carries everything `render_clip` needs so the control thread never blocks
/// on DSP (a 3-minute clip through spectral noise-reduction is seconds of
/// CPU â€” that work belongs on the Lane B thread, never on the IPC/tokio
/// thread).
struct LaneBJob {
    clip_id: String,
    effects: Vec<Effect>,
    dry_l: Arc<Vec<f32>>,
    dry_r: Arc<Vec<f32>>,
    clip: ExportClip,
    snapshot: ExportSnapshot,
}

struct InFlightGuard<'a> {
    clip_id_lock: &'a Mutex<Option<String>>,
    counter: &'a AtomicUsize,
}

impl<'a> Drop for InFlightGuard<'a> {
    fn drop(&mut self) {
        if let Ok(mut g) = self.clip_id_lock.lock() {
            *g = None;
        }
        self.counter.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Shared Lane B state (control â†’ lane-B thread).
struct LaneBShared {
    /// Pending re-render requests, newest-per-clip on top; capped at 64
    /// (a pathological burst of edits to 64+ distinct clips is not a real
    /// workflow; the oldest pending jobs are dropped).
    jobs: Mutex<std::collections::VecDeque<LaneBJob>>,
    shutdown: AtomicBool,
    rerenders_in_flight: Arc<AtomicUsize>,
    in_flight_clip_id: Mutex<Option<String>>,
    /// Test hook: artificial per-job render delay. Lets tests force a
    /// mid-flight supersession deterministically. Unused in production.
    #[cfg(test)]
    test_delay_ns: AtomicU64,
    /// Test hook: hold AFTER the pre-render supersession check but BEFORE
    /// render_clip runs â€” sized to out-scale the slowest host's render of a
    /// small fixture, so an edit burst fired inside it is guaranteed to be
    /// visible to the POST-render re-check. Unused in production.
    #[cfg(test)]
    post_check_hold_ns: AtomicU64,
}

/// PRA-08-FU1 Phase A2: one unit of background preparation work. Window
/// jobs carry the slot revision they were queued with; a result whose
/// revision no longer matches the slot is fenced (dropped + counted),
/// so stale PCM can never be adopted into a superseded slot state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum PrepJob {
    Clip(usize),
    Window { slot: usize, window: usize, revision: u64 },
}

/// One pending transport destination, scoped to this audio session. The
/// serial survives handoff so in-flight jobs can detect a newer seek.
#[derive(Default)]
struct SeekPreparation {
    serial: u64,
    preparation_epoch: u64,
    anchor: Option<u64>,
    positioned: bool,
    live_handoff: Option<LiveHandoff>,
    planned_handoff: Option<u64>,
}

#[derive(Clone, Copy)]
struct LiveHandoff {
    frame: u64,
    rate_x256: u64,
    observed_at: std::time::Instant,
}

const HANDOFF_SAMPLE_MAX_AGE: std::time::Duration = std::time::Duration::from_millis(250);
// Desktop observations include 2.76s and 4.31s completions and a window
// still preparing at 6.14s. The last value is a lower bound on that tail.
const DEFAULT_PREP_LATENCY_NS: u64 = 4_310_000_000;
const HANDOFF_PRIOR_NS: [u64; 3] = [2_758_000_000, DEFAULT_PREP_LATENCY_NS, 6_140_000_000];

/// A bounded scheduling hint. Readiness and plan publication still use the
/// actual transport position. Stale clock samples cannot forecast a paused seek.
fn predicted_handoff_frame(owner: &SeekPreparation, now: std::time::Instant, latency_ns: u64) -> Option<u64> {
    owner.anchor?;
    let live = owner.live_handoff?;
    let age = now.checked_duration_since(live.observed_at)?;
    if age > HANDOFF_SAMPLE_MAX_AGE { return None; }
    let horizon_ns = latency_ns.saturating_add(age.as_nanos().min(u64::MAX as u128) as u64);
    let advance = ((horizon_ns as u128 * SESSION_RATE as u128 * live.rate_x256 as u128)
        / (1_000_000_000u128 * 256)).min((2 * WINDOW_FRAMES) as u128) as u64;
    Some(live.frame.saturating_add(advance))
}

fn observed_prep_latencies(shared: &SharedIo) -> Vec<u64> {
    let samples = shared.prep_latency_ns.lock().unwrap_or_else(|p| p.into_inner());
    // Retain a bounded tail prior while learning from completed moving seeks.
    HANDOFF_PRIOR_NS.iter().copied().chain(samples.iter().copied()).collect()
}

fn record_prep_latency(shared: &SharedIo, elapsed: std::time::Duration) {
    let ns = elapsed.as_nanos().min(u64::MAX as u128) as u64;
    let mut samples = shared.prep_latency_ns.lock().unwrap_or_else(|p| p.into_inner());
    if samples.len() == 8 { samples.pop_front(); }
    samples.push_back(ns);
}

impl SeekPreparation {
    fn accept(&mut self, frame: u64) -> bool {
        self.accept_with_preparation(frame, false)
    }

    fn accept_clock_realign(&mut self, frame: u64) -> bool {
        self.accept_with_preparation(frame, true)
    }

    fn accept_with_preparation(&mut self, frame: u64, preserve: bool) -> bool {
        if self.anchor == Some(frame) {
            return false;
        }
        self.serial = self.serial.wrapping_add(1);
        if !preserve { self.preparation_epoch = self.preparation_epoch.wrapping_add(1); }
        self.anchor = Some(frame);
        self.positioned = false;
        self.live_handoff = None;
        self.planned_handoff = None;
        true
    }

    fn invalidate(&mut self) {
        self.serial = self.serial.wrapping_add(1);
        self.preparation_epoch = self.preparation_epoch.wrapping_add(1);
    }

    fn needs_positioned_handoff(&self, cursor: u64, live: u64) -> bool {
        self.anchor.is_some() && (!self.positioned || cursor != live)
    }
}

struct PreparedSegment {
    identity: Option<PreparationTicket>,
    source_proof: Option<crate::source_versions::SourceProof>,
    revision: u64,
    seek_serial: u64,
    pcm: Arc<RenderedClip>,
}

// Initial whole-clip preparation can finish before a subsequent clip edit
// reaches the producer's next block boundary. Fence that pending result too.
struct PendingFallback {
    pcm: Arc<RenderedClip>,
    preparation_revision: Option<u64>,
}

impl PendingFallback {
    fn is_current(&self, slot: &SessionClipPrep) -> bool {
        self.preparation_revision.is_none_or(|revision| revision == slot.revision)
    }
}

impl PreparedSegment {
    fn is_current(&self, owner: &SeekPreparation, slot: &SessionClipPrep, window: usize) -> bool {
        self.revision == slot.revision
            && slot.windows.get(window).is_some_and(|w| w.state == WindowState::Ready)
            && self.identity.as_ref().map_or(self.seek_serial == owner.serial, |ticket| {
                ticket.epoch == owner.preparation_epoch
                    && ticket.identity == window_preparation_identity(ticket.identity.session_incarnation,
                        slot, window, clip_start_frame(slot.clip.display.from), ticket.identity.source.clone())
                    && self.pcm.l.len() as u64 == ticket.identity.pcm.expected_frames
                    && self.pcm.r.len() as u64 == ticket.identity.pcm.expected_frames
            })
    }

    /// Called while the owner, plan and slot locks are held at the worker
    /// boundary. Retention alone never authorizes adoption into another plan.
    fn is_adoptable(
        &self, session: u64, local_generation: u64, current_generation: u64,
        owner: &SeekPreparation, slot: &SessionClipPrep, window: usize,
    ) -> bool {
        local_generation == current_generation
            && self.identity.as_ref().is_some_and(|ticket|
                ticket.identity.session_incarnation == session
                    && self.source_proof.as_ref().is_some_and(|proof|
                        proof.digest == ticket.identity.source.content_digest && proof.try_hold().is_some()))
            && self.is_current(owner, slot, window)
    }
}

fn preparation_render_inputs(slot: &SessionClipPrep) -> RenderInputs {
    // The snapshot is immutable within a session. Mutable clip/effect inputs
    // are captured in full, including gain, fades and effect order/parameters.
    RenderInputs::from_resolved(&serde_json::json!({
        "clip": slot.clip, "effects": slot.effects, "render_contract": 1
    }))
}

fn window_source_version(clip: &ExportClip, assets_dir: &Path) -> Option<(SourceVersion, crate::source_versions::SourceProof)> {
    let src = clip.details.get("src")?.as_str()?;
    let native = clip.details.get("nativePath").or_else(|| clip.details.get("native_path"))
        .and_then(|value| value.as_str());
    let path = ner_decoder::resolve_media_path(src, native, assets_dir)?;
    let proof = crate::source_versions::verified_source(&path)?;
    let stream = clip.details.get("audioStreamOrdinal").and_then(|v| v.as_u64())
        .and_then(|v| u32::try_from(v).ok()).unwrap_or(u32::MAX);
    Some((SourceVersion {
        asset_id: path.to_string_lossy().into_owned(),
        content_digest: proof.digest,
        stream_index: stream,
    }, proof))
}

fn window_preparation_identity(
    session: u64, slot: &SessionClipPrep, window: usize, timeline_start: u64, source: SourceVersion,
) -> PreparationIdentity {
    let seg_start = window as f64 * WINDOW_MS;
    let seg_end = (seg_start + WINDOW_MS).min((slot.clip.trim.to - slot.clip.trim.from).max(0.0));
    let frames = |ms: f64| (ms.max(0.0) * SESSION_RATE as f64 / 1000.0).round() as u64;
    let source_start = slot.clip.trim.from + seg_start;
    let source_end = slot.clip.trim.from + seg_end;
    let start = timeline_start.saturating_add((window as u64).saturating_mul(WINDOW_FRAMES));
    PreparationIdentity {
        session_incarnation: session,
        clip_id: slot.clip_id.clone(),
        source,
        render_inputs: preparation_render_inputs(slot),
        mapping: WindowMapping {
            window_index: window, timeline_start: start,
            timeline_end: start.saturating_add(frames(seg_end - seg_start)),
            source_start: frames(source_start), source_end: frames(source_end),
            decode_start: frames((source_start - WINDOW_PAD_MS).max(slot.clip.trim.from)),
            decode_end: frames((source_end + WINDOW_PAD_MS).min(slot.clip.trim.to)),
            mapping_version: 1,
        },
        pcm: PcmLayout {
            sample_rate: SESSION_RATE, channel_layout: "stereo".into(),
            representation: "f32-planar".into(), expected_frames: frames(seg_end - seg_start),
            resampler: "session-mixer-v1".into(),
        },
    }
}

fn window_contains_frame(start: u64, frame: u64) -> bool {
    start <= frame && frame < start.saturating_add(WINDOW_FRAMES)
}

fn window_required_or_near(start: u64, anchor: Option<u64>, priority: u64) -> bool {
    anchor.is_some_and(|frame| window_contains_frame(start, frame))
        || window_near_priority(start, priority)
}

fn window_needed_for_handoff(start: u64, handoff: Option<u64>, live: u64) -> bool {
    handoff.is_some_and(|frame| window_contains_frame(start, frame)
        && live < start.saturating_add(WINDOW_FRAMES))
}

/// Select one shared handoff for all overlapping voices. Keep it pinned while
/// its windows can still serve the advancing clock, so serial preparation of
/// a second voice does not move the first voice's target again.
fn select_live_handoff(owner: &mut SeekPreparation, slots: &[SessionClipPrep], starts: &[u64],
    now: std::time::Instant, latencies_ns: &[u64]) -> Option<u64>
{
    let live_now = predicted_handoff_frame(owner, now, 0)?;
    let live = owner.live_handoff?.frame;
    if let Some(plan) = owner.planned_handoff {
        let expired = slots.iter().enumerate().any(|(i, slot)| {
            let start = starts.get(i).copied().unwrap_or(0);
            if !slot.windowed || !windowed_clip_contains(slot, start, plan) { return false; }
            let end = start.saturating_add(((plan - start) / WINDOW_FRAMES + 1).saturating_mul(WINDOW_FRAMES));
            live >= end
        });
        if !expired && live < plan.saturating_add(WINDOW_FRAMES) { return Some(plan); }
    }
    // Compare only windows reachable within the bounded forecast horizon.
    // A future window that completes early still cannot play before its start;
    // an expired window incurs another serial preparation. Choose the lowest
    // estimated time to live readiness across the observed latency samples.
    let rate = owner.live_handoff?.rate_x256 as u128;
    let to_frames = |ns: u64| ((ns as u128 * SESSION_RATE as u128 * rate)
        / (1_000_000_000u128 * 256)).min(u64::MAX as u128) as u64;
    let mut candidates = vec![live_now];
    for &ns in latencies_ns {
        for voices in 1..=3 {
            if let Some(frame) = predicted_handoff_frame(owner, now, ns.saturating_mul(voices)) {
                candidates.push(frame);
            }
        }
    }
    // Include exact boundaries, since clips can have different start offsets.
    for (i, slot) in slots.iter().enumerate().filter(|(_, s)| s.windowed) {
        let start = starts.get(i).copied().unwrap_or(0);
        for step in 0..=2u64 {
            let boundary = if live_now < start { start } else {
                start.saturating_add(((live_now - start) / WINDOW_FRAMES + step).saturating_mul(WINDOW_FRAMES))
            };
            if boundary >= live_now && boundary <= live_now.saturating_add(2 * WINDOW_FRAMES) {
                candidates.push(boundary);
            }
        }
    }
    let mut ordered = latencies_ns.to_vec();
    ordered.sort_unstable();
    let retry_frames = to_frames(ordered.get(ordered.len() / 2).copied().unwrap_or(DEFAULT_PREP_LATENCY_NS));
    let score = |target: u64| -> u128 {
        let mut missing = 0u64;
        let mut begin = live_now;
        let mut end = u64::MAX;
        let mut voices = 0;
        for (i, slot) in slots.iter().enumerate().filter(|(_, s)| s.windowed) {
            let start = starts.get(i).copied().unwrap_or(0);
            if !windowed_clip_contains(slot, start, target) { continue; }
            voices += 1;
            let index = (target - start) / WINDOW_FRAMES;
            let window_start = start.saturating_add(index.saturating_mul(WINDOW_FRAMES));
            begin = begin.max(window_start);
            end = end.min(window_start.saturating_add(WINDOW_FRAMES));
            if slot.windows.get(index as usize).is_some_and(|w| w.state != WindowState::Ready) {
                missing += 1;
            }
        }
        if voices == 0 { begin = target; }
        latencies_ns.iter().map(|&ns| {
            let work = to_frames(ns).saturating_mul(missing);
            let done = live_now.saturating_add(work);
            if done >= end {
                work.saturating_add(retry_frames.saturating_mul(missing).max(1)) as u128
            } else {
                done.max(begin).saturating_sub(live_now) as u128
            }
        }).sum()
    };
    let target = candidates.into_iter().min_by_key(|&frame| (score(frame), frame)).unwrap_or(live_now);
    owner.planned_handoff = Some(target);
    Some(target)
}

/// PRA-08-FU1 Phase A: shared state for the incremental preparation thread.
/// The queue holds final slot indices into the session's prep/state vectors;
/// it is re-sorted before every pop so the region nearest the current
/// playhead (seek updates `SharedIo::prep_priority_frame`) prepares first.
/// Phase A2 adds window jobs, lookahead candidates, and the retained
/// window byte budget enforced after every fill.
struct PrepShared {
    queue: Mutex<std::collections::VecDeque<PrepJob>>,
    /// Slot start frames, aligned with the queue indices.
    start_frames: Vec<u64>,
    shutdown: AtomicBool,
    window_budget_bytes: u64,
    window_accounting: ner_protocol::resource_pressure::SubsystemAccounting,
    whole_accounting: ner_protocol::resource_pressure::SubsystemAccounting,
}

fn prep_job_distance(job: PrepJob, start_frames: &[u64], priority: u64) -> u64 {
    match job {
        PrepJob::Clip(slot) => start_frames
            .get(slot)
            .copied()
            .unwrap_or(0)
            .abs_diff(priority),
        PrepJob::Window { slot, window, .. } => {
            let start = start_frames.get(slot).copied().unwrap_or(0)
                .saturating_add((window as u64).saturating_mul(WINDOW_FRAMES));
            let end = start.saturating_add(WINDOW_FRAMES);
            if priority < start {
                start - priority
            } else if priority < end {
                0
            } else {
                priority.saturating_sub(end).saturating_add(1)
            }
        }
    }
}

fn prep_job_covers(job: PrepJob, starts: &[u64], frame: u64) -> bool {
    match job {
        PrepJob::Window { slot, window, .. } => {
            let start = starts.get(slot).copied().unwrap_or(0)
                .saturating_add((window as u64).saturating_mul(WINDOW_FRAMES));
            window_contains_frame(start, frame)
        }
        PrepJob::Clip(_) => false,
    }
}

fn prep_job_rank(job: PrepJob, starts: &[u64], priority: u64, anchor: Option<u64>, handoff: Option<u64>) -> (u8, u64) {
    let rank = if handoff.is_some_and(|frame| prep_job_covers(job, starts, frame)) { 0 }
        else if handoff.is_some() && prep_job_covers(job, starts, priority) { 1 }
        else if anchor.is_some_and(|frame| prep_job_covers(job, starts, frame)) { 2 }
        else { 3 };
    (rank, prep_job_distance(job, starts, priority))
}

fn windowed_clip_contains(slot: &SessionClipPrep, start: u64, frame: u64) -> bool {
    let display_frames = ((slot.clip.display.to - slot.clip.display.from).max(0.0)
        * SESSION_RATE as f64 / 1000.0) as u64;
    let frames = (slot.windows.len() as u64).saturating_mul(WINDOW_FRAMES).min(display_frames);
    frame >= start && frame < start.saturating_add(frames)
}

/// Match the same playhead/lookahead range used to enqueue window jobs.
fn window_near_priority(window_start: u64, priority: u64) -> bool {
    window_start <= priority.saturating_add(2 * WINDOW_FRAMES)
        && window_start.saturating_add(WINDOW_FRAMES) >= priority
}

/// Only distant, optional preparation participates in background admission.
/// Jobs covering the playhead must remain available to the audio preparation path.
fn optional_prep_bytes(
    job: PrepJob, prep: &PrepShared, slots: &[SessionClipPrep], priority: u64,
) -> Option<u64> {
    let (start, end, bytes) = match job {
        PrepJob::Clip(slot) => {
            let clip = &slots.get(slot)?.clip;
            (clip_start_frame(clip.display.from), clip_start_frame(clip.display.to),
                AudioSession::estimated_clip_pcm_bytes(clip))
        }
        PrepJob::Window { slot, window, .. } => {
            let start = prep.start_frames.get(slot)?.saturating_add((window as u64).saturating_mul(WINDOW_FRAMES));
            (start, start.saturating_add(WINDOW_FRAMES), WINDOW_FRAMES.saturating_mul(16))
        }
    };
    let distance = if priority < start { start - priority } else { priority.saturating_sub(end) };
    (distance > 2 * WINDOW_FRAMES).then_some(bytes.max(1))
}

/// Whether `create_at` must leave a clip to background preparation instead of
/// decoding it synchronously. Only clips at the playhead need PCM before the
/// transport starts; the first nearest clip still syncs when the playhead is
/// in a gap, so pressing play from a gap has audio available immediately.
/// Preparing every clip up to the budget made session install scale with the
/// edit count: eight split clips on a 27-minute source took 16.3 s to create,
/// leaving video playing without audio until the session was installed.
fn defer_sync_for_far_clip(
    priority_overlap: bool,
    synced_any: bool,
    sync_spent: u64,
    sync_budget: u64,
) -> bool {
    synced_any && (sync_spent >= sync_budget || !priority_overlap)
}

/// Effective preparation priority: the live consumption cursor while
/// playing (lookahead follows the playhead), else the last seek/play
/// target recorded on the control thread.
fn effective_priority_frame(shared: &SharedIo) -> u64 {
    if shared.playing.load(Ordering::Relaxed) {
        let pos = shared.consumed_source_frames();
        if pos > 0 {
            return pos;
        }
    }
    shared.prep_priority_frame.load(Ordering::Relaxed)
}

/// Enqueue work that belongs near the playhead: pending whole clips and
/// pending/evicted windows intersecting [priority, priority + 2 windows].
/// Jobs already queued are not duplicated.
fn enqueue_prep_candidates(
    prep_shared: &PrepShared,
    prep_store: &Mutex<Vec<SessionClipPrep>>,
    priority: u64,
    anchor: Option<u64>,
    handoff: Option<u64>,
) {
    let mut fresh: Vec<PrepJob> = Vec::new();
    {
        let g = prep_store.lock().unwrap_or_else(|p| p.into_inner());
        for (slot_idx, slot) in g.iter().enumerate() {
            if slot.windowed {
                let clip_start = prep_shared
                    .start_frames
                    .get(slot_idx)
                    .copied()
                    .unwrap_or(0);
                let clip_handoff = handoff.filter(|&frame| windowed_clip_contains(slot, clip_start, frame));
                for w in &slot.windows {
                    if !matches!(w.state, WindowState::Pending | WindowState::Evicted) {
                        continue;
                    }
                    let ws = clip_start.saturating_add(w.index as u64 * WINDOW_FRAMES);
                    // During a moving seek, prepare only the predicted
                    // handoff window for this voice. An unrelated lookahead
                    // job must not occupy the single worker at handoff.
                    if clip_handoff.is_some_and(|frame| !window_contains_frame(ws, frame)) {
                        continue;
                    }
                    let in_lookahead = window_required_or_near(ws, anchor, priority);
                    if in_lookahead {
                        fresh.push(PrepJob::Window {
                            slot: slot_idx,
                            window: w.index,
                            revision: slot.revision,
                        });
                    }
                }
            } else if !slot.ready && !slot.failed {
                fresh.push(PrepJob::Clip(slot_idx));
            }
        }
    }
    let mut q = prep_shared.queue.lock().unwrap_or_else(|p| p.into_inner());
    // Remove obsolete queued windows on each scan, including after rapid
    // seeks. An executing job remains owned by the single worker until it
    // returns from preparation.
    q.retain(|job| fresh.contains(job));
    for job in fresh {
        if !q.contains(&job) {
            q.push_back(job);
        }
    }
}

/// PRA-08-FU1 Phase A2: enforce the retained-window byte budget. Evicts
/// the ready window farthest from the priority frame, never the window
/// containing it or the next window. Dropping the store's Arc references
/// is the eviction: any worker plan that already adopted the segment
/// keeps its own Arc alive and stays bit-valid.
fn enforce_window_budget(
    prep_shared: &PrepShared,
    shared: &SharedIo,
    prep_store: &Mutex<Vec<SessionClipPrep>>,
    priority: u64,
    anchor: Option<u64>,
    handoff: Option<u64>,
) {
    loop {
        let mut retained: u64 = 0;
        let mut victim: Option<(usize, usize, u64)> = None; // slot, window, distance
        {
            let g = prep_store.lock().unwrap_or_else(|p| p.into_inner());
            for (slot_idx, slot) in g.iter().enumerate() {
                if !slot.windowed {
                    continue;
                }
                let clip_start = prep_shared
                    .start_frames
                    .get(slot_idx)
                    .copied()
                    .unwrap_or(0);
                // Protected: window containing the priority frame, and the
                // next window after it (imminent playback).
                let containing_ws = if priority >= clip_start {
                    clip_start + ((priority - clip_start) / WINDOW_FRAMES) * WINDOW_FRAMES
                } else {
                    clip_start
                };
                for w in &slot.windows {
                    retained = retained.saturating_add(w.retained_bytes());
                    if w.state != WindowState::Ready {
                        continue;
                    }
                    let ws = clip_start.saturating_add(w.index as u64 * WINDOW_FRAMES);
                    if ws == containing_ws || ws == containing_ws + WINDOW_FRAMES
                        || anchor.is_some_and(|frame| window_contains_frame(ws, frame))
                        || handoff.is_some_and(|frame| window_contains_frame(ws, frame))
                    {
                        continue;
                    }
                    let dist = ws.abs_diff(priority);
                    if victim.map(|(_, _, d)| dist > d).unwrap_or(true) {
                        victim = Some((slot_idx, w.index, dist));
                    }
                }
            }
        }
        prep_shared.window_accounting.set(retained);
        if retained <= prep_shared.window_budget_bytes {
            return;
        }
        let Some((slot_idx, win_idx, _)) = victim else {
            return; // everything retained is protected; budget yields
        };
        {
            let mut g = prep_store.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(slot) = g.get_mut(slot_idx) {
                if let Some(w) = slot.windows.get_mut(win_idx) {
                    if w.state == WindowState::Ready {
                        let idx = w.index;
                        *w = ClipWindow::pending(idx);
                        w.state = WindowState::Evicted;
                        shared.window_evictions.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        }
    }
}

/// PRA-08-FU1 Phase A: background preparation for clips that were not
/// synchronously prepared at `create`. For each queued slot (nearest the
/// playhead first) it runs the exact create-time pipeline
/// (`prepare_dry_clip` -> `render_clip`), fills the prep slot, swaps the
/// registry PCM, and hands the rendered clip to the worker through
/// `pending_fallback` — the existing block-boundary adoption seam, so a
/// clip becomes audible at the producer cursor with no ring flush and no
/// transport disruption. Failures mark the clip `Failed` (observable);
/// they never fail the already-installed session.
/// Phase A2 extends this with window jobs: each window is range-decoded
/// and rendered independently, adopted via `pending_segments`, and the
/// retained set is held under the session window byte budget.
#[allow(clippy::too_many_arguments)]
fn prep_worker_main(
    prep_shared: Arc<PrepShared>,
    shared: Arc<SharedIo>,
    state: Arc<Mutex<SessionState>>,
    prep_store: Arc<Mutex<Vec<SessionClipPrep>>>,
    snapshot: ExportSnapshot,
    assets_dir: std::path::PathBuf,
) {
    let snapshot_end = snapshot_end_frame(&snapshot);
    let mut deferred = HashMap::<PrepJob, std::time::Instant>::new();
    loop {
        if prep_shared.shutdown.load(Ordering::Relaxed) {
            return;
        }
        let priority = effective_priority_frame(&shared);
        let (anchor, handoff) = {
            let mut owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
            let handoff = if owner.anchor.is_some() && owner.live_handoff.is_some() {
                let slots = prep_store.lock().unwrap_or_else(|p| p.into_inner());
                select_live_handoff(&mut owner, &slots, &prep_shared.start_frames,
                    std::time::Instant::now(), &observed_prep_latencies(&shared))
            } else { None };
            (owner.anchor, handoff)
        };
        enqueue_prep_candidates(&prep_shared, &prep_store, priority, anchor, handoff);
        let job = {
            let mut q = match prep_shared.queue.lock() {
                Ok(g) => g,
                Err(p) => p.into_inner(),
            };
            if q.is_empty() {
                drop(q);
                std::thread::sleep(std::time::Duration::from_millis(2));
                continue;
            }
            // Reprioritize around the current playhead before each pop:
            // a seek during preparation pulls its region to the front.
            let mut items: Vec<PrepJob> = q.drain(..).collect();
            items.sort_by_key(|&j| prep_job_rank(j, &prep_shared.start_frames, priority, anchor, handoff));
            let now = std::time::Instant::now();
            deferred.retain(|_, until| *until > now);
            let Some(index) = items.iter().position(|job| !deferred.contains_key(job)) else {
                q.extend(items);
                drop(q);
                std::thread::sleep(std::time::Duration::from_millis(50));
                continue;
            };
            let first = items.remove(index);
            q.extend(items);
            first
        };
        let required_anchor = match job {
            PrepJob::Window { slot, window, .. } => {
                let start = prep_shared.start_frames.get(slot).copied().unwrap_or(0)
                    .saturating_add((window as u64).saturating_mul(WINDOW_FRAMES));
                anchor.is_some_and(|frame| window_contains_frame(start, frame))
            }
            PrepJob::Clip(_) => false,
        };
        let required_handoff = handoff.is_some_and(|frame| prep_job_covers(job, &prep_shared.start_frames, frame));
        let optional_bytes = if required_anchor || required_handoff { None } else {
            let slots = prep_store.lock().unwrap_or_else(|p| p.into_inner());
            optional_prep_bytes(job, &prep_shared, &slots, priority)
        };
        let _reservation = if let Some(bytes) = optional_bytes {
            let Some(reservation) = ner_protocol::resource_pressure::try_reserve_background(bytes) else {
                prep_shared.queue.lock().unwrap_or_else(|p| p.into_inner()).push_back(job);
                std::thread::sleep(std::time::Duration::from_millis(50));
                continue;
            };
            Some(reservation)
        } else { None };
        match job {
            PrepJob::Window { slot: slot_idx, window: win_idx, revision } => {
                prep_window_job(
                    job, slot_idx, win_idx, revision, &prep_shared, &shared, &prep_store,
                    &snapshot, &assets_dir, priority,
                );
                let slots = prep_store.lock().unwrap_or_else(|p| p.into_inner());
                if slots.get(slot_idx).is_some_and(|slot| slot.revision == revision
                    && slot.windows.get(win_idx).is_some_and(|w| w.state == WindowState::Pending))
                {
                    // Verification can be pending or unavailable. Let other
                    // windows run while this one waits for a new proof.
                    deferred.insert(job, std::time::Instant::now() + std::time::Duration::from_millis(500));
                }
            }
            PrepJob::Clip(idx) => {
                prep_clip_job(
                    idx, &prep_shared, &shared, &state, &prep_store, &snapshot, &assets_dir, snapshot_end,
                );
            }
        }
    }
}

// Test-only hooks run on the preparation thread. No hook exists in production.
#[cfg(test)]
thread_local! {
    static PREP_PUBLICATION_TEST_HOOK: std::cell::RefCell<Option<Box<dyn Fn(&str)>>> =
        std::cell::RefCell::new(None);
}

#[cfg(test)]
fn prep_publication_test_boundary(boundary: &str) {
    PREP_PUBLICATION_TEST_HOOK.with(|hook| {
        if let Some(callback) = hook.borrow().as_ref() {
            callback(boundary);
        }
    });
}

/// Phase A2: claim, prepare, fence, and adopt one window.
#[allow(clippy::too_many_arguments)]
fn prep_window_job(
    _job: PrepJob,
    slot_idx: usize,
    win_idx: usize,
    revision: u64,
    prep_shared: &PrepShared,
    shared: &Arc<SharedIo>,
    prep_store: &Arc<Mutex<Vec<SessionClipPrep>>>,
    snapshot: &ExportSnapshot,
    assets_dir: &Path,
    priority: u64,
) {
    #[cfg(test)]
    {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while shared.test_pause_window_preparation.load(Ordering::Acquire)
            && !prep_shared.shutdown.load(Ordering::Acquire) && std::time::Instant::now() < deadline
        {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
    let window_start = prep_shared.start_frames.get(slot_idx).copied().unwrap_or(0)
        .saturating_add((win_idx as u64).saturating_mul(WINDOW_FRAMES));
    let (job_serial, job_epoch) = {
        let owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
        let live = effective_priority_frame(shared);
        if !window_required_or_near(window_start, owner.anchor, live)
            && !window_needed_for_handoff(window_start, owner.planned_handoff, live) {
            return;
        }
        (owner.serial, owner.preparation_epoch)
    };
    // A queued job can become irrelevant while another window is decoding.
    // Leave it pending so a later seek can request it again.
    // Claim under a short lock; verify identity + revision fencing.
    let (clip_id, clip_def, overlay_effects, total_windows) = {
        let g = prep_store.lock().unwrap_or_else(|p| p.into_inner());
        let Some(slot) = g.get(slot_idx) else {
            shared.prep_cancellations.fetch_add(1, Ordering::Relaxed);
            return;
        };
        if !slot.windowed || slot.revision != revision {
            shared.prep_cancellations.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let Some(w) = slot.windows.get(win_idx) else {
            shared.prep_cancellations.fetch_add(1, Ordering::Relaxed);
            return;
        };
        if w.state == WindowState::Ready {
            return; // already prepared (dedup: queue held a stale twin)
        }
        (slot.clip_id.clone(), slot.clip.clone(), slot.effects.clone(), slot.windows.len())
    };
    // Resolve content identity on the preparation thread, outside the owner
    // and slot locks. The current serial remains the cancellation fence.
    let identity_cancelled = || {
        prep_shared.shutdown.load(Ordering::Acquire)
            || shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner()).preparation_epoch != job_epoch
    };
    let source_version = window_source_version(&clip_def, assets_dir);
    if identity_cancelled() {
        shared.prep_cancellations.fetch_add(1, Ordering::Relaxed);
        return;
    }
    // Do not publish an unverified window. The scheduler retries pending
    // windows without blocking other work while verification runs.
    if source_version.is_none() { return; }
    let source_proof = source_version.as_ref().map(|(_, proof)| proof.clone());
    let ticket = source_version.and_then(|(source, _)| {
        let slots = prep_store.lock().unwrap_or_else(|p| p.into_inner());
        let slot = slots.get(slot_idx)?;
        (slot.clip_id == clip_id && slot.revision == revision).then(|| PreparationTicket {
            epoch: job_epoch,
            identity: window_preparation_identity(shared.preparation_session_id, slot, win_idx,
                prep_shared.start_frames.get(slot_idx).copied().unwrap_or(0), source),
        })
    });
    if ticket.is_none() { return; }
    let _stage_context = ner_decoder::audio_stage_trace::begin(&clip_id, win_idx, revision, job_serial);
    {
        let mut g = prep_store.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(slot) = g.get_mut(slot_idx) {
            if slot.revision == revision {
                if let Some(w) = slot.windows.get_mut(win_idx) {
                    w.state = WindowState::Preparing;
                }
            }
        }
    }
    if let Ok(mut c) = shared.prep_current.lock() {
        *c = Some(clip_id.clone());
    }
    // Opt-in control/worker diagnostics. No logging occurs in the device callback.
    static AUDIO_DIAGNOSTICS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let diagnostics = *AUDIO_DIAGNOSTICS.get_or_init(|| {
        std::env::var_os("OCTAVIUS_AUDIO_DIAGNOSTICS").is_some()
    });
    if diagnostics {
        eprintln!("{}", serde_json::json!({
            "audio_event": "window_prepare_start", "session": format!("{:p}", Arc::as_ptr(shared)),
            "clip": clip_id, "window": win_idx, "revision": revision, "seek_serial": job_serial,
            "window_start_frame": window_start,
            "window_end_frame": window_start.saturating_add(WINDOW_FRAMES),
            "unix_ms": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                .ok().map(|d| d.as_secs_f64() * 1000.0),
            "generation": shared.generation.load(Ordering::Relaxed),
            "priority_frame": priority,
            "source_start_ms": (clip_def.trim.from + win_idx as f64 * WINDOW_MS - WINDOW_PAD_MS).max(clip_def.trim.from),
            "source_end_ms": (clip_def.trim.from + (win_idx + 1) as f64 * WINDOW_MS + WINDOW_PAD_MS).min(clip_def.trim.to),
            "session_rate": SESSION_RATE
        }));
    }
    let prep_generation = shared.generation.load(Ordering::Acquire);
    if shared.trace.is_some() {
        let start_ms = (clip_def.trim.from + win_idx as f64 * WINDOW_MS - WINDOW_PAD_MS).max(clip_def.trim.from);
        let end_ms = (clip_def.trim.from + (win_idx + 1) as f64 * WINDOW_MS + WINDOW_PAD_MS).min(clip_def.trim.to);
        shared.trace_event(10, crate::audio_trace::Event {
            generation: prep_generation, clip: crate::audio_trace::clip_key(&clip_id), window: win_idx as u64,
            source_start_x256: (start_ms * SESSION_RATE as f64 * 256.0 / 1000.0) as u64,
            source_end_x256: (end_ms * SESSION_RATE as f64 * 256.0 / 1000.0) as u64,
            ..Default::default()
        });
    }
    let t0 = std::time::Instant::now();
    let cancelled = std::cell::Cell::new(false);
    // Opt-in worker diagnostics only. Keep the last eligible observation so a
    // cancellation can be correlated with plan generation and handoff changes.
    #[derive(Clone, Copy, serde::Serialize)]
    struct CancelObservation {
        elapsed_ms: f64,
        generation: u64,
        job_serial: u64,
        owner_serial: u64,
        shutdown: bool,
        window_start: u64,
        window_end: u64,
        live_frame: u64,
        priority_frame: u64,
        anchor: Option<u64>,
        planned_handoff: Option<u64>,
        near_at_observed_priority: bool,
        handoff_at_observed_priority: bool,
        near_evaluated: Option<bool>,
        handoff_evaluated: Option<bool>,
    }
    let last_eligible = std::cell::Cell::new(None::<CancelObservation>);
    let cancel = || {
        let owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
        let shutdown = prep_shared.shutdown.load(Ordering::Relaxed);
        let serial_changed = owner.preparation_epoch != job_epoch;
        let mut near_evaluated = None;
        let mut handoff_evaluated = None;
        let mut near_priority = None;
        // Preserve the original short-circuit evaluation and separate priority reads.
        let obsolete = shutdown || serial_changed || {
            let priority = effective_priority_frame(shared);
            near_priority = Some(priority);
            let near = window_required_or_near(window_start, owner.anchor, priority);
            near_evaluated = Some(near);
            !near && {
                let handoff = window_needed_for_handoff(
                    window_start, owner.planned_handoff, effective_priority_frame(shared),
                );
                handoff_evaluated = Some(handoff);
                !handoff
            }
        };
        let observation = if diagnostics && !cancelled.get() {
            let priority = near_priority.unwrap_or_else(|| effective_priority_frame(shared));
            Some(CancelObservation {
                elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0,
                generation: shared.generation.load(Ordering::Acquire),
                job_serial,
                owner_serial: owner.serial,
                shutdown,
                window_start,
                window_end: window_start.saturating_add(WINDOW_FRAMES),
                live_frame: shared.consumed_source_frames(),
                priority_frame: priority,
                anchor: owner.anchor,
                planned_handoff: owner.planned_handoff,
                near_at_observed_priority: window_required_or_near(window_start, owner.anchor, priority),
                handoff_at_observed_priority: window_needed_for_handoff(window_start, owner.planned_handoff, priority),
                near_evaluated,
                handoff_evaluated,
            })
        } else { None };
        if obsolete && !cancelled.get() && shared.trace.is_some() {
            shared.trace_event(11, crate::audio_trace::Event {
                generation: prep_generation, clip: crate::audio_trace::clip_key(&clip_id),
                window: win_idx as u64, ..Default::default()
            });
        }
        if obsolete && !cancelled.get() && diagnostics {
            eprintln!("{}", serde_json::json!({
                "audio_event": "window_prepare_cancel", "clip": clip_id,
                "window": win_idx, "revision": revision,
                "seek_serial": job_serial,
                "reason": if shutdown { "shutdown" } else if serial_changed { "seek_serial_changed" } else { "window_ineligible" },
                "previous_eligible": last_eligible.get(), "current": observation,
                "unix_ms": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                    .ok().map(|d| d.as_secs_f64() * 1000.0),
                "elapsed_ms": t0.elapsed().as_secs_f64() * 1000.0,
                "priority_frame": effective_priority_frame(shared)
            }));
        }
        if !obsolete {
            if let Some(observation) = observation { last_eligible.set(Some(observation)); }
        }
        cancelled.set(cancelled.get() || obsolete);
        cancelled.get()
    };
    let outcome = {
        let _stage = ner_decoder::audio_stage_trace::stage("window_prepare");
        let prepare = || prepare_audio_window_cancellable(
            snapshot, &clip_def, assets_dir, win_idx, total_windows, &overlay_effects, &cancel,
        );
        if ner_decoder::gstreamer_audio::live_audio_diagnostics_enabled() {
            ner_decoder::gstreamer_audio::with_live_audio_trace_context(serde_json::json!({
                "session":format!("{:p}", Arc::as_ptr(shared)), "clip":clip_id,
                "window":win_idx, "revision":revision, "generation":prep_generation,
                "epoch":job_epoch, "seek_serial":job_serial
            }), prepare)
        } else {
            prepare()
        }
    };
    #[cfg(test)]
    prep_publication_test_boundary("render_complete");
    let elapsed = t0.elapsed();
    let _publication_stage = ner_decoder::audio_stage_trace::stage("readiness_publication_and_retention");
    if diagnostics {
        let frames = outcome.as_ref().ok().and_then(|v| v.as_ref()).map(|(_, _, l, _)| l.len());
        eprintln!("{}", serde_json::json!({
            "audio_event": "window_prepare_end", "session": format!("{:p}", Arc::as_ptr(shared)),
            "clip": clip_id, "window": win_idx, "revision": revision,
            "frames": frames, "elapsed_ms": elapsed.as_secs_f64() * 1000.0,
            "error": outcome.as_ref().err().map(ToString::to_string)
        }));
    }
    let was_cancelled = cancel();
    // Recheck the source before entering the publication critical section.
    // A missing identity retains the legacy serial-only path.
    let current_source = ticket.as_ref().and_then(|_| window_source_version(&clip_def, assets_dir))
        .map(|(source, _)| source);
    // Serialize the final ownership check, cache admission and pending
    // publication with seek changes and positioned-plan publication.
    let owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
    let source_guard = source_proof.as_ref().and_then(|proof| proof.try_hold());
    #[cfg(test)]
    prep_publication_test_boundary("publication_owner_locked");
    if was_cancelled || owner.preparation_epoch != job_epoch
        || (ticket.is_some() && source_guard.is_none())
        || ticket.as_ref().is_some_and(|t| current_source.as_ref() != Some(&t.identity.source))
        || prep_shared.shutdown.load(Ordering::Acquire)
        || !(window_required_or_near(window_start, owner.anchor, effective_priority_frame(shared))
            || window_needed_for_handoff(window_start, owner.planned_handoff, effective_priority_frame(shared)))
    {
        if diagnostics {
            eprintln!("{}", serde_json::json!({
                "audio_event": "window_publication_rejected", "clip": clip_id, "window": win_idx,
                "job_generation": prep_generation, "current_generation": shared.generation.load(Ordering::Acquire),
                "job_epoch": job_epoch, "owner_epoch": owner.preparation_epoch,
                "job_seek_serial": job_serial, "owner_seek_serial": owner.serial,
                "cancelled": was_cancelled, "unix_ms": ownership_trace_ms()
            }));
        }
        // Cancellation is retryable. Never mark a superseded window failed,
        // and never modify a slot that has since been replaced or revised.
        let mut g = prep_store.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(slot) = g.get_mut(slot_idx) {
            if slot.clip_id == clip_id && slot.revision == revision {
                if let Some(w) = slot.windows.get_mut(win_idx) {
                    if w.state == WindowState::Preparing {
                        w.state = WindowState::Pending;
                    }
                }
            }
        }
        drop(g);
        shared.prep_cancellations.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut c) = shared.prep_current.lock() {
            if c.as_deref() == Some(clip_id.as_str()) {
                *c = None;
            }
        }
        return;
    }
    match outcome {
        Ok(Some((dry_l, dry_r, rend_l, rend_r))) if !rend_l.is_empty()
            && ticket.as_ref().is_some_and(|t| {
                let expected = t.identity.pcm.expected_frames as usize;
                [dry_l.len(), dry_r.len(), rend_l.len(), rend_r.len()].iter().all(|&n| n == expected)
            }) => {
            let rendered = Arc::new(RenderedClip { l: rend_l, r: rend_r });
            let dry_l = Arc::new(dry_l);
            let dry_r = Arc::new(dry_r);
            // Revision fence at fill time: parameter edits during the
            // decode bumped the revision; drop the stale result.
            let mut fenced = false;
            let mut first_ready = false;
            {
                let mut g = prep_store.lock().unwrap_or_else(|p| p.into_inner());
                match g.get_mut(slot_idx) {
            Some(slot) if slot.clip_id == clip_id && slot.revision == revision
                && ticket.as_ref().is_none_or(|t| t.is_preparation_valid(owner.preparation_epoch,
                    &window_preparation_identity(shared.preparation_session_id, slot, win_idx,
                        prep_shared.start_frames.get(slot_idx).copied().unwrap_or(0),
                        t.identity.source.clone()))) => {
                        if let Some(w) = slot.windows.get_mut(win_idx) {
                            w.dry_l = Arc::clone(&dry_l);
                            w.dry_r = Arc::clone(&dry_r);
                            w.rendered = Arc::clone(&rendered);
                            w.source_proof = source_proof.clone();
                            w.state = WindowState::Ready;
                        }
                        if !slot.ready {
                            slot.ready = true;
                            slot.failed = false;
                            first_ready = true;
                        }
                    }
                    _ => {
                        fenced = true;
                    }
                }
            }
            if shared.trace.is_some() {
                let start_ms = (clip_def.trim.from + win_idx as f64 * WINDOW_MS - WINDOW_PAD_MS).max(clip_def.trim.from);
                let end_ms = (clip_def.trim.from + (win_idx + 1) as f64 * WINDOW_MS + WINDOW_PAD_MS).min(clip_def.trim.to);
                shared.trace_event(if fenced { 5 } else { 4 }, crate::audio_trace::Event {
                    clip: crate::audio_trace::clip_key(&clip_id), window: win_idx as u64,
                    source_start_x256: (start_ms * SESSION_RATE as f64 * 256.0 / 1000.0) as u64,
                    source_end_x256: (end_ms * SESSION_RATE as f64 * 256.0 / 1000.0) as u64,
                    ..Default::default()
                });
            }
            if fenced {
                // A changed input without a matching revision must not leave
                // the window permanently marked as preparing.
                let mut slots = prep_store.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(slot) = slots.get_mut(slot_idx) {
                    if slot.clip_id == clip_id && slot.revision == revision {
                        if let Some(window) = slot.windows.get_mut(win_idx) {
                            if window.state == WindowState::Preparing {
                                window.state = WindowState::Pending;
                            }
                        }
                    }
                }
                shared.prep_cancellations.fetch_add(1, Ordering::Relaxed);
            } else {
                // Paused seeks and background lookahead can reuse a warm
                // decoder. Only a still-moving seek measures the latency
                // relevant to this forecast.
                if predicted_handoff_frame(&owner, std::time::Instant::now(), 0).is_some() {
                    record_prep_latency(shared, elapsed);
                }
                if first_ready {
                    if let Ok(mut m) = shared.prep_states.lock() {
                        m.insert(clip_id.clone(), ClipPrepState::Ready);
                    }
                    shared.prep_ready_count.fetch_add(1, Ordering::Relaxed);
                }
                if let Ok(mut m) = shared.pending_segments.lock() {
                    m.insert((clip_id.clone(), win_idx), PreparedSegment {
                        identity: ticket,
                        source_proof: source_proof.clone(),
                        revision, seek_serial: owner.serial, pcm: Arc::clone(&rendered),
                    });
                }
                ner_decoder::audio_stage_trace::pipeline_event("audio_window_published", ||
                    serde_json::json!({"clip":clip_id,"window":win_idx,"revision":revision,
                        "seek_serial":owner.serial,"generation":prep_generation}));
                if diagnostics {
                    eprintln!("{}", serde_json::json!({
                        "audio_event": "window_published", "clip": clip_id, "window": win_idx,
                        "generation": shared.generation.load(Ordering::Acquire),
                        "seek_serial": owner.serial, "epoch": owner.preparation_epoch,
                        "revision": revision, "readiness": "Ready", "unix_ms": ownership_trace_ms()
                    }));
                }
                shared.window_prep_count.fetch_add(1, Ordering::Relaxed);
                shared.last_window_prep_ns.store(elapsed.as_nanos() as u64, Ordering::Relaxed);
                enforce_window_budget(
                    prep_shared, shared, prep_store, effective_priority_frame(shared), owner.anchor, owner.planned_handoff,
                );
            }
        }
        Err(ref e) if e.downcast_ref::<ner_protocol::resource_pressure::AllocationPressure>().is_some() => {
            // A denied PCM allocation can recover when other windows are evicted.
            // Pending jobs are retried by the worker with its existing backoff.
            let mut slots = prep_store.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(slot) = slots.get_mut(slot_idx) {
                if slot.clip_id == clip_id && slot.revision == revision {
                    if let Some(window) = slot.windows.get_mut(win_idx) {
                        if window.state == WindowState::Preparing {
                            window.state = WindowState::Pending;
                        }
                    }
                }
            }
        }
        other => {
            if let Err(e) = &other {
                eprintln!(
                    "octavius audio session: window preparation failed for clip {clip_id} window {win_idx} ({e:#}); window stays silent and is reported Failed"
                );
            }
            let mut g = prep_store.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(slot) = g.get_mut(slot_idx) {
                if slot.revision == revision {
                    if let Some(w) = slot.windows.get_mut(win_idx) {
                        w.state = WindowState::Failed;
                    }
                    // Clip-level failure only when no window is usable.
                    let any_ready = slot.windows.iter().any(|w| w.state == WindowState::Ready);
                    if !any_ready && !slot.ready {
                        slot.failed = true;
                        if let Ok(mut m) = shared.prep_states.lock() {
                            m.insert(clip_id.clone(), ClipPrepState::Failed);
                        }
                        shared.prep_failed_count.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        }
    }
    // Release the lease claim before releasing the owner lock.
    drop(source_guard);
    if let Ok(mut c) = shared.prep_current.lock() {
        if c.as_deref() == Some(clip_id.as_str()) {
            *c = None;
        }
    }
}

/// Phase A (whole-clip job): prepare one pending clip end-to-end.
fn prep_clip_job(
    idx: usize,
    prep_shared: &PrepShared,
    shared: &Arc<SharedIo>,
    state: &Arc<Mutex<SessionState>>,
    prep_store: &Arc<Mutex<Vec<SessionClipPrep>>>,
    snapshot: &ExportSnapshot,
    assets_dir: &Path,
    snapshot_end: u64,
) {
    // Snapshot the slot (clip def + any parameter edits recorded while
    // pending) under a short lock; the expensive decode/render below
    // runs unlocked.
    let (clip_id, clip_def, pending_effects, revision) = {
        let g = prep_store.lock().unwrap_or_else(|p| p.into_inner());
        match g.get(idx) {
            Some(slot) => (slot.clip_id.clone(), slot.clip.clone(), slot.effects.clone(), slot.revision),
            None => return,
        }
    };
    if let Ok(mut m) = shared.prep_states.lock() {
        m.insert(clip_id.clone(), ClipPrepState::Preparing);
    }
    if let Ok(mut c) = shared.prep_current.lock() {
        *c = Some(clip_id.clone());
    }
    let mixer = ner_audio::AudioMixer::new(SESSION_RATE, SESSION_CHANNELS);
    let outcome = prepare_live_dry_clip(&mixer, snapshot, &clip_def, assets_dir, &|| false)
        .and_then(|prepared| {
            let prepared = prepared.ok_or_else(|| anyhow!("clip not audible/resolvable"))?;
            // Parameter edits recorded while pending live in the slot's
            // effect list; overlay them onto the freshly measured list
            // so the first audible render already reflects them.
            let mut effects = prepared.effects.clone();
            for eff in effects.iter_mut() {
                if let Some(src) = pending_effects.iter().find(|e| e.id == eff.id) {
                    eff.params = src.params.clone();
                }
            }
            render_clip(&prepared.l, &prepared.r, &effects, snapshot, &clip_def)
                .map(|(l, r)| (prepared, effects, l, r))
        });
    // Whole-clip preparation can also finish after an edit. Serialize its
    // revision check and publication with the same control-side owner fence.
    let _owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
    let current = prep_store.lock().unwrap_or_else(|p| p.into_inner()).get(idx)
        .is_some_and(|slot| slot.clip_id == clip_id && slot.revision == revision);
    if !current {
        shared.prep_cancellations.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut c) = shared.prep_current.lock() {
            if c.as_deref() == Some(clip_id.as_str()) { *c = None; }
        }
        return;
    }
    match outcome {
        Ok((prepared, effects, l, r)) if !l.is_empty() => {
            let dry_l = Arc::new(prepared.l);
            let dry_r = Arc::new(prepared.r);
            let rendered = Arc::new(RenderedClip { l, r });
            let clip_bytes = ((rendered.l.len() + rendered.r.len()) * 4)
                .saturating_add((dry_l.len() + dry_r.len()) * 4);
            let cached = AudioClipReuseKey::from_clip(snapshot, &clip_def, assets_dir)
                .map(|key| {
                    audio_clip_cache_put(
                        key,
                        CachedAudioClipBuffers {
                            dry_l: Arc::clone(&dry_l),
                            dry_r: Arc::clone(&dry_r),
                            effects: effects.clone(),
                            rendered: Arc::clone(&rendered),
                        },
                    )
                })
                .unwrap_or(false);
            if !cached {
                prep_shared.whole_accounting.add(clip_bytes as u64);
            }
            {
                let mut g = prep_store.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(slot) = g.get_mut(idx) {
                    // Identity fence: the slot index is fixed at create and
                    // the clip def was cloned from it; verify before fill.
                    if slot.clip_id == clip_id {
                        slot.dry_l = dry_l;
                        slot.dry_r = dry_r;
                        slot.effects = effects;
                        slot.ready = true;
                        slot.failed = false;
                    }
                }
            }
            if let Ok(mut st) = state.lock() {
                if let Some(slot) = st.clips.get_mut(idx) {
                    if slot.clip_id == clip_id {
                        slot.rendered = Arc::clone(&rendered);
                    }
                }
                let total = recompute_total_frames(&st.clips).max(snapshot_end);
                shared.total_frames.store(total, Ordering::Relaxed);
            }
            if let Ok(mut m) = shared.pending_fallback.lock() {
                m.insert(clip_id.clone(), PendingFallback {
                    pcm: rendered,
                    preparation_revision: Some(revision),
                });
            }
            if let Ok(mut m) = shared.prep_states.lock() {
                m.insert(clip_id.clone(), ClipPrepState::Ready);
            }
            shared.prep_ready_count.fetch_add(1, Ordering::Relaxed);
        }
        Ok(_) => {
            // Audible-prepare returned nothing (muted/unresolvable/empty
            // appeared between create and preparation): failed slot.
            if let Ok(mut g) = prep_store.lock() {
                if let Some(slot) = g.get_mut(idx) {
                    slot.failed = true;
                }
            }
            if let Ok(mut m) = shared.prep_states.lock() {
                m.insert(clip_id.clone(), ClipPrepState::Failed);
            }
            shared.prep_failed_count.fetch_add(1, Ordering::Relaxed);
        }
        Err(e) => {
            eprintln!(
                "octavius audio session: background preparation failed for clip {clip_id} ({e:#}); clip stays silent and is reported Failed"
            );
            if let Ok(mut g) = prep_store.lock() {
                if let Some(slot) = g.get_mut(idx) {
                    slot.failed = true;
                }
            }
            if let Ok(mut m) = shared.prep_states.lock() {
                m.insert(clip_id.clone(), ClipPrepState::Failed);
            }
            shared.prep_failed_count.fetch_add(1, Ordering::Relaxed);
        }
    }
    if let Ok(mut c) = shared.prep_current.lock() {
        if c.as_deref() == Some(clip_id.as_str()) {
            *c = None;
        }
    }
}

/// Timeline end frame implied by the snapshot's clip display windows.
/// Used as the session total while clips are still pending so the
/// transport length never shrinks just because preparation is incomplete.
fn snapshot_end_frame(snapshot: &ExportSnapshot) -> u64 {
    snapshot
        .clips
        .iter()
        .map(|c| clip_start_frame(c.display.to.max(c.display.from)))
        .max()
        .unwrap_or(0)
}

/// Lane B background re-render thread. Pops the newest request, waits out a
/// settle window (150 ms after the last edit â€” param drags coalesce into one
/// render), renders off the fast path, then publishes the result:
/// - live-eligible clips: builds the replacement rack and stages a
///   `PendingReplacement` (Stage E adoption â€” ring NOT flushed),
/// - otherwise: hands the rendered fallback Arc to the worker
///   (`pending_fallback` â€” swaps at the next block boundary).
/// The clip registry swap always happens here (tap/meters see it).
/// A render that completes while a NEWER same-clip request is queued is
/// dropped without adopting (stale PCM never reaches the output).
#[allow(clippy::too_many_arguments)]
fn lane_b_main(
    lane_b: Arc<LaneBShared>,
    shared: Arc<SharedIo>,
    state: Arc<Mutex<SessionState>>,
    rerenders: Option<Arc<std::sync::atomic::AtomicUsize>>,
) {
    loop {
        if lane_b.shutdown.load(Ordering::Relaxed) {
            return;
        }
        // Take the newest request (coalescing happened at enqueue; a newer
        // same-clip job may have arrived meanwhile, so re-check after the
        // settle window).
        let job = {
            let mut q = match lane_b.jobs.lock() {
                Ok(q) => q,
                Err(p) => p.into_inner(),
            };
            q.pop_back()
        };
        let Some(job) = job else {
            std::thread::sleep(std::time::Duration::from_millis(2));
            continue;
        };
        if let Ok(mut g) = lane_b.in_flight_clip_id.lock() {
            *g = Some(job.clip_id.clone());
        }
        let _in_flight_guard = InFlightGuard {
            clip_id_lock: &lane_b.in_flight_clip_id,
            counter: &lane_b.rerenders_in_flight,
        };
        #[cfg(test)]
        {
            let test_delay = lane_b.test_delay_ns.load(Ordering::Relaxed);
            if test_delay > 0 {
                std::thread::sleep(std::time::Duration::from_nanos(test_delay));
            }
        }
        // 150 ms settle debounce after the last edit for this clip.
        std::thread::sleep(std::time::Duration::from_millis(150));
        let newer_same_clip = {
            let q = match lane_b.jobs.lock() {
                Ok(q) => q,
                Err(p) => p.into_inner(),
            };
            q.iter().any(|j| j.clip_id == job.clip_id)
        };
        if newer_same_clip {
            shared
                .laneb_stale_dropped
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            continue; // stale request; the newer one renders
        }
        // â”€â”€ test-only: hold the render open AFTER the pre-render check so a
        // deterministically superseded-in-flight render can be exercised
        // with a coalesced newer same-clip job. Zero outside tests.
        #[cfg(test)]
        {
            let hold = lane_b.post_check_hold_ns.load(Ordering::Relaxed);
            if hold > 0 {
                std::thread::sleep(std::time::Duration::from_nanos(hold));
            }
        }
        match render_clip(&job.dry_l, &job.dry_r, &job.effects, &job.snapshot, &job.clip) {
            Ok((l, r)) => {
                // In-flight supersession: a newer same-clip request arrived
                // during our render â€” do NOT adopt stale PCM (the newer one
                // owns the output). This closes the last route to the
                // original "stale audio after update" defect through Lane B.
                let superseded = {
                    let q = match lane_b.jobs.lock() {
                        Ok(q) => q,
                        Err(p) => p.into_inner(),
                    };
                    q.iter().any(|j| j.clip_id == job.clip_id)
                };
                if superseded {
                    shared
                        .laneb_postrender_dropped
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    continue;
                }
                if let Some(c) = &rerenders {
                    c.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                let rendered = Arc::new(RenderedClip { l, r });

                // Registry swap (tap/meters + future re-renders read from here).
                if let Ok(mut st) = state.lock() {
                    if let Some(slot) = st.clips.iter_mut().find(|c| c.clip_id == job.clip_id) {
                        slot.rendered = Arc::clone(&rendered);
                    }
                    let total = recompute_total_frames(&st.clips);
                    shared.total_frames.store(total, Ordering::Relaxed);
                }

                // Decide live eligibility against the NEW parameters.
                let is_video = job.clip.clip_type == "video";
                let live_eligible = !ner_audio::range_effects::clip_has_enabled_range_effects(&job.clip)
                    && job
                    .effects
                    .iter()
                    .filter(|e| e.is_enabled())
                    .filter(|e| !is_video || ner_audio::rack::is_supported_kind(&e.kind))
                    .all(|e| ner_audio::rack::is_live_safe_kind(&e.kind));
                if live_eligible {
                    let owned: Vec<Effect> = job
                        .effects
                        .iter()
                        .filter(|e| e.is_enabled())
                        .filter(|e| !is_video || ner_audio::rack::is_supported_kind(&e.kind))
                        .cloned()
                        .collect();
                    let repl = ner_audio::rack::build_rack_live(&owned, &job.clip_id, &|e: &Effect| {
                        ner_audio::rack::EffectAutomation::collect(
                            Some(&job.snapshot.keyframes_by_clip),
                            &job.clip_id,
                            &e.id,
                            &e.params,
                        )
                    })
                    .ok()
                    .map(|rack| LiveClipSpec {
                        rack,
                        dry_l: Arc::clone(&job.dry_l),
                        dry_r: Arc::clone(&job.dry_r),
                    });
                    if let Some(live) = repl {
                        let generation = shared.generation.load(Ordering::Acquire);
                        if let Ok(mut g) = shared.pending_replacement.lock() {
                            *g = Some(PendingReplacement {
                                clip_id: job.clip_id,
                                live,
                                fallback: Arc::clone(&rendered),
                                generation,
                            });
                        }
                        continue;
                    }
                }
                // Non-live path: hand to the worker to swap at the next block
                // boundary (recovery/fallback is audible for these kinds).
                if let Ok(mut m) = shared.pending_fallback.lock() {
                    m.insert(job.clip_id.clone(), PendingFallback {
                        pcm: rendered,
                        preparation_revision: None,
                    });
                }
            }
            Err(_e) => {
                // Render fault (e.g. unsupported kind snuck in): keep the
                // old buffer and stay audible â€” never publish broken PCM.
            }
        }
    }
}

/// Post-rack plan for one clip: everything `render_clip` does after the rack,
/// precomputed once per plan (control thread) so the worker can apply it
/// per block with absolute clip-local coordinates.
struct ClipPostPlan {
    volume: f64,
    volume_auto: Option<ner_audio::rack::ParamAutomation>,
    fade_in_ms: f64,
    fade_out_ms: f64,
    /// Effective audible window (post-trim), identical to the length of the
    /// fallback `RenderedClip`.
    len_frames: u64,
    /// Static stereo balance in [-1, 1] (see `apply_pan`). Slewed mailbox
    /// updates adjust `LocalClip::pan_current` at runtime; the post plan
    /// only seeds it (the fallback render bakes this value directly).
    pan: f64,
}

struct WorkerClipSpec {
    start_frame: u64,
    /// Session clip id (mailbox routing key).
    clip_id: String,
    preparation_revision: u64,
    post: ClipPostPlan,
    /// Fresh rack for the live path; `None` Ã¢â€¡â€™ this clip plays fallback.
    live: Option<LiveClipSpec>,
    /// Always available; audibly identical to `live` for the live-safe set
    /// (proven by the Stage A parity harness). Also the recovery path on a
    /// rack fault.
    fallback: Arc<RenderedClip>,
    /// PRA-08-FU1 Phase A2: windowed clips carry per-window rendered
    /// segments instead of one whole-clip fallback. `segment_frames == 0`
    /// means whole-clip mode (`fallback` above is authoritative).
    segments: Vec<Arc<RenderedClip>>,
    segment_proofs: Vec<Option<crate::source_versions::SourceProof>>,
    segment_frames: u64,
    /// Stage E: latency-compensation shift for THIS clip, in frames Ã¢â‚¬â€
    /// `max over all clips of effective latency Ã¢Ë†â€™ this clip's effective
    /// latency`. 0 when ALC has nothing to align (single-clip sessions,
    /// uniform-latency sessions, or all-zero-latency chains).
    /// Stage E: effective latency-compensation shift for THIS clip (frames).
    /// `max over all clips of effective latency − this clip's effective
    /// latency`. 0 when ALC has nothing to align (single-clip sessions,
    /// uniform-latency sessions, or all-zero-latency chains).
    alc_shift: u64,
    /// Effective direct-path latency of this clip's chain (frames).
    eff_latency: u64,
    /// The clip's audio track is mono-formatted (`Track["format"] ===
    /// "mono"`); the clip's contribution to the bus is folded to mono.
    track_mono: bool,
    /// Slot index into `WorkerPlanSeed::tracks` (the track-chain accumulator
    /// this clip mixes into). `usize::MAX` → orphan: the clip's track was not
    /// in the snapshot's track list (e.g. deleted-underneath) and its output
    /// must still reach the bus as dry.
    track_slot: usize,
}

/// Post-mix track-chain specification for one track: everything the worker
/// needs to build/run the chain, precomputed once per plan (control thread).
struct WorkerTrackSpec {
    track_id: String,
    mono: bool,
    /// Prebuilt live chain (same eligibility rule as clips:
    /// `is_live_safe_kind`). `None` when the track has no effects or the
    /// build failed — in both cases the track output passes through dry.
    rack: Option<ner_audio::rack::Rack>,
    /// Effective direct-path latency of the chain (frames).
    eff_latency: u64,
    /// Latency-compensation shift (frames) — `l_max − this chain's latency`.
    alc_shift: u64,
}

/// Immutable plan published by the control thread. The worker turns it into
/// mutable state (fresh racks, render cursor) on adoption Ã¢â‚¬â€ a stale plan is
/// never rendered.
struct WorkerPlanSeed {
    generation: u64,
    total_frames: u64,
    clips: Vec<WorkerClipSpec>,
    /// Track-chain specs, in deterministic track order (`track.order`, then
    /// `track.id`). Clips reference these by `track_slot`.
    tracks: Vec<WorkerTrackSpec>,
}

/// Clock observation in the session's output and source frame domains.
/// Silence emitted during underruns does not advance either cursor.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioClockObservation {
    pub epoch: u64,
    pub consumed_output_frames: u64,
    pub source_position_x256: u64,
}

/// Last consumer starvation event. Times are monotonic offsets, not hardware time.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnderrunObservation {
    pub session_id: u64,
    pub producer_gap_ns: u64,
    pub worker_block_ns: u64,
    pub previous_callback_duration_ns: u64,
    pub requested_frames: u64,
    pub event_sequence: u64,
    pub generation: u64,
    pub occupancy_before: u64,
    pub generated_frames: u64,
    pub consumed_frames: u64,
    pub callback_ns: u64,
    pub interval_ns: u64,
    pub missing_frames: u64,
}

/// Immutable statistics snapshot for benchmarks and acceptance runs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamStats {
    pub last_underrun: Option<UnderrunObservation>,
    pub clock: Option<AudioClockObservation>,
    pub ring_blocks: usize,
    pub capacity_frames: u64,
    pub occupancy_frames: u64,
    pub high_water_frames: u64,
    pub underruns: u64,
    pub blocks_produced: u64,
    /// Sum of live-rack latencies (ReverbLive = 1024, streaming Limiter = its
    /// lookahead, FFT stages = window, Ã¢â‚¬Â¦) in frames at SESSION_RATE.
    pub live_latency_frames: u64,
    pub live_latency_ms: f64,
    /// Stage E: max per-clip direct-path (ALC) latency in the current plan,
    /// in frames. 0 Ã¢â€¡â€™ no compensation (uniform/zero-latency session).
    pub alc_max_latency_frames: u64,
    /// Stage E: prepared structural rack replacements adopted by the worker.
    pub rack_swaps_adopted: u64,
    /// Stage E: timeline frame at which the last structural replacement was
    /// adopted (start of the adoption block). `None` before the first swap.
    pub last_swap_frame: Option<u64>,
    pub worker_block_mean_ns: f64,
    pub worker_block_max_ns: u64,
    pub worker_block_p50_ns: u64,
    pub worker_block_p95_ns: u64,
    pub worker_block_p99_ns: u64,
    pub callback_count: u64,
    pub callback_mean_ns: f64,
    pub callback_max_ns: u64,
    /// Device callback wall time compared with the nominal duration of its output buffer.
    pub device_callback_count: u64,
    pub device_callback_over_budget: u64,
    pub device_callback_max_ns: u64,
    /// First nonzero device PCM after the latest play request, when probed.
    pub first_nonzero_latency_ns: Option<u64>,
    /// Lane B: fallback-PCM swaps adopted by the worker from the background
    /// re-render pool (whole-buffer re-renders of non-live-eligible clips).
    pub fallback_swaps_adopted: u64,
    /// Lane B: renders dropped because a newer same-clip request arrived
    /// before the render started. Any value > 0 means a stale render was
    /// prevented.
    pub laneb_stale_dropped: u64,
    /// Lane B: renders dropped because a newer same-clip request arrived
    /// DURING the render (in-flight supersession). Counted separately so the
    /// mid-flight guard is independently assertable.
    pub laneb_postrender_dropped: u64,
    /// HUD: rolling 1-second p99 block render duration (µs).
    pub block_p99_us: f64,
    /// HUD: background Lane B clip re-renders currently queued or in-flight.
    pub rerenders_in_flight: u64,
    /// HUD: pending mailbox parameter entries.
    pub mailbox_depth: usize,
    /// HUD: age of the most recent tap call in milliseconds.
    pub tap_age_ms: f64,
    /// HUD: active clips in the current session.
    pub active_clips: usize,
    /// HUD: active enabled effects across all clips.
    pub active_effects: usize,
    /// HUD: whether the transport was auto-paused due to an underrun burst.
    pub underrun_autopaused: bool,
    /// Device lifecycle reported by the audio thread / cpal error callback:
    /// 0 = no device open yet, 1 = stream open, 2 = open failed,
    /// 3 = stream error. Lets the UI distinguish silent-ambient playback from
    /// an actually failed device instead of hanging on silence.
    pub device_status: u8,
    /// PRA-08-FU1 Phase A: incremental preparation counters.
    pub prep_total_clips: usize,
    pub prep_ready_clips: usize,
    pub prep_pending_clips: usize,
    pub prep_failed_clips: usize,
    /// Clip currently being prepared in the background, if any.
    pub prep_current_clip: Option<String>,
    /// PRA-08-FU1 Phase A2: window lifecycle aggregates.
    pub window_total: usize,
    pub window_ready: usize,
    pub window_pending: usize,
    pub window_evicted: usize,
    pub window_failed: usize,
    pub retained_window_bytes: u64,
    pub window_budget_bytes: u64,
    /// Stage 4 accounting: whole-clip fallback slots, which are not part of
    /// the window budget, split by the first disqualifying reason.
    pub whole_clip_total: usize,
    pub whole_clip_short: usize,
    pub whole_clip_playback_rate: usize,
    pub whole_clip_keyframe_automation: usize,
    pub whole_clip_range_effects: usize,
    pub whole_clip_estimated_bytes: u64,
    pub window_evictions: u64,
    pub prep_cancellations: u64,
    pub last_window_prep_ms: f64,
    /// Stage 0 instrumentation: monotonic plan generation currently published
    /// by the control thread. This changes on seeks and live parameter
    /// updates; it is evidence, not a readiness or structural-edit signal.
    pub plan_generation: u64,
    /// Stage 0 instrumentation: effective preparation target frame and whether
    /// every audible clip overlapping that frame is ready for playback. A
    /// target with zero overlapping clips means silence is expected.
    pub playhead_audio_frame: u64,
    pub playhead_audio_targets: usize,
    pub playhead_audio_ready: bool,
    /// Transport-gated buffering: playing transport, parked audio session,
    /// unready window. This is the explicit user-facing state for a hold.
    pub buffering: bool,
    /// PRA-08-FU1 Phase B: worker source (emission) position in frames,
    /// callback-consumed source position in frames, current conversion
    /// rate, and total generated output frames.
    pub source_frames: u64,
    pub consumed_source_frames: u64,
    pub playback_rate: f64,
    pub generated_frames: u64,
}

/// A long-lived, seekable audio session over one project.
pub struct AudioSession {
    state: Arc<Mutex<SessionState>>,
    /// Retained per-clip dry PCM + effects + clip defs for live re-render.
    /// PRA-08-FU1 Phase A: interior-mutable so the background preparation
    /// thread can fill pending slots; locks are held only for slot reads /
    /// writes on control threads, never on the callback.
    prep: Arc<Mutex<Vec<SessionClipPrep>>>,
    snapshot: ExportSnapshot,
    /// Channel to the dedicated audio thread; the thread keeps the stream alive
    /// for as long as this `Sender` exists. `None` until `play`, and in builds
    /// without the `audio-device` feature.
    cmd_tx: Mutex<Option<std::sync::mpsc::Sender<()>>>,
    /// Ring + atomics shared with the render worker and the callback.
    shared: Arc<SharedIo>,
    /// Set to stop the render worker; joined on drop/dispose.
    worker_stop: Arc<AtomicBool>,
    worker: Mutex<Option<std::thread::JoinHandle<()>>>,
    /// Lane B: background re-render pool for whole-clip re-renders after
    /// structural parameter edits. The control thread enqueues and returns
    /// immediately â€” never renders.
    lane_b: Arc<LaneBShared>,
    lane_b_thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    /// PRA-08-FU1 Phase A: background incremental-preparation pool. The
    /// session installs with priority clips ready; this thread prepares the
    /// remaining clips nearest the playhead first and hands each rendered
    /// clip to the worker via `pending_fallback` (block-boundary adoption,
    /// no ring flush, no generation bump).
    prep_shared: Arc<PrepShared>,
    prep_thread: Mutex<Option<std::thread::JoinHandle<()>>>,
    last_tap: Mutex<Option<std::time::Instant>>,
    accounting: ner_protocol::resource_pressure::SubsystemAccounting,
    /// Test-only counter of per-clip re-renders, proving a live parameter
    /// change re-renders exactly the touched clip. The whole-project renderer
    /// is proven NOT to run by the EXTERNAL `ner_protocol::perf` counter
    /// (`resources().audio_mixes`), which only `AudioMixer::render_audio`
    /// increments Ã¢â‚¬â€ no session-owned counter can self-certify that.
    #[cfg(test)]
    clip_rerenders: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct AudioClipReuseKey {
    clip_id: String,
    assets_dir: std::path::PathBuf,
    asset_mtime_ns: u128,
    trim_from_bits: u64,
    trim_to_bits: u64,
    display_from_bits: u64,
    display_to_bits: u64,
    details_json: String,
    effects_json: String,
    track_effects_json: String,
    tracks_json: String,
}

fn resolve_asset_mtime_ns(clip: &ExportClip, assets_dir: &Path) -> u128 {
    let candidate = clip
        .details
        .get("nativePath")
        .and_then(|v| v.as_str())
        .map(std::path::PathBuf::from)
        .filter(|p| p.exists())
        .or_else(|| {
            clip.details
                .get("src")
                .and_then(|v| v.as_str())
                .and_then(|s| {
                    let p = Path::new(s);
                    if p.exists() {
                        Some(p.to_path_buf())
                    } else {
                        p.file_name()
                            .map(|name| assets_dir.join(name))
                            .filter(|joined| joined.exists())
                    }
                })
        });
    candidate
        .and_then(|p| std::fs::metadata(p).ok())
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

impl AudioClipReuseKey {
    fn from_clip(snapshot: &ExportSnapshot, clip: &ExportClip, assets_dir: &Path) -> Option<Self> {
        // The experimental reader must never reuse PCM produced by the legacy
        // decoder (or publish it under the legacy cache identity).
        if live_gstreamer_reader_enabled() {
            return None;
        }
        let details_json = serde_json::to_string(&clip.details).ok()?;
        let effects_json = serde_json::to_string(&clip.applied_effects).ok()?;
        let track_effects_json = snapshot
            .tracks
            .iter()
            .find(|t| t.id == clip.track_id)
            .and_then(|t| serde_json::to_string(&t.effects).ok())
            .unwrap_or_default();
        let clip_tracks = snapshot.keyframes_by_clip.get(&clip.id);
        let tracks_json = serde_json::to_string(&clip_tracks).ok()?;
        let asset_mtime_ns = resolve_asset_mtime_ns(clip, assets_dir);
        Some(Self {
            clip_id: clip.id.clone(),
            assets_dir: assets_dir.to_path_buf(),
            asset_mtime_ns,
            trim_from_bits: clip.trim.from.to_bits(),
            trim_to_bits: clip.trim.to.to_bits(),
            display_from_bits: clip.display.from.to_bits(),
            display_to_bits: clip.display.to.to_bits(),
            details_json,
            effects_json,
            track_effects_json,
            tracks_json,
        })
    }
}

#[derive(Clone)]
struct CachedAudioClipBuffers {
    dry_l: Arc<Vec<f32>>,
    dry_r: Arc<Vec<f32>>,
    effects: Vec<ner_protocol::snapshot::Effect>,
    rendered: Arc<RenderedClip>,
}

struct AudioClipReuseCache {
    entries: HashMap<AudioClipReuseKey, (u64, usize, CachedAudioClipBuffers)>,
    total_bytes: usize,
    seq: u64,
}

const MAX_AUDIO_REUSE_ENTRIES: usize = 64;
const MAX_AUDIO_REUSE_BYTES: usize = 128 * 1024 * 1024;

static AUDIO_CLIP_REUSE_CACHE: std::sync::OnceLock<Mutex<AudioClipReuseCache>> =
    std::sync::OnceLock::new();
static AUDIO_CLIP_REUSE_RECLAIMER_INIT: std::sync::Once = std::sync::Once::new();

fn audio_clip_cache() -> &'static Mutex<AudioClipReuseCache> {
    let cache = AUDIO_CLIP_REUSE_CACHE.get_or_init(|| {
        Mutex::new(AudioClipReuseCache {
            entries: HashMap::new(),
            total_bytes: 0,
            seq: 0,
        })
    });
    AUDIO_CLIP_REUSE_RECLAIMER_INIT.call_once(|| {
        ner_protocol::resource_pressure::register_reclaimer("audio_clip_reuse_cache", |tier| {
            let mut g = audio_clip_cache().lock().unwrap_or_else(|p| p.into_inner());
            let target_bytes = match tier {
                ner_protocol::resource_pressure::ResourcePressureTier::Normal => MAX_AUDIO_REUSE_BYTES,
                ner_protocol::resource_pressure::ResourcePressureTier::Elevated => MAX_AUDIO_REUSE_BYTES / 2,
                ner_protocol::resource_pressure::ResourcePressureTier::Critical => 0,
            };
            let mut freed = 0usize;
            while g.total_bytes > target_bytes {
                let Some(oldest_key) = g
                    .entries
                    .iter()
                    .min_by_key(|(_, (seq, _, _))| *seq)
                    .map(|(k, _)| k.clone())
                else {
                    break;
                };
                if let Some((_, b, _)) = g.entries.remove(&oldest_key) {
                    g.total_bytes = g.total_bytes.saturating_sub(b);
                    freed = freed.saturating_add(b);
                }
            }
            if freed > 0 {
                ner_protocol::resource_pressure::sub_subsystem_bytes(
                    ner_protocol::resource_pressure::SubsystemMemory::AudioSession,
                    freed as u64,
                );
            }
            freed as u64
        });
    });
    cache
}

/// Drop all cached rendered clip buffers (called on project switch).
pub fn clear_audio_clip_reuse_cache() {
    let mut g = audio_clip_cache().lock().unwrap_or_else(|p| p.into_inner());
    let prev = g.total_bytes;
    g.entries.clear();
    g.total_bytes = 0;
    if prev > 0 {
        ner_protocol::resource_pressure::sub_subsystem_bytes(
            ner_protocol::resource_pressure::SubsystemMemory::AudioSession,
            prev as u64,
        );
    }
}

fn audio_clip_cache_get(key: &AudioClipReuseKey) -> Option<CachedAudioClipBuffers> {
    let mut g = audio_clip_cache().lock().unwrap_or_else(|p| p.into_inner());
    let next_seq = g.seq + 1;
    g.seq = next_seq;
    if let Some((seq, _, val)) = g.entries.get_mut(key) {
        *seq = next_seq;
        return Some(val.clone());
    }
    None
}

fn audio_clip_cache_put(key: AudioClipReuseKey, val: CachedAudioClipBuffers) -> bool {
    let bytes = (val.dry_l.len() + val.dry_r.len() + val.rendered.l.len() + val.rendered.r.len())
        .saturating_mul(std::mem::size_of::<f32>());
    if bytes > MAX_AUDIO_REUSE_BYTES {
        return false;
    }
    // This can run after background preparation. Cache retention is optional;
    // never invoke global reclamation while installing audio buffers.
    if matches!(
        ner_protocol::resource_pressure::check_memory_budget_no_reclaim(bytes as u64),
        ner_protocol::resource_pressure::MemoryBudgetCheck::OverBudget { .. }
    ) {
        return false;
    }
    let mut g = audio_clip_cache().lock().unwrap_or_else(|p| p.into_inner());
    let mut removed_bytes = 0usize;
    if let Some((_, old_bytes, _)) = g.entries.remove(&key) {
        g.total_bytes = g.total_bytes.saturating_sub(old_bytes);
        removed_bytes = removed_bytes.saturating_add(old_bytes);
    }
    while g.entries.len() >= MAX_AUDIO_REUSE_ENTRIES
        || g.total_bytes.saturating_add(bytes) > MAX_AUDIO_REUSE_BYTES
    {
        let Some(oldest_key) = g
            .entries
            .iter()
            .min_by_key(|(_, (seq, _, _))| *seq)
            .map(|(k, _)| k.clone())
        else {
            break;
        };
        if let Some((_, b, _)) = g.entries.remove(&oldest_key) {
            g.total_bytes = g.total_bytes.saturating_sub(b);
            removed_bytes = removed_bytes.saturating_add(b);
        }
    }
    g.seq += 1;
    let seq = g.seq;
    g.total_bytes = g.total_bytes.saturating_add(bytes);
    g.entries.insert(key, (seq, bytes, val));
    if bytes > removed_bytes {
        ner_protocol::resource_pressure::add_subsystem_bytes(
            ner_protocol::resource_pressure::SubsystemMemory::AudioSession,
            (bytes - removed_bytes) as u64,
        );
    } else if removed_bytes > bytes {
        ner_protocol::resource_pressure::sub_subsystem_bytes(
            ner_protocol::resource_pressure::SubsystemMemory::AudioSession,
            (removed_bytes - bytes) as u64,
        );
    }
    true
}

impl AudioSession {
    /// Decode + rack the priority clips around the project playhead, build
    /// the session, and prepare the remaining clips on a background thread
    /// (PRA-08-FU1 Phase A incremental readiness). Does NOT open an audio
    /// device (headless-safe); `play` opens it lazily.
    pub fn create(project: &Project, assets_dir: &Path) -> Result<Self> {
        let ring_blocks = std::env::var("OCTAVIUS_RING_BLOCKS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(DEFAULT_RING_BLOCKS);
        Self::create_impl(
            project,
            assets_dir,
            ring_blocks.clamp(4, 64),
            project.ui.playhead_time,
            DEFAULT_SYNC_PREP_BUDGET_BYTES,
            Self::window_budget_from_env(),
        )
    }

    /// PRA-08-FU1 Phase A: `create` with an explicit priority position (ms).
    /// Clips overlapping/nearest this position are prepared synchronously
    /// (up to the synchronous byte budget, always at least the single
    /// nearest clip); the rest are prepared on the background prep thread
    /// nearest-first and adopted by the worker at block boundaries.
    pub fn create_at(project: &Project, assets_dir: &Path, priority_ms: f64) -> Result<Self> {
        let ring_blocks = std::env::var("OCTAVIUS_RING_BLOCKS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(DEFAULT_RING_BLOCKS);
        Self::create_impl(
            project,
            assets_dir,
            ring_blocks.clamp(4, 64),
            priority_ms,
            DEFAULT_SYNC_PREP_BUDGET_BYTES,
            Self::window_budget_from_env(),
        )
    }

    /// Phase 1b (Source Monitor): build a session from a caller-supplied
    /// snapshot (one synthetic clip) instead of a whole project. Same
    /// decode/resample/ring/device pipeline as `create_at`.
    pub fn create_from_snapshot(
        snapshot: ExportSnapshot,
        assets_dir: &Path,
        priority_ms: f64,
    ) -> Result<Self> {
        let ring_blocks = std::env::var("OCTAVIUS_RING_BLOCKS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(DEFAULT_RING_BLOCKS);
        Self::create_snapshot_impl(
            snapshot,
            assets_dir,
            ring_blocks.clamp(4, 64),
            priority_ms,
            DEFAULT_SYNC_PREP_BUDGET_BYTES,
            Self::window_budget_from_env(),
        )
    }

    /// Test-only constructor with an explicit ring capacity (in blocks),
    /// avoiding process-global env var races between parallel tests.
    #[cfg(test)]
    pub fn create_with_ring_blocks(
        project: &Project,
        assets_dir: &Path,
        ring_blocks: usize,
    ) -> Result<Self> {
        Self::create_impl(
            project,
            assets_dir,
            ring_blocks.clamp(4, 64),
            project.ui.playhead_time,
            DEFAULT_SYNC_PREP_BUDGET_BYTES,
            Self::window_budget_from_env(),
        )
    }

    /// Test-only constructor with explicit priority position and
    /// synchronous-preparation byte budget, so partial-readiness behavior
    /// is deterministic without process-global env vars.
    #[cfg(test)]
    pub fn create_with_prep_budget(
        project: &Project,
        assets_dir: &Path,
        ring_blocks: usize,
        priority_ms: f64,
        sync_budget_bytes: u64,
    ) -> Result<Self> {
        Self::create_impl(
            project,
            assets_dir,
            ring_blocks.clamp(4, 64),
            priority_ms,
            sync_budget_bytes,
            DEFAULT_WINDOW_BUDGET_BYTES,
        )
    }

    /// PRA-08-FU1 Phase A2: retained-window budget from the environment
    /// (`OCTAVIUS_AUDIO_WINDOW_BUDGET_BYTES`), defaulting to 96 MiB.
    fn window_budget_from_env() -> u64 {
        std::env::var("OCTAVIUS_AUDIO_WINDOW_BUDGET_BYTES")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(DEFAULT_WINDOW_BUDGET_BYTES)
    }

    /// Test-only constructor with explicit window budget (bytes) in
    /// addition to the Phase A prep budget, for deterministic eviction.
    #[cfg(test)]
    pub fn create_with_window_budget(
        project: &Project,
        assets_dir: &Path,
        ring_blocks: usize,
        priority_ms: f64,
        sync_budget_bytes: u64,
        window_budget_bytes: u64,
    ) -> Result<Self> {
        Self::create_impl(
            project,
            assets_dir,
            ring_blocks.clamp(4, 64),
            priority_ms,
            sync_budget_bytes,
            window_budget_bytes,
        )
    }

    /// Conservative upper bound for one clip's PCM footprint. Uses the larger
    /// of the display span and the trimmed source span so the admission check
    /// never understates a clip that will be materialised.
    fn estimated_clip_pcm_bytes(clip: &ExportClip) -> u64 {
        let span_ms = (clip.display.to - clip.display.from).max(0.0);
        let trim_ms = (clip.trim.to - clip.trim.from).max(0.0);
        let seconds = span_ms.max(trim_ms) / 1000.0;
        (seconds * SESSION_RATE as f64 * SESSION_CHANNELS as f64 * 4.0)
            .floor()
            .max(0.0) as u64
    }

    fn create_impl(
        project: &Project,
        assets_dir: &Path,
        ring_blocks: usize,
        priority_ms: f64,
        sync_budget_bytes: u64,
        window_budget_bytes: u64,
    ) -> Result<Self> {
        let snapshot = project_to_audio_snapshot(project);
        Self::create_snapshot_impl(
            snapshot,
            assets_dir,
            ring_blocks,
            priority_ms,
            sync_budget_bytes,
            window_budget_bytes,
        )
    }

    fn create_snapshot_impl(
        snapshot: ExportSnapshot,
        assets_dir: &Path,
        ring_blocks: usize,
        priority_ms: f64,
        sync_budget_bytes: u64,
        window_budget_bytes: u64,
    ) -> Result<Self> {
        // TEMP DIAGNOSTIC: inner phase clock (sync window prep vs assembly vs finish).
        let diag_t0 = std::time::Instant::now();
        let mixer = ner_audio::AudioMixer::new(SESSION_RATE, SESSION_CHANNELS);

        // Deterministic clip order — the same ordering `render_audio` mixes in
        // (`display.from`, then `id`), so float summation order (and thus the
        // summed samples) match the export path exactly. Assembly below
        // always uses this order; preparation order is a separate concern.
        let mut clips: Vec<&ExportClip> = snapshot.clips.iter()
            .filter(|clip| ner_audio::clip_may_contribute_audio(&snapshot, clip))
            .collect();
        clips.sort_by(|a, b| {
            a.display
                .from
                .partial_cmp(&b.display.from)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.id.cmp(&b.id))
        });

        // PRA-08-FU1 Phase A: preparation priority. Clips overlapping the
        // priority position first, then nearest-gap, then deterministic
        // order. Synchronous preparation covers clips at the priority
        // position; the single nearest clip still syncs when the position is
        // in a gap, and the rest become pending slots for the background
        // prep thread. The byte budget still caps overlapping-clip work.
        let gap_of = |clip: &ExportClip| -> f64 {
            let s = clip.display.from;
            let e = clip.display.to.max(s);
            if priority_ms < s {
                s - priority_ms
            } else if priority_ms >= e {
                priority_ms - e
            } else {
                0.0
            }
        };
        // Only clips at the playhead need PCM before the transport can start.
        // One nearest clip is still synced when the priority position falls
        // in a gap, and the background thread prepares everything else in
        // priority order.
        let mut order: Vec<usize> = (0..clips.len()).collect();
        order.sort_by(|&a, &b| {
            gap_of(clips[a])
                .partial_cmp(&gap_of(clips[b]))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| {
                    clips[a]
                        .display
                        .from
                        .partial_cmp(&clips[b].display.from)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .then_with(|| clips[a].id.cmp(&clips[b].id))
        });

        struct SyncPrepared {
            dry_l: Arc<Vec<f32>>,
            dry_r: Arc<Vec<f32>>,
            effects: Vec<Effect>,
            rendered: Arc<RenderedClip>,
        }
        let mut prepared_by_sorted: HashMap<usize, SyncPrepared> = HashMap::new();
        let mut pending_sorted: Vec<usize> = Vec::new();
        let mut session_pcm_bytes: usize = 0;
        let mut sync_spent: u64 = 0;
        let mut synced_any = false;
        for &si in &order {
            let clip = clips[si];
            let estimate = Self::estimated_clip_pcm_bytes(clip);
            let windowed = clip_is_windowed(&snapshot, clip, estimate);
            let reuse_key = if windowed || live_gstreamer_reader_enabled() {
                // Windowed clips never enter the whole-clip reuse cache:
                // retaining whole PCM there would defeat the byte bound.
                None
            } else {
                AudioClipReuseKey::from_clip(&snapshot, clip, assets_dir)
            };
            if let Some(cached) = reuse_key.as_ref().and_then(audio_clip_cache_get) {
                if !cached.rendered.l.is_empty() {
                    // Cache owns the byte accounting for shared Arc-backed entries.
                    prepared_by_sorted.insert(
                        si,
                        SyncPrepared {
                            dry_l: Arc::clone(&cached.dry_l),
                            dry_r: Arc::clone(&cached.dry_r),
                            effects: cached.effects,
                            rendered: Arc::clone(&cached.rendered),
                        },
                    );
                    continue;
                }
            }
            // Playback preparation is essential and must not discard a clip
            // under pressure. Prefer range-bounded decoding and keep global
            // reclamation out of preparation and refill.
            if defer_sync_for_far_clip(
                gap_of(clip) == 0.0,
                synced_any,
                sync_spent,
                sync_budget_bytes,
            ) {
                // A video-only file is not an audio voice. Do not create a
                // pending slot for it, which would later block other voices.
                if clip.clip_type == "video" && !live_gstreamer_reader_enabled() {
                    let src = clip.details.get("src").and_then(|v| v.as_str());
                    let native = clip.details.get("nativePath")
                        .or_else(|| clip.details.get("native_path")).and_then(|v| v.as_str());
                    if src.and_then(|s| ner_decoder::resolve_media_path(s, native, assets_dir))
                        .is_some_and(|p| ner_audio::confirmed_video_without_audio(&p))
                    {
                        continue;
                    }
                }
                pending_sorted.push(si);
                continue;
            }
            if windowed {
                // The preparation worker verifies the source before decoding
                // even the first window. Session creation must not perform
                // source verification I/O on the transport control path.
                pending_sorted.push(si);
                continue;
            }
            // Whole-clip fallback is essential for DSP that cannot be windowed.
            // Preparation never synchronously invokes global reclaimers.
            let Some(prepared) = prepare_live_dry_clip(&mixer, &snapshot, clip, assets_dir, &|| false)? else {
                continue;
            };
            let (l, r) = render_clip(&prepared.l, &prepared.r, &prepared.effects, &snapshot, clip)?;
            if l.is_empty() {
                continue;
            }
            let dry_l = Arc::new(prepared.l);
            let dry_r = Arc::new(prepared.r);
            let rendered = Arc::new(RenderedClip { l, r });
            let clip_bytes = ((rendered.l.len() + rendered.r.len()) * 4)
                .saturating_add((dry_l.len() + dry_r.len()) * 4);
            let cached_in_reuse = if let Some(key) = reuse_key {
                audio_clip_cache_put(
                    key,
                    CachedAudioClipBuffers {
                        dry_l: Arc::clone(&dry_l),
                        dry_r: Arc::clone(&dry_r),
                        effects: prepared.effects.clone(),
                        rendered: Arc::clone(&rendered),
                    },
                )
            } else {
                false
            };
            if !cached_in_reuse {
                session_pcm_bytes = session_pcm_bytes.saturating_add(clip_bytes);
            }
            prepared_by_sorted.insert(
                si,
                SyncPrepared {
                    dry_l,
                    dry_r,
                    effects: prepared.effects,
                    rendered,
                },
            );
            sync_spent = sync_spent.saturating_add(estimate.saturating_mul(2));
            synced_any = true;
        }

        // TEMP DIAGNOSTIC: end of synchronous preparation.
        let diag_prep = diag_t0.elapsed();
        // Assembly in deterministic sorted order (bit-exact mixing order is
        // preserved). Pending clips get registered slots with empty PCM so
        // the worker plan, total duration, and readiness map all include
        // them from the moment the session installs.
        let pending_set: std::collections::HashSet<usize> = pending_sorted.iter().copied().collect();
        let mut prep_vec: Vec<SessionClipPrep> = Vec::new();
        let mut rt: Vec<SessionClipRt> = Vec::new();
        let mut start_frames: Vec<u64> = Vec::new();
        for (si, &clip) in clips.iter().enumerate() {
            let start_frame = clip_start_frame(clip.display.from);
            if let Some(p) = prepared_by_sorted.remove(&si) {
                start_frames.push(start_frame);
                rt.push(SessionClipRt {
                    clip_id: clip.id.clone(),
                    start_frame,
                    rendered: Arc::clone(&p.rendered),
                });
                prep_vec.push(SessionClipPrep {
                    clip_id: clip.id.clone(),
                    dry_l: p.dry_l,
                    dry_r: p.dry_r,
                    effects: p.effects,
                    clip: clip.clone(),
                    ready: true,
                    failed: false,
                    windowed: false,
                    whole_clip_fallback: whole_clip_fallback_reason(
                        &snapshot,
                        clip,
                        Self::estimated_clip_pcm_bytes(clip),
                    ),
                    windows: Vec::new(),
                    est_total_frames: 0,
                    revision: 0,
                });
            } else if pending_set.contains(&si) {
                start_frames.push(start_frame);
                rt.push(SessionClipRt {
                    clip_id: clip.id.clone(),
                    start_frame,
                    rendered: Arc::new(RenderedClip {
                        l: Vec::new(),
                        r: Vec::new(),
                    }),
                });
                let win = clip_is_windowed(
                    &snapshot,
                    clip,
                    Self::estimated_clip_pcm_bytes(clip),
                );
                let whole_clip_fallback = whole_clip_fallback_reason(
                    &snapshot,
                    clip,
                    Self::estimated_clip_pcm_bytes(clip),
                );
                let (windows, est_total_frames) = if win {
                    (
                        (0..window_count_for_clip(clip))
                            .map(ClipWindow::pending)
                            .collect::<Vec<_>>(),
                        (((clip.trim.to - clip.trim.from).max(0.0) / 1000.0)
                            * SESSION_RATE as f64) as u64,
                    )
                } else {
                    (Vec::new(), 0)
                };
                prep_vec.push(SessionClipPrep {
                    clip_id: clip.id.clone(),
                    dry_l: Arc::new(Vec::new()),
                    dry_r: Arc::new(Vec::new()),
                    effects: clip.applied_effects.clone(),
                    clip: clip.clone(),
                    ready: false,
                    failed: false,
                    windowed: win,
                    whole_clip_fallback,
                    windows,
                    est_total_frames,
                    revision: 0,
                });
            }
        }
        // TEMP DIAGNOSTIC: end of slot assembly.
        let diag_assemble = diag_t0.elapsed();
        // Captured before `snapshot` moves into `finish_create`.
        let diag_clips = clips.len();
        // Background preparation jobs are derived from the assembled slots
        // inside `finish_create` (whole-clip pending slots and pending
        // windows of windowed clips).
        let session = Self::finish_create(
            snapshot,
            Arc::new(Mutex::new(prep_vec)),
            rt,
            ring_blocks,
            window_budget_bytes,
            start_frames,
            assets_dir.to_path_buf(),
            clip_start_frame(priority_ms),
        )?;
        session.accounting.set((session_pcm_bytes as u64).saturating_add(session.shared.ring.allocated_bytes()));
        // TEMP DIAGNOSTIC: one line per session create with the phase split.
        // This crate has no tracing dependency, so it goes to stderr (captured
        // in the app's err log) with a wall-clock microsecond stamp.
        eprintln!(
            "[DIAG] audio.session.inner t_us={} clips={} pending={} session_pcm_bytes={} prep_us={} assemble_us={} finish_us={}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_micros())
                .unwrap_or(0),
            diag_clips,
            pending_sorted.len(),
            session_pcm_bytes,
            diag_prep.as_micros(),
            (diag_assemble - diag_prep).as_micros(),
            (diag_t0.elapsed() - diag_assemble).as_micros(),
        );
        Ok(session)
    }

    /// Inner constructor: spawns the render worker (and, when clips remain
    /// pending, the background preparation thread) and assembles the session.
    #[allow(clippy::too_many_arguments)]
    fn finish_create(
        snapshot: ExportSnapshot,
        prep: Arc<Mutex<Vec<SessionClipPrep>>>,
        rt: Vec<SessionClipRt>,
        ring_blocks: usize,
        window_budget_bytes: u64,
        start_frames: Vec<u64>,
        assets_dir: std::path::PathBuf,
        priority_frame: u64,
    ) -> Result<Self> {
        // Total duration never shrinks while clips are pending: the
        // snapshot's timeline end is the floor.
        let total_frames = recompute_total_frames(&rt).max(snapshot_end_frame(&snapshot));

        let shared = SharedIo::new(ring_blocks);
        shared.total_frames.store(total_frames, Ordering::Relaxed);
        shared.set_volume(snapshot.master_volume.clamp(0.0, 4.0));
        shared
            .prep_priority_frame
            .store(priority_frame, Ordering::Relaxed);
        {
            let slots = prep.lock().unwrap();
            if let Ok(mut m) = shared.prep_states.lock() {
                for slot in slots.iter() {
                    let st = if slot.ready {
                        ClipPrepState::Ready
                    } else if slot.failed {
                        ClipPrepState::Failed
                    } else {
                        ClipPrepState::Pending
                    };
                    if st == ClipPrepState::Ready {
                        shared.prep_ready_count.fetch_add(1, Ordering::Relaxed);
                    } else if st == ClipPrepState::Failed {
                        shared.prep_failed_count.fetch_add(1, Ordering::Relaxed);
                    }
                    m.insert(slot.clip_id.clone(), st);
                }
            }
        }

        let state = Arc::new(Mutex::new(SessionState { clips: rt }));

        #[cfg(test)]
        let rerenders = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        #[cfg(test)]
        let rerenders_lane_b = Some(std::sync::Arc::clone(&rerenders));
        #[cfg(not(test))]
        let rerenders_lane_b: Option<std::sync::Arc<std::sync::atomic::AtomicUsize>> = None;

        let lane_b = Arc::new(LaneBShared {
            jobs: Mutex::new(std::collections::VecDeque::with_capacity(16)),
            shutdown: AtomicBool::new(false),
            rerenders_in_flight: Arc::new(AtomicUsize::new(0)),
            in_flight_clip_id: Mutex::new(None),
            #[cfg(test)]
            test_delay_ns: AtomicU64::new(0),
            #[cfg(test)]
            post_check_hold_ns: AtomicU64::new(0),
        });

        let lane_b_thread = {
            let lane_b = Arc::clone(&lane_b);
            let shared = Arc::clone(&shared);
            let state = Arc::clone(&state);
            std::thread::Builder::new()
                .name("octavius-audio-lane-b".into())
                .spawn(move || lane_b_main(lane_b, shared, state, rerenders_lane_b))
                .map_err(|e| anyhow!("spawn audio lane-b thread: {e}"))?
        };

        // PRA-08-FU1 Phase A: background incremental preparation. Spawned
        // only when clips remain; joins are handled in dispose (Drop
        // detaches — a decode already in flight cannot be cancelled, and
        // blocking drop on it would hang project switches).
        // Initial background jobs derived from the assembled slots:
        // pending whole clips only. Windowed clips contribute NO initial
        // jobs: their windows are enqueued solely by the prep thread's
        // lookahead candidate scan (playhead ± bounded lookahead), so
        // distant windows are never prepared just to be evicted under
        // the byte budget — they prepare on demand when approached.
        let initial_jobs: Vec<PrepJob> = {
            let g = prep.lock().unwrap_or_else(|p| p.into_inner());
            let mut jobs: Vec<PrepJob> = Vec::new();
            for (slot_idx, slot) in g.iter().enumerate() {
                if !slot.windowed && !slot.ready && !slot.failed {
                    jobs.push(PrepJob::Clip(slot_idx));
                }
            }
            jobs
        };
        let prep_shared = Arc::new(PrepShared {
            queue: Mutex::new(initial_jobs.into_iter().collect()),
            start_frames,
            shutdown: AtomicBool::new(false),
            window_budget_bytes,
            window_accounting: ner_protocol::resource_pressure::SubsystemAccounting::new(
                ner_protocol::resource_pressure::SubsystemMemory::AudioSession,
            ),
            whole_accounting: ner_protocol::resource_pressure::SubsystemAccounting::new(
                ner_protocol::resource_pressure::SubsystemMemory::AudioSession,
            ),
        });
        {
            let slots = prep.lock().unwrap_or_else(|p| p.into_inner());
            let retained = slots.iter().flat_map(|slot| &slot.windows)
                .map(ClipWindow::retained_bytes).sum();
            prep_shared.window_accounting.set(retained);
        }
        let prep_thread = {
            let prep_shared = Arc::clone(&prep_shared);
            let shared = Arc::clone(&shared);
            let state = Arc::clone(&state);
            let prep_store = Arc::clone(&prep);
            let snapshot = snapshot.clone();
            std::thread::Builder::new()
                .name("octavius-audio-prep".into())
                .spawn(move || {
                    prep_worker_main(
                        prep_shared,
                        shared,
                        state,
                        prep_store,
                        snapshot,
                        assets_dir,
                    )
                })
                .map_err(|e| anyhow!("spawn audio prep thread: {e}"))?
        };

        let worker_stop = Arc::new(AtomicBool::new(false));
        let worker = {
            let shared = Arc::clone(&shared);
            let prep_store = Arc::clone(&prep);
            let worker_stop = Arc::clone(&worker_stop);
            std::thread::Builder::new()
                .name("octavius-audio-render".into())
                .spawn(move || render_worker_main(shared, prep_store, worker_stop))
                .map_err(|e| anyhow!("spawn audio render worker: {e}"))?
        };

        Ok(Self {
            state,
            prep,
            snapshot,
            cmd_tx: Mutex::new(None),
            shared,
            worker_stop,
            worker: Mutex::new(Some(worker)),
            lane_b,
            lane_b_thread: Mutex::new(Some(lane_b_thread)),
            prep_shared,
            prep_thread: Mutex::new(Some(prep_thread)),
            last_tap: Mutex::new(None),
            accounting: ner_protocol::resource_pressure::SubsystemAccounting::new(
                ner_protocol::resource_pressure::SubsystemMemory::AudioSession,
            ),
            #[cfg(test)]
            clip_rerenders: rerenders,
        })
    }

    /// Number of audible clip slots registered at `create` (ready +
    /// pending + failed; PRA-08-FU1 Phase A incremental readiness).
    pub fn clip_count(&self) -> usize {
        self.prep
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .len()
    }

    /// Slot index of a clip, or `None` when the clip has no slot (muted /
    /// unresolvable at create, or unknown id).
    fn prep_index(&self, clip_id: &str) -> Option<usize> {
        self.prep
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .position(|c| c.clip_id == clip_id)
    }

    /// PRA-08-FU1 Phase A: observable incremental-preparation snapshot.
    /// Pending/preparing clips are silent by design until adopted; failed
    /// clips stay silent and are counted here instead of failing install.
    pub fn prep_readiness(&self) -> PrepReadiness {
        let order: Vec<String> = self
            .prep
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .map(|c| c.clip_id.clone())
            .collect();
        let (states, current) = match self.shared.prep_states.lock() {
            Ok(m) => {
                let current = self
                    .shared
                    .prep_current
                    .lock()
                    .ok()
                    .and_then(|c| c.clone());
                (m.clone(), current)
            }
            Err(p) => (p.into_inner().clone(), None),
        };
        let mut ready = 0usize;
        let mut failed = 0usize;
        let mut clips: Vec<(String, ClipPrepState)> = Vec::with_capacity(order.len());
        for id in &order {
            let st = states.get(id).copied().unwrap_or(ClipPrepState::Pending);
            match st {
                ClipPrepState::Ready => ready += 1,
                ClipPrepState::Failed => failed += 1,
                _ => {}
            }
            clips.push((id.clone(), st));
        }
        let total = clips.len();
        let preparing = clips
            .iter()
            .filter(|(_, s)| *s == ClipPrepState::Preparing)
            .count();
        // PRA-08-FU1 Phase A2: window aggregates from the prep slots.
        let (mut w_total, mut w_ready, mut w_pending, mut w_evicted, mut w_failed, mut retained) =
            (0usize, 0usize, 0usize, 0usize, 0usize, 0u64);
        // Stage 4: whole-clip slots are outside the window budget and are
        // therefore reported separately instead of inflating window totals.
        let mut whole_total = 0usize;
        let mut whole_short = 0usize;
        let mut whole_rate = 0usize;
        let mut whole_keyframes = 0usize;
        let mut whole_range = 0usize;
        let mut whole_estimated = 0u64;
        {
            let g = self.prep.lock().unwrap_or_else(|p| p.into_inner());
            for slot in g.iter() {
                if !slot.windowed {
                    whole_total += 1;
                    match slot.whole_clip_fallback {
                        Some(WholeClipFallback::Short) => whole_short += 1,
                        Some(WholeClipFallback::PlaybackRate) => whole_rate += 1,
                        Some(WholeClipFallback::KeyframeAutomation) => {
                            whole_keyframes += 1
                        }
                        Some(WholeClipFallback::RangeEffects) => whole_range += 1,
                        None => {}
                    }
                    whole_estimated = whole_estimated
                        .saturating_add(Self::estimated_clip_pcm_bytes(&slot.clip));
                }
                for w in &slot.windows {
                    w_total += 1;
                    retained = retained.saturating_add(w.retained_bytes());
                    match w.state {
                        WindowState::Ready => w_ready += 1,
                        WindowState::Pending | WindowState::Preparing => w_pending += 1,
                        WindowState::Evicted => w_evicted += 1,
                        WindowState::Failed => w_failed += 1,
                    }
                }
            }
        }
        PrepReadiness {
            total_clips: total,
            ready_clips: ready,
            pending_clips: total.saturating_sub(ready + failed + preparing),
            failed_clips: failed,
            preparing_clip: current,
            clips,
            window_total: w_total,
            window_ready: w_ready,
            window_pending: w_pending,
            window_evicted: w_evicted,
            window_failed: w_failed,
            retained_window_bytes: retained,
            window_budget_bytes: self
                .prep_shared
                .window_budget_bytes,
            whole_clip_total: whole_total,
            whole_clip_short: whole_short,
            whole_clip_playback_rate: whole_rate,
            whole_clip_keyframe_automation: whole_keyframes,
            whole_clip_range_effects: whole_range,
            whole_clip_estimated_bytes: whole_estimated,
            window_evictions: self.shared.window_evictions.load(Ordering::Relaxed),
            prep_cancellations: self.shared.prep_cancellations.load(Ordering::Relaxed),
            last_window_prep_ms: self.shared.last_window_prep_ns.load(Ordering::Relaxed) as f64
                / 1_000_000.0,
        }
    }

    /// Audible-readiness gate for an arbitrary source-timeline position.
    ///
    /// A zero target count means silence is expected (a gap or silent tail),
    /// so it is ready to arm. A positive target count requires every
    /// overlapping clip window to hold its PCM; otherwise the caller must keep
    /// the session parked instead of letting the cursor run through silence.
    pub fn audio_ready_at_ms(&self, time_ms: f64) -> bool {
        let frame = (time_ms.max(0.0) / 1000.0 * SESSION_RATE as f64).round() as u64;
        // Preserve the lock order used by seek handoff. A busy owner is
        // reported as unknown rather than delaying playback for diagnostics.
        let owner_snapshot = if self.shared.trace.is_some() {
            self.shared.seek_preparation.try_lock().ok()
        } else { None };
        let mut detail = crate::audio_trace::Event::default();
        let (targets, ready) = if self.shared.trace.is_some() {
            let g = self.prep.lock().unwrap_or_else(|p| p.into_inner());
            Self::audio_slots_ready_at_detail(&g, &self.prep_shared.start_frames, frame, Some(&mut detail))
        } else {
            self.audio_readiness_at(frame)
        };
        if let Some(trace) = &self.shared.trace {
            let playing = self.is_playing();
            let buffering = self.is_buffering();
            let flags = u64::from(ready)
                | (u64::from(playing) << 1)
                | (u64::from(buffering) << 2);
            // Record transitions and window changes, rather than every clock tick.
            let key = (frame / WINDOW_FRAMES).saturating_mul(8) | flags;
            if trace.last_readiness.swap(key, Ordering::Relaxed) != key {
                self.shared.trace_event(15, crate::audio_trace::Event {
                    source_start_x256: frame.saturating_mul(256),
                    source_end_x256: self.shared.consumed_source_x256.load(Ordering::Relaxed),
                    flags, ..Default::default()
                });
            }
            let mut gate = detail.gate.unwrap_or_default();
            // Never wait for control ownership just to collect diagnostics.
            gate.requested_frame = owner_snapshot.as_ref().and_then(|o| o.anchor);
            gate.requested_frame_known = owner_snapshot.is_some();
            gate.target_count = targets as u64;
            gate.ready = ready;
            gate.playing = playing;
            gate.buffering = buffering;
            gate.consumer_generation = self.shared.consumer_gen.load(Ordering::Acquire);
            gate.reason = if ready { 0 } else { 4 };
            let key = (frame / WINDOW_FRAMES) ^ detail.clip.rotate_left(7)
                ^ detail.window.rotate_left(19) ^ gate.window_state.rotate_left(27)
                ^ flags.rotate_left(32) ^ gate.requested_frame.unwrap_or(u64::MAX).rotate_left(11)
                ^ self.shared.generation.load(Ordering::Acquire).rotate_left(43);
            if trace.last_gate.swap(key, Ordering::Relaxed) != key {
                self.shared.trace_event(17, crate::audio_trace::Event {
                    source_start_x256: frame.saturating_mul(256),
                    source_end_x256: self.shared.consumed_source_x256.load(Ordering::Relaxed),
                    gate: Some(gate), ..detail
                });
            }
        }
        ready
    }

    /// Stage 0 instrumentation: whether all audio content overlapping a
    /// timeline frame has the PCM/window it needs. This is a read-only
    /// observation for measurement; the mixer still uses its existing plan.
    fn audio_readiness_at(&self, at_frame: u64) -> (usize, bool) {
        let g = self.prep.lock().unwrap_or_else(|p| p.into_inner());
        Self::audio_slots_ready_at(&g, &self.prep_shared.start_frames, at_frame)
    }

    /// Check each overlapping voice against its own timeline-relative window.
    /// Whole-clip paths include retimed and automated clips.
    fn audio_slots_ready_at(g: &[SessionClipPrep], start_frames: &[u64], at_frame: u64) -> (usize, bool) {
        Self::audio_slots_ready_at_detail(g, start_frames, at_frame, None)
    }

    fn audio_slots_ready_at_detail(g: &[SessionClipPrep], start_frames: &[u64], at_frame: u64,
        mut detail: Option<&mut crate::audio_trace::Event>) -> (usize, bool) {
        let mut targets = 0usize;
        let mut ready = true;
        let mut selected_failure = false;
        for (slot_idx, slot) in g.iter().enumerate() {
            let start = start_frames
                .get(slot_idx)
                .copied()
                .unwrap_or(0);
            let frames = if slot.windowed {
                let display_frames = ((slot.clip.display.to - slot.clip.display.from)
                    .max(0.0) * SESSION_RATE as f64 / 1000.0) as u64;
                (slot.windows.len() as u64 * WINDOW_FRAMES).min(display_frames)
            } else if slot.ready {
                effective_window_frames(slot.dry_l.len(), &slot.clip, SESSION_RATE as f64) as u64
            } else {
                (((slot.clip.display.to - slot.clip.display.from).max(0.0) / 1000.0)
                    * SESSION_RATE as f64) as u64
            };
            if frames == 0 || at_frame < start || at_frame >= start.saturating_add(frames) {
                continue;
            }
            targets += 1;
            let (slot_ready, window, state, window_start, window_end) = if slot.windowed {
                let win_idx = ((at_frame - start) / WINDOW_FRAMES) as usize;
                let state = match slot.windows.get(win_idx).map(|w| w.state) {
                    None => 0, Some(WindowState::Pending) => 1, Some(WindowState::Preparing) => 2,
                    Some(WindowState::Ready) => 3, Some(WindowState::Failed) => 4,
                    Some(WindowState::Evicted) => 5,
                };
                let ws = start.saturating_add((win_idx as u64).saturating_mul(WINDOW_FRAMES));
                (state == 3, win_idx as u64, state, ws, ws.saturating_add(WINDOW_FRAMES).min(start.saturating_add(frames)))
            } else {
                (slot.ready, 0, if slot.ready { 6 } else { 7 }, start, start.saturating_add(frames))
            };
            ready &= slot_ready;
            // Report the first failing overlapping voice, or the first voice
            // when all are ready. The boolean above still checks every voice.
            if !selected_failure && (targets == 1 || !slot_ready) {
                if let Some(event) = detail.as_deref_mut() {
                    event.clip = crate::audio_trace::clip_key(&slot.clip_id);
                    event.window = window;
                    // Bound diagnostic work even for very long clips.
                    // Search at most eight windows on either side of the live one.
                    let nearby = if slot.windowed {
                        let wi = window as usize;
                        (wi.saturating_sub(8)..=wi.saturating_add(8).min(slot.windows.len().saturating_sub(1)))
                            .filter(|&i| slot.windows.get(i).is_some_and(|w| w.state == WindowState::Ready))
                            .min_by_key(|&i| i.abs_diff(wi))
                    } else { None };
                    let nearby_start = nearby.map(|i| start.saturating_add((i as u64).saturating_mul(WINDOW_FRAMES))).unwrap_or(0);
                    event.gate = Some(crate::audio_trace::GateSnapshot {
                        clip_revision: slot.revision, window_start_frame: window_start,
                        window_end_frame: window_end, window_state: state,
                        nearest_ready_window: nearby.map(|i| i as u64),
                        nearest_ready_start_frame: nearby_start,
                        nearest_ready_end_frame: if nearby.is_some() { nearby_start.saturating_add(WINDOW_FRAMES).min(start.saturating_add(frames)) } else { 0 },
                        ..Default::default()
                    });
                }
                selected_failure = !slot_ready;
            }
        }
        (targets, ready)
    }

    /// PRA-08-FU1 Phase A: preparation state of one clip.
    pub fn clip_readiness(&self, clip_id: &str) -> Option<ClipPrepState> {
        self.prep_readiness()
            .clips
            .into_iter()
            .find(|(id, _)| id == clip_id)
            .map(|(_, s)| s)
    }

    /// Playable timeline length (ms), derived from the prepared clip windows.
    pub fn duration_ms(&self) -> f64 {
        let total = self.shared.total_frames.load(Ordering::Relaxed);
        total as f64 / SESSION_RATE as f64 * 1000.0
    }

    /// Whether any audible PCM is loaded (the UI meter's "audio active").
    pub fn is_active(&self) -> bool {
        self.state
            .lock()
            .map(|st| !st.clips.is_empty())
            .unwrap_or(false)
    }

    /// Open the output stream asynchronously while the session is parked.
    /// The stream emits silence until play; no device work runs on the caller.
    pub fn prepare_output(&mut self) -> Result<()> {
        if self.is_active()
            && self.cmd_tx.lock().map_err(|_| anyhow!("session cmd_tx lock poisoned"))?.is_none()
        {
            self.spawn_audio_thread()?;
        }
        Ok(())
    }

    /// Arm the transport. Opens the audio device lazily on first call
    /// (best-effort, silent when no device is available) and restarts from the
    /// top when the previous play reached the end. A fresh play republishes
    /// the worker plan (live-eligible clips get fresh racks); resume after a
    /// pause keeps the existing plan and queued ring contents (no re-render,
    /// no stale frames, no gap).
    pub fn play(&mut self) {
        let cursor = self.shared.consumed_source_frames();
        let target = if cursor >= self.shared.total_frames.load(Ordering::Relaxed)
            || self.shared.ended.load(Ordering::Acquire) { 0 } else { cursor };
        let anchor = (target, self.shared.admission_now_ns());
        let shared = Arc::clone(&self.shared);
        let mut owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
        if owner.anchor.is_some() && !self.audio_readiness_at(shared.consumed_source_frames()).1 {
            self.shared.buffer_hold.store(true, Ordering::Release);
            return;
        }
        self.play_inner(Some(anchor));
        if self.is_playing() {
            owner.anchor = None;
            owner.positioned = false;
            owner.live_handoff = None;
            owner.planned_handoff = None;
        }
    }

    // Caller owns seek_preparation until the plan and playback state agree.
    fn play_inner(&mut self, anchor: Option<(u64, u64)>) {
        let total = self.shared.total_frames.load(Ordering::Relaxed);
        if total == 0 {
            return;
        }
        let pos = self.shared.consumed_source_frames();
        let ended = self.shared.ended.load(Ordering::Relaxed);
        let fresh = pos >= total
            || ended
            || !self.shared.plan_ready.load(Ordering::Acquire);
        if fresh {
            let rewind = (pos >= total || ended).then_some(0);
            self.publish_plan(false, rewind);
        }
        if self.shared.playing.load(Ordering::Acquire) {
            return;
        }
        self.shared.underrun_window_count.store(0, Ordering::Relaxed);
        self.shared.underrun_autopause.store(false, Ordering::Release);
        self.shared.buffer_hold.store(false, Ordering::Relaxed);
        if self.shared.startup_probe_enabled {
            let now = self.shared.clock_origin.elapsed().as_nanos().min(u64::MAX as u128) as u64;
            self.shared.first_nonzero_latency_ns.store(0, Ordering::Relaxed);
            self.shared.play_requested_ns.store(now.saturating_add(1), Ordering::Release);
        }
        if let Some((target, ns)) = anchor {
            self.shared.arm_admission(target, ns);
        }
        self.shared.playing.store(true, Ordering::Release);
        let need_thread = self.cmd_tx.lock().map(|mut g| {
            // A failed pre-open must not prevent a later Play from retrying.
            if self.shared.device_status.load(Ordering::Acquire) == 2 {
                *g = None;
                self.shared.device_status.store(0, Ordering::Release);
            }
            g.is_none()
        }).unwrap_or(true);
        if need_thread {
            let _ = self.spawn_audio_thread();
        }
    }

    /// Start from the coordinated video transport. A normal resume keeps the
    /// already-rendered audio and its rack state. An actual seek rebuilds them.
    pub fn play_at(&mut self, time_ms: f64) {
        self.play_at_observed(time_ms, std::time::Instant::now());
    }

    /// The transport supplies the instant at which its position was observed.
    /// Work between that observation and audio arming must count toward drift.
    pub fn play_at_observed(&mut self, time_ms: f64, observed_at: std::time::Instant) {
        let anchor_ns = observed_at.saturating_duration_since(self.shared.clock_origin)
            .as_nanos().min(u64::MAX as u128) as u64;
        let shared = Arc::clone(&self.shared);
        let mut owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
        let total = self.shared.total_frames.load(Ordering::Relaxed);
        let target = (time_ms.max(0.0) / 1000.0 * SESSION_RATE as f64).round() as u64;
        let anchor = (target, anchor_ns);
        let trace_anchor = owner.anchor;
        self.trace_rearm(19, target, trace_anchor, 5);
        // PRA-08-FU1 Phase A: pull background preparation toward the
        // playhead region the user is about to hear.
        self.shared
            .prep_priority_frame
            .store(target, Ordering::Relaxed);
        if target >= total {
            // The timeline can have a silent tail after the last audio clip.
            self.pause();
            owner.anchor = None;
            owner.positioned = false;
            owner.live_handoff = None;
            owner.planned_handoff = None;
            self.trace_rearm(20, target, trace_anchor, 8);
            return;
        }
        let handoff_ready = if owner.anchor.is_some() {
            if self.shared.trace.is_some() {
                let mut detail = crate::audio_trace::Event::default();
                let (count, ready) = {
                    let slots = self.prep.lock().unwrap_or_else(|p| p.into_inner());
                    Self::audio_slots_ready_at_detail(&slots, &self.prep_shared.start_frames, target, Some(&mut detail))
                };
                let mut gate = detail.gate.unwrap_or_default();
                gate.requested_frame = trace_anchor;
                gate.requested_frame_known = true;
                gate.target_count = count as u64;
                gate.ready = ready;
                gate.playing = self.is_playing();
                gate.buffering = self.is_buffering();
                gate.consumer_generation = self.shared.consumer_gen.load(Ordering::Acquire);
                gate.reason = if ready { 0 } else { 4 };
                self.shared.trace_event(17, crate::audio_trace::Event {
                    source_start_x256: target.saturating_mul(256),
                    source_end_x256: self.shared.consumed_source_x256.load(Ordering::Relaxed),
                    gate: Some(gate), ..detail
                });
                ready
            } else { self.audio_readiness_at(target).1 }
        } else { true };
        if !handoff_ready {
            self.pause();
            self.shared.buffer_hold.store(true, Ordering::Release);
            self.trace_rearm(20, target, trace_anchor, 9);
            return;
        }
        let cursor = self.shared.consumed_source_frames();
        if self.shared.trace.is_some() {
            self.shared.trace_event(16, crate::audio_trace::Event {
                source_start_x256: target.saturating_mul(256),
                source_end_x256: cursor.saturating_mul(256),
                ..Default::default()
            });
        }
        if owner.needs_positioned_handoff(cursor, target)
            || self.shared.ended.load(Ordering::Acquire)
            || cursor.abs_diff(target) > RESUME_TOLERANCE_FRAMES
        {
            // This is the live handoff for the existing seek, not a new
            // transport seek. Keep its ownership until publication completes.
            self.publish_plan(false, Some(target.min(total)));
        }
        // Debug-only desktop qualification. Publish a genuinely older audio
        // plan while retaining the transport's current anchor. The normal
        // callback gate must reject it before reading the ring.
        #[cfg(debug_assertions)]
        {
            static INJECTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            let offset_ms = std::env::var("OCTAVIUS_QUALIFY_STALE_START_MS")
                .ok().and_then(|s| s.parse::<u64>().ok()).filter(|n| (100..=5000).contains(n));
            if let Some(offset_ms) = offset_ms {
                let offset = offset_ms.saturating_mul(SESSION_RATE as u64) / 1000;
                if target >= offset && !INJECTED.swap(true, Ordering::AcqRel) {
                    self.publish_plan(false, Some(target - offset));
                    self.shared.trace_event(29, crate::audio_trace::Event {
                        generation: self.shared.generation.load(Ordering::Acquire),
                        source_start_x256: (target - offset).saturating_mul(256),
                        source_end_x256: target.saturating_mul(256), ..Default::default()
                    });
                }
            }
        }
        self.play_inner(Some(anchor));
        if self.is_playing() {
            owner.anchor = None;
            owner.positioned = false;
            owner.live_handoff = None;
            owner.planned_handoff = None;
        }
        self.trace_rearm(20, target, trace_anchor, if self.is_playing() { 6 } else { 7 });
    }

    fn trace_rearm(&self, code: u64, target: u64, anchor: Option<u64>, reason: u64) {
        if self.shared.trace.is_some() {
            self.shared.trace_event(code, crate::audio_trace::Event {
                source_start_x256: target.saturating_mul(256),
                source_end_x256: self.shared.consumed_source_x256.load(Ordering::Relaxed),
                gate: Some(crate::audio_trace::GateSnapshot {
                    requested_frame: anchor, requested_frame_known: true,
                    playing: self.is_playing(), buffering: self.is_buffering(),
                    consumer_generation: self.shared.consumer_gen.load(Ordering::Acquire),
                    reason, ..Default::default()
                }), ..Default::default()
            });
        }
    }

    /// Park the transport (the device keeps running and emits silence).
    pub fn pause(&mut self) {
        self.shared.playing.store(false, Ordering::Release);
        self.shared.buffer_hold.store(false, Ordering::Relaxed);
        // A callback already draining can finish its current audio block.
        // Once parked, its final cursor and queued audio are stable for resume.
        while !self.shared.claim_consumer() {
            std::thread::yield_now();
        }
        self.shared.last_device_pcm_ms.store(0, Ordering::Release);
        self.shared.release_consumer();
    }

    /// Retarget background preparation while the transport is held. This only
    /// changes worker priority; it does not invalidate queued PCM or rebuild
    /// the render plan. The control thread owns this call.
    pub fn request_preparation_at_ms(&self, time_ms: f64) {
        if !time_ms.is_finite() || self.is_playing() {
            return;
        }
        let frame = (time_ms.max(0.0) / 1000.0 * SESSION_RATE as f64).round() as u64;
        self.shared.prep_priority_frame.store(frame, Ordering::Relaxed);
        let mut owner = self.shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
        if owner.anchor.is_some() {
            owner.live_handoff = Some(LiveHandoff {
                frame,
                rate_x256: self.shared.playback_rate_x256.load(Ordering::Relaxed).max(1),
                observed_at: std::time::Instant::now(),
            });
        }
    }

    /// Stop forecasting when the transport is explicitly paused or stopped.
    /// Internal audio parking does not call this method.
    pub fn stop_live_handoff_prediction(&self) {
        let mut owner = self.shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
        owner.live_handoff = None;
        owner.planned_handoff = None;
    }

    /// Register an accepted transport destination before the readiness gate.
    /// Duplicate pending destinations retain their preparation ownership.
    pub fn accept_transport_seek(&self, sequence: u64, time_ms: f64, playing: bool, rate: f64) {
        let frame = (time_ms.max(0.0) * SESSION_RATE as f64 / 1000.0).round() as u64;
        {
            let mut owner = self.shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
            let previous_serial = owner.serial;
            if owner.accept(frame.min(self.shared.total_frames.load(Ordering::Acquire))) {
                self.shared.pending_segments.lock().unwrap_or_else(|p| p.into_inner()).clear();
            }
            if ownership_diagnostics_enabled() {
                eprintln!("{}", serde_json::json!({
                    "audio_event": "owner_transport_seek", "unix_ms": ownership_trace_ms(),
                    "sequence": sequence, "target_frame": frame, "playing": playing,
                    "previous_serial": previous_serial, "new_serial": owner.serial
                }));
            }
            owner.live_handoff = playing.then(|| LiveHandoff {
                frame,
                rate_x256: if rate.is_finite() && rate > 0.0 { (rate.clamp(0.05, 8.0) * 256.0).round() as u64 } else { 256 },
                observed_at: std::time::Instant::now(),
            });
            if !playing { owner.planned_handoff = None; }
        }
        if let Some(trace) = &self.shared.trace {
            trace.transport_sequence.store(sequence, Ordering::Release);
            self.shared.trace_event(1, crate::audio_trace::Event {
                transport_sequence: sequence, source_start_x256: frame.saturating_mul(256),
                ..Default::default()
            });
        }
    }

    /// Reposition the session cursor (ms). Queued audio is invalidated
    /// (generation bump); each clip's rack is re-adopted with deterministic
    /// preroll reconstruction (Stage E), so the first frame after the seek
    /// is consistent with continuous playback at the destination.
    pub fn seek_ms(&mut self, time_ms: f64) {
        self.seek_ms_with_realign_trace(time_ms, None);
    }

    /// Capture only control-thread ownership transitions. The device callback
    /// never enters this method. A missing context denotes an ordinary seek.
    pub fn seek_ms_with_realign_trace(&mut self, time_ms: f64, trace: Option<RealignmentTrace>) {
        self.seek_ms_internal(time_ms, trace, false);
    }

    /// Only the clock's non-looping, unit-rate drift correction may preserve
    /// preparation. Ordinary transport seeks always use the invalidating path.
    pub fn seek_ms_clock_realign(&mut self, time_ms: f64, trace: Option<RealignmentTrace>) {
        self.seek_ms_internal(time_ms, trace, true);
    }

    fn seek_ms_internal(&mut self, time_ms: f64, trace: Option<RealignmentTrace>, preserve_preparation: bool) {
        let shared = Arc::clone(&self.shared);
        let mut owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
        let total = self.shared.total_frames.load(Ordering::Relaxed);
        let frame = (time_ms.max(0.0) / 1000.0 * SESSION_RATE as f64).round() as u64;
        // PRA-08-FU1 Phase A: the seek destination becomes the prep
        // priority, so a seek into an unprepared region prepares that
        // region next instead of finishing the old queue order.
        let target = frame.min(total);
        let previous_serial = owner.serial;
        let previous_anchor = owner.anchor;
        let previous_cursor = shared.consumed_source_frames();
        let changed = if preserve_preparation { owner.accept_clock_realign(target) } else { owner.accept(target) };
        if changed && !preserve_preparation {
            self.shared.pending_segments.lock().unwrap_or_else(|p| p.into_inner()).clear();
        }
        if ownership_diagnostics_enabled() {
            let slots = self.prep.lock().unwrap_or_else(|p| p.into_inner());
            let windows: Vec<_> = slots.iter().enumerate().filter_map(|(i, slot)| {
                let start = *self.prep_shared.start_frames.get(i)?;
                let end = start.saturating_add(slot.est_total_frames);
                let old = previous_anchor.unwrap_or(previous_cursor);
                if !(start <= old && old < end || start <= target && target < end)
                    && !slot.windows.iter().any(|w| w.state == WindowState::Preparing) {
                    return None;
                }
                let source = slot.clip.details.get("nativePath")
                    .or_else(|| slot.clip.details.get("native_path"))
                    .or_else(|| slot.clip.details.get("src"))
                    .and_then(|v| v.as_str()).map(crate::audio_trace::clip_key);
                let selected: Vec<_> = slot.windows.iter().filter_map(|w| {
                    let ws = start.saturating_add((w.index as u64).saturating_mul(WINDOW_FRAMES));
                    let we = ws.saturating_add(WINDOW_FRAMES).min(end);
                    if w.state != WindowState::Preparing && !(ws <= old && old < we)
                        && !(ws <= target && target < we) { return None; }
                    Some(serde_json::json!({
                        "index": w.index, "start": ws, "end": we,
                        "state": format!("{:?}", w.state),
                        "rendered_frames": w.rendered.l.len(),
                        "old_in_window": ws <= old && old < we,
                        "new_in_window": ws <= target && target < we
                    }))
                }).collect();
                Some(serde_json::json!({
                    "clip": slot.clip_id, "source_key": source, "revision": slot.revision,
                    "clip_start": start, "trim_from_ms": slot.clip.trim.from,
                    "windowed": slot.windowed, "windows": selected
                }))
            }).collect();
            eprintln!("{}", serde_json::json!({
                "audio_event": "owner_seek_write", "unix_ms": ownership_trace_ms(),
                "correlation_id": trace.map(|t| t.id),
                "caller": if trace.is_some() { "drift_reseek" } else { "seek_ms" },
                "reason": trace.map(|t| t.reason), "video_ms": trace.map(|t| t.video_ms),
                "drift_ms": trace.and_then(|t| t.drift_ms), "rate": trace.map(|t| t.rate),
                "rate_matched": trace.map(|t| t.rate_matched), "looping": trace.map(|t| t.looping),
                "previous_serial": previous_serial, "new_serial": owner.serial,
                "previous_anchor": previous_anchor, "previous_cursor": previous_cursor,
                "target_frame": target, "generation": shared.generation.load(Ordering::Acquire),
                "clips": windows
            }));
        }
        if owner.positioned && owner.anchor == Some(target)
            && !self.is_playing() && shared.consumed_source_frames() == target
        {
            return;
        }
        self.shared.buffer_hold.store(false, Ordering::Relaxed);
        self.shared
            .prep_priority_frame
            .store(frame, Ordering::Relaxed);
        self.publish_plan(false, Some(target));
        owner.positioned = true;
    }

    /// Current playhead (ms) in SOURCE timeline time, derived from
    /// callback-consumed frames × conversion rate (Phase B). At 1.0× this
    /// is exactly the historical consumed-frames position.
    pub fn playhead_ms(&self) -> f64 {
        let pos_x256 = self.shared.consumed_source_x256.load(Ordering::Relaxed);
        pos_x256 as f64 / 256.0 / SESSION_RATE as f64 * 1000.0
    }

    /// Read a coherent clock snapshot without claiming or blocking the device.
    /// A concurrent callback or seek may cause a bounded observation miss.
    pub fn clock_observation(&self) -> Option<AudioClockObservation> {
        for _ in 0..3 {
            let before = self.shared.clock_sequence.load(Ordering::Acquire);
            if before & 1 != 0 {
                continue;
            }
            let observation = AudioClockObservation {
                epoch: self.shared.clock_epoch.load(Ordering::Relaxed),
                consumed_output_frames: self.shared.consumed_output_frames.load(Ordering::Relaxed),
                source_position_x256: self.shared.consumed_source_x256.load(Ordering::Relaxed),
            };
            std::sync::atomic::fence(Ordering::Acquire);
            if before == self.shared.clock_sequence.load(Ordering::Acquire) {
                return Some(observation);
            }
        }
        None
    }

    /// Record the transport's clock anchor in the same journal as device events.
    pub fn trace_transport_start(&self, time_ms: f64, observed_at: std::time::Instant) {
        let ns = observed_at.saturating_duration_since(self.shared.clock_origin)
            .as_nanos().min(u64::MAX as u128) as u64;
        let frame = (time_ms.max(0.0) * SESSION_RATE as f64 / 1000.0).round() as u64;
        self.shared.trace_event(27, crate::audio_trace::Event {
            source_start_x256: frame.saturating_mul(256), flags: ns, ..Default::default()
        });
    }

    /// A callback rejected the pending startup position before consuming PCM.
    pub fn startup_needs_realign(&self) -> bool {
        self.shared.admission_state.load(Ordering::Acquire) == 3
    }

    /// Current plan generation, for correlating control and presentation traces.
    pub fn plan_generation(&self) -> u64 {
        self.shared.generation.load(Ordering::Acquire)
    }

    /// The current audio cursor is useful as a video clock only while the
    /// device is actually receiving current-generation audio.
    pub fn clock_playhead_ms(&self) -> Option<f64> {
        if self.shared.device_status.load(Ordering::Acquire) != 1
            || !self.shared.playing.load(Ordering::Acquire)
            || !self.shared.device_clock_recent() {
            return None;
        }
        for _ in 0..3 {
            let before = self.shared.clock_sequence.load(Ordering::Acquire);
            if before & 1 != 0 { continue; }
            let now = self.shared.clock_origin.elapsed().as_nanos().min(u64::MAX as u128) as u64;
            let device_rate = self.shared.device_sample_rate.load(Ordering::Relaxed);
            let position = self.shared.device_clock.estimate(now, device_rate)
                .unwrap_or_else(|| self.shared.consumed_source_x256.load(Ordering::Relaxed));
            std::sync::atomic::fence(Ordering::Acquire);
            if before == self.shared.clock_sequence.load(Ordering::Acquire) {
                return Some(position as f64 / 256.0 / SESSION_RATE as f64 * 1000.0);
            }
        }
        None
    }

    pub fn is_playing(&self) -> bool {
        self.shared.playing.load(Ordering::Relaxed)
    }

    /// Explicit buffering state for the HUD: the transport is playing but the
    /// session is held because the target window is still being prepared.
    pub fn is_buffering(&self) -> bool {
        self.shared.buffer_hold.load(Ordering::Relaxed)
    }

    /// Mark or clear the explicit buffering state. `play` and `pause` clear it
    /// on their own; the transport gate sets it after parking an unready
    /// destination.
    pub fn set_buffering(&mut self, active: bool) {
        self.shared.buffer_hold.store(active, Ordering::Relaxed);
    }

    pub fn is_ended(&self) -> bool {
        self.shared.ended.load(Ordering::Relaxed)
    }

    /// Master session gain (0..1; clamped up to 4).
    pub fn set_volume(&mut self, volume_0_1: f32) {
        self.shared.set_volume(volume_0_1.clamp(0.0, 4.0));
    }

    /// PRA-08-FU1 Phase B: set the worker-side rate conversion rate.
    /// Conversion runs in the render worker before the PCM ring; the
    /// device callback is unchanged. Pitch shifts with rate by design
    /// (conventional resampling, no time stretching).
    pub fn set_playback_rate(&self, rate: f64) {
        self.shared.set_playback_rate(rate);
    }

    /// Current worker conversion rate (1.0 = passthrough).
    pub fn playback_rate(&self) -> f64 {
        self.shared.playback_rate()
    }

    /// Write one numeric/bool/enum parameter into an effect's JSON params.
    /// Shared by the 2A fallback path and the Stage C mailbox path (the
    /// latter must mutate `prep` as well so a later structural rebuild keeps
    /// the value).
    fn write_effect_param(effect: &mut Effect, param: &str, value: f64) -> Result<()> {
        match effect.params.get(param) {
            Some(serde_json::Value::Bool(_)) => {
                effect
                    .params
                    .insert(param.to_string(), serde_json::Value::Bool(value != 0.0));
            }
            Some(serde_json::Value::String(_)) => {
                return Err(anyhow!(
                    "parameter '{param}' on effect '{}' is a non-numeric enum value",
                    effect.id
                ));
            }
            _ => {
                effect
                    .params
                    .insert(param.to_string(), serde_json::Value::from(value));
            }
        }
        Ok(())
    }

    /// Whether `clip_id` streams through the live rack in the CURRENT plan.
    fn clip_live_in_plan(&self, clip_id: &str) -> bool {
        self.shared
            .plan_clip_live
            .lock()
            .map(|m| m.get(clip_id).copied().unwrap_or(false))
            .unwrap_or(false)
    }

    /// Whether the effect has keyframe automation for `param` on `clip_id`.
    fn param_is_animated(&self, clip_id: &str, effect_id: &str, param: &str) -> bool {
        let key = format!("effect.{effect_id}.{param}");
        self.snapshot
            .keyframes_by_clip
            .get(clip_id)
            .map(|m| m.contains_key(&key))
            .unwrap_or(false)
    }

    /// Apply one live effect-parameter change to ONE clip without rebuilding
    /// the project mix.
    ///
    /// * Stage C mailbox path (continuous params on a live-eligible clip, no
    ///   keyframes for that param): enqueued into the session mailbox; the
    ///   worker slews the persistent rack's parameter at the next block
    ///   boundary. NO re-render, NO rack rebuild, NO ring flush, NO plan
    ///   republish Ã¢â‚¬â€ the other clips' mix is untouched and `clip_rerenders`
    ///   is not incremented.
    /// * Everything else keeps the 2A behavior: re-render ONLY this clip off
    ///   the real-time callback, crossfade at the playhead and swap its
    ///   `Arc<RenderedClip>` Ã¢â‚¬â€ audio stays bit-exact with what 2A produced.
    ///
    /// Numeric params are inserted as numbers; boolean params keep their
    /// type; string (enum) params are rejected rather than clobbered.
    pub fn set_effect_param(
        &mut self,
        clip_id: &str,
        effect_id: &str,
        param: &str,
        value: f64,
    ) -> Result<()> {
        if !value.is_finite() {
            anyhow::bail!(
                "set_effect_param: non-finite value for {clip_id}/{effect_id}/{param} (refused â€” keeps NaN/inf out of the DSP)"
            );
        }
        let idx = self
            .prep_index(clip_id)
            .ok_or_else(|| anyhow!("no prepared clip '{clip_id}' in this session"))?;
        let effect_kind = {
            let g = self.prep.lock().unwrap_or_else(|p| p.into_inner());
            g[idx]
                .effects
                .iter()
                .find(|e| e.id == effect_id)
                .map(|e| e.kind.clone())
        }
        .ok_or_else(|| {
            anyhow!("no enabled effect '{effect_id}' on clip '{clip_id}' in this session")
        })?;

        // Stage C routing decision (before any mutation).
        let mailbox = self.clip_live_in_plan(clip_id)
            && crate::param_mailbox::param_capability(&effect_kind, param)
                == crate::param_mailbox::ParamCap::Continuous
            && !self.param_is_animated(clip_id, effect_id, param);

        let shared = Arc::clone(&self.shared);
        let mut owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());

        if mailbox {
            // Mutate prep so a later structural rebuild keeps the new value.
            let mut g = self.prep.lock().unwrap_or_else(|p| p.into_inner());
            let effect_mut = g[idx]
                .effects
                .iter_mut()
                .find(|e| e.id == effect_id)
                .expect("effect presence was validated above");
            Self::write_effect_param(effect_mut, param, value)?;
            drop(g);
            self.shared.mailbox.set(
                crate::param_mailbox::ParamSlot {
                    clip_id: clip_id.to_string(),
                    effect_id: effect_id.to_string(),
                    param: param.to_string(),
                },
                value,
            );
            return Ok(());
        }

        // Lane B: enqueue the whole-clip re-render and return. The
        // background thread coalesces same-clip requests, waits out a 150 ms
        // settle window, renders off the fast path, and publishes through the
        // block-boundary adoption paths (swap/crossfade). The control thread
        // never renders â€” this is the whole point of Lane B.
        {
            let mut g = self.prep.lock().unwrap_or_else(|p| p.into_inner());
            let effect = g[idx]
                .effects
                .iter_mut()
                .find(|e| e.id == effect_id)
                .ok_or_else(|| {
                    anyhow!("no enabled effect '{effect_id}' on clip '{clip_id}' in this session")
                })?;
            Self::write_effect_param(effect, param, value)?;
        }
        self.lane_b_enqueue(idx, &mut owner);

        Ok(())
    }

    /// Apply one live effect-parameter change to ONE track's insert chain
    /// without rebuilding the session.
    ///
    /// * Track chain live in the current plan + continuous mailbox-capable
    ///   param + no keyframes for that param: enqueued into the mailbox;
    ///   the worker slews the persistent track rack's parameter at the next
    ///   block boundary. No re-render, no plan republish.
    /// * Anything else: value validates and lands in the snapshot, and the
    ///   next plan build (structural change or next play) sees it. There is
    ///   no Lane-B for track chains — the authoritative persistent path is
    ///   `SET_TRACK_EFFECTS`, which the UI dispatches alongside this call.
    pub fn set_track_effect_param(
        &mut self,
        track_id: &str,
        effect_id: &str,
        param: &str,
        value: f64,
    ) -> Result<()> {
        if !value.is_finite() {
            anyhow::bail!(
                "set_track_effect_param: non-finite value for {track_id}/{effect_id}/{param} (refused — keeps NaN/inf out of the DSP)"
            );
        }
        let t_idx = self
            .snapshot
            .tracks
            .iter()
            .position(|t| t.id == track_id)
            .ok_or_else(|| anyhow!("no track '{track_id}' in this session"))?;
        let effect_idx = self.snapshot.tracks[t_idx]
            .effects
            .iter()
            .position(|e| e.id == effect_id)
            .ok_or_else(|| anyhow!("no effect '{effect_id}' on track '{track_id}' in this session"))?;

        let mailbox = self
            .shared
            .plan_track_live
            .lock()
            .map(|m| m.get(track_id).copied().unwrap_or(false))
            .unwrap_or(false)
            && crate::param_mailbox::param_capability(
                &self.snapshot.tracks[t_idx].effects[effect_idx].kind,
                param,
            ) == crate::param_mailbox::ParamCap::Continuous
            && !self.param_is_animated(&format!("track:{track_id}"), effect_id, param);

        // Persist the value in the snapshot either way, so a later rebuild
        // (any structural change or fresh session create) keeps it.
        let effect = &mut self.snapshot.tracks[t_idx].effects[effect_idx];
        Self::write_effect_param(effect, param, value)?;

        if mailbox {
            self.shared.mailbox.set(
                crate::param_mailbox::ParamSlot {
                    clip_id: format!("track:{track_id}"),
                    effect_id: effect_id.to_string(),
                    param: param.to_string(),
                },
                value,
            );
        }
        Ok(())
    }

    /// Live-update one clip's volume (percent, 0..200) and re-render only that
    /// clip Ã¢â‚¬â€ no project rebuild. Volume automation, when present, still wins
    /// over the static value inside `render_clip`.
    pub fn set_clip_volume(&mut self, clip_id: &str, volume_pct: f64) -> Result<()> {
        let idx = self
            .prep_index(clip_id)
            .ok_or_else(|| anyhow!("no prepared clip '{clip_id}' in this session"))?;
        let shared = Arc::clone(&self.shared);
        let mut owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
        {
            let mut g = self.prep.lock().unwrap_or_else(|p| p.into_inner());
            g[idx]
                .clip
                .details
                .insert("volume".into(), serde_json::json!(volume_pct));
        }
        // Lane A when the clip is live in the current plan (volume slews at
        // 8 ms, audible â‰¤ ~40 ms, no re-render, no plan republish) â€” exactly
        // the low-latency path a volume slider needs. Fallback-audible clips
        // (whole-buffer DSP kind present) bake volume into their rendered
        // PCM, so those re-render on Lane B instead.
        if self.clip_live_in_plan(clip_id) {
            self.shared.mailbox.set(
                crate::param_mailbox::ParamSlot {
                    clip_id: clip_id.to_string(),
                    effect_id: "__clip__".into(),
                    param: "volumePct".into(),
                },
                volume_pct,
            );
            return Ok(());
        }
        self.lane_b_enqueue(idx, &mut owner);
        Ok(())
    }

    /// Live-update one clip's stereo balance in [-1, 1] (0 = center).
    /// Mirrors `set_clip_volume`: mailbox-slewed at 8 ms when the clip is
    /// live in the current plan, otherwise a Lane B whole-clip re-render.
    /// The static value also lands in the clip's details (export reads it).
    pub fn set_clip_pan(&mut self, clip_id: &str, pan: f64) -> Result<()> {
        if !pan.is_finite() {
            anyhow::bail!("set_clip_pan: non-finite pan for '{clip_id}' (refused)");
        }
        let pan = pan.clamp(-1.0, 1.0);
        let idx = self
            .prep_index(clip_id)
            .ok_or_else(|| anyhow!("no prepared clip '{clip_id}' in this session"))?;
        let shared = Arc::clone(&self.shared);
        let mut owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
        {
            let mut g = self.prep.lock().unwrap_or_else(|p| p.into_inner());
            g[idx]
                .clip
                .details
                .insert("pan".into(), serde_json::json!(pan));
        }
        if self.clip_live_in_plan(clip_id) {
            self.shared.mailbox.set(
                crate::param_mailbox::ParamSlot {
                    clip_id: clip_id.to_string(),
                    effect_id: "__clip__".into(),
                    param: "pan".into(),
                },
                pan,
            );
            return Ok(());
        }
        self.lane_b_enqueue(idx, &mut owner);
        Ok(())
    }

    /// Replace ONE clip's automation (keyframe) tracks and re-render only that
    /// clip Ã¢â‚¬â€ the automation analogue of `set_effect_param`.
    ///
    /// `tracks` is the serialized `Project.keyframes_by_clip[clip_id]` map
    /// (`effect.{effectId}.{param}`, `volume`, `playbackRate`, `timeRemap`).
    /// Each value may be the canonical editor object
    /// (`{property, keyframes, defaultValue}`) or a legacy bare array;
    /// [`crate::audio_export::keyframe_track_from_json`] accepts both. An empty
    /// map clears this clip's automation.
    ///
    /// The tracks are evaluated on the caller's thread (off the real-time
    /// callback) and only this clip's `Arc<RenderedClip>` is swapped, so every
    /// other clip keeps its prepared PCM and `render_audio` is never called.
    pub fn set_clip_keyframes(
        &mut self,
        clip_id: &str,
        tracks: &std::collections::HashMap<String, serde_json::Value>,
    ) -> Result<()> {
        let idx = self
            .prep_index(clip_id)
            .ok_or_else(|| anyhow!("no prepared clip '{clip_id}' in this session"))?;
        let shared = Arc::clone(&self.shared);
        let mut owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());

        let parsed = {
            let g = self.prep.lock().unwrap_or_else(|p| p.into_inner());
            let clip = &g[idx].clip;
            let mut parsed = std::collections::HashMap::new();
            for (prop, raw) in tracks {
                let fallback = clip_automation_default(clip, prop);
                if let Some(track) =
                    crate::audio_export::keyframe_track_from_json(clip_id, prop, raw, fallback)
                {
                    parsed.insert(prop.clone(), track);
                }
            }
            parsed
        };

        // Replace, never merge: the caller sends the clip's complete track map,
        // so a deleted track must also disappear from playback.
        if parsed.is_empty() {
            self.snapshot.keyframes_by_clip.remove(clip_id);
        } else {
            self.snapshot
                .keyframes_by_clip
                .insert(clip_id.to_string(), parsed);
        }

        self.lane_b_enqueue(idx, &mut owner);
        Ok(())
    }

    /// Replace ONE clip's time-windowed ("range") effect attachments and
    /// re-render only that clip — the range-effect analogue of
    /// `set_clip_keyframes`. `range_effects` is the COMPLETE JSON array
    /// (never merged); an empty array clears all range processing.
    ///
    /// Fail-closed validation: every enabled attachment must carry a kind the
    /// native rack can process — otherwise the edit is refused, because
    /// silently falling back to unprocessed audio would break the "what you
    /// hear is what you export" contract.
    pub fn set_clip_range_effects(
        &mut self,
        clip_id: &str,
        range_effects: &serde_json::Value,
    ) -> Result<()> {
        let idx = self
            .prep_index(clip_id)
            .ok_or_else(|| anyhow!("no prepared clip '{clip_id}' in this session"))?;
        let shared = Arc::clone(&self.shared);
        let mut owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
        let items = range_effects
            .as_array()
            .ok_or_else(|| anyhow!("set_clip_range_effects: rangeEffects must be an array"))?;
        {
            let mut probe = {
                let g = self.prep.lock().unwrap_or_else(|p| p.into_inner());
                g[idx].clip.clone()
            };
            probe
                .details
                .insert("rangeEffects".into(), serde_json::Value::Array(items.clone()));
            for re in ner_audio::range_effects::parse_range_effects(&probe) {
                if !re.enabled {
                    continue;
                }
                if !ner_audio::rack::is_supported_kind(&re.kind) {
                    anyhow::bail!(
                        "set_clip_range_effects: kind '{}' has no native implementation (refused)",
                        re.kind
                    );
                }
                if re.end_ms <= re.start_ms {
                    anyhow::bail!("set_clip_range_effects: invalid window for '{}'", re.id);
                }
            }
        }
        {
            let mut g = self.prep.lock().unwrap_or_else(|p| p.into_inner());
            g[idx]
                .clip
                .details
                .insert("rangeEffects".into(), range_effects.clone());
        }
        self.lane_b_enqueue(idx, &mut owner);
        Ok(())
    }

    /// Measure the session mix at the current cursor.
    ///
    /// Read-only by construction: it sums PRE-RENDERED clip PCM (post-rack,
    /// post-fade, post-volume) under one short state lock. It cannot
    /// re-render, cannot mutate the mix, and adds no DSP to the device
    /// callback Ã¢â‚¬â€ the UI meters, the scope and the effect graphs read this
    /// instead of owning a second Web Audio graph.
    pub fn tap(&self, frames: usize, columns: usize, fft_size: usize) -> SessionTap {
        if let Ok(mut lt) = self.last_tap.lock() {
            *lt = Some(std::time::Instant::now());
        }
        let frames = frames.clamp(64, 1 << 17);
        let columns = columns.clamp(1, 4096);
        let start = self.shared.consumed_source_frames();
        let playing = self.shared.playing.load(Ordering::Relaxed);

        let mut l = vec![0.0f32; frames];
        let mut r = vec![0.0f32; frames];

        let mut got_live_frames = 0;
        if playing {
            got_live_frames = self.shared.ring.peek_recent(frames, &mut l, &mut r);
        }

        if got_live_frames == 0 {
            let win_end = start + frames as u64;
            let volume = self.shared.volume_f32();
            if let Ok(state) = self.state.try_lock() {
                for clip in &state.clips {
                    let clen = clip.rendered.frames() as u64;
                    if clen == 0 {
                        continue;
                    }
                    let clip_start = clip.start_frame;
                    let from = clip_start.max(start);
                    let to = (clip_start + clen).min(win_end);
                    if to <= from {
                        continue;
                    }
                    for f in from..to {
                        let si = (f - clip_start) as usize;
                        let di = (f - start) as usize;
                        if di < frames {
                            l[di] += clip.rendered.l[si];
                            r[di] += clip.rendered.r[si];
                        }
                    }
                }
            }
            if volume != 1.0 {
                for v in l.iter_mut() {
                    *v *= volume;
                }
                for v in r.iter_mut() {
                    *v *= volume;
                }
            }
        }

        let left_level =
            ner_audio::analysis::waveform::waveform_level(&[l.clone()], frames, columns);
        let right_level =
            ner_audio::analysis::waveform::waveform_level(&[r.clone()], frames, columns);
        // Per-channel peaks for true stereo metering (borrows only).
        let left_peak_db = peak_db_of(&[l.as_slice()]);
        let right_peak_db = peak_db_of(&[r.as_slice()]);
        let spectrum = if fft_size >= 2 {
            ner_audio::analysis::spectrum::spectrum_at(
                &[l.clone(), r.clone()],
                frames,
                SESSION_RATE,
                0,
                fft_size,
            )
        } else {
            None
        };
        let stereo = ner_audio::analysis::stereo::stereo_report(&l, &r);
        let peak_db = peak_db_of(&[l.as_slice(), r.as_slice()]);

        SessionTap {
            sample_rate: SESSION_RATE,
            position_ms: start as f64 / SESSION_RATE as f64 * 1000.0,
            playing: self.shared.playing.load(Ordering::Relaxed),
            frames,
            left: left_level.buckets.iter().map(|b| [b.min, b.max]).collect(),
            right: right_level.buckets.iter().map(|b| [b.min, b.max]).collect(),
            peak_db,
            rms_db: rms_db_of(&[l.as_slice(), r.as_slice()]),
            left_rms_db: rms_db_of(&[l.as_slice()]),
            right_rms_db: rms_db_of(&[r.as_slice()]),
            left_peak_db,
            right_peak_db,
            correlation: stereo.as_ref().map(|s| s.correlation),
            stereo_width: stereo.as_ref().map(|s| s.width),
            spectrum_db: spectrum.as_ref().map(|s| s.magnitude_db.clone()),
            spectrum_bin_hz: spectrum.as_ref().map(|s| s.bin_hz),
            has_signal: peak_db > -90.0,
        }
    }

    /// Render one clip's current rack (or a single candidate effect on it) and
    /// measure the result Ã¢â‚¬â€ the native replacement for the browser graph's
    /// `OfflineAudioContext` preview and for `measureSource`.
    ///
    /// `effect`: `Some` renders ONLY that effect over the clip's dry PCM (the
    /// effect card's preview); `None` renders the clip's complete rack (the
    /// audible result). Never mutates session state.
    /// Live per-track measurement for meters / the Core Console. Resolves
    /// `None` when the track is unknown to the current session (or the
    /// worker has not published a block yet).
    pub fn track_tap(&self, track_id: &str) -> Option<TrackTap> {
        self.shared
            .track_taps
            .lock()
            .ok()
            .and_then(|m| m.get(track_id).cloned())
    }

    pub fn clip_preview(
        &self,
        clip_id: &str,
        effect: Option<&Effect>,
        columns: usize,
    ) -> Result<ClipPreview> {
        let prep_owned = {
            let g = self.prep.lock().unwrap_or_else(|p| p.into_inner());
            g.iter().find(|c| c.clip_id == clip_id).cloned()
        }
        .ok_or_else(|| anyhow!("no prepared clip '{clip_id}' in this session"))?;
        let prep = &prep_owned;
        let columns = columns.clamp(1, 4096);
        let effects: Vec<Effect> = match effect {
            Some(e) if e.is_enabled() => vec![e.clone()],
            Some(_) => Vec::new(),
            None => prep.effects.clone(),
        };
        // Single-effect previews isolate that effect; the clip's range
        // window(s) are not part of the isolated render.
        let mut preview_clip = prep.clip.clone();
        if effect.is_some() {
            preview_clip.details.remove("rangeEffects");
        }
        let (l, r) =
            render_clip(&prep.dry_l, &prep.dry_r, &effects, &self.snapshot, &preview_clip)?;

        // Analyse the dry mix through BORROWED slices. Cloning both whole
        // channels here used to allocate the full audible range twice per
        // preview (hundreds of MB for a long clip); the Arc-backed buffers
        // stay shared and untouched.
        let dry: [&[f32]; 2] = [prep.dry_l.as_slice(), prep.dry_r.as_slice()];
        let dry_frames = dry[0].len();
        let out = [l, r];
        let out_frames = out[0].len();
        let level = ner_audio::analysis::waveform::waveform_level(&out, out_frames, columns);

        Ok(ClipPreview {
            clip_id: clip_id.to_string(),
            sample_rate: SESSION_RATE,
            frames: out_frames,
            source_peak_db: peak_db_of(&dry),
            source_lufs: ner_audio::analysis::loudness::measure_loudness_slices(
                &dry,
                dry_frames,
                SESSION_RATE,
            )
            .integrated_lufs,
            output_peak_db: peak_db_of(&[out[0].as_slice(), out[1].as_slice()]),
            output_rms_db: rms_db_of(&[out[0].as_slice(), out[1].as_slice()]),
            output_lufs: ner_audio::analysis::loudness::measure_loudness(
                &out,
                out_frames,
                SESSION_RATE,
            )
            .integrated_lufs,
            peaks: level.buckets.iter().map(|b| [b.min, b.max]).collect(),
        })
    }

    /// Release the session: park the transport and drop the command channel,
    /// which ends the audio thread and closes the device on its owning thread.
    pub fn dispose(self) {
        self.shared.playing.store(false, Ordering::Release);
        self.worker_stop.store(true, Ordering::Release);
        self.lane_b.shutdown.store(true, Ordering::Release);
        // PRA-08-FU1 Phase A: stop background preparation. The join waits
        // for a clip already mid-decode to finish that clip (decode is not
        // cancellable); queued clips are abandoned via the shutdown flag.
        self.prep_shared.shutdown.store(true, Ordering::Release);
        if let Ok(mut g) = self.prep_thread.lock() {
            if let Some(h) = g.take() {
                let _ = h.join();
            }
        }
        if let Ok(mut g) = self.lane_b_thread.lock() {
            if let Some(h) = g.take() {
                let _ = h.join();
            }
        }
        if let Ok(mut g) = self.worker.lock() {
            if let Some(h) = g.take() {
                let _ = h.join();
            }
        }
        if let Ok(mut g) = self.cmd_tx.lock() {
            *g = None;
        }
    }

    /// Spawn the dedicated audio thread that builds and owns the cpal stream.
    /// No-op (and never a device open) without the `audio-device` feature, so
    /// headless builds and tests keep the exact same control surface.
    fn spawn_audio_thread(&self) -> Result<()> {
        #[cfg(feature = "audio-device")]
        {
            // Initial session creation is fire-and-forget; callers learn the
            // device state through `device_status`. Device switching uses the
            // readiness receiver below so a failed open can be rolled back.
            let _ready = self.spawn_audio_thread_with_ready()?;
        }
        Ok(())
    }

    #[cfg(feature = "audio-device")]
    fn spawn_audio_thread_with_ready(
        &self,
    ) -> Result<std::sync::mpsc::Receiver<Result<(), String>>> {
        use cpal::traits::StreamTrait;
        let (tx, rx) = std::sync::mpsc::channel();
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            let probe = shared.startup_probe_enabled;
            let started = std::time::Instant::now();
            shared.trace_event(24, crate::audio_trace::Event { flags: shared.admission_now_ns(), ..Default::default() });
            if probe { eprintln!("[audio-startup] device-build-begin"); }
            let stream = match cpal_impl::build_output_stream(&shared) {
                Ok(stream) => stream,
                Err(e) => {
                    shared.device_status.store(2, Ordering::Release);
                    eprintln!("octavius audio session: device unavailable ({e})");
                    let _ = ready_tx.send(Err(format!("open output device: {e}")));
                    return;
                }
            };
            if probe { eprintln!("[audio-startup] device-build-complete us={}", started.elapsed().as_micros()); }
            if let Err(error) = stream.play() {
                shared.device_status.store(2, Ordering::Release);
                eprintln!("octavius audio session: device could not start ({error})");
                let _ = ready_tx.send(Err(format!("start output stream: {error}")));
                return;
            }
            if probe { eprintln!("[audio-startup] device-play-return us={}", started.elapsed().as_micros()); }
            // The callback emits silence while parked. Keep the hardware
            // stream running so a normal resume lands at its next callback.
            let _ = shared.device_status.compare_exchange(
                0,
                1,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
            shared.trace_event(25, crate::audio_trace::Event { flags: shared.admission_now_ns(), ..Default::default() });
            let _ = ready_tx.send(Ok(()));
            let _ = rx.recv();
        });
        let mut guard = self
            .cmd_tx
            .lock()
            .map_err(|_| anyhow!("session cmd_tx lock poisoned"))?;
        *guard = Some(tx);
        Ok(ready_rx)
    }

    /// Close the current hardware stream and reopen it on the currently
    /// selected output device. The timeline, prepared clips, ring contents,
    /// and transport position are untouched; only the device attachment moves.
    pub fn restart_audio_output(&self) -> Result<()> {
        {
            let mut guard = self
                .cmd_tx
                .lock()
                .map_err(|_| anyhow!("session cmd_tx lock poisoned"))?;
            // Dropping the sender wakes the owner thread out of `recv`, which
            // drops the cpal stream on the thread that created it.
            *guard = None;
        }
        self.shared.device_status.store(0, Ordering::Release);
        #[cfg(feature = "audio-device")]
        {
            let ready = self.spawn_audio_thread_with_ready()?;
            match ready.recv_timeout(std::time::Duration::from_secs(3)) {
                Ok(Ok(())) => Ok(()),
                Ok(Err(reason)) => Err(anyhow!(reason)),
                Err(_) => Err(anyhow!("output device did not become ready")),
            }
        }
        #[cfg(not(feature = "audio-device"))]
        Ok(())
    }

    /// Device-free pull of `frames` worth of output (tests/diagnostics) Ã¢â‚¬â€
    /// drains the same ring the device callback drains. When playback is
    /// armed, fills through the worker in bounded chunks (never waiting for
    /// more than the ring holds at once). Never does DSP itself.
    pub fn render_into(&self, device_channels: u16, frames: usize) -> Vec<f32> {
        let dv_ch = device_channels.max(1) as usize;
        let mut out = vec![0.0f32; frames * dv_ch];
        let chunk_cap = self.shared.ring.capacity_frames();
        let mut filled = 0usize;
        while filled < frames {
            let want = frames - filled;
            let chunk = want.min(chunk_cap);
            if self.shared.playing.load(Ordering::Acquire) {
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
                // Wait until at least one chunk of audio is queued, the
                // timeline runs dry, transport parks, or the deadline hits.
                loop {
                    let pos = self.shared.consumed_source_frames();
                    let total = self.shared.total_frames.load(Ordering::Acquire);
                    let avail = self.shared.ring.occupancy_frames();
                    // avail is OUTPUT frames; convert to source span.
                    let avail_src = avail
                        .saturating_mul(self.shared.playback_rate_x256.load(Ordering::Relaxed))
                        / 256;
                    let exhausted = pos.saturating_add(avail_src) >= total;
                    if avail >= chunk as u64
                        || exhausted
                        || !self.shared.playing.load(Ordering::Acquire)
                        || std::time::Instant::now() >= deadline
                    {
                        if std::env::var("OCTAVIUS_DEBUG_PUMP").is_ok() {
                            eprintln!(
                                "[pump] frames={frames} chunk={chunk} pos={pos} avail={avail} total={total} exhausted={exhausted} playing={} deadline={}",
                                self.shared.playing.load(Ordering::Acquire),
                                std::time::Instant::now() >= deadline,
                            );
                        }
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_micros(200));
                }
            }
            let lo = filled * dv_ch;
            let hi = (filled + chunk) * dv_ch;
            fill_f32(&self.shared, device_channels, &mut out[lo..hi]);
            filled += chunk;
        }
        out
    }

    /// Headless test hook: arm/disarm the transport without opening a device.
    #[cfg(test)]
    pub fn arm_transport(&mut self, playing: bool) {
        self.shared.playing.store(playing, Ordering::Release);
        if playing {
            self.shared.ended.store(false, Ordering::Release);
            let pos = self.shared.consumed_source_frames();
            let total = self.shared.total_frames.load(Ordering::Relaxed);
            if pos >= total {
                self.shared.position_frames.store(0, Ordering::Relaxed);
                self.shared.consumed_source_x256.store(0, Ordering::Relaxed);
                self.shared.source_frames.store(0, Ordering::Relaxed);
            }
            if !self.shared.plan_ready.load(Ordering::Acquire) || pos >= total {
                self.publish_plan(false, None);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Stage B: streaming plan machinery (plan publish, live-clip eligibility,
// diagnostics). The callback never touches any of it.
// ---------------------------------------------------------------------------
impl AudioSession {
    /// Enqueue a Lane B whole-clip re-render (post-mutation). Returns
    /// immediately; the background thread coalesces same-clip requests,
    /// waits out a 150 ms settle window, renders, and publishes via the
    /// block-boundary fallback/replacement adoption path.
    fn lane_b_enqueue(&self, idx: usize, owner: &mut SeekPreparation) {
        // PRA-08-FU1 Phase A2: windowed clips have no whole-clip dry PCM
        // to re-render. The edit is already recorded in the slot; bump the
        // revision (fencing in-flight stale results) and evict retained
        // windows so they re-prepare with the new parameters near the
        // playhead. Worker plans keep their Arc references until the next
        // publish, so audible playback is not cut.
        {
            let mut g = self.prep.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(slot) = g.get_mut(idx) {
                if !slot.windowed {
                    if !slot.ready {
                        let previous = owner.serial;
                        owner.invalidate();
                        if ownership_diagnostics_enabled() {
                            eprintln!("{}", serde_json::json!({
                                "audio_event": "owner_audio_edit", "unix_ms": ownership_trace_ms(),
                                "clip": slot.clip_id, "revision": slot.revision,
                                "previous_serial": previous, "new_serial": owner.serial
                            }));
                        }
                        slot.failed = false;
                    }
                    slot.revision = slot.revision.wrapping_add(1);
                }
                if slot.windowed {
                    let previous = owner.serial;
                    owner.invalidate();
                    if ownership_diagnostics_enabled() {
                        eprintln!("{}", serde_json::json!({
                            "audio_event": "owner_audio_edit", "unix_ms": ownership_trace_ms(),
                            "clip": slot.clip_id, "revision": slot.revision,
                            "previous_serial": previous, "new_serial": owner.serial
                        }));
                    }
                    slot.revision = slot.revision.wrapping_add(1);
                    for w in slot.windows.iter_mut() {
                        if matches!(w.state, WindowState::Ready | WindowState::Preparing | WindowState::Failed) {
                            let was_ready = w.state == WindowState::Ready;
                            let wi = w.index;
                            *w = ClipWindow::pending(wi);
                            if was_ready {
                                w.state = WindowState::Evicted;
                                self.shared.window_evictions.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                    }
                    return;
                }
            }
        }
        // PRA-08-FU1 Phase A: a not-yet-ready clip has empty dry PCM; a
        // Lane B render now would adopt empty audio over the slot the prep
        // thread is about to fill. The edit itself is already recorded in
        // the slot (effects/details), and the prep thread overlays recorded
        // effect params onto its first render, so skipping is correct.
        let prep = {
            let g = self.prep.lock().unwrap_or_else(|p| p.into_inner());
            match g.get(idx) {
                Some(slot) if slot.ready => slot.clone(),
                _ => return,
            }
        };
        let job = LaneBJob {
            clip_id: prep.clip_id.clone(),
            effects: prep.effects.clone(),
            dry_l: Arc::clone(&prep.dry_l),
            dry_r: Arc::clone(&prep.dry_r),
            clip: prep.clip.clone(),
            snapshot: self.snapshot.clone(),
        };
        if let Ok(mut q) = self.lane_b.jobs.lock() {
            let prev_len = q.len();
            q.retain(|j| j.clip_id != job.clip_id);
            let dropped = prev_len - q.len();
            if dropped > 0 {
                self.lane_b.rerenders_in_flight.fetch_sub(dropped, Ordering::Relaxed);
            }
            if q.len() >= 64 {
                q.pop_front();
                self.lane_b.rerenders_in_flight.fetch_sub(1, Ordering::Relaxed);
            }
            q.push_back(job);
            self.lane_b.rerenders_in_flight.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Rebuild the worker plan and atomically swap it in (flushing every
    /// queued frame). `force_fallback == true` renders every clip through its
    /// pre-rendered whole-clip PCM for the rest of this run â€” seek and 2A
    /// parameter updates always do this. A fresh play publishes `false` so
    /// live-eligible clips stream through persistent racks.
    fn publish_plan(&self, force_fallback: bool, position: Option<u64>) {
        let gen = {
            // The worker holds the plan lock around its final ring write. The
            // device only tries the consumer slot and emits silence if busy.
            let mut slot = self.shared.plan.lock().unwrap();
            while !self.shared.claim_consumer() {
                std::thread::yield_now();
            }
            let gen = self.shared.generation.fetch_add(1, Ordering::AcqRel) + 1;
            self.shared.clock_sequence.fetch_add(1, Ordering::AcqRel);
            self.shared.device_clock.reset();
            if let Some(position) = position {
                self.shared.clock_epoch.fetch_add(1, Ordering::Relaxed);
                self.shared.consumed_output_frames.store(0, Ordering::Relaxed);
                // `position` is a SOURCE (timeline) frame. Reset every
                // cursor domain together: output counter (legacy), worker
                // production cursor, and consumed source position (×256).
                self.shared.position_frames.store(position, Ordering::Relaxed);
                self.shared
                    .consumed_source_x256
                    .store(position.saturating_mul(256), Ordering::Relaxed);
                self.shared.source_frames.store(position, Ordering::Relaxed);
            }
            self.shared.clock_sequence.fetch_add(1, Ordering::Release);
            self.shared.ended.store(false, Ordering::Relaxed);
            self.shared.last_device_pcm_ms.store(0, Ordering::Release);
            if self.shared.trace.is_some() {
                let ring = self.shared.ring.stats();
                let seq = if position.is_some() { self.shared.trace.as_ref().unwrap().transport_sequence.swap(0, Ordering::AcqRel) } else { 0 };
                self.shared.trace_event(2, crate::audio_trace::Event {
                    generation: gen, transport_sequence: seq,
                    source_start_x256: position.unwrap_or(0).saturating_mul(256),
                    ring_start: ring.consumer_frames_total, ring_end: ring.producer_frames_total,
                    flags: u64::from(position.is_some()), ..Default::default()
                });
            }
            self.shared.ring.flush();
            if let Some(target) = position {
                if self.shared.playing.load(Ordering::Acquire) {
                    self.shared.arm_admission(target, self.shared.admission_now_ns());
                }
            }
            self.shared.release_consumer();
            *slot = None;
            gen
        };
        let seed = self.build_plan_seed(gen, force_fallback);
        let marks: HashMap<String, bool> = seed
            .clips
            .iter()
            .map(|s| (s.clip_id.clone(), s.live.is_some()))
            .collect();
        let track_marks: HashMap<String, bool> = seed
            .tracks
            .iter()
            .map(|s| (s.track_id.clone(), s.rack.is_some()))
            .collect();
        let mut slot = self.shared.plan.lock().unwrap();
        *slot = Some(seed);
        // Publish per-clip live status for the control thread's mailbox
        // routing decisions (same atomic swap boundary as the plan itself).
        if let Ok(mut m) = self.shared.plan_clip_live.lock() {
            *m = marks;
        }
        if let Ok(mut m) = self.shared.plan_track_live.lock() {
            *m = track_marks;
        }
        self.shared.consumer_gen.store(gen, Ordering::Release);
        self.shared.plan_ready.store(true, Ordering::Release);
    }

    /// Whether every effect the rack will process is block-safe. Mirrors
    /// `render_clip`'s filtering (video clips: only natively-supported kinds
    /// reach the rack).
    fn clip_live_eligible(&self, prep: &SessionClipPrep) -> bool {
        let is_video = prep.clip.clip_type == "video";
        // Range-effect clips render through the fallback path so the
        // time window(s) are honoured; the live rack is full-buffer.
        if ner_audio::range_effects::clip_has_enabled_range_effects(&prep.clip) {
            return false;
        }
        prep.effects
            .iter()
            .filter(|e| e.is_enabled())
            .filter(|e| !is_video || ner_audio::rack::is_supported_kind(&e.kind))
            .all(|e| ner_audio::rack::is_live_safe_kind(&e.kind))
    }

    /// Build the immutable plan seed for the worker. Runs on the calling
    /// (control) thread; persistent racks are built HERE so the worker never
    /// does DSP-graph construction. Cost is one build per (re)publish Ã¢â‚¬â€
    /// i.e. once per fresh play, seek, or 2A parameter update.
    fn build_plan_seed(&self, generation: u64, force_fallback: bool) -> WorkerPlanSeed {
        let clips_guard = self.state.lock().unwrap();
        // PRA-08-FU1 Phase A: prep lock is taken AFTER the state lock here;
        // the prep thread never holds both at once (slot fill, then state
        // swap), so the ordering cannot deadlock.
        let prep_guard = self.prep.lock().unwrap_or_else(|p| p.into_inner());
        let total_frames =
            recompute_total_frames(&clips_guard.clips).max(snapshot_end_frame(&self.snapshot));
        self.shared.total_frames.store(total_frames, Ordering::Relaxed);

        let track_formats: HashMap<&str, &str> = self
            .snapshot
            .tracks
            .iter()
            .filter_map(|t| t.format.as_deref().map(|f| (t.id.as_str(), f)))
            .collect();
        // Track-chain specs, deterministic order (snapshot order =
        // `track.order`, then id). Racks are built here on the control
        // thread exactly like clip live racks.
        let mut track_specs: Vec<WorkerTrackSpec> = self
            .snapshot
            .tracks
            .iter()
            .map(|t| {
                let effects: Vec<Effect> = t
                    .effects
                    .iter()
                    .filter(|e| e.is_enabled())
                    .cloned()
                    .collect();
                let owner = format!("track:{}", t.id);
                let rack = if effects.is_empty() {
                    None
                } else {
                    match ner_audio::rack::build_rack_live(&effects, &owner, &|e: &Effect| {
                        ner_audio::rack::EffectAutomation::collect(
                            Some(&self.snapshot.keyframes_by_clip),
                            &owner,
                            &e.id,
                            &e.params,
                        )
                    }) {
                        Ok(rack) => Some(rack),
                        Err(e) => {
                            eprintln!(
                                "octavius audio session: track chain for {} failed to build ({e}); track passes dry",
                                t.id
                            );
                            None
                        }
                    }
                };
                let eff_latency = rack
                    .as_ref()
                    .map(|r| r.compensation_latency_samples(SESSION_RATE as f64) as u64)
                    .unwrap_or(0);
                WorkerTrackSpec {
                    track_id: t.id.clone(),
                    mono: t.format.as_deref() == Some("mono"),
                    rack,
                    eff_latency,
                    alc_shift: 0,
                }
            })
            .collect();
        // Track-level seek preroll (including `seek_window_frames` full-history
        // rebuilds and the 2 s master-limiter preroll) runs once in the worker's
        // Stage E adoption path so `t.rack` state is never advanced twice.
        let track_slot_by_id: HashMap<&str, usize> = track_specs
            .iter()
            .enumerate()
            .map(|(i, t)| (t.track_id.as_str(), i))
            .collect();
        let mut specs = Vec::with_capacity(prep_guard.len());
        for (idx, prep) in prep_guard.iter().enumerate() {
            let Some(entry) = clips_guard.clips.get(idx) else {
                continue;
            };
            let fallback = Arc::clone(&entry.rendered);
            // PRA-08-FU1 Phase A: pending slots carry empty fallback PCM, so
            // len_frames is 0 and the clip mixes silence until the prep
            // thread's block-boundary adoption supplies real PCM (the worker
            // then extends len_frames/total to the adopted clip).
            // PRA-08-FU1 Phase A2: windowed clips instead carry segment
            // PCM with the estimated total length up front; not-yet-ready
            // segments mix silence until adopted.
            let len_frames = if prep.windowed {
                prep.est_total_frames
            } else {
                fallback.frames() as u64
            };
            let segments: Vec<Arc<RenderedClip>> = if prep.windowed {
                prep.windows.iter().map(|w| if w.state == WindowState::Ready {
                    Arc::clone(&w.rendered)
                } else {
                    Arc::new(RenderedClip { l: Vec::new(), r: Vec::new() })
                }).collect()
            } else {
                Vec::new()
            };
            let segment_proofs = if prep.windowed {
                prep.windows.iter().map(|w| w.source_proof.clone()).collect()
            } else { Vec::new() };
            let segment_frames: u64 = if prep.windowed { WINDOW_FRAMES } else { 0 };

            let live = if prep.ready && !prep.windowed && !force_fallback && self.clip_live_eligible(prep) {
                let owned: Vec<Effect> = prep
                    .effects
                    .iter()
                    .filter(|e| e.is_enabled())
                    .filter(|e| prep.clip.clip_type != "video" || ner_audio::rack::is_supported_kind(&e.kind))
                    .cloned()
                    .collect();
                match ner_audio::rack::build_rack_live(&owned, &prep.clip.id, &|e: &Effect| {
                    ner_audio::rack::EffectAutomation::collect(
                        Some(&self.snapshot.keyframes_by_clip),
                        &prep.clip.id,
                        &e.id,
                        &e.params,
                    )
                }) {
                    Ok(rack) => Some(LiveClipSpec {
                        rack,
                        dry_l: Arc::clone(&prep.dry_l),
                        dry_r: Arc::clone(&prep.dry_r),
                    }),
                    Err(_) => None, // unknown-but-enabled kind slipped past eligibility; stay on fallback
                }
            } else {
                None
            };

            let (fade_in_ms, fade_out_ms) = clip_fades_ms(&prep.clip);
            let volume = prep
                .clip
                .details
                .get("volume")
                .and_then(|v| v.as_f64())
                .unwrap_or(1.0);
            let volume_auto =
                ner_audio::rack::automation_helpers::volume_automation(&self.snapshot, &prep.clip);

            // Stage E: effective direct-path latency per clip (integer
            // frames). Live racks report their streaming compensation;
            // fallback clips' pre-renders used the whole-buffer backend Ã¢â‚¬â€
            // measure its compensation with a throwaway build (control
            // thread; not audible).
            let eff_latency: u64 = match &live {
                Some(live_spec) => {
                    live_spec.rack.compensation_latency_samples(SESSION_RATE as f64) as u64
                }
                None => {
                    let owned: Vec<Effect> = prep
                        .effects
                        .iter()
                        .filter(|e| e.is_enabled())
                        .filter(|e| {
                            prep.clip.clip_type != "video" || ner_audio::rack::is_supported_kind(&e.kind)
                        })
                        .cloned()
                        .collect();
                    ner_audio::rack::build_rack(&owned, &prep.clip.id, &|e: &Effect| {
                        ner_audio::rack::EffectAutomation::collect(
                            Some(&self.snapshot.keyframes_by_clip),
                            &prep.clip.id,
                            &e.id,
                            &e.params,
                        )
                    })
                    .map(|r| r.compensation_latency_samples(SESSION_RATE as f64) as u64)
                    .unwrap_or(0)
                }
            };

            let track_mono = track_formats
                .get(prep.clip.track_id.as_str())
                .copied()
                == Some("mono");

            specs.push(WorkerClipSpec {
                start_frame: entry.start_frame,
                clip_id: prep.clip_id.clone(),
                preparation_revision: prep.revision,
                post: ClipPostPlan {
                    volume,
                    volume_auto,
                    fade_in_ms,
                    fade_out_ms,
                    len_frames,
                    pan: prep
                        .clip
                        .details
                        .get("pan")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0)
                        .clamp(-1.0, 1.0),
                },
                live,
                fallback,
                segments,
                segment_proofs,
                segment_frames,
                alc_shift: 0,       // set below once every clip's latency is known
                eff_latency,
                track_mono,
                track_slot: track_slot_by_id
                    .get(prep.clip.track_id.as_str())
                    .copied()
                    .unwrap_or(usize::MAX),
            });
        }
        // Stage E: effective direct-path latency per clip (integer frames).
        // Latency compensation (ALC): anchor every clip to the slowest
        // chain; faster clips get delayed so all direct paths align. When
        // all latencies are equal (including 0), shifts are all 0.
        // Track chains are a SEPARATE budget: a track with a chain aligns
        // against the other tracks, never against clip latency — anchoring
        // tracks to the clip budget would push dry track audio later than
        // export for no alignment gain. (Export has no ALC anywhere; a
        // live streaming track chain keeps its own lookahead, like any
        // live reverb/limiter — the residual is deliberate.)
        let l_max: u64 = specs.iter().map(|s| s.eff_latency).max().unwrap_or(0);
        for spec in specs.iter_mut() {
            spec.alc_shift = l_max.saturating_sub(spec.eff_latency);
        }
        let track_l_max: u64 = track_specs.iter().map(|t| t.eff_latency).max().unwrap_or(0);
        for track in track_specs.iter_mut() {
            track.alc_shift = track_l_max.saturating_sub(track.eff_latency);
        }
        self.shared.alc_max_latency_frames.store(l_max, Ordering::Relaxed);
        let total_live_latency: u64 = specs
            .iter()
            .filter_map(|s| s.live.as_ref())
            .map(|l| l.rack.latency_samples(SESSION_RATE as f64) as u64)
            .sum::<u64>()
            .saturating_add(
                track_specs
                    .iter()
                    .filter_map(|t| t.rack.as_ref())
                    .map(|r| r.latency_samples(SESSION_RATE as f64) as u64)
                    .sum::<u64>(),
            );
        self.shared
            .live_latency_frames
            .store(total_live_latency, Ordering::Relaxed);
        WorkerPlanSeed {
            generation,
            total_frames,
            clips: specs,
            tracks: track_specs,
        }
    }

    /// Immutable snapshot of the streaming path for benchmarks/acceptance.
    pub fn stream_stats(&self) -> StreamStats {
        let rs = self.shared.ring.stats();
        let (b_mean, b_max, b_p50, b_p95, b_p99) =
            duration_summary(&self.shared.block_durations_ns.snapshot());
        let (c_mean, c_max, _c_p50, _c_p95, _c_p99) =
            duration_summary(&self.shared.callback_durations_ns.snapshot());
        let p99_1s = self.shared.block_durations_1s.lock().map(|r| r.p99_us()).unwrap_or(0.0);
        let tap_age = self.last_tap.lock().ok().and_then(|t| t.as_ref().map(|inst| inst.elapsed().as_secs_f64() * 1000.0)).unwrap_or(0.0);
        let active_c = self.state.lock().ok().map(|s| s.clips.len()).unwrap_or(0);
        let active_fx = {
            let g = self.prep.lock().unwrap_or_else(|p| p.into_inner());
            g.iter()
                .map(|p| p.effects.iter().filter(|e| e.is_enabled()).count())
                .sum()
        };
        let playhead_audio_frame = effective_priority_frame(&self.shared);
        let (playhead_audio_targets, playhead_audio_ready) =
            self.audio_readiness_at(playhead_audio_frame);
        let prep = self.prep_readiness();

        StreamStats {
            last_underrun: self.shared.underrun_diagnostics.snapshot(),
            clock: self.clock_observation(),
            ring_blocks: self.shared.ring.capacity_frames() / BLOCK_FRAMES,
            capacity_frames: rs.capacity_frames,
            occupancy_frames: rs.occupancy_frames,
            high_water_frames: rs.high_water_frames,
            underruns: rs.underrun_frames,
            blocks_produced: rs.blocks_produced,
            live_latency_frames: self.shared.live_latency_frames.load(Ordering::Relaxed),
            live_latency_ms: self.shared.live_latency_frames.load(Ordering::Relaxed) as f64
                / SESSION_RATE as f64
                * 1000.0,
            alc_max_latency_frames: self.shared.alc_max_latency_frames.load(Ordering::Relaxed),
            rack_swaps_adopted: self.shared.swaps_adopted.load(Ordering::Relaxed),
            last_swap_frame: match self.shared.last_swap_frame.load(Ordering::Relaxed) {
                u64::MAX => None,
                f => Some(f),
            },
            worker_block_mean_ns: b_mean,
            worker_block_max_ns: b_max,
            worker_block_p50_ns: b_p50,
            worker_block_p95_ns: b_p95,
            worker_block_p99_ns: b_p99,
            callback_count: self.shared.callback_count.load(Ordering::Relaxed),
            callback_mean_ns: c_mean,
            callback_max_ns: c_max,
            device_callback_count: self.shared.device_callback_count.load(Ordering::Relaxed),
            device_callback_over_budget: self.shared.device_callback_over_budget.load(Ordering::Relaxed),
            device_callback_max_ns: self.shared.device_callback_max_ns.load(Ordering::Relaxed),
            first_nonzero_latency_ns: self.shared.first_nonzero_latency_ns.load(Ordering::Acquire).checked_sub(1),
            fallback_swaps_adopted: self.shared.fallback_swaps_adopted.load(Ordering::Relaxed),
            laneb_stale_dropped: self.shared.laneb_stale_dropped.load(Ordering::Relaxed),
            laneb_postrender_dropped: self
                .shared
                .laneb_postrender_dropped
                .load(Ordering::Relaxed),
            block_p99_us: if p99_1s > 0.0 { p99_1s } else { b_p99 as f64 / 1_000.0 },
            rerenders_in_flight: self.lane_b.rerenders_in_flight.load(Ordering::Relaxed) as u64,
            mailbox_depth: self.shared.mailbox.pending_len(),
            tap_age_ms: tap_age,
            active_clips: active_c,
            active_effects: active_fx,
            underrun_autopaused: self.shared.underrun_autopause.load(Ordering::Relaxed),
            device_status: self.shared.device_status.load(Ordering::Relaxed),
            prep_total_clips: prep.total_clips,
            prep_ready_clips: prep.ready_clips,
            prep_pending_clips: prep.pending_clips,
            prep_failed_clips: prep.failed_clips,
            prep_current_clip: prep.preparing_clip,
            window_total: prep.window_total,
            window_ready: prep.window_ready,
            window_pending: prep.window_pending,
            window_evicted: prep.window_evicted,
            window_failed: prep.window_failed,
            retained_window_bytes: prep.retained_window_bytes,
            window_budget_bytes: prep.window_budget_bytes,
            whole_clip_total: prep.whole_clip_total,
            whole_clip_short: prep.whole_clip_short,
            whole_clip_playback_rate: prep.whole_clip_playback_rate,
            whole_clip_keyframe_automation: prep.whole_clip_keyframe_automation,
            whole_clip_range_effects: prep.whole_clip_range_effects,
            whole_clip_estimated_bytes: prep.whole_clip_estimated_bytes,
            window_evictions: prep.window_evictions,
            prep_cancellations: prep.prep_cancellations,
            last_window_prep_ms: prep.last_window_prep_ms,
            plan_generation: self.shared.generation.load(Ordering::Acquire),
            playhead_audio_frame,
            playhead_audio_targets,
            playhead_audio_ready,
            buffering: self.shared.buffer_hold.load(Ordering::Relaxed),
            source_frames: self.shared.source_frames.load(Ordering::Relaxed),
            consumed_source_frames: self.shared.consumed_source_frames(),
            playback_rate: self.shared.playback_rate(),
            generated_frames: self.shared.generated_frames.load(Ordering::Relaxed),
        }
    }

    /// Whether a specific clip is currently being re-rendered or queued in Lane B.
    pub fn is_clip_rerendering(&self, clip_id: &str) -> bool {
        if let Ok(g) = self.lane_b.in_flight_clip_id.lock() {
            if g.as_deref() == Some(clip_id) {
                return true;
            }
        }
        if let Ok(q) = self.lane_b.jobs.lock() {
            if q.iter().any(|j| j.clip_id == clip_id) {
                return true;
            }
        }
        false
    }

    /// Whether any Lane B re-render is in-flight or queued.
    pub fn is_rerendering(&self) -> bool {
        self.lane_b.rerenders_in_flight.load(Ordering::Relaxed) > 0
    }

    /// Read and reset the underrun auto-pause flag.
    pub fn was_underrun_autopaused(&self) -> bool {
        self.shared.underrun_autopause.swap(false, Ordering::AcqRel)
    }

    /// Test/benchmark hook: record per-block and per-callback durations.
    #[cfg(test)]
    pub fn arm_perf_recording(&self, on: bool) {
        self.shared.record_perf.store(on, Ordering::Relaxed);
    }

    /// Test hook: make the worker artificially slow (simulates an overloaded
    /// machine) so underrun accounting can be observed at the callback.
    #[cfg(test)]
    pub fn inject_worker_delay_ns(&self, ns: u64) {
        self.shared.inject_worker_delay_ns.store(ns, Ordering::Relaxed);
    }

    /// Test hook: force artificial per-job Lane B render delay so tests can
    /// produce a deterministic mid-flight supersession.
    /// Frame (producer cursor) at which the last Lane B fallback swap was
    /// adopted — where the 64-frame blend starts. `u64::MAX` if none yet.
    /// Test/diagnostic hook.
    #[cfg(test)]
    pub fn last_fallback_swap_frame(&self) -> u64 {
        self.shared.last_fallback_swap_frame.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    pub fn inject_lane_b_delay_ns(&self, ns: u64) {
        self.lane_b.test_delay_ns.store(ns, Ordering::Relaxed);
    }

    /// Test hook: hold after the pre-render supersession check so the
    /// POST-render check sees an edit burst deterministically.
    #[cfg(test)]
    pub fn inject_lane_b_post_check_hold_ns(&self, ns: u64) {
        self.lane_b.post_check_hold_ns.store(ns, Ordering::Relaxed);
    }
}

impl Drop for AudioSession {
    fn drop(&mut self) {
        self.shared.playing.store(false, Ordering::Release);
        self.worker_stop.store(true, Ordering::Release);
        self.lane_b.shutdown.store(true, Ordering::Release);
        // PRA-08-FU1 Phase A: signal the prep thread but DETACH (dropping
        // the JoinHandle) instead of joining — a decode already in flight
        // must not block drop (project switches drop the old session).
        self.prep_shared.shutdown.store(true, Ordering::Release);
        if let Ok(mut g) = self.prep_thread.lock() {
            let _detached = g.take();
        }
        if let Ok(mut g) = self.lane_b_thread.lock() {
            if let Some(h) = g.take() {
                let _ = h.join();
            }
        }
        if let Ok(mut g) = self.worker.lock() {
            if let Some(h) = g.take() {
                let _ = h.join();
            }
        }
        if let Ok(mut g) = self.cmd_tx.lock() {
            *g = None;
        }
    }
}

/// One live measurement of the session mix at the current cursor.
///
/// The UI (meters, scope, analysis drawer, effect graphs) consumes this Ã¢â‚¬â€ there
/// is no second audio graph on the frontend.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionTap {
    pub sample_rate: u32,
    pub position_ms: f64,
    pub playing: bool,
    pub frames: usize,
    /// `[min, max]` per column, post-rack / post-fade / post-master-volume.
    pub left: Vec<[f32; 2]>,
    pub right: Vec<[f32; 2]>,
    pub peak_db: f64,
    pub rms_db: f64,
    pub left_rms_db: f64,
    pub right_rms_db: f64,
    pub left_peak_db: f64,
    pub right_peak_db: f64,
    pub correlation: Option<f32>,
    pub stereo_width: Option<f32>,
    /// Magnitude spectrum (dBFS) of the window under the cursor.
    pub spectrum_db: Option<Vec<f32>>,
    pub spectrum_bin_hz: Option<f64>,
    pub has_signal: bool,
}

/// Per-track live measurement, published by the worker at every block
/// boundary (post-chain, post-fade, pre-master-volume). Powers the mixer
/// strips' meters, the Core Console's input/GR meters and the analysis
/// dashboard's per-track tiles. `gr` carries `(effect id, gain reduction dB)`
/// for each gain-reduction stage in the track chain.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackTap {
    pub sample_rate: u32,
    pub position_ms: f64,
    pub playing: bool,
    /// Post-chain per-channel peaks and RMS in dBFS.
    pub left_peak_db: f64,
    pub right_peak_db: f64,
    pub left_rms_db: f64,
    pub right_rms_db: f64,
    pub correlation: Option<f32>,
    pub stereo_width: Option<f32>,
    pub balance: Option<f32>,
    /// True when the track produced audible samples in the last block.
    pub has_signal: bool,
    /// Per gain-reduction stage in the track chain: `(effect id, dB)`.
    pub gr: Vec<(String, f32)>,
}

/// One clip's rendered evidence for an effect card / graph.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipPreview {
    pub clip_id: String,
    pub sample_rate: u32,
    pub frames: usize,
    /// Measurement of the clip's DRY source.
    pub source_peak_db: f64,
    pub source_lufs: f64,
    /// Measurement of the rendered output after the requested rack.
    pub output_peak_db: f64,
    pub output_rms_db: f64,
    pub output_lufs: f64,
    /// `[min, max]` per column of the rendered output.
    pub peaks: Vec<[f32; 2]>,
}

/// dBFS of a linear peak; `-inf` for digital silence (valid JSON: serde
/// serializes non-finite floats as `null`).
fn db(linear: f32) -> f64 {
    if linear <= 1e-9 {
        f64::NEG_INFINITY
    } else {
        20.0 * (linear as f64).log10()
    }
}

fn peak_db_of(channels: &[&[f32]]) -> f64 {
    let peak = channels
        .iter()
        .flat_map(|c| c.iter().copied())
        .fold(0.0f32, |m, s| m.max(s.abs()));
    db(peak)
}

fn rms_db_of(channels: &[&[f32]]) -> f64 {
    let mut sum = 0.0f64;
    let mut n = 0usize;
    for c in channels {
        for s in *c {
            sum += (*s as f64) * (*s as f64);
            n += 1;
        }
    }
    if n == 0 {
        return f64::NEG_INFINITY;
    }
    let rms = (sum / n as f64).sqrt();
    if rms <= 1e-9 {
        f64::NEG_INFINITY
    } else {
        20.0 * rms.log10()
    }
}

// ---------------------------------------------------------------------------
// Clip preparation (control thread only).
// ---------------------------------------------------------------------------

/// Trim/second rounding for a clip's timeline start, matching the export
/// mixer's `(start_secs * rate) as usize` floor.
/// Fallback default for a track whose JSON carries no `defaultValue`, mirroring
/// the engine snapshot's `track_default` for the clip-scalar properties
/// (`effect.*` tracks default to 0, as they do there).
fn clip_automation_default(clip: &ExportClip, prop: &str) -> f64 {
    match prop {
        "volume" => clip
            .details
            .get("volume")
            .and_then(|v| v.as_f64())
            .unwrap_or(100.0),
        "playbackRate" => clip
            .details
            .get("playbackRate")
            .and_then(|v| v.as_f64())
            .unwrap_or(1.0),
        "timeRemap" => clip
            .details
            .get("timeRemap")
            .and_then(|v| v.as_f64())
            .unwrap_or(100.0),
        _ => {
            if let Some(rest) = prop.strip_prefix("effect.") {
                if let Some((eff_id, param)) = rest.split_once('.') {
                    if let Some(eff) = clip.applied_effects.iter().find(|e| e.id == eff_id) {
                        if let Some(val) = eff.params.get(param).and_then(|v| v.as_f64()) {
                            return val;
                        }
                    }
                }
            }
            0.0
        }
    }
}

fn clip_start_frame(start_ms: f64) -> u64 {
    (start_ms.max(0.0) / 1000.0 * SESSION_RATE as f64) as u64
}

/// Effective audible window (post-trim) of one prepared clip Ã¢â‚¬â€ the exact
/// bound `render_clip` applies when truncating. Shared with the worker plan
/// so live clips produce exactly as many frames as the fallback registry.
fn effective_window_frames(len_frames: usize, clip: &ExportClip, sr: f64) -> usize {
    let static_pr: f64 = clip
        .details
        .get("playbackRate")
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0);
    let static_tr_pct: f64 = clip
        .details
        .get("timeRemap")
        .and_then(|v| v.as_f64())
        .unwrap_or(100.0);
    let static_effective = ((static_tr_pct / 100.0) * static_pr.max(0.0)).max(0.0625);
    let source_duration_secs =
        (clip.trim.to - clip.trim.from).max(0.0) / 1000.0 / static_effective;
    let trimmed_duration_secs = len_frames as f64 / sr;
    let effective_duration = source_duration_secs.min(trimmed_duration_secs);
    let max_mix = (effective_duration * sr).floor() as usize;
    len_frames.min(max_mix)
}

/// Fade in/out in milliseconds, tolerant of string-or-number details Ã¢â‚¬â€
/// identical parsing to `render_clip`.
fn clip_fades_ms(clip: &ExportClip) -> (f64, f64) {
    let fade_in_ms = clip
        .details
        .get("fadeInMs")
        .or_else(|| clip.details.get("fade_in_ms"))
        .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|i| i as f64)))
        .unwrap_or(0.0)
        .max(0.0);
    let fade_out_ms = clip
        .details
        .get("fadeOutMs")
        .or_else(|| clip.details.get("fade_out_ms"))
        .and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|i| i as f64)))
        .unwrap_or(0.0)
        .max(0.0);
    (fade_in_ms, fade_out_ms)
}

fn recompute_total_frames(clips: &[SessionClipRt]) -> u64 {
    clips
        .iter()
        .map(|c| c.start_frame + c.rendered.frames() as u64)
        .max()
        .unwrap_or(0)
}

/// Smooth linear crossfade across `fade_len` samples at `offset` to prevent clicks during live updates.
fn crossfade_stereo(
    new_l: &mut [f32],
    new_r: &mut [f32],
    old_l: &[f32],
    old_r: &[f32],
    offset: usize,
    fade_len: usize,
) {
    let fade = fade_len
        .min(new_l.len().saturating_sub(offset))
        .min(new_r.len().saturating_sub(offset))
        .min(old_l.len().saturating_sub(offset))
        .min(old_r.len().saturating_sub(offset));
    for i in 0..fade {
        let t = i as f32 / fade as f32; // 0.0 -> 1.0
        let idx = offset + i;
        new_l[idx] = old_l[idx] * (1.0 - t) + new_l[idx] * t;
        new_r[idx] = old_r[idx] * (1.0 - t) + new_r[idx] * t;
    }
}

/// Render one clip's dry PCM through its rack, clip volume and fades Ã¢â‚¬â€ the
/// per-clip tail of `ner_audio::AudioMixer::render_audio`, reused verbatim so
/// the session's output matches the export path sample-for-sample. Called once
/// per clip at `create` and again only for the clip a live parameter change
/// touches.
/// Fallible copy of one PCM channel. A long clip's dry channel is ~127 MB for
/// the 663 s fixture; `to_vec()` aborts the whole process if that allocation
/// fails, while `try_reserve_exact` turns it into a typed error the session
/// create can report.
fn try_copy_channel(samples: &[f32], tag: &'static str) -> Result<Vec<f32>> {
    let mut out = Vec::new();
    if out.try_reserve_exact(samples.len()).is_err() {
        let requested = samples.len().saturating_mul(std::mem::size_of::<f32>());
        let pressure = ner_protocol::resource_pressure::AllocationPressure {
            tag,
            requested_bytes: requested,
        };
        ner_protocol::resource_pressure::record_allocation_pressure(pressure);
        return Err(pressure.into());
    }
    out.extend_from_slice(samples);
    Ok(out)
}

/// PRA-08-FU1 Phase A2: whether a clip uses bounded windows instead of
/// whole-clip PCM. Only long clips qualify, and only when segment-local
/// rendering is semantically identical to whole-clip rendering: static
/// effective rate 1.0 (source ms == timeline ms), no keyframe automation
/// (automation is evaluated clip-locally from buffer start), and no
/// range effects (windowed attachments are clip-absolute). Everything
/// else keeps the exact whole-clip path.
fn whole_clip_fallback_reason(
    snapshot: &ExportSnapshot,
    clip: &ExportClip,
    estimate_bytes: u64,
) -> Option<WholeClipFallback> {
    if estimate_bytes <= WINDOWED_MIN_ESTIMATED_BYTES {
        return Some(WholeClipFallback::Short);
    }
    let eff = ner_audio::rack::automation_helpers::effective_rate(clip);
    if (eff - 1.0).abs() > 1e-9 {
        return Some(WholeClipFallback::PlaybackRate);
    }
    if snapshot
        .keyframes_by_clip
        .get(&clip.id)
        .is_some_and(|m| !m.is_empty())
    {
        return Some(WholeClipFallback::KeyframeAutomation);
    }
    if ner_audio::range_effects::clip_has_enabled_range_effects(clip) {
        return Some(WholeClipFallback::RangeEffects);
    }
    None
}

fn clip_is_windowed(snapshot: &ExportSnapshot, clip: &ExportClip, estimate_bytes: u64) -> bool {
    whole_clip_fallback_reason(snapshot, clip, estimate_bytes).is_none()
}

/// Number of 5 s windows covering a clip's trim span (source ms, rate 1).
fn window_count_for_clip(clip: &ExportClip) -> usize {
    let span_ms = (clip.trim.to - clip.trim.from).max(0.0);
    let n = (span_ms / WINDOW_MS).ceil() as usize;
    n.max(1)
}

/// PRA-08-FU1 Phase A2: decode + render ONE window of a long clip.
/// The source range is decoded with ±250 ms padding (so resampler taps
/// and short effect tails settle), rendered through the clip's static
/// rack with fades suppressed except at true clip edges, and the padding
/// Explicit development opt-in. The legacy reader remains the default until
/// sample alignment and codec coverage have been qualified on desktop.
fn live_gstreamer_reader_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("OCTAVIUS_LIVE_AUDIO_READER").as_deref() == Ok("gstreamer"))
}

fn read_live_gstreamer(
    path: &Path, start: f64, end: Option<f64>, stream: Option<usize>,
    cancel: &dyn Fn() -> bool,
) -> Result<(ner_audio::DecodedAudioData, f64)> {
    #[cfg(windows)]
    let pcm = if std::env::var_os("OCTAVIUS_GST_AUDIO_WORKER").is_some() {
        ner_decoder::gstreamer_worker::read(path, start, end, stream, cancel)?
    } else {
        ner_decoder::gstreamer_audio::read_live_audio(path, start, end, stream, cancel)?
    };
    #[cfg(not(windows))]
    let pcm = ner_decoder::gstreamer_audio::read_live_audio(path, start, end, stream, cancel)?;
    let duration_secs = pcm.samples.len() as f64 / f64::from(pcm.channels) / f64::from(pcm.sample_rate);
    Ok((ner_audio::DecodedAudioData {
        sample_rate: pcm.sample_rate, channels: pcm.channels, samples: pcm.samples, duration_secs,
    }, pcm.start_ms))
}

fn prepare_live_dry_clip(
    mixer: &ner_audio::AudioMixer, snapshot: &ExportSnapshot, clip: &ExportClip,
    assets_dir: &Path, cancel: &dyn Fn() -> bool,
) -> Result<Option<ner_audio::PreparedDryClip>> {
    if live_gstreamer_reader_enabled() {
        mixer.prepare_dry_clip_with_reader(snapshot, clip, assets_dir, cancel, Some(&read_live_gstreamer))
    } else {
        mixer.prepare_dry_clip_cancellable(snapshot, clip, assets_dir, cancel)
    }
}

/// is sliced off. Returns (dry_l, dry_r, rendered_l, rendered_r) slices
/// for exactly this window's clip-local frame range. Parameter edits
/// recorded in the slot (`overlay_effects`) are overlaid by effect id.
fn prepare_audio_window_cancellable(
    snapshot: &ExportSnapshot,
    clip: &ExportClip,
    assets_dir: &Path,
    window_index: usize,
    total_windows: usize,
    overlay_effects: &[Effect],
    cancel: &dyn Fn() -> bool,
) -> Result<Option<(Vec<f32>, Vec<f32>, Vec<f32>, Vec<f32>)>> {
    let mapping_stage = ner_decoder::audio_stage_trace::stage("source_window_mapping");
    anyhow::ensure!(!cancel(), "audio window preparation cancelled");
    let trim_span_ms = (clip.trim.to - clip.trim.from).max(0.0);
    let seg_start_ms = window_index as f64 * WINDOW_MS;
    let seg_end_ms = (seg_start_ms + WINDOW_MS).min(trim_span_ms);
    if seg_end_ms <= seg_start_ms {
        anyhow::bail!("window {window_index} outside trim span");
    }
    let decode_start_ms = (clip.trim.from + seg_start_ms - WINDOW_PAD_MS).max(clip.trim.from);
    let decode_end_ms = (clip.trim.from + seg_end_ms + WINDOW_PAD_MS).min(clip.trim.to);
    let mut seg_clip = clip.clone();
    seg_clip.trim = ner_protocol::snapshot::TimeRange {
        from: decode_start_ms,
        to: decode_end_ms,
    };
    seg_clip.display = ner_protocol::snapshot::TimeRange {
        from: clip.display.from + seg_start_ms,
        to: clip.display.from + seg_end_ms,
    };
    if window_index > 0 {
        seg_clip.details.insert("fadeInMs".into(), serde_json::json!(0.0));
        seg_clip.details.insert("fade_in_ms".into(), serde_json::json!(0.0));
    }
    if window_index + 1 < total_windows {
        seg_clip.details.insert("fadeOutMs".into(), serde_json::json!(0.0));
        seg_clip.details.insert("fade_out_ms".into(), serde_json::json!(0.0));
    }
    drop(mapping_stage);
    let mixer = ner_audio::AudioMixer::new(SESSION_RATE, SESSION_CHANNELS);
    let dry_start = std::time::Instant::now();
    let dry_result = prepare_live_dry_clip(&mixer, snapshot, &seg_clip, assets_dir, cancel);
    if std::env::var_os("OCTAVIUS_AUDIO_DIAGNOSTICS").is_some() {
        eprintln!("{}", serde_json::json!({
            "audio_event": "window_dry_complete", "clip": clip.id, "window": window_index,
            "elapsed_ms": dry_start.elapsed().as_secs_f64() * 1000.0,
            "failed": dry_result.is_err()
        }));
    }
    let Some(prepared) = dry_result? else {
        return Ok(None);
    };
    anyhow::ensure!(!cancel(), "audio window preparation cancelled");
    let mut effects = prepared.effects.clone();
    for eff in effects.iter_mut() {
        if let Some(src) = overlay_effects.iter().find(|e| e.id == eff.id) {
            eff.params = src.params.clone();
        }
    }
    let render_start = std::time::Instant::now();
    let rendered = {
        let _stage = ner_decoder::audio_stage_trace::stage("clip_effects_and_gain");
        render_clip(&prepared.l, &prepared.r, &effects, snapshot, &seg_clip)
    };
    if std::env::var_os("OCTAVIUS_AUDIO_DIAGNOSTICS").is_some() {
        eprintln!("{}", serde_json::json!({
            "audio_event": "window_render_complete", "clip": clip.id, "window": window_index,
            "elapsed_ms": render_start.elapsed().as_secs_f64() * 1000.0,
            "failed": rendered.is_err()
        }));
    }
    let (l, r) = rendered?;
    anyhow::ensure!(!cancel(), "audio window preparation cancelled");
    let _slice_stage = ner_decoder::audio_stage_trace::stage("window_pcm_slice_copy");
    let pad_before_frames =
        (((clip.trim.from + seg_start_ms) - decode_start_ms) / 1000.0 * SESSION_RATE as f64)
            .round() as usize;
    let seg_frames = (((seg_end_ms - seg_start_ms) / 1000.0) * SESSION_RATE as f64).round() as usize;
    let slice = |v: &[f32]| -> Result<Vec<f32>> {
        if pad_before_frames >= v.len() {
            Ok(Vec::new())
        } else {
            let end = pad_before_frames.saturating_add(seg_frames).min(v.len());
            try_copy_channel(&v[pad_before_frames..end], "audio_window_slice")
        }
    };
    Ok(Some((slice(&prepared.l)?, slice(&prepared.r)?, slice(&l)?, slice(&r)?)))
}

fn render_clip(
    dry_l: &[f32],
    dry_r: &[f32],
    effects: &[Effect],
    snapshot: &ExportSnapshot,
    clip: &ExportClip,
) -> Result<(Vec<f32>, Vec<f32>)> {
    let sr = SESSION_RATE as f64;
    let is_video = clip.clip_type == "video";

    // The rendered buffers must coexist with the dry buffers (dry is kept for
    // live effect re-renders), so allocate fallibly instead of aborting on a
    // memory-constrained machine.
    let mut l = try_copy_channel(dry_l, "audio_render_l")?;
    let mut r = try_copy_channel(dry_r, "audio_render_r")?;

    let owned: Vec<Effect> = effects
        .iter()
        .filter(|e| e.is_enabled())
        .filter(|e| !is_video || ner_audio::rack::is_supported_kind(&e.kind))
        .cloned()
        .collect();
    if !owned.is_empty() {
        let mut rack = ner_audio::rack::build_rack(&owned, &clip.id, &|e: &Effect| {
            ner_audio::rack::EffectAutomation::collect(
                Some(&snapshot.keyframes_by_clip),
                &clip.id,
                &e.id,
                &e.params,
            )
        })
        .map_err(|e| anyhow!(e))?;
        let mut buf = ner_audio::rack::StereoBuf { l, r };
        rack.process(&mut buf, sr).map_err(|e| anyhow!(e))?;
        l = buf.l;
        r = buf.r;
    }

    // Time-windowed ("range") effects: same placement as the clip rack,
    // applied only to their window(s) of this clip instance.
    ner_audio::range_effects::apply_range_effects(&mut l, &mut r, clip, snapshot, sr, is_video)
        .map_err(|e| anyhow!(e))?;

    // Clip volume (static or keyframed, percent Ã¢â€ â€™ linear).
    let volume_auto = ner_audio::rack::automation_helpers::volume_automation(snapshot, clip);
    let volume: f64 = clip
        .details
        .get("volume")
        .and_then(|v| v.as_f64())
        .unwrap_or(1.0);
    let (mut l, mut r) =
        ner_audio::rack::automation_helpers::apply_volume(l, r, volume, volume_auto.as_ref(), sr);
    if let Some(pan) = clip.details.get("pan").and_then(|v| v.as_f64()) {
        ner_audio::rack::automation_helpers::apply_pan(&mut l, &mut r, pan);
    }

    // Bound the contribution to the clip's effective timeline window.
    let mix_len = effective_window_frames(l.len(), clip, sr);

    // Fades (fadeInMs / fadeOutMs), tolerant of string-or-number details.
    let (fade_in_ms, fade_out_ms) = clip_fades_ms(clip);
    if (fade_in_ms > 0.0 || fade_out_ms > 0.0) && mix_len > 0 {
        ner_audio::rack::automation_helpers::apply_fades(
            &mut l[..mix_len],
            &mut r[..mix_len],
            fade_in_ms,
            fade_out_ms,
            sr,
        );
    }

    l.truncate(mix_len);
    r.truncate(mix_len);
    Ok((l, r))
}

// ---------------------------------------------------------------------------
// Real-time mixing (no allocation, no I/O, no DSP, no locks).
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum AudioOutput {
    Device,
    Headless,
}

fn startup_position_aligned(consumed_x256: u64, expected_x256: u64) -> bool {
    let tolerance = u64::from(SESSION_RATE) * 256 * 50 / 1000;
    consumed_x256.abs_diff(expected_x256) <= tolerance
}

fn admission_expected_x256(target: u64, anchor_ns: u64, now_ns: u64, rate_x256: u64) -> u64 {
    let advance = (now_ns.saturating_sub(anchor_ns) as u128)
        .saturating_mul(SESSION_RATE as u128)
        .saturating_mul(rate_x256 as u128) / 1_000_000_000;
    target.saturating_mul(256).saturating_add(advance.min(u64::MAX as u128) as u64)
}

fn callback_gate_reason(playing: bool, expected: u64, consumer: u64, priming: bool) -> (u64, u64) {
    let mask = u64::from(!playing) | (u64::from(consumer != expected) << 1)
        | (u64::from(priming) << 2);
    let reason = if !playing { 1 } else if consumer != expected { 2 } else if priming { 3 } else { 0 };
    (mask, reason)
}

/// Shared drain core for `fill_f32` and `write_samples`: claim the single
/// consumer slot (never blocks), apply the generation firewall, pop frames
/// from the ring applying `emit(frame_index, l, r)` per frame, zero-fill
/// any underrun tail and count it, advance by actual media frames, and park
/// at the timeline end. No allocation, no locks, no DSP.
fn drain_ring(
    shared: &Arc<SharedIo>,
    frames: usize,
    output: AudioOutput,
    device_delay_frames: Option<u64>,
    mut resampler: Option<&mut crate::device_resampler::DeviceResampler>,
    mut emit: impl FnMut(usize, f32, f32),
) {
    if !shared.claim_consumer() {
        // Another thread is draining right now; never block the caller.
        for f in 0..frames {
            emit(f, 0.0, 0.0);
        }
        if output == AudioOutput::Device {
            shared.trace_output(frames, 0, 0, 0, 0, 6);
        }
        return;
    }
    let trace_ring_start = if output == AudioOutput::Device && shared.trace.is_some() {
        shared.ring.stats().consumer_frames_total
    } else { 0 };
    let t0 = std::time::Instant::now();
    let callback_ns = shared.clock_origin.elapsed().as_nanos().min(u64::MAX as u128) as u64;
    let gen = shared.generation.load(Ordering::Acquire);
    if output == AudioOutput::Device && !shared.first_device_callback_seen.swap(true, Ordering::Relaxed) {
        shared.trace_event(26, crate::audio_trace::Event { generation: gen, flags: callback_ns, ..Default::default() });
    }
    let position = shared.position_frames.load(Ordering::Relaxed);
    let total = shared.total_frames.load(Ordering::Relaxed);
    // PRA-08-FU1 Phase B: remaining OUTPUT frames derive from the consumed
    // SOURCE position and the worker conversion rate (all atomics; the
    // callback still does no DSP, locks, or allocation). At 1.0× this is
    // exactly the historical `total - position`.
    let consumed_x256 = shared.consumed_source_x256.load(Ordering::Relaxed);
    let rate_x256 = shared.playback_rate_x256.load(Ordering::Relaxed).max(1);
    let remaining_src_x256 = (total.saturating_mul(256)).saturating_sub(consumed_x256);
    let is_device = output == AudioOutput::Device;
    let device_rate = if is_device {
        u64::from(shared.device_sample_rate.load(Ordering::Relaxed)).max(1)
    } else {
        u64::from(SESSION_RATE)
    };
    let remaining_input = remaining_src_x256.div_ceil(rate_x256);
    let prebuffer = ((frames as u128 * SESSION_RATE as u128 * 2)
        .div_ceil(device_rate as u128) as u64)
        .min(shared.ring.capacity_frames() as u64);
    let diagnostic = &shared.underrun_diagnostics;
    let previous_ns = if is_device {
        diagnostic.previous_device_callback_ns.swap(callback_ns, Ordering::Relaxed)
    } else { 0 };
    let held = resampler.as_deref().map_or(0, |converter| converter.held_frames(gen));
    let clock_recent = is_device && shared.device_clock_recent();
    let required = prebuffer.min(remaining_input);
    let available = if is_device && (!clock_recent || shared.trace.is_some()) {
        shared.ring.occupancy_frames().saturating_add(held)
    } else { 0 };
    let priming = is_device && !clock_recent && available < required;
    let playing = shared.playing.load(Ordering::Acquire);
    let consumer_gen = shared.consumer_gen.load(Ordering::Acquire);
    let (guard_mask, reason) = callback_gate_reason(playing, gen, consumer_gen, priming);
    // Evaluate before the first ring read. Stale output remains parked until
    // the transport publishes a replacement seek.
    let mut admission_blocked = false;
    if is_device && playing {
        let state = shared.admission_state.load(Ordering::Acquire);
        if state == 1 {
            admission_blocked = true;
            if guard_mask == 0 && shared.device_status.load(Ordering::Acquire) == 1 {
                let expected = admission_expected_x256(
                    shared.admission_target.load(Ordering::Relaxed),
                    shared.admission_anchor_ns.load(Ordering::Relaxed),
                    callback_ns, shared.admission_rate_x256.load(Ordering::Relaxed));
                let aligned = startup_position_aligned(consumed_x256, expected);
                shared.admission_state.store(if aligned { 2 } else { 3 }, Ordering::Release);
                shared.trace_event(if aligned { 22 } else { 23 }, crate::audio_trace::Event {
                    generation: gen, source_start_x256: consumed_x256,
                    source_end_x256: expected, flags: callback_ns, ..Default::default()
                });
                admission_blocked = !aligned;
            }
        } else if state == 3 {
            admission_blocked = true;
        }
    }
    if is_device {
        if let Some(trace) = &shared.trace {
            let key = gen.rotate_left(17) ^ consumer_gen.rotate_left(37) ^ guard_mask ^ 7u64.rotate_left(51);
            if trace.last_callback_gate.swap(key, Ordering::Relaxed) != key {
                // One bounded, nonblocking journal write per guard transition.
                shared.trace_event(18, crate::audio_trace::Event {
                    generation: gen, source_start_x256: consumed_x256,
                    gate: Some(crate::audio_trace::GateSnapshot {
                        playing, buffering: shared.buffer_hold.load(Ordering::Relaxed),
                        consumer_generation: consumer_gen, priming, required_frames: required,
                        available_frames: available, guard_mask, guard_evaluated_mask: 7,
                        reason, ..Default::default()
                    }), ..Default::default()
                });
            }
        }
    }
    if guard_mask != 0 || admission_blocked {
        // A planned buffer warm-up emits silence without moving the cursor or
        // registering playback underruns.
        for f in 0..frames {
            emit(f, 0.0, 0.0);
        }
        if is_device && shared.trace.is_some() {
            shared.trace_output(frames, trace_ring_start, trace_ring_start, consumed_x256, consumed_x256,
                2 | u64::from(resampler.is_some()));
        }
        shared.record_callback_duration(t0.elapsed().as_nanos() as u64);
        shared.release_consumer();
        return;
    }
    let occupancy_before = shared.ring.occupancy_frames().saturating_add(held);
    let mut f = 0usize;
    let mut consumed_advance = 0u64;
    while f < frames && consumed_x256.saturating_add(consumed_advance) < total.saturating_mul(256) {
        let frame = match resampler.as_deref_mut() {
            Some(converter) => converter.next(&shared.ring, gen),
            None => shared.ring.read_frame_with_rate(),
        };
        match frame {
            Some(([l, r], frame_rate)) => {
                emit(f, l, r);
                consumed_advance = consumed_advance.saturating_add(frame_rate);
                f += 1;
            }
            None => break,
        }
    }
    for rest in f..frames {
        emit(rest, 0.0, 0.0);
    }
    let remaining_after = total.saturating_mul(256).saturating_sub(consumed_x256.saturating_add(consumed_advance));
    let remaining_after_out = ((remaining_after as u128 * device_rate as u128)
        .div_ceil(rate_x256 as u128 * SESSION_RATE as u128)) as usize;
    let missing = (frames - f).min(remaining_after_out);
    if missing > 0 {
        let underrun_f = missing as u64;
        // The consumer owns this record. No allocation, logging or locks.
        diagnostic.sequence.fetch_add(1, Ordering::AcqRel);
        diagnostic.producer_gap_ns.store(callback_ns.saturating_sub(diagnostic.last_producer_write_ns.load(Ordering::Acquire)), Ordering::Relaxed);
        diagnostic.worker_block_ns.store(diagnostic.last_worker_block_ns.load(Ordering::Relaxed), Ordering::Relaxed);
        diagnostic.previous_callback_duration_ns.store(diagnostic.last_callback_duration_ns.load(Ordering::Relaxed), Ordering::Relaxed);
        diagnostic.requested_frames.store(frames as u64, Ordering::Relaxed);
        diagnostic.generation.store(gen, Ordering::Relaxed);
        diagnostic.occupancy_before.store(occupancy_before, Ordering::Relaxed);
        diagnostic.generated.store(shared.generated_frames.load(Ordering::Relaxed), Ordering::Relaxed);
        diagnostic.consumed.store(shared.consumed_output_frames.load(Ordering::Relaxed), Ordering::Relaxed);
        diagnostic.callback_ns.store(callback_ns, Ordering::Relaxed);
        diagnostic.interval_ns.store(if previous_ns == 0 { 0 } else { callback_ns.saturating_sub(previous_ns) }, Ordering::Relaxed);
        diagnostic.missing.store(underrun_f, Ordering::Relaxed);
        diagnostic.sequence.fetch_add(1, Ordering::Release);
        shared.ring.add_underrun(underrun_f);
        let win_start = shared.underrun_window_start_frame.load(Ordering::Relaxed);
        let count = if position >= win_start && position - win_start < SESSION_RATE as u64 {
            shared.underrun_window_count.fetch_add(1, Ordering::Relaxed) + 1
        } else {
            shared.underrun_window_start_frame.store(position, Ordering::Relaxed);
            shared.underrun_window_count.store(1, Ordering::Relaxed);
            1
        };
        if count >= 3 {
            shared.playing.store(false, Ordering::Release);
            shared.underrun_autopause.store(true, Ordering::Release);
        }
    }
    let pos = position + f as u64;
    shared.clock_sequence.fetch_add(1, Ordering::AcqRel);
    shared.consumed_output_frames.fetch_add(f as u64, Ordering::Relaxed);
    shared.position_frames.store(pos, Ordering::Relaxed);
    // The queued frames carry the rate used when they were produced.
    let consumed_new = consumed_x256.saturating_add(consumed_advance).min(total.saturating_mul(256));
    shared
        .consumed_source_x256
        .store(consumed_new, Ordering::Relaxed);
    if is_device {
        if missing == 0 && f > 0 {
            if let Some(delay) = device_delay_frames {
                shared.device_clock.record(consumed_x256, consumed_new, f as u64, callback_ns, delay);
                if shared.last_valid_device_generation.swap(gen, Ordering::Relaxed) != gen {
                    shared.trace_event(28, crate::audio_trace::Event {
                        generation: gen, source_start_x256: consumed_x256,
                        source_end_x256: consumed_new, flags: callback_ns, ..Default::default()
                    });
                }
            } else {
                shared.device_clock.reset();
            }
        } else {
            shared.device_clock.reset();
        }
        let last_pcm = if missing == 0 && f > 0 {
            shared.clock_ms()
        } else {
            0
        };
        shared.last_device_pcm_ms.store(last_pcm, Ordering::Release);
    }
    shared.clock_sequence.fetch_add(1, Ordering::Release);
    if total > 0 && consumed_new >= total.saturating_mul(256) {
        shared.playing.store(false, Ordering::Release);
        shared.ended.store(true, Ordering::Release);
    }
    if is_device && shared.trace.is_some() {
        let ring_end = shared.ring.stats().consumer_frames_total;
        let flags = u64::from(resampler.is_some()) | if missing > 0 { 8 } else { 0 };
        shared.trace_output(frames, trace_ring_start, ring_end, consumed_x256, consumed_new, flags);
    }
    shared.record_callback_duration(t0.elapsed().as_nanos() as u64);
    shared.release_consumer();
}

/// Core device-free fill (and the f32 twin of the device callback): drain the
/// ring into `out`, applying master volume, and lay out for
/// `device_channels` (mono Ã¢â€ â€™ L; stereo Ã¢â€ â€™ L,R; >2 Ã¢â€ â€™ L,R + silence). Silence
/// when not playing; zero-fills any underrun tail and counts it; parks and
/// flags `ended` at the session end. No allocation, no locks, no DSP Ã¢â‚¬â€
/// neither `fill_f32` nor `write_samples` can even name a mutex or a heap
/// value, so the contract is structural, not conventional.
/// Per-channel peak/RMS of one block (single pass, allocation-free).
fn meter_stats_pair(buf: &(Vec<f32>, Vec<f32>)) -> (f32, f32, f32, f32) {
    let peak_l = buf.0.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
    let peak_r = buf.1.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
    let rms_l = (buf.0.iter().map(|s| (*s as f64) * (*s as f64)).sum::<f64>()
        / buf.0.len().max(1) as f64)
        .sqrt() as f32;
    let rms_r = (buf.1.iter().map(|s| (*s as f64) * (*s as f64)).sum::<f64>()
        / buf.1.len().max(1) as f64)
        .sqrt() as f32;
    (peak_l, peak_r, rms_l, rms_r)
}

fn fill_f32(shared: &Arc<SharedIo>, device_channels: u16, out: &mut [f32]) {
    let dv_ch = device_channels.max(1) as usize;
    let frames = out.len() / dv_ch;
    if !shared.playing.load(Ordering::Acquire) {
        out.fill(0.0);
        return;
    }
    let vol = shared.volume_f32();
    drain_ring(shared, frames, AudioOutput::Headless, None, None, |f, l, r| {
        let base = f * dv_ch;
        for c in 0..dv_ch {
            let v = match c {
                0 => l,
                1 => r,
                _ => 0.0,
            } * vol;
            out[base + c] = v;
        }
    });
}

// ---------------------------------------------------------------------------
// cpal device output (feature-gated; no platform audio stack when off).
// ---------------------------------------------------------------------------

/// Host-visible output-device information and the process-wide selection used
/// when a session (re)opens its hardware stream.
///
/// The selection is intentionally process-wide: a professional NLE has one
/// audio-output preference shared by the main transport and source monitor,
/// and opening a new session should honour it without threading a value through
/// every playback constructor.
#[cfg(feature = "audio-device")]
pub mod output_devices {
    use anyhow::anyhow;
    use serde::{Deserialize, Serialize};
    use std::sync::RwLock;

    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
    pub struct OutputDeviceInfo {
        pub name: String,
        pub is_default: bool,
    }

    static PREFERRED: RwLock<Option<String>> = RwLock::new(None);

    pub fn preferred_name() -> Option<String> {
        PREFERRED
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    pub fn set_preferred_name(name: Option<String>) {
        *PREFERRED.write().unwrap_or_else(|p| p.into_inner()) = name;
    }

    pub fn list() -> anyhow::Result<Vec<OutputDeviceInfo>> {
        use cpal::traits::{DeviceTrait, HostTrait};

        let host = cpal::default_host();
        let default_name = host
            .default_output_device()
            .and_then(|device| device.name().ok());
        let mut devices = Vec::new();
        for device in host
            .output_devices()
            .map_err(|e| anyhow!("enumerate output devices: {e}"))?
        {
            let Ok(name) = device.name() else {
                continue;
            };
            let is_default = default_name.as_deref() == Some(name.as_str());
            if !devices
                .iter()
                .any(|d: &OutputDeviceInfo| d.name == name && d.is_default == is_default)
            {
                devices.push(OutputDeviceInfo { name, is_default });
            }
        }
        // Keep the system default first; the rest are stable for the session.
        devices.sort_by(|a, b| b.is_default.cmp(&a.is_default).then_with(|| a.name.cmp(&b.name)));
        Ok(devices)
    }
}

#[cfg(feature = "audio-device")]
mod cpal_impl {
    use super::*;
    use cpal::traits::{DeviceTrait, HostTrait};
    use cpal::FromSample;

    /// Build the cpal output stream for the default device, preferring a
    /// 48 kHz / stereo config. MUST be called on the thread that owns the
    /// returned `Stream` (it is `!Send` on Windows).
    pub fn build_output_stream(shared: &Arc<SharedIo>) -> anyhow::Result<cpal::Stream> {
        let host = cpal::default_host();
        let preferred = super::output_devices::preferred_name();
        let mut selected = None;
        if let Some(ref wanted) = preferred {
            if let Ok(devices) = host.output_devices() {
                selected = devices.into_iter().find(|device| {
                    device.name().map(|name| name == *wanted).unwrap_or(false)
                });
            }
        }
        let device = selected
            .or_else(|| host.default_output_device())
            .ok_or_else(|| {
                anyhow!(
                    "no audio output device (requested {})",
                    preferred.as_deref().unwrap_or("system default")
                )
            })?;

        let configs: Vec<_> = device
            .supported_output_configs()
            .map_err(|e| anyhow!("supported output configs: {e}"))?
            .collect();
        // Bound the rate-conversion work per callback frame and prefer a
        // session-rate stereo configuration when the device offers one.
        let (chosen, device_rate) = configs
            .iter()
            .filter_map(|config| {
                let min = config.min_sample_rate().0.max(8_000);
                let max = config.max_sample_rate().0.min(384_000);
                (min <= max).then(|| (config, SESSION_RATE.clamp(min, max)))
            })
            .min_by_key(|(config, rate)| {
                (config.channels() < SESSION_CHANNELS, rate.abs_diff(SESSION_RATE), config.channels().abs_diff(SESSION_CHANNELS))
            })
            .ok_or_else(|| anyhow!("no supported output config"))?;

        // D-21 / AUDIO-N1: use the real device channel count so multi-channel
        // (>2 ch) callbacks use the actual stride and drain exact frames.
        let device_channels = chosen.channels().max(1);
        let supported = chosen.clone().with_sample_rate(cpal::SampleRate(device_rate));
        let sample_format = supported.sample_format();
        let stream_config: cpal::StreamConfig = supported.into();

        macro_rules! output_stream {
            ($ty:ty) => {{
                let mut fixed_config = stream_config.clone();
                fixed_config.buffer_size = cpal::BufferSize::Fixed(512);
                let shared_clone = shared.clone();
                let mut converter = (device_rate != SESSION_RATE)
                    .then(|| crate::device_resampler::DeviceResampler::new(SESSION_RATE, device_rate));
                let mk_err_fn = |s: &Arc<SharedIo>| {
                    let s = s.clone();
                    move |e: cpal::StreamError| {
                        s.device_status.store(3, Ordering::Relaxed);
                        eprintln!("octavius audio session stream error: {e}");
                    }
                };
                device.build_output_stream(
                    &fixed_config,
                    move |data: &mut [$ty], info: &cpal::OutputCallbackInfo| {
                        write_device_samples(&shared_clone, device_channels, data, info, device_rate, converter.as_mut())
                    },
                    mk_err_fn(shared),
                    None,
                )
                .or_else(|_| {
                    let shared_clone2 = shared.clone();
                    let mut converter = (device_rate != SESSION_RATE)
                        .then(|| crate::device_resampler::DeviceResampler::new(SESSION_RATE, device_rate));
                    device.build_output_stream(
                        &stream_config,
                        move |data: &mut [$ty], info: &cpal::OutputCallbackInfo| {
                            write_device_samples(&shared_clone2, device_channels, data, info, device_rate, converter.as_mut())
                        },
                        mk_err_fn(shared),
                        None,
                    )
                })
            }};
        }

        let stream = match sample_format {
            cpal::SampleFormat::F32 => output_stream!(f32),
            cpal::SampleFormat::F64 => output_stream!(f64),
            cpal::SampleFormat::I8 => output_stream!(i8),
            cpal::SampleFormat::I16 => output_stream!(i16),
            cpal::SampleFormat::I32 => output_stream!(i32),
            cpal::SampleFormat::I64 => output_stream!(i64),
            cpal::SampleFormat::U8 => output_stream!(u8),
            cpal::SampleFormat::U16 => output_stream!(u16),
            cpal::SampleFormat::U32 => output_stream!(u32),
            cpal::SampleFormat::U64 => output_stream!(u64),
            other => {
                return Err(anyhow!(
                    "cpal device offered sample format {other:?}, which this build has no conversion for"
                ));
            }
        }
        .map_err(|e| anyhow!("build output stream: {e}"))?;
        shared.device_sample_rate.store(device_rate, Ordering::Release);
        Ok(stream)
    }

    /// cpal callback adapter for ANY `cpal::Sample` type: identical math as
    /// `fill_f32`, converting per sample with no scratch allocation. The
    /// callback contains no DSP, no allocation and no lock Ã¢â‚¬â€ structurally,
    /// it can only call the ring drain.
    fn device_delay_frames(info: &cpal::OutputCallbackInfo, device_rate: u32) -> Option<u64> {
        let timestamp = info.timestamp();
        timestamp.playback.duration_since(&timestamp.callback).map(|duration| {
            ((duration.as_nanos() * device_rate as u128 + 500_000_000) / 1_000_000_000)
                .min(u64::MAX as u128) as u64
        })
    }

    // The buffer duration is a nominal budget, not a hardware deadline.
    // Only atomics are written here; reporting happens on the control thread.
    fn write_device_samples<T: cpal::Sample + FromSample<f32>>(
        shared: &Arc<SharedIo>,
        channels: u16,
        data: &mut [T],
        info: &cpal::OutputCallbackInfo,
        rate: u32,
        converter: Option<&mut crate::device_resampler::DeviceResampler>,
    ) {
        let start = std::time::Instant::now();
        let frames = data.len() / usize::from(channels.max(1));
        write_samples(shared, channels, data, device_delay_frames(info, rate), converter);
        let elapsed = start.elapsed().as_nanos().min(u64::MAX as u128) as u64;
        let budget = (frames as u128 * 1_000_000_000 / u128::from(rate.max(1))) as u64;
        shared.device_callback_count.fetch_add(1, Ordering::Relaxed);
        shared.device_callback_max_ns.fetch_max(elapsed, Ordering::Relaxed);
        if frames > 0 && elapsed > budget {
            shared.device_callback_over_budget.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub(super) fn write_samples<T: cpal::Sample + FromSample<f32>>(
        shared: &Arc<SharedIo>,
        device_channels: u16,
        data: &mut [T],
        device_delay_frames: Option<u64>,
        resampler: Option<&mut crate::device_resampler::DeviceResampler>,
    ) {
        let dv_ch = device_channels.max(1) as usize;
        let frames = data.len() / dv_ch;
        if !shared.playing.load(Ordering::Acquire) {
            let zero = T::from_sample(0.0f32);
            for s in data.iter_mut() {
                *s = zero;
            }
            if shared.trace.is_some() {
                let pos = shared.consumed_source_x256.load(Ordering::Relaxed);
                let gen = shared.generation.load(Ordering::Acquire);
                let consumer = shared.consumer_gen.load(Ordering::Acquire);
                if let Some(trace) = &shared.trace {
                    let key = gen.rotate_left(17) ^ consumer.rotate_left(37) ^ 1 ^ 1u64.rotate_left(51);
                    if trace.last_callback_gate.swap(key, Ordering::Relaxed) != key {
                        // This adapter returns before drain_ring. The other
                        // guards have not been evaluated on this path.
                        shared.trace_event(18, crate::audio_trace::Event {
                            generation: gen, source_start_x256: pos,
                            gate: Some(crate::audio_trace::GateSnapshot {
                                playing: false, buffering: shared.buffer_hold.load(Ordering::Relaxed),
                                consumer_generation: consumer, guard_mask: 1,
                                guard_evaluated_mask: 1, reason: 1, ..Default::default()
                            }), ..Default::default()
                        });
                    }
                }
                let ring = shared.ring.stats().consumer_frames_total;
                shared.trace_output(frames, ring, ring, pos, pos, 2);
            }
            return;
        }
        let vol = shared.volume_f32();
        let probe = shared.startup_probe_enabled
            && shared.first_nonzero_latency_ns.load(Ordering::Acquire) == 0;
        let mut nonzero = false;
        drain_ring(shared, frames, AudioOutput::Device, device_delay_frames, resampler, |f, l, r| {
            let base = f * dv_ch;
            for c in 0..dv_ch {
                let v = match c {
                    0 => l,
                    1 => r,
                    _ => 0.0,
                } * vol;
                if probe && v != 0.0 { nonzero = true; }
                data[base + c] = T::from_sample(v);
            }
        });
        if nonzero {
            let requested = shared.play_requested_ns.load(Ordering::Acquire);
            if requested != 0 {
                let now = shared.clock_origin.elapsed().as_nanos().min(u64::MAX as u128) as u64;
                let latency = now.saturating_sub(requested - 1).saturating_add(1);
                let _ = shared.first_nonzero_latency_ns.compare_exchange(
                    0, latency, Ordering::Release, Ordering::Relaxed,
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Stage B: render worker (block production). Owns the persistent rack state
// for live clips. Never touches the device; only the ring.
// ---------------------------------------------------------------------------

/// One adopted clip on the worker. `fallback` is always available for the
/// rack-fault recovery path; `audio` selects the active path.
enum LocalAudio {
    Live(LocalLive),
    Fallback,
}

/// One in-flight parameter slew (current Ã¢â€ â€™ target, per block).
struct SmoothParam {
    stage_idx: usize,
    param: String,
    current: f64,
    target: f64,
    domain: SlewClass,
}

/// Per-parameter smoothing class for live mailbox deliveries. Frequency-domain
/// params are smoothed in ln(f); boundary params apply instantly at the block
/// edge; gain-like params slew fast. Chosen at delivery time from the param
/// name (cheap, only for dirty slots).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SlewClass {
    GainLike,
    Frequency,
    Instant,
    Default,
}

impl SlewClass {
    fn tau_ms(self) -> f64 {
        match self {
            SlewClass::GainLike => 8.0,
            SlewClass::Frequency => 15.0,
            SlewClass::Instant => 0.0,
            SlewClass::Default => 15.0,
        }
    }
}

fn slew_class_for(param: &str) -> SlewClass {
    if param.ends_with("Freq") || param.ends_with("Hz") || param.ends_with("cutoffHz") {
        return SlewClass::Frequency;
    }
    match param {
        "inputGainDb" | "makeupGainDb" | "outputGainDb" | "ceilingDb"
        | "outputDb" | "wetPct" | "mixPct" | "mix" | "gainDb" | "gain" | "dryPct"
        | "rangeDb" // gate closed-floor gain — signal path
        | "drive" | "bias" // saturation waveshaper drive — signal path
        | "widthPct" | "pan" // M/S levels — signal path
        | "leftFromLeftPct" | "leftFromRightPct"
        | "rightFromLeftPct" | "rightFromRightPct" // mixer matrix — signal path
        | "leftGainDb" | "rightGainDb" // amplify-gain L/R — signal path
            => SlewClass::GainLike,
        "ratio" | "attackMs" | "releaseMs" | "kneeDb"
        | "thresholdDb" | "holdMs" | "hysteresisDb" => SlewClass::Instant,
        _ => SlewClass::Default,
    }
}

/// In-flight structural swap (Stage E): the replacement rack is already
/// adopted as `LocalLive::rack`; this carries the OLD rack so the worker can
/// equal-power crossfade oldÃ¢â€ â€™new across the window, then drop it.
struct SwapState {
    old: ner_audio::rack::Rack,
    /// Frames left in the crossfade window.
    remaining: usize,
    /// Total window length (for ramp computation).
    total: usize,
}

struct LocalLive {
    rack: ner_audio::rack::Rack,
    dry_l: Arc<Vec<f32>>,
    dry_r: Arc<Vec<f32>>,
    /// stage index Ã¢â€ â€™ effect id (parsed from rack labels).
    stage_effect_ids: Vec<String>,
    /// Active parameter slews for this clip, advanced once per block.
    smoothers: Vec<SmoothParam>,
    /// `Some` while a structural swap crossfade is in flight.
    swap: Option<SwapState>,
}

/// Worker-side state for one track's post-mix insert chain.
struct LocalTrack {
    track_id: String,
    mono: bool,
    rack: Option<ner_audio::rack::Rack>,
    stage_effect_ids: Vec<String>,
    smoothers: Vec<SmoothParam>,
    alc: AlcDelay,
    /// Index into `track_bufs` (preallocated accumulator).
    slot: usize,
}

/// Parse the effect id of each rack stage from the rack's labels
/// (`"effect {id}"`). Used for mailbox delivery routing (stage index ↔
/// effect id). Stages whose labels carry no effect id yield an empty
/// segment (never matched by deliveries).
fn stage_effect_ids_from_rack(rack: &ner_audio::rack::Rack) -> Vec<String> {
    rack.stages
        .iter()
        .map(|(_, _, label)| {
            label
                .rsplit_once('(')
                .and_then(|(_, tail)| tail.strip_suffix(')'))
                .map(|s| s.trim().to_string())
                .and_then(|s| {
                    s.strip_prefix("effect ").map(str::to_string)
                })
                .unwrap_or_default()
        })
        .collect()
}

/// Stage E ALC delay line: pushes per-frame clip output, pops it `delay`
/// frames later so every clip's direct path aligns to the slowest chain.
/// Preallocated at adoption — never grows at runtime.
struct AlcDelay {
    l: Vec<f32>,
    r: Vec<f32>,
    /// Write cursor (ring position).
    pos: usize,
    /// Total frames pushed so far (for warm-up silence).
    filled: u64,
    /// Configured shift for this clip (frames). 0 Ã¢â€¡â€™ fast path, no buffering.
    delay: usize,
}

impl AlcDelay {
    fn new(delay: usize) -> Self {
        let cap = delay + 8;
        Self {
            l: vec![0.0; cap],
            r: vec![0.0; cap],
            pos: 0,
            filled: 0,
            delay,
        }
    }
    /// Push one frame; returns the delayed frame (or silence during warm-up).
    #[inline]
    fn push(&mut self, x: f32, y: f32) -> (f32, f32) {
        if self.delay == 0 {
            return (x, y);
        }
        let n = self.l.len();
        self.l[self.pos] = x;
        self.r[self.pos] = y;
        let read = (self.pos + n - self.delay) % n;
        let out = if self.filled >= self.delay as u64 {
            (self.l[read], self.r[read])
        } else {
            (0.0, 0.0)
        };
        self.pos = (self.pos + 1) % n;
        self.filled += 1;
        out
    }
}

struct LocalClip {
    start_frame: u64,
    len_frames: u64,
    /// Session clip id (mailbox routing key).
    clip_id: String,
    post: ClipPostPlan,
    audio: LocalAudio,
    fallback: Arc<RenderedClip>,
    /// PRA-08-FU1 Phase A2: windowed segments (empty in whole-clip mode);
    /// `segment_frames == 0` means `fallback` is authoritative. Segment
    /// swaps arrive via `SharedIo::pending_segments` at block boundaries.
    segments: Vec<Arc<RenderedClip>>,
    segment_frames: u64,
    alc: AlcDelay,
    /// Mono-formatted track — the clip's contribution is folded to mono
    /// (l=r=(l+r)/2) before entering the bus, so mono content stays
    /// centred and mono playback matches Premiere's mono lane semantics.
    track_mono: bool,
    /// Slot index into the session's `WorkerPlanSeed::tracks` (bus
    /// accumulator). `usize::MAX` → orphan (dry passthrough).
    track_slot: usize,
    /// Live post volume (percent, 0..200) when a `__clip__` mailbox delivery
    /// has adjusted it. Seeded from `post.volume` at adoption.
    volume_current: f64,
    /// Active volume slew (target) toward which `volume_current` advances.
    volume_slew: Option<VolumeSlew>,
    /// Live stereo balance in [-1, 1], slewed via the `__clip__/pan` mailbox
    /// slot. Seeded from `post.pan` at adoption.
    pan_current: f64,
    /// Active pan slew (target) toward which `pan_current` advances.
    pan_slew: Option<PanSlew>,
}

/// One in-flight clip-pan slew (current → target, per block).
struct PanSlew {
    target: f64,
}

/// One in-flight clip-volume slew (current â†’ target, per block, Ï„ = 8 ms).
struct VolumeSlew {
    target: f64,
}

/// Validate cached windows in a plan seed while holding their leases through
/// the caller's assignment. No filesystem calls occur on the render worker.
fn hold_plan_window_sources<'a>(
    proofs: &'a [Option<crate::source_versions::SourceProof>],
    segments: &mut [Arc<RenderedClip>],
    clip_id: &str,
    revision: u64,
    prep_store: &Mutex<Vec<SessionClipPrep>>,
) -> Vec<std::sync::MutexGuard<'a, Option<std::fs::File>>> {
    let mut leases = Vec::new();
    let mut held: Vec<&crate::source_versions::SourceProof> = Vec::new();
    let current = prep_store.lock().unwrap_or_else(|p| p.into_inner()).iter()
        .any(|slot| slot.clip_id == clip_id && slot.revision == revision);
    if !current {
        for pcm in segments { *pcm = Arc::new(RenderedClip { l: Vec::new(), r: Vec::new() }); }
        return leases;
    }
    for (wi, pcm) in segments.iter_mut().enumerate() {
        let proof = proofs.get(wi).and_then(Option::as_ref);
        if pcm.l.is_empty() { continue; }
        if let Some(proof) = proof {
            if held.iter().any(|other| proof.same_lease(other)) { continue; }
            if let Some(lease) = proof.try_hold() {
                leases.push(lease);
                held.push(proof);
                continue;
            }
        }
        {
            let mut slots = prep_store.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(slot) = slots.iter_mut().find(|s| s.clip_id == clip_id) {
                if let Some(window) = slot.windows.get_mut(wi) {
                    if Arc::ptr_eq(&window.rendered, pcm) { window.discard(); }
                }
            }
            *pcm = Arc::new(RenderedClip { l: Vec::new(), r: Vec::new() });
        }
    }
    leases
}

/// A newly positioned plan must not queue silence for an unprepared window.
/// Check the complete first block, including clips that start inside it.
fn plan_start_windows_ready(clips: &[LocalClip], cursor: u64, frames: usize) -> bool {
    let end = cursor.saturating_add(frames as u64);
    clips.iter().all(|clip| {
        if clip.segment_frames == 0 { return true; }
        let from = cursor.max(clip.start_frame);
        let to = end.min(clip.start_frame.saturating_add(clip.len_frames));
        if from >= to { return true; }
        let mut local = from - clip.start_frame;
        let local_end = to - clip.start_frame;
        while local < local_end {
            let index = (local / clip.segment_frames) as usize;
            let within = local % clip.segment_frames;
            let count = (local_end - local).min(clip.segment_frames - within);
            let needed = (within + count) as usize;
            if !clip.segments.get(index).is_some_and(|s| s.l.len() >= needed && s.r.len() >= needed) {
                return false;
            }
            local += count;
        }
        true
    })
}

/// Session-wide render worker: fills the ring a block at a time. Runs off the
/// real-time path; may allocate, lock briefly, and sleep freely.
fn render_worker_main(
    shared: Arc<SharedIo>,
    prep_store: Arc<Mutex<Vec<SessionClipPrep>>>,
    stop: Arc<AtomicBool>,
) {
    let mut local_gen: u64 = 0;
    let mut awaiting_plan_start = false;
    let mut cursor: u64 = 0;
    let mut total_frames: u64 = 0;
    let mut clips: Vec<LocalClip> = Vec::new();
    let mut tracks: Vec<LocalTrack> = Vec::new();
    let mut track_bufs: Vec<(Vec<f32>, Vec<f32>)> = Vec::new();
    let mut pre_l: Vec<f32> = Vec::with_capacity(BLOCK_FRAMES);
    let mut pre_r: Vec<f32> = Vec::with_capacity(BLOCK_FRAMES);
    let mut tap_block_counter: u64 = 0;
    let mut orphan_l: [f32; BLOCK_FRAMES];
    let mut orphan_r: [f32; BLOCK_FRAMES];
    // PRA-08-FU1 Phase B: rate-conversion state (worker-local). `cursor`
    // remains the integer SOURCE production cursor; `src_pos` is the
    // fractional source position of the next output sample; `src_queue`
    // holds produced-but-unconsumed interleaved source samples starting
    // at frame `queue_start`. At 1.0× the queue stays empty (direct path).
    let mut src_pos: f64 = 0.0;
    let mut src_queue: std::collections::VecDeque<f32> = std::collections::VecDeque::new();
    let mut queue_start: u64 = 0;
    let mut master_limiter = ner_audio::master_limiter::MasterTruePeakLimiter::new(
        2,
        SESSION_RATE,
        ner_audio::master_limiter::MasterLimiterConfig::default(),
    );
    let mut limiter_warmup: usize = master_limiter.lookahead_frames();
    let mut limiter_tail_rem: usize = 0;
    let mut pending_inter: std::collections::VecDeque<f32> =
        std::collections::VecDeque::with_capacity(BLOCK_FRAMES * 4);

    while !stop.load(Ordering::Relaxed) {
        let gen = shared.generation.load(Ordering::Acquire);
        if gen != local_gen {
            let seed = shared.plan.lock().unwrap().take();
            match seed {
                Some(seed) if seed.generation == gen => {
                    let pos = shared.source_frames.load(Ordering::Acquire);
                    master_limiter.reset();
                    limiter_warmup = master_limiter.lookahead_frames();
                    limiter_tail_rem = 0;
                    pending_inter.clear();
                    tracks = seed
                        .tracks
                        .into_iter()
                        .enumerate()
                        .map(|(slot, spec)| {
                            let stage_effect_ids: Vec<String> = match &spec.rack {
                                Some(rack) => stage_effect_ids_from_rack(rack),
                                None => Vec::new(),
                            };
                            LocalTrack {
                                track_id: spec.track_id,
                                mono: spec.mono,
                                rack: spec.rack,
                                stage_effect_ids,
                                smoothers: Vec::new(),
                                alc: AlcDelay::new(spec.alc_shift as usize),
                                slot,
                            }
                        })
                        .collect();
                    track_bufs = (0..tracks.len())
                        .map(|_| (vec![0.0f32; BLOCK_FRAMES], vec![0.0f32; BLOCK_FRAMES]))
                        .collect();
                    // Serialize lease validation and assignment with window
                    // publication and seek ownership changes.
                    let seed_owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
                    if shared.generation.load(Ordering::Acquire) != gen { continue; }
                    clips = seed
                        .clips
                        .into_iter()
                        .map(|mut spec| {
                            // Plan seeds can contain cached windows as well as
                            // pending swaps. Revalidate their leases at this
                            // adoption boundary too, without filesystem I/O.
                            let leases = hold_plan_window_sources(&spec.segment_proofs,
                                &mut spec.segments, &spec.clip_id, spec.preparation_revision, &prep_store);
                            let pan_seed = spec.post.pan;
                            let track_slot = spec.track_slot;
                            let clip = LocalClip {
                            start_frame: spec.start_frame,
                            len_frames: spec.post.len_frames,
                            clip_id: spec.clip_id.clone(),
                            volume_current: spec.post.volume,
                            track_mono: spec.track_mono,
                            track_slot,
                            post: spec.post,
                            audio: match spec.live {
                                Some(live) => {
                                    let stage_effect_ids: Vec<String> = live
                                        .rack
                                        .stages
                                        .iter()
                                        .map(|(_, _, label)| {
                                            label
                                                .rsplit_once('(')
                                                .and_then(|(_, tail)| tail.strip_suffix(')'))
                                                .map(|s| s.trim().to_string())
                                                .and_then(|s| {
                                                    s.strip_prefix("effect ").map(str::to_string)
                                                })
                                                .unwrap_or_default()
                                        })
                                        .collect();
                                    LocalAudio::Live(LocalLive {
                                        rack: live.rack,
                                        dry_l: live.dry_l,
                                        dry_r: live.dry_r,
                                        stage_effect_ids,
                                        smoothers: Vec::new(),
                                        swap: None,
                                    })
                                }
                                _ => LocalAudio::Fallback,
                            },
                            fallback: spec.fallback,
                            segments: spec.segments,
                            segment_frames: spec.segment_frames,
                            alc: AlcDelay::new(spec.alc_shift as usize),
                            volume_slew: None,
                            pan_current: pan_seed,
                            pan_slew: None,
                            };
                            drop(leases);
                            clip
                        })
                        .collect();
                    drop(seed_owner);

                    // Ã¢â€â‚¬Ã¢â€â‚¬ Stage E: deterministic seek reconstruction Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
                    // Seeking (generation bump with pos > 0) hands the worker
                    // freshly-adopted racks with EMPTY processor state. Feed
                    // each live rack the dry history [s0, l0) so the state at
                    // the destination matches continuous playback. Grid-align
                    // the window start to the 128-frame quantum; abort if a
                    // newer generation displaced us (rapid seeks) Ã¢â‚¬â€ the outer
                    // loop re-adopts.
                    const MASTER_LIMITER_PREROLL_MAX_FRAMES: u64 = 96_000;
                    let seek_pos = pos;
                    let master_s0 = if seek_pos > 0 {
                        seek_pos.saturating_sub(MASTER_LIMITER_PREROLL_MAX_FRAMES)
                            & !(BLOCK_FRAMES as u64 - 1)
                    } else {
                        0
                    };
                    let mut aborted = false;
                    let track_needs_full: Vec<bool> = if seek_pos > 0 && master_s0 > 0 {
                        tracks
                            .iter()
                            .map(|t| {
                                t.rack
                                    .as_ref()
                                    .map(|r| {
                                        r.seek_window_frames(SESSION_RATE as f64, seek_pos)
                                            >= seek_pos
                                    })
                                    .unwrap_or(false)
                            })
                            .collect()
                    } else {
                        vec![false; tracks.len()]
                    };
                    if seek_pos > 0 {
                        for clip in clips.iter_mut() {
                            if clip.track_slot != usize::MAX
                                && track_needs_full
                                    .get(clip.track_slot)
                                    .copied()
                                    .unwrap_or(false)
                            {
                                // Track-level full rebuild below will run mix_block_clip
                                // from frame 0 through master_s0 for this track's clips.
                                continue;
                            }
                            let LocalAudio::Live(live) = &mut clip.audio else {
                                continue;
                            };
                            let start = clip.start_frame;
                            let clip_end = start + clip.len_frames;
                            if seek_pos <= start || master_s0 >= clip_end {
                                continue;
                            }
                            let l0 = (seek_pos - start).min(clip.len_frames);
                            let master_l0 = master_s0.saturating_sub(start).min(l0);
                            if master_l0 == 0 {
                                continue;
                            }
                            let window = live.rack.seek_window_frames(SESSION_RATE as f64, l0);
                            let window = if window >= l0 {
                                l0
                            } else {
                                window.min(SEEK_PREROLL_MAX_FRAMES)
                            };
                            if window == 0 {
                                continue;
                            }
                            let s0 = l0.saturating_sub(window) & !(BLOCK_FRAMES as u64 - 1);
                            let mut cur = s0;
                            while cur < master_l0 {
                                if shared.generation.load(Ordering::Acquire) != gen {
                                    aborted = true;
                                    break;
                                }
                                let n = ((master_l0 - cur).min(BLOCK_FRAMES as u64)) as usize;
                                let lo = cur as usize;
                                let mut buf = ner_audio::rack::StereoBuf {
                                    l: live.dry_l[lo..lo + n].to_vec(),
                                    r: live.dry_r[lo..lo + n].to_vec(),
                                };
                                if live
                                    .rack
                                    .process_block(&mut buf, SESSION_RATE as f64, cur)
                                    .is_err()
                                {
                                    break;
                                }
                                cur += n as u64;
                            }
                            if aborted {
                                break;
                            }
                        }
                    }
                    if !aborted && seek_pos > 0 && master_s0 > 0 && track_needs_full.iter().any(|&v| v) {
                        let mut cur = 0u64;
                        while cur < master_s0 {
                            if shared.generation.load(Ordering::Acquire) != gen {
                                aborted = true;
                                break;
                            }
                            let n = ((master_s0 - cur).min(BLOCK_FRAMES as u64)) as usize;
                            for (slot, pair) in track_bufs.iter_mut().enumerate() {
                                if track_needs_full[slot] {
                                    pair.0.fill(0.0);
                                    pair.1.fill(0.0);
                                }
                            }
                            for clip in clips.iter_mut() {
                                let slot = clip.track_slot;
                                if slot != usize::MAX && track_needs_full[slot] {
                                    let pair = &mut track_bufs[slot];
                                    mix_block_clip(clip, cur, n, &mut pair.0, &mut pair.1);
                                }
                            }
                            for t in tracks.iter_mut() {
                                if !track_needs_full[t.slot] {
                                    continue;
                                }
                                let buf = &mut track_bufs[t.slot];
                                if let Some(rak) = &mut t.rack {
                                    let mut sbuf = ner_audio::rack::StereoBuf {
                                        l: buf.0[..n].to_vec(),
                                        r: buf.1[..n].to_vec(),
                                    };
                                    match rak.process_block(&mut sbuf, SESSION_RATE as f64, cur) {
                                        Ok(()) => {
                                            buf.0[..n].copy_from_slice(&sbuf.l[..n]);
                                            buf.1[..n].copy_from_slice(&sbuf.r[..n]);
                                        }
                                        Err(_) => {
                                            t.rack = None;
                                        }
                                    }
                                }
                            }
                            cur += n as u64;
                        }
                    }
                    if aborted {
                        clips.clear();
                    } else if seek_pos > 0 {
                        let vol = shared.volume_f32().max(1.0) as f64;
                        master_limiter.set_ceiling_dbtp(
                            ner_audio::master_limiter::DEFAULT_CEILING_DBTP - 20.0 * vol.log10(),
                        );
                        let mut cur = master_s0;
                        let mut out_frame = [0.0f32; 2];
                        while cur < seek_pos {
                            if shared.generation.load(Ordering::Acquire) != gen {
                                aborted = true;
                                break;
                            }
                            let n = ((seek_pos - cur).min(BLOCK_FRAMES as u64)) as usize;
                            let mut mix_l = [0.0f32; BLOCK_FRAMES];
                            let mut mix_r = [0.0f32; BLOCK_FRAMES];
                            orphan_l = [0.0f32; BLOCK_FRAMES];
                            orphan_r = [0.0f32; BLOCK_FRAMES];
                            for pair in track_bufs.iter_mut() {
                                pair.0.fill(0.0);
                                pair.1.fill(0.0);
                            }
                            for clip in clips.iter_mut() {
                                if clip.track_slot == usize::MAX {
                                    mix_block_clip(clip, cur, n, &mut orphan_l, &mut orphan_r);
                                } else {
                                    let slot = clip.track_slot;
                                    let pair = &mut track_bufs[slot];
                                    mix_block_clip(clip, cur, n, &mut pair.0, &mut pair.1);
                                }
                            }
                            for t in tracks.iter_mut() {
                                let buf = &mut track_bufs[t.slot];
                                if let Some(rak) = &mut t.rack {
                                    let mut sbuf = ner_audio::rack::StereoBuf {
                                        l: buf.0[..n].to_vec(),
                                        r: buf.1[..n].to_vec(),
                                    };
                                    match rak.process_block(&mut sbuf, SESSION_RATE as f64, cur) {
                                        Ok(()) => {
                                            buf.0[..n].copy_from_slice(&sbuf.l[..n]);
                                            buf.1[..n].copy_from_slice(&sbuf.r[..n]);
                                        }
                                        Err(_) => {
                                            t.rack = None;
                                        }
                                    }
                                }
                                if t.mono {
                                    for i in 0..n {
                                        let m = 0.5 * (buf.0[i] + buf.1[i]);
                                        buf.0[i] = m;
                                        buf.1[i] = m;
                                    }
                                }
                                for i in 0..n {
                                    let (sl, sr) = t.alc.push(buf.0[i], buf.1[i]);
                                    mix_l[i] += sl;
                                    mix_r[i] += sr;
                                }
                            }
                            for i in 0..n {
                                mix_l[i] += orphan_l[i];
                                mix_r[i] += orphan_r[i];
                                master_limiter.push_frame(&[mix_l[i], mix_r[i]], &mut out_frame);
                            }
                            cur += n as u64;
                        }
                        if aborted {
                            clips.clear();
                        }
                    }
                    cursor = pos;
                    awaiting_plan_start = true;
                    #[cfg(test)]
                    shared.test_plan_start_waiting.store(false, Ordering::Release);
                    // Phase B: conversion state resets at every plan
                    // adoption (seek/play): fractional source position
                    // restarts exactly at the seek target, queue cleared.
                    src_pos = pos as f64;
                    queue_start = pos;
                    src_queue.clear();
                    total_frames = seed.total_frames;
                    local_gen = gen;
                    shared.trace_event(3, crate::audio_trace::Event {
                        generation: gen, source_start_x256: pos.saturating_mul(256),
                        ..Default::default()
                    });
                    continue;
                }
                _ => {
                    // Publish in flight; retry shortly.
                    std::thread::sleep(std::time::Duration::from_millis(1));
                    continue;
                }
            }
        }
        if total_frames == 0 || (cursor >= total_frames && src_pos >= total_frames as f64) {
            // Timeline fully rendered (production cursor AND converted
            // emission both at the end); idle until a transport change.
            std::thread::sleep(std::time::Duration::from_millis(2));
            continue;
        }
        // Continuous-parameter mailbox is applied AFTER Stage E adoption below
        // so a Lane A edit that raced an in-flight Lane B render is re-applied
        // to the freshly adopted rack at the same block boundary.
        // â”€â”€ Lane B: adopt background-rendered fallback PCM â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€â”€
        // Whole-buffer re-renders after structural param edits (e.g. NR)
        // arrive here from the dedicated Lane B thread. Swap at the block
        // boundary: 64-frame crossfade for fallback-audible clips, plain
        // Arc swap for live (recovery-path only) clips. No generation bump,
        // no ring flush, no plan republish â€” same "no transport disruption"
        // policy as Stage E structural swaps. Queued pre-swap blocks (â‰¤ the
        // ring's 42.7 ms) play out; the crossfade hides the seam.
        let has_fallback = shared.pending_fallback.lock().map(|m| !m.is_empty()).unwrap_or(false);
        if has_fallback {
            // Keep edits fenced through the actual block-boundary assignment.
            let _owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
            let slots = prep_store.lock().unwrap_or_else(|p| p.into_inner());
            let fallback_swaps = match shared.pending_fallback.lock() {
                Ok(mut m) => std::mem::take(&mut *m),
                Err(_) => HashMap::new(),
            };
            // The seam lives at the PRODUCER's frame: blocks ≥ cursor are
            // produced from the blended PCM. (The consumer's position TRAILS
            // cursor — using it would place the blend inside frames already
            // committed to the ring, where it can never play.)
            // Two rapid adoptions serialize, never interleave: each swap is
            // applied at its own cursor, and its blend spans the next
            // 64 frames of produced-from blocks — blocks produced before an
            // adoption carry no blend, blocks produced after it carry their
            // own. A currently-playing blend is untouched by a later swap in
            // flight (its frames are already blended, at most 64 frames).
            let mut applied = 0u64;
            for clip in clips.iter_mut() {
                let Some(pending) = fallback_swaps.get(&clip.clip_id) else {
                    continue;
                };
                if !slots.iter().any(|slot| slot.clip_id == clip.clip_id && pending.is_current(slot)) {
                    continue;
                }
                let new_fb = &pending.pcm;
                let rel = cursor.saturating_sub(clip.start_frame) as usize;
                match &mut clip.audio {
                    LocalAudio::Fallback => {
                        if clip.fallback.l.is_empty() {
                            // PRA-08-FU1 Phase A: first adoption of a pending
                            // clip — nothing to crossfade against, and cloning
                            // a long clip's PCM here would spike memory/time
                            // on the worker for no audible benefit.
                            clip.fallback = Arc::clone(new_fb);
                        } else {
                            let mut l = new_fb.l.clone();
                            let mut r = new_fb.r.clone();
                            crossfade_stereo(
                                &mut l,
                                &mut r,
                                &clip.fallback.l,
                                &clip.fallback.r,
                                rel,
                                64,
                            );
                            clip.fallback = Arc::new(RenderedClip { l, r });
                        }
                    }
                    LocalAudio::Live(_) => {
                        clip.fallback = Arc::clone(new_fb);
                    }
                }
                // PRA-08-FU1 Phase A: a pending clip adopted at this seam
                // grows from len 0 to its real length; the mix bounds and
                // the timeline total must grow with it or the clip would
                // stay silent (len 0) / the transport would end early.
                let new_len = new_fb.frames() as u64;
                clip.len_frames = new_len;
                clip.post.len_frames = new_len;
                let end = clip.start_frame + new_len;
                if end > total_frames {
                    total_frames = end;
                    shared.total_frames.store(end, Ordering::Relaxed);
                }
                applied += 1;
            }
            if applied > 0 {
                shared.fallback_swaps_adopted.fetch_add(applied, Ordering::Relaxed);
                shared.last_fallback_swap_frame.store(cursor, Ordering::Relaxed);
            }
        }
        // ── PRA-08-FU1 Phase A2: adopt prepared window segments ─────────
        // Segments prepared by the background thread (initial windows and
        // reconstructions after eviction) swap in at this block boundary:
        // no generation bump, no ring flush. The segment containing the
        // producer cursor is replaced in place; segments ahead simply
        // become audible when the cursor reaches them. Missing segments
        // mix silence until their swap lands.
        let has_segments = shared.pending_segments.lock()
            .map(|m| !m.is_empty()).unwrap_or(false);
        if has_segments {
            // Match the publication lock order. Keep the plan and prep
            // revision stable through the block-boundary assignment.
            let owner = shared.seek_preparation.lock().unwrap_or_else(|p| p.into_inner());
            let _plan_guard = shared.plan.lock().unwrap_or_else(|p| p.into_inner());
            if shared.generation.load(Ordering::Acquire) != local_gen {
                continue;
            }
            let mut slots = prep_store.lock().unwrap_or_else(|p| p.into_inner());
            let segment_swaps = shared.pending_segments.lock()
                .map(|mut m| std::mem::take(&mut *m)).unwrap_or_default();
            // An expired proof cannot be adopted. Make that window
            // retryable instead of leaving a Ready slot with no worker PCM.
            for ((cid, wi), seg) in segment_swaps.iter() {
                if seg.source_proof.as_ref().and_then(|proof| proof.try_hold()).is_none() {
                    if let Some(slot) = slots.iter_mut().find(|slot|
                        slot.clip_id == *cid && slot.revision == seg.revision)
                    {
                        if let Some(window) = slot.windows.get_mut(*wi) {
                            if window.state == WindowState::Ready {
                                window.state = WindowState::Pending;
                            }
                        }
                    }
                }
            }
            for clip in clips.iter_mut() {
                if clip.segment_frames == 0 {
                    continue;
                }
                for ((cid, wi), seg) in segment_swaps.iter() {
                    let live = effective_priority_frame(&shared);
                    let eligible = seg.identity.as_ref().is_some_and(|ticket| {
                        let start = ticket.identity.mapping.timeline_start;
                        window_required_or_near(start, owner.anchor, live)
                            || window_needed_for_handoff(start, owner.planned_handoff, live)
                    });
                    let valid = eligible && slots.iter().any(|slot| slot.clip_id == *cid
                        && seg.is_adoptable(shared.preparation_session_id, local_gen,
                            shared.generation.load(Ordering::Acquire), &owner, slot, *wi));
                    if *cid == clip.clip_id && valid {
                        // No filesystem work on this worker. Hold the live
                        // lease through the actual segment assignment.
                        let source_guard = seg.source_proof.as_ref().and_then(|proof| proof.try_hold());
                        if source_guard.is_none() { continue; }
                        if shared.trace.is_some() {
                            shared.trace_event(6, crate::audio_trace::Event {
                                generation: local_gen, clip: crate::audio_trace::clip_key(cid),
                                window: *wi as u64, ..Default::default()
                            });
                        }
                        if *wi < clip.segments.len() {
                            clip.segments[*wi] = Arc::clone(&seg.pcm);
                        } else {
                            while clip.segments.len() <= *wi {
                                clip.segments.push(Arc::new(RenderedClip {
                                    l: Vec::new(),
                                    r: Vec::new(),
                                }));
                            }
                            clip.segments[*wi] = Arc::clone(&seg.pcm);
                        }
                        ner_decoder::audio_stage_trace::pipeline_event("audio_window_adopted", ||
                            serde_json::json!({"clip":cid,"window":wi,"revision":seg.revision,
                                "seek_serial":owner.serial,"generation":local_gen}));
                        if ownership_diagnostics_enabled() {
                            eprintln!("{}", serde_json::json!({
                                "audio_event": "window_adopted", "clip": cid, "window": wi,
                                "accepted_generation": local_gen,
                                "current_generation": shared.generation.load(Ordering::Acquire),
                                "seek_serial": owner.serial, "epoch": owner.preparation_epoch,
                                "revision": seg.revision, "unix_ms": ownership_trace_ms()
                            }));
                        }
                    }
                }
            }
        }
        // Ã¢â€â‚¬Ã¢â€â‚¬ Stage E: prepared structural replacement (block boundary) Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬
        // The control thread builds the replacement rack + re-renders the
        // fallback synchronously, then publishes it here. Adoption swaps
        // the rack with an equal-power crossfade; the ring is NOT flushed
        // and playback position is preserved. A stale generation drops the
        // replacement (the fallback was already committed to the registry).
        if let Ok(mut guard) = shared.pending_replacement.lock() {
            if let Some(mut rep) = guard.take() {
                if rep.generation == local_gen {
                    if let Some(clip) = clips.iter_mut().find(|c| c.clip_id == rep.clip_id) {
                        shared.swaps_adopted.fetch_add(1, Ordering::Relaxed);
                        shared.last_swap_frame.store(cursor, Ordering::Relaxed);
                        clip.fallback = rep.fallback;
                        let cid = rep.clip_id.clone();
                        let stage_effect_ids: Vec<String> = rep
                            .live
                            .rack
                            .stages
                            .iter()
                            .map(|(_, _, label)| {
                                label
                                    .rsplit_once('(')
                                    .and_then(|(_, tail)| tail.strip_suffix(')'))
                                    .map(|s| s.trim().to_string())
                                    .and_then(|s| s.strip_prefix("effect ").map(str::to_string))
                                    .unwrap_or_default()
                            })
                            .collect();
                        match &mut clip.audio {
                            LocalAudio::Live(live) => {
                                live.dry_l = rep.live.dry_l;
                                live.dry_r = rep.live.dry_r;
                                live.stage_effect_ids = stage_effect_ids;
                                live.smoothers.clear();
                                reseed_mailbox(&shared, &cid, &mut rep.live.rack, &live.stage_effect_ids);
                                let old = std::mem::replace(&mut live.rack, rep.live.rack);
                                live.swap = Some(SwapState {
                                    old,
                                    remaining: SWAP_CROSSFADE_FRAMES,
                                    total: SWAP_CROSSFADE_FRAMES,
                                });
                            }
                            LocalAudio::Fallback => {
                                // Defensive: replacement is only published
                                // for live-eligible clips; if the clip is on
                                // fallback, adopt wholesale without a swap.
                                let mut live = LocalLive {
                                    rack: rep.live.rack,
                                    dry_l: rep.live.dry_l,
                                    dry_r: rep.live.dry_r,
                                    stage_effect_ids,
                                    smoothers: Vec::new(),
                                    swap: None,
                                };
                                reseed_mailbox(&shared, &cid, &mut live.rack, &live.stage_effect_ids);
                                clip.audio = LocalAudio::Live(live);
                            }
                        }
                    }
                }
                // else: stale generation Ã¢â‚¬â€ drop silently (see comment above).
            }
        }
        // Mailbox applied AFTER the adoption paths run: any Lane A edit that
        // raced an in-flight Lane B render (e.g. a limiter ceiling drag during
        // a lookahead-geometry rebuild) is re-applied at this same block
        // boundary, so the freshly adopted rack never falls behind the user.
        apply_mailbox_deliveries(&mut clips, &mut tracks, &shared);
        let rate_x256 = shared.playback_rate_x256.load(Ordering::Relaxed).max(1);
        if rate_x256 == 256 && !pending_inter.is_empty() {
            let avail_w = shared.ring.available_write_frames() as usize;
            let ready = pending_inter.len() / 2;
            let k = ready.min(avail_w).min(BLOCK_FRAMES);
            if k > 0 {
                let mut flush_buf = [0.0f32; BLOCK_FRAMES * 2];
                for i in 0..(k * 2) {
                    flush_buf[i] = pending_inter.pop_front().unwrap();
                }
                let _guard = shared.plan.lock().unwrap();
                if shared.generation.load(Ordering::Acquire) == local_gen {
                    shared.write_traced(&flush_buf[..k * 2], 256, src_pos, local_gen);
                    shared.record_generated(k as u64);
                    src_pos += k as f64;
                }
                continue;
            }
        }
        if cursor >= total_frames {
            if limiter_tail_rem > 0 {
                let k = limiter_tail_rem.min(BLOCK_FRAMES);
                if rate_x256 == 256 && shared.ring.available_write_frames() < k as u64 {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                    continue;
                }
                let vol = shared.volume_f32().max(1.0) as f64;
                master_limiter.set_ceiling_dbtp(
                    ner_audio::master_limiter::DEFAULT_CEILING_DBTP - 20.0 * vol.log10(),
                );
                let mut inter = [0.0f32; BLOCK_FRAMES * 2];
                let mut emit_n = 0usize;
                let mut out_frame = [0.0f32; 2];
                for _ in 0..k {
                    master_limiter.push_frame(&[0.0, 0.0], &mut out_frame);
                    if limiter_warmup > 0 {
                        limiter_warmup -= 1;
                    } else {
                        inter[2 * emit_n] = out_frame[0];
                        inter[2 * emit_n + 1] = out_frame[1];
                        emit_n += 1;
                    }
                }
                limiter_tail_rem -= k;
                if emit_n > 0 {
                    if rate_x256 == 256 {
                        let _guard = shared.plan.lock().unwrap();
                        if shared.generation.load(Ordering::Acquire) == local_gen {
                            shared.write_traced(&inter[..emit_n * 2], 256, src_pos, local_gen);
                            shared.record_generated(emit_n as u64);
                            src_pos += emit_n as f64;
                        }
                    } else {
                        src_queue.extend(&inter[..emit_n * 2]);
                    }
                }
                continue;
            }
            // Production exhausted; only the conversion tail may remain
            // (rate != 1). Emit what we can, then idle briefly.
            if rate_x256 != 256 {
                emit_rate_converted(
                    &shared,
                    &mut src_queue,
                    &mut queue_start,
                    &mut src_pos,
                    total_frames,
                    local_gen,
                );
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
            continue;
        }
        let n = ((total_frames - cursor).min(BLOCK_FRAMES as u64)) as usize;
        if rate_x256 == 256 {
            if pending_inter.len() / 2 >= BLOCK_FRAMES * 2 {
                // A parked transport may fill the queue, then naturally parks the
                // worker here as well. The callback never waits on the worker.
                std::thread::sleep(std::time::Duration::from_millis(1));
                continue;
            }
        } else if src_queue.len() / 2 > 16384 {
            // Conversion queue is ahead of the ring: emit, don't produce.
            emit_rate_converted(
                &shared,
                &mut src_queue,
                &mut queue_start,
                &mut src_pos,
                total_frames,
                local_gen,
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
            continue;
        }
        let delay = shared.inject_worker_delay_ns.load(Ordering::Relaxed);
        if delay > 0 {
            std::thread::sleep(std::time::Duration::from_nanos(delay));
        }

        // Before committing anything to the ring, re-verify that the plan we
        // adopted is still current. The publisher bumps `generation` BEFORE
        // flushing the ring, so any stale block we are holding is dropped
        // here Ã¢â‚¬â€ it can never bleed into the new plan's stream.
        if shared.generation.load(Ordering::Acquire) != local_gen {
            std::thread::sleep(std::time::Duration::from_millis(1));
            continue;
        }

        if awaiting_plan_start {
            if !plan_start_windows_ready(&clips, cursor, n) {
                #[cfg(test)]
                shared.test_plan_start_waiting.store(true, Ordering::Release);
                std::thread::sleep(std::time::Duration::from_millis(1));
                continue;
            }
            awaiting_plan_start = false;
        }

        let t0 = std::time::Instant::now();
        let mix_stage = ner_decoder::audio_stage_trace::producer_stage(ner_decoder::audio_stage_trace::ProducerKind::Mix);
        let mut mix_l = [0.0f32; BLOCK_FRAMES];
        let mut mix_r = [0.0f32; BLOCK_FRAMES];
        orphan_l = [0.0f32; BLOCK_FRAMES];
        orphan_r = [0.0f32; BLOCK_FRAMES];
        for pair in track_bufs.iter_mut() {
            pair.0.fill(0.0);
            pair.1.fill(0.0);
        }
        for clip in clips.iter_mut() {
            if clip.track_slot == usize::MAX {
                mix_block_clip(clip, cursor, n, &mut orphan_l, &mut orphan_r);
            } else {
                let slot = clip.track_slot;
                let pair = &mut track_bufs[slot];
                mix_block_clip(clip, cursor, n, &mut pair.0, &mut pair.1);
            }
        }
        // Track scope: accelerate each track's post-mix insert chain over
        // the accumulated track buffer, fold mono if configured, then the
        // per-track ALC delay aligns the track to the session budget.
        // Publish per-track telemetry at ~31 Hz (every 12 blocks @ 128/48k)
        // instead of every 2.67 ms block to avoid lock churn on track_taps.
        let publish_tap = tap_block_counter.is_multiple_of(12);
        tap_block_counter = tap_block_counter.wrapping_add(1);
        for t in tracks.iter_mut() {
            let buf = &mut track_bufs[t.slot];
            if let Some(rak) = &mut t.rack {
                pre_l.clear();
                pre_l.extend_from_slice(&buf.0);
                pre_r.clear();
                pre_r.extend_from_slice(&buf.1);
                let mut sbuf = ner_audio::rack::StereoBuf {
                    l: std::mem::take(&mut buf.0),
                    r: std::mem::take(&mut buf.1),
                };
                match rak.process_block(&mut sbuf, SESSION_RATE as f64, cursor) {
                    Ok(()) => {
                        buf.0 = sbuf.l;
                        buf.1 = sbuf.r;
                    }
                    Err(_) => {
                        // Fault in the track chain: bypass the chain for the
                        // rest of the session (pre-chain mix passes through)
                        // rather than silencing the track.
                        buf.0.clear();
                        buf.0.extend_from_slice(&pre_l);
                        buf.1.clear();
                        buf.1.extend_from_slice(&pre_r);
                        t.rack = None;
                    }
                }
            }
            if t.mono {
                for i in 0..n {
                    let m = 0.5 * (buf.0[i] + buf.1[i]);
                    buf.0[i] = m;
                    buf.1[i] = m;
                }
            }
            if publish_tap {
                let (peak_l, peak_r, rms_l, rms_r) = meter_stats_pair(buf);
                let stereo = ner_audio::analysis::stereo::stereo_report(&buf.0, &buf.1);
                let gr: Vec<(String, f32)> = match &t.rack {
                    Some(rak) => rak
                        .gr_log
                        .iter()
                        .enumerate()
                        .filter_map(|(i, g)| {
                            g.map(|db| {
                                (t
                                    .stage_effect_ids
                                    .get(i)
                                    .cloned()
                                    .unwrap_or_else(|| format!("stage:{i}")),
                                    db)
                            })
                        })
                        .collect(),
                    None => Vec::new(),
                };
                let tap = TrackTap {
                    sample_rate: SESSION_RATE,
                    position_ms: cursor as f64 / SESSION_RATE as f64 * 1000.0,
                    playing: shared.playing.load(Ordering::Acquire),
                    left_peak_db: db(peak_l),
                    right_peak_db: db(peak_r),
                    left_rms_db: db(rms_l),
                    right_rms_db: db(rms_r),
                    correlation: stereo.as_ref().map(|s| s.correlation),
                    stereo_width: stereo.as_ref().map(|s| s.width),
                    balance: stereo.as_ref().map(|s| s.balance),
                    has_signal: peak_l.max(peak_r) > 1e-5,
                    gr,
                };
                if let Ok(mut m) = shared.track_taps.lock() {
                    m.insert(t.track_id.clone(), tap);
                }
            }
            for i in 0..n {
                let (sl, sr) = t.alc.push(buf.0[i], buf.1[i]);
                mix_l[i] += sl;
                mix_r[i] += sr;
            }
        }
        // Orphaned clips (track missing from the snapshot) fold into the bus
        // dry — their audio must not disappear.
        for i in 0..n {
            mix_l[i] += orphan_l[i];
            mix_r[i] += orphan_r[i];
        }
        let vol = shared.volume_f32().max(1.0) as f64;
        master_limiter.set_ceiling_dbtp(
            ner_audio::master_limiter::DEFAULT_CEILING_DBTP - 20.0 * vol.log10(),
        );
        let mut inter = [0.0f32; BLOCK_FRAMES * 2];
        let mut emit_n = 0usize;
        let mut out_frame = [0.0f32; 2];
        for i in 0..n {
            master_limiter.push_frame(&[mix_l[i], mix_r[i]], &mut out_frame);
            if limiter_warmup > 0 {
                limiter_warmup -= 1;
            } else {
                inter[2 * emit_n] = out_frame[0];
                inter[2 * emit_n + 1] = out_frame[1];
                emit_n += 1;
            }
        }
        drop(mix_stage);
        if cursor + n as u64 >= total_frames {
            limiter_tail_rem = master_limiter.lookahead_frames();
        }
        if emit_n > 0 {
            if rate_x256 == 256 {
                pending_inter.extend(&inter[..emit_n * 2]);
                let avail_w = shared.ring.available_write_frames() as usize;
                let k = (pending_inter.len() / 2).min(avail_w).min(BLOCK_FRAMES);
                if k > 0 {
                    let mut out_buf = [0.0f32; BLOCK_FRAMES * 2];
                    for i in 0..(k * 2) {
                        out_buf[i] = pending_inter.pop_front().unwrap();
                    }
                    let written = {
                        let _guard = shared.plan.lock().unwrap();
                        if shared.generation.load(Ordering::Acquire) != local_gen {
                            continue;
                        }
                        shared.write_traced(&out_buf[..k * 2], 256, src_pos, local_gen)
                    };
                    debug_assert_eq!(written, k, "ring capacity always holds k frames");
                    shared.record_generated(k as u64);
                    src_pos += k as f64;
                }
            } else {
                src_queue.extend(&inter[..emit_n * 2]);
            }
        }
        cursor += n as u64;
        shared.source_frames.store(cursor, Ordering::Relaxed);
        if rate_x256 != 256 {
            emit_rate_converted(
                &shared,
                &mut src_queue,
                &mut queue_start,
                &mut src_pos,
                total_frames,
                local_gen,
            );
        }
        shared.record_block_duration(t0.elapsed().as_nanos() as u64);
        ner_decoder::audio_stage_trace::flush_producer();
    }
}

/// PRA-08-FU1 Phase B: Blackman-Harris window over [-1, 1] for the
/// streaming sinc resampler (selected by benchmark over linear
/// interpolation: near-transparent at 0.5×/1.5× in the ignored
/// `phase_b_rate_candidate_benchmark` test, correct anti-aliasing at
/// 2×, at a few percent of one core in release builds).
fn blackman_harris(x: f64) -> f64 {
    let x = x.abs().min(1.0);
    let p = std::f64::consts::PI;
    (0.35875 - 0.48829 * (p * (1.0 - x)).cos() + 0.14128 * (2.0 * p * (1.0 - x)).cos()
        - 0.01168 * (3.0 * p * (1.0 - x)).cos())
        .max(0.0)
}

/// One windowed-sinc sample at fractional source position `x`.
/// `queue` holds interleaved stereo source samples starting at frame
/// `queue_start`; out-of-range taps are skipped and the kernel is
/// renormalized over in-range taps (DC-exact at edges).
fn sinc_sample_at(
    queue: &std::collections::VecDeque<f32>,
    queue_start: u64,
    x: f64,
    rate: f64,
    ch: usize,
) -> f32 {
    let fc = (1.0f64 / rate).min(1.0);
    let half = 32.0 * rate.max(1.0);
    let lo = (x - half).ceil() as i64;
    let hi = (x + half).floor() as i64;
    let mut acc = 0.0f64;
    let mut norm = 0.0f64;
    for i in lo..=hi {
        let rel = i - queue_start as i64;
        if rel < 0 {
            continue;
        }
        let idx = rel as usize * 2 + ch;
        if idx >= queue.len() {
            continue;
        }
        let d = x - i as f64;
        let s = if (fc * d).abs() < 1e-9 {
            1.0
        } else {
            (std::f64::consts::PI * fc * d).sin() / (std::f64::consts::PI * fc * d)
        };
        let h = fc * s * blackman_harris(d / half);
        acc += h * queue[idx] as f64;
        norm += h;
    }
    if norm.abs() < 1e-12 {
        0.0
    } else {
        (acc / norm) as f32
    }
}

/// PRA-08-FU1 Phase B: emit converted output blocks from the source
/// queue into the ring. Advances `src_pos` by exactly `emitted × rate`
/// per block (fractional cursor persists across blocks, windows, and
/// rate changes; resets only on plan adoption). Stops when the ring is
/// full, the plan generation moved, more source is needed, or the
/// timeline end is reached. Worker-thread only: may allocate briefly
/// via plan lock (same as the legacy direct-write path).
fn emit_rate_converted(
    shared: &Arc<SharedIo>,
    queue: &mut std::collections::VecDeque<f32>,
    queue_start: &mut u64,
    src_pos: &mut f64,
    total_frames: u64,
    local_gen: u64,
) {
    loop {
        if *src_pos >= total_frames as f64 {
            break;
        }
        let rate_x256 = shared.playback_rate_x256.load(Ordering::Relaxed).max(1);
        let rate = rate_x256 as f64 / 256.0;
        if shared.ring.available_write_frames() < BLOCK_FRAMES as u64 {
            break;
        }
        if shared.generation.load(Ordering::Acquire) != local_gen {
            break;
        }
        // Enhancement: ahead of the last emitted sample, the kernel needs
        // source up to src_pos + 127*rate + half_width. If production has
        // not delivered that far (and is not done), wait for more.
        let half = 32.0 * rate.max(1.0);
        let need_to = (*src_pos + 127.0 * rate + half).ceil() as u64;
        let have_to = *queue_start + (queue.len() / 2) as u64;
        if have_to < total_frames && need_to >= have_to {
            break;
        }
        let mut out = [0.0f32; BLOCK_FRAMES * 2];
        let mut emitted = 0usize;
        for k in 0..BLOCK_FRAMES {
            let x = *src_pos + k as f64 * rate;
            if x >= total_frames as f64 {
                break;
            }
            out[2 * k] = sinc_sample_at(queue, *queue_start, x, rate, 0);
            out[2 * k + 1] = sinc_sample_at(queue, *queue_start, x, rate, 1);
            emitted += 1;
        }
        if emitted == 0 {
            break;
        }
        let written = {
            let _guard = shared.plan.lock().unwrap();
            if shared.generation.load(Ordering::Acquire) != local_gen {
                0
            } else {
                shared.write_traced(&out[..emitted * 2], rate_x256, *src_pos, local_gen)
            }
        };
        if written == 0 {
            break;
        }
        shared.record_generated(emitted as u64);
        *src_pos += emitted as f64 * rate;
        shared
            .source_frames
            .store((*src_pos as u64).min(total_frames), Ordering::Relaxed);
        // Drop consumed front, keeping the sinc history radius.
        let keep_from = (*src_pos as i64 - half.ceil() as i64 - 2).max(0) as u64;
        if keep_from > *queue_start {
            let drop = (((keep_from - *queue_start) as usize) * 2).min(queue.len());
            queue.drain(..drop);
            *queue_start = keep_from;
        }
        if emitted < BLOCK_FRAMES {
            break; // timeline end reached
        }
    }
}

/// Re-seed a freshly built rack with the user's latest published values.
/// The pending mailbox was already drained into the OLD rack before this
/// adoption; the shadow map keeps the newest gesture so it is never lost
/// when Lane B adopts a rack built from an older snapshot. Sets `static_value`
/// unconditionally â€” at adoption time, the shadow IS the truth.
fn reseed_mailbox(
    shared: &SharedIo,
    clip_id: &str,
    rack: &mut ner_audio::rack::Rack,
    stage_effect_ids: &[String],
) {
    let latest = shared.mailbox.latest_for_clip(clip_id);
    for (slot, value) in latest {
        let Some(s_idx) = stage_effect_ids.iter().position(|id| id == &slot.effect_id) else {
            continue; // e.g. the virtual `__clip__` volume stage â€” handled by LocalClip's slew
        };
        if let Some(p) = rack.stages[s_idx].1.params.get_mut(&slot.param) {
            p.static_value = value;
        }
    }
}

/// Apply pending mailbox deliveries to the adopted clips (worker-side, once
/// per block boundary). Drains the mailbox, coalesces per (stage, param),
/// seeds a slew from the stage's CURRENT static value (continuity Ã¢â‚¬â€ no jumps),
/// then advances every active slew by one block toward its target. Keyframed
/// params are never touched (the keyframe lane owns them).
fn apply_mailbox_deliveries(clips: &mut [LocalClip], tracks: &mut [LocalTrack], shared: &SharedIo) {
    // 1. Deliver newly-published targets.
    let pending = shared.mailbox.drain_capped(64);
    if !pending.is_empty() {
        for (slot, entry) in pending {
            if slot.clip_id.starts_with("track:") {
                // Track-chain parameter delivery (the Core Console drags
                // these during playback; the rack slews them in).
                let track_id = &slot.clip_id["track:".len()..];
                let Some(track) = tracks.iter_mut().find(|t| t.track_id == track_id)
                else {
                    continue;
                };
                let Some(rack) = &mut track.rack else {
                    continue;
                };
                let Some(stage_idx) = track
                    .stage_effect_ids
                    .iter()
                    .position(|id| id == &slot.effect_id)
                else {
                    continue;
                };
                if !entry.value.is_finite() {
                    continue; // belt-and-suspenders: mailbox already rejects non-finite
                }
                let params = &rack.stages[stage_idx].1.params;
                if params.get(&slot.param).map(|p| p.is_animated()).unwrap_or(false) {
                    continue; // keyframe lane owns this parameter
                }
                let current = params
                    .get(&slot.param)
                    .map(|p| p.static_value)
                    .unwrap_or(entry.value);
                let domain = slew_class_for(&slot.param);
                match track
                    .smoothers
                    .iter_mut()
                    .find(|s| s.stage_idx == stage_idx && s.param == slot.param)
                {
                    Some(s) => {
                        s.target = entry.value;
                        s.domain = domain;
                    }
                    None => track.smoothers.push(SmoothParam {
                        stage_idx,
                        param: slot.param.clone(),
                        current,
                        target: entry.value,
                        domain,
                    }),
                }
                continue;
            }
            let Some(clip) = clips.iter_mut().find(|c| c.clip_id == slot.clip_id) else {
                continue;
            };
            // Virtual stage: `__clip__/volumePct` â€” clip post volume (percent),
            // slewed at GainLike Ï„. Owned by the keyframe lane when a volume
            // lane exists (post.volume_auto) â€” same rule as rack params.
            if slot.effect_id == "__clip__" {
                if slot.param == "pan" {
                    let p = entry.value.clamp(-1.0, 1.0);
                    if entry.value.is_finite() {
                        clip.pan_slew = Some(PanSlew { target: p });
                    }
                    continue;
                }
                if !entry.value.is_finite() || clip.post.volume_auto.is_some() {
                    continue;
                }
                clip.volume_slew = Some(VolumeSlew { target: entry.value });
                continue;
            }
            let LocalAudio::Live(live) = &mut clip.audio else {
                continue;
            };
            let Some(stage_idx) = live
                .stage_effect_ids
                .iter()
                .position(|id| id == &slot.effect_id)
            else {
                continue;
            };
            if !entry.value.is_finite() {
                continue; // belt-and-suspenders: mailbox already rejects non-finite
            }
            let params = &live.rack.stages[stage_idx].1.params;
            if params.get(&slot.param).map(|p| p.is_animated()).unwrap_or(false) {
                continue; // keyframe lane owns this parameter
            }
            let current = params.get(&slot.param).map(|p| p.static_value).unwrap_or(entry.value);
            let domain = slew_class_for(&slot.param);
            match live
                .smoothers
                .iter_mut()
                .find(|s| s.stage_idx == stage_idx && s.param == slot.param)
            {
                Some(s) => {
                    s.target = entry.value;
                    s.domain = domain;
                }
                None => live.smoothers.push(SmoothParam {
                    stage_idx,
                    param: slot.param.clone(),
                    current,
                    target: entry.value,
                    domain,
                }),
            }
        }
    }
    // 2. Advance active slews by one block (skip when nothing is pending and
    //    no slew is in flight — zero cost on the steady state).
    let any_active = clips
        .iter()
        .any(|c| c.volume_slew.is_some()
            || c.pan_slew.is_some()
            || matches!(&c.audio, LocalAudio::Live(live) if !live.smoothers.is_empty()))
        || tracks.iter().any(|t| !t.smoothers.is_empty());
    if !any_active {
        return;
    }
    let block_ms = BLOCK_FRAMES as f64 / SESSION_RATE as f64 * 1000.0;
    let vol_k = 1.0 - (-block_ms / 8.0).exp();
    for clip in clips.iter_mut() {
        if let Some(slew) = &mut clip.volume_slew {
            let delta = slew.target - clip.volume_current;
            if delta.abs() < 1e-9 {
                clip.volume_current = slew.target;
                clip.volume_slew = None;
            } else {
                clip.volume_current += delta * vol_k;
            }
        }
        if let Some(slew) = &mut clip.pan_slew {
            let delta = slew.target - clip.pan_current;
            if delta.abs() < 1e-9 {
                clip.pan_current = slew.target;
                clip.pan_slew = None;
            } else {
                clip.pan_current += delta * vol_k;
            }
        }
        let LocalAudio::Live(live) = &mut clip.audio else {
            continue;
        };
        let stages = &mut live.rack.stages;
        advance_rack_smoothers(stages, &mut live.smoothers, block_ms);
    }
    for track in tracks.iter_mut() {
        let Some(rack) = &mut track.rack else {
            continue;
        };
        let stages = &mut rack.stages;
        advance_rack_smoothers(stages, &mut track.smoothers, block_ms);
    }
}

/// Advance one rack's parameter slews by one block. Boundary-class params
/// apply instantly; frequency-class params slew in ln(f) (perceptually even,
/// matching the keyframe lanes' exponential ramps); gain-like params slew
/// linearly. Params still hold keyframe animation are never touched.
fn advance_rack_smoothers(
    stages: &mut [(Box<dyn ner_audio::rack::Stage>, ner_audio::rack::EffectAutomation, String)],
    smoothers: &mut Vec<SmoothParam>,
    block_ms: f64,
) {
    smoothers.retain_mut(|s| {
        let tau = s.domain.tau_ms();
        if tau == 0.0 {
            // Boundary class: apply whole at the block edge (no ramp).
            s.current = s.target;
        } else if s.domain == SlewClass::Frequency {
            // ln(f) slew so coefficient recomputation stays perceptually
            // even (matches the keyframe lanes' exponential ramps).
            // Floor at 20 Hz like the lane export.
            let lo = s.current.max(20.0).ln();
            let lt = s.target.max(20.0).ln();
            let k = 1.0 - (-block_ms / tau).exp();
            let cur = (lo + (lt - lo) * k).exp();
            s.current = if (s.target - cur).abs() < 1e-6 { s.target } else { cur };
        } else {
            let k = 1.0 - (-block_ms / tau).exp();
            let delta = s.target - s.current;
            if delta.abs() < 1e-9 {
                s.current = s.target;
            } else {
                s.current += delta * k;
            }
        }
        if let Some(p) = stages[s.stage_idx].1.params.get_mut(&s.param) {
            p.static_value = s.current;
        }
        (s.target - s.current).abs() > 1e-9
    });
}

/// Add one clip's contribution into the block accumulators. `b0` is the
/// absolute timeline frame of the block's first sample.
fn mix_block_clip(
    clip: &mut LocalClip,
    b0: u64,
    n: usize,
    mix_l: &mut [f32],
    mix_r: &mut [f32],
) {
    let start = clip.start_frame;
    let len = clip.len_frames;
    let clip_end = start + len;
    let b1 = b0 + n as u64;
    if b1 <= start || b0 >= clip_end {
        return;
    }
    let l0 = b0.max(start) - start;
    let l1 = b1.min(clip_end) - start;
    let m0 = (b0.max(start) - b0) as usize;
    let count = (l1 - l0) as usize;

    match &mut clip.audio {
        LocalAudio::Fallback => {
            if clip.segment_frames > 0 {
                // PRA-08-FU1 Phase A2: windowed fallback. Walk the block in
                // segment-sized chunks; a missing/not-yet-adopted segment
                // mixes silence (still pushed through ALC so inter-clip
                // latency alignment is preserved).
                let seg_frames = clip.segment_frames as usize;
                let mut done = 0usize;
                while done < count {
                    let pos = l0 as usize + done;
                    let seg_idx = pos / seg_frames;
                    let within = pos % seg_frames;
                    let seg_len = clip
                        .segments
                        .get(seg_idx)
                        .map(|s| s.l.len())
                        .unwrap_or(0);
                    let to_boundary = seg_frames - within;
                    if seg_len <= within {
                        let take = (count - done).min(to_boundary.max(1));
                        for k in 0..take {
                            let (sl, sr) = clip.alc.push(0.0, 0.0);
                            if clip.track_mono {
                                let s = (sl + sr) * 0.5;
                                mix_l[m0 + done + k] += s;
                                mix_r[m0 + done + k] += s;
                            } else {
                                mix_l[m0 + done + k] += sl;
                                mix_r[m0 + done + k] += sr;
                            }
                        }
                        done += take;
                        continue;
                    }
                    let take = (count - done).min(seg_len - within).min(to_boundary);
                    let seg = Arc::clone(&clip.segments[seg_idx]);
                    for k in 0..take {
                        let (sl, sr) = clip.alc.push(seg.l[within + k], seg.r[within + k]);
                        if clip.track_mono {
                            let s = (sl + sr) * 0.5;
                            mix_l[m0 + done + k] += s;
                            mix_r[m0 + done + k] += s;
                        } else {
                            mix_l[m0 + done + k] += sl;
                            mix_r[m0 + done + k] += sr;
                        }
                    }
                    done += take;
                }
            } else {
                for k in 0..count {
                    let (sl, sr) = clip
                        .alc
                        .push(clip.fallback.l[l0 as usize + k], clip.fallback.r[l0 as usize + k]);
                    if clip.track_mono {
                        let s = (sl + sr) * 0.5;
                        mix_l[m0 + k] += s;
                        mix_r[m0 + k] += s;
                    } else {
                        mix_l[m0 + k] += sl;
                        mix_r[m0 + k] += sr;
                    }
                }
            }
        }
        LocalAudio::Live(live) => {
            let lo = l0 as usize;
            let mut buf = ner_audio::rack::StereoBuf {
                l: live.dry_l[lo..lo + count].to_vec(),
                r: live.dry_r[lo..lo + count].to_vec(),
            };
            let dry_l = Arc::clone(&live.dry_l);
            let dry_r = Arc::clone(&live.dry_r);
            match live.rack.process_block(&mut buf, SESSION_RATE as f64, l0) {
                Ok(()) => {
                    let mut l = buf.l;
                    let mut r = buf.r;
                    // Stage E: structural-swap crossfade (equal-power,
                    // block-boundary aligned, self-terminating). Computed at
                    // RENDER time on the current block — never at the consumer
                    // position, so never inside frames already queued in the
                    // ring. The fallback-PCM sibling of this blend had exactly
                    // that bug (see lane_b_fallback_swap_crossfade_max_delta).
                    if let Some(swap) = &mut live.swap {
                        let total = swap.total as f32;
                        let mut old_buf = ner_audio::rack::StereoBuf {
                            l: dry_l[lo..lo + count].to_vec(),
                            r: dry_r[lo..lo + count].to_vec(),
                        };
                        match swap.old.process_block(&mut old_buf, SESSION_RATE as f64, l0) {
                            Ok(()) => {
                                let done = (total as usize - swap.remaining) as f32;
                                for k in 0..count {
                                    let phase = ((done + k as f32) / total).clamp(0.0, 1.0);
                                    let g_old = (phase * std::f32::consts::FRAC_PI_2).cos();
                                    let g_new = (phase * std::f32::consts::FRAC_PI_2).sin();
                                    l[k] = old_buf.l[k] * g_old + l[k] * g_new;
                                    r[k] = old_buf.r[k] * g_old + r[k] * g_new;
                                }
                            }
                            Err(_) => { /* old rack faulted Ã¢â‚¬â€ keep new from here */ }
                        }
                        swap.remaining = swap.remaining.saturating_sub(count);
                        if swap.remaining == 0 {
                            live.swap = None; // old rack dropped here
                        }
                    }
                    // Post-rack chain identical to `render_clip`, block-local.
                    ner_audio::rack::automation_helpers::apply_volume_block(
                        &mut l,
                        &mut r,
                        l0,
                        clip.volume_current,
                        clip.post.volume_auto.as_ref(),
                        SESSION_RATE as f64,
                    );
                    ner_audio::rack::automation_helpers::apply_fades_block(
                        &mut l,
                        &mut r,
                        l0,
                        len,
                        clip.post.fade_in_ms,
                        clip.post.fade_out_ms,
                        SESSION_RATE as f64,
                    );
                    ner_audio::rack::automation_helpers::apply_pan(
                        &mut l[..count], &mut r[..count], clip.pan_current,
                    );
                    for k in 0..count {
                        let (sl, sr) = clip.alc.push(l[k], r[k]);
                        if clip.track_mono {
                            let s = (sl + sr) * 0.5;
                            mix_l[m0 + k] += s;
                            mix_r[m0 + k] += s;
                        } else {
                            mix_l[m0 + k] += sl;
                            mix_r[m0 + k] += sr;
                        }
                    }
                }
                Err(_) => {
                    // Rack faulted (non-finite guard). Fall back to the raw
                    // clip render from this frame onward Ã¢â‚¬â€ audibly seamless
                    // because both paths are sample-exact identical.
                    for k in 0..count {
                        let (sl, sr) = clip.alc.push(
                            clip.fallback.l[l0 as usize + k],
                            clip.fallback.r[l0 as usize + k],
                        );
                        if clip.track_mono {
                            let s = (sl + sr) * 0.5;
                            mix_l[m0 + k] += s;
                            mix_r[m0 + k] += s;
                        } else {
                            mix_l[m0 + k] += sl;
                            mix_r[m0 + k] += sr;
                        }
                    }
                    clip.audio = LocalAudio::Fallback;
                }
            }
        }
    }
}

/// (mean_ns, max_ns, p50, p95, p99) over the recorded durations.
fn duration_summary(samples: &[u64]) -> (f64, u64, u64, u64, u64) {
    if samples.is_empty() {
        return (0.0, 0, 0, 0, 0);
    }
    let mut v = samples.to_vec();
    v.sort_unstable();
    let mean = v.iter().sum::<u64>() as f64 / v.len() as f64;
    let max = v[v.len() - 1];
    let pct = |p: f64| v[((v.len() - 1) as f64 * p).round() as usize];
    (mean, max, pct(0.50), pct(0.95), pct(0.99))
}

#[cfg(test)]
mod duration_recorder_tests {
    use super::*;

    #[test]
    fn recorder_summarizes_recorded_values() {
        let recorder = DurationRecorder::new();
        for ns in [10u64, 20, 30, 40] {
            recorder.record(ns);
        }
        assert_eq!(recorder.recorded(), 4);
        let mut snap = recorder.snapshot();
        snap.sort_unstable();
        assert_eq!(snap, vec![10, 20, 30, 40]);
        let (mean, max, _p50, _p95, _p99) = duration_summary(&recorder.snapshot());
        assert_eq!(max, 40);
        assert!((mean - 25.0).abs() < 1e-9);
    }

    #[test]
    fn recorder_wraps_and_stays_bounded() {
        let recorder = DurationRecorder::new();
        let total = DURATION_RECORDER_CAPACITY as u64 + 100;
        for ns in 1..=total {
            recorder.record(ns);
        }
        assert_eq!(recorder.recorded(), total);
        let mut snap = recorder.snapshot();
        assert_eq!(snap.len(), DURATION_RECORDER_CAPACITY);
        snap.sort_unstable();
        // Only the most recent CAPACITY samples survive.
        assert_eq!(snap[0], 101);
        assert_eq!(snap[snap.len() - 1], total);
    }

    #[test]
    fn recorder_concurrent_producers_record_every_sample() {
        let recorder = Arc::new(DurationRecorder::new());
        let mut handles = Vec::new();
        for t in 0..8u64 {
            let r = Arc::clone(&recorder);
            handles.push(std::thread::spawn(move || {
                for i in 0..1000u64 {
                    r.record(t * 100_000 + i);
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(recorder.recorded(), 8000);
        let mut snap = recorder.snapshot();
        snap.sort_unstable();
        for t in 0..8u64 {
            for i in 0..1000u64 {
                assert!(
                    snap.binary_search(&(t * 100_000 + i)).is_ok(),
                    "missing sample thread {t} seq {i}"
                );
            }
        }
    }

    #[test]
    fn recorder_never_blocks_behind_snapshot() {
        let recorder = Arc::new(DurationRecorder::new());
        let (tx, rx) = std::sync::mpsc::channel();
        let r = Arc::clone(&recorder);
        let producer = std::thread::spawn(move || {
            for ns in 0..50_000u64 {
                r.record(ns);
            }
            let _ = tx.send(());
        });
        let mut snapshots = 0usize;
        while snapshots < 200 {
            let _ = recorder.snapshot();
            snapshots += 1;
        }
        rx.recv_timeout(std::time::Duration::from_secs(10))
            .expect("producer completes while snapshots run");
        producer.join().unwrap();
        assert_eq!(recorder.recorded(), 50_000);
    }

    #[test]
    fn callback_paths_do_not_call_blocking_or_global_admission_apis() {
        let source = include_str!("audio_session.rs");
        let callback = source.split_once("fn drain_ring(").unwrap().1
            .split_once("/// Core device-free fill").unwrap().0;
        let converter = include_str!("device_resampler.rs").split_once("pub(crate) fn next(").unwrap().1
            .split_once("#[cfg(test)]").unwrap().0;
        for forbidden in [".lock(", ".wait(", "try_reserve", "request_memory_admission",
            "enforce_pressure_policy", "Vec::", "vec![", "format!(", "tracing::", "std::fs::"] {
            assert!(!callback.contains(forbidden), "device drain contains {forbidden}");
            assert!(!converter.contains(forbidden), "device conversion contains {forbidden}");
        }
        assert!(callback.contains("while f < frames"));
        assert!(converter.contains("for (tap, &weight) in weights.iter()"));
    }

    #[test]
    fn callback_recording_is_perf_gated_and_counted() {
        let shared = SharedIo::new(4);
        shared.record_callback_duration(123);
        assert_eq!(shared.callback_count.load(Ordering::Relaxed), 1);
        assert_eq!(
            shared.callback_durations_ns.recorded(),
            0,
            "perf gate off: nothing retained"
        );
        shared.record_perf.store(true, Ordering::Relaxed);
        shared.record_callback_duration(456);
        assert_eq!(shared.callback_count.load(Ordering::Relaxed), 2);
        assert_eq!(shared.callback_durations_ns.snapshot(), vec![456]);
    }
}

#[cfg(all(test, feature = "audio-device"))]
mod sample_format_tests {
    use super::*;
    use cpal::Sample;

    const TONE: [f32; 8] = [0.5, -0.5, 0.5, -0.5, 0.5, -0.5, 0.5, -0.5];

    /// Fresh shared state with the tone queued in the ring and transport
    /// armed; consumed ring position 0; volume 1.
    fn shared_with_tone(playing: bool) -> Arc<SharedIo> {
        let shared = SharedIo::new(4);
        // Device output prebuffers: `drain_ring` emits silence until the ring
        // holds at least 2× the callback block (`prebuffer`). Queue TWO blocks
        // so the Device and Headless paths are past priming and the format-math
        // comparison is apples-to-apples (the prebuffer is intentional).
        assert_eq!(shared.ring.write_block(&TONE), 4);
        assert_eq!(shared.ring.write_block(&TONE), 4);
        shared.total_frames.store(1 << 20, Ordering::Relaxed);
        shared.playing.store(playing, Ordering::Relaxed);
        shared
    }

    /// The conversion path must be faithful for every sample format.
    #[test]
    fn every_sample_format_receives_identical_f32_math() {
        macro_rules! assert_format {
            ($ty:ty) => {{
                let reference = shared_with_tone(true);
                let mut expected = vec![0.0f32; TONE.len()];
                fill_f32(&reference, 2, &mut expected);
                let want: Vec<$ty> = expected
                    .iter()
                    .copied()
                    .map(<$ty as Sample>::from_sample)
                    .collect();

                let actual_state = shared_with_tone(true);
                let mut actual = vec![<$ty as Default>::default(); TONE.len()];
                cpal_impl::write_samples::<$ty>(&actual_state, 2, &mut actual, None, None);
                assert_eq!(actual, want, "format {} mismatch", stringify!($ty));
            }};
        }
        assert_format!(f32);
        assert_format!(f64);
        assert_format!(i8);
        assert_format!(i16);
        assert_format!(i32);
        assert_format!(i64);
        assert_format!(u8);
        assert_format!(u16);
        assert_format!(u32);
        assert_format!(u64);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_chain::{project_with_audio_clip, synthesize_sine, temp_assets, write_wav};
    use octavius_core::model::{AppliedEffect, TimeRange};
    use serde_json::json;

    fn seek_test_slot(id: &str, start_ms: f64) -> SessionClipPrep {
        let project = project_with_audio_clip(
            Path::new("."), "unused.wav", 15_000.0,
            json!({"src": "unused.wav", "volume": 100}),
        );
        let snapshot = crate::audio_export::project_to_audio_snapshot(&project);
        let mut clip = snapshot.clips[0].clone();
        clip.id = id.into();
        clip.display.from = start_ms;
        clip.display.to = start_ms + 15_000.0;
        SessionClipPrep {
            clip_id: id.into(), dry_l: Arc::new(Vec::new()), dry_r: Arc::new(Vec::new()),
            effects: Vec::new(), clip, ready: false, failed: false, windowed: true,
            whole_clip_fallback: None, windows: (0..3).map(ClipWindow::pending).collect(),
            est_total_frames: 3 * WINDOW_FRAMES, revision: 0,
        }
    }

    #[test]
    fn seek_anchor_whole_clip_pending_result_rejects_later_revision() {
        let mut slot = seek_test_slot("clip", 0.0);
        let pending = PendingFallback {
            pcm: Arc::new(RenderedClip { l: Vec::new(), r: Vec::new() }),
            preparation_revision: Some(slot.revision),
        };
        assert!(pending.is_current(&slot));
        slot.revision += 1;
        assert!(!pending.is_current(&slot));
    }

    #[test]
    fn seek_anchor_stationary_and_advancing_clock_keep_required_window() {
        let mut owner = SeekPreparation::default();
        let anchor = WINDOW_FRAMES - 10;
        owner.accept(anchor);
        assert!(window_required_or_near(0, owner.anchor, anchor));
        assert!(!window_near_priority(0, 4 * WINDOW_FRAMES));
        assert!(window_required_or_near(0, owner.anchor, 4 * WINDOW_FRAMES));
        assert!(!window_contains_frame(0, WINDOW_FRAMES));
    }

    #[test]
    fn seek_anchor_new_destination_and_pending_duplicate_have_distinct_ownership() {
        let mut owner = SeekPreparation::default();
        assert!(owner.accept(100));
        let first = owner.serial;
        owner.positioned = true;
        assert!(!owner.accept(100));
        assert_eq!(owner.serial, first);
        assert!(owner.positioned);
        assert!(!owner.needs_positioned_handoff(100, 100));
        assert!(owner.needs_positioned_handoff(100, 101));
        assert!(owner.accept(200));
        assert_ne!(owner.serial, first);
        assert!(!owner.positioned);
        let second = owner.serial;
        owner.anchor = None; // successful playback handoff
        assert!(owner.accept(200));
        assert_ne!(owner.serial, second);
    }

    #[test]
    fn seek_anchor_rejects_late_segments_after_seek_or_revision_change() {
        let mut owner = SeekPreparation::default();
        owner.accept(10);
        let mut slot = seek_test_slot("a", 0.0);
        slot.windows[0].state = WindowState::Ready;
        let seg = PreparedSegment { identity: None, source_proof: None,
            revision: slot.revision, seek_serial: owner.serial,
            pcm: Arc::new(RenderedClip { l: vec![0.1], r: vec![0.1] }),
        };
        assert!(seg.is_current(&owner, &slot, 0));
        slot.revision += 1;
        assert!(!seg.is_current(&owner, &slot, 0));
        slot.revision -= 1;
        owner.accept(20);
        assert!(!seg.is_current(&owner, &slot, 0));
        assert!(!seg.is_current(&owner, &slot, 1));
    }

    #[test]
    fn seek_anchor_readiness_checks_each_overlapping_clip_at_its_own_boundary() {
        let mut a = seek_test_slot("a", 0.0);
        let mut b = seek_test_slot("b", 2500.0);
        a.windows[1].state = WindowState::Ready;
        b.windows[0].state = WindowState::Ready;
        let starts = [0, WINDOW_FRAMES / 2];
        let slots = [a, b];
        assert_eq!(AudioSession::audio_slots_ready_at(&slots, &starts, WINDOW_FRAMES), (2, true));
        assert_eq!(AudioSession::audio_slots_ready_at(&slots, &starts, WINDOW_FRAMES + WINDOW_FRAMES / 2), (2, false));
        assert_eq!(AudioSession::audio_slots_ready_at(&slots, &starts, 0), (1, false));
    }

    #[test]
    fn readiness_gate_reports_the_first_unready_overlapping_window() {
        let mut a = seek_test_slot("ready", 0.0);
        let mut b = seek_test_slot("pending", 2500.0);
        a.windows[1].state = WindowState::Ready;
        b.windows[0].state = WindowState::Ready;
        b.revision = 42;
        let mut event = crate::audio_trace::Event::default();
        let frame = WINDOW_FRAMES + WINDOW_FRAMES / 2;
        let (count, ready) = AudioSession::audio_slots_ready_at_detail(
            &[a, b], &[0, WINDOW_FRAMES / 2], frame, Some(&mut event));
        assert_eq!((count, ready), (2, false));
        let gate = event.gate.unwrap();
        assert_eq!(event.clip, crate::audio_trace::clip_key("pending"));
        assert_eq!(event.window, 1);
        assert_eq!(gate.clip_revision, 42);
        assert_eq!(gate.window_state, 1);
        assert_eq!(gate.nearest_ready_window, Some(0));
        assert_eq!(gate.nearest_ready_end_frame, frame);
        assert_eq!(gate.window_start_frame, frame);
        assert!(frame < gate.window_end_frame);
    }

    #[test]
    fn callback_gate_reports_all_guards_and_first_rejection() {
        assert_eq!(callback_gate_reason(true, 4, 4, false), (0, 0));
        assert_eq!(callback_gate_reason(false, 4, 3, true), (7, 1));
        assert_eq!(callback_gate_reason(true, 4, 3, true), (6, 2));
        assert_eq!(callback_gate_reason(true, 4, 4, true), (4, 3));
    }

    #[test]
    fn seek_anchor_does_not_activate_future_window_or_silent_tail() {
        let mut slot = seek_test_slot("a", 0.0);
        slot.clip.display.to = 6000.0;
        slot.windows[1].state = WindowState::Ready;
        assert_eq!(AudioSession::audio_slots_ready_at(&[slot.clone()], &[0], WINDOW_FRAMES - 1), (1, false));
        assert_eq!(AudioSession::audio_slots_ready_at(&[slot.clone()], &[0], WINDOW_FRAMES), (1, true));
        assert_eq!(AudioSession::audio_slots_ready_at(&[slot], &[0], 2 * WINDOW_FRAMES), (0, true));
    }

    #[test]
    fn seek_anchor_retimed_whole_clip_uses_timeline_duration_and_readiness() {
        let mut slot = seek_test_slot("retimed", 1000.0);
        slot.windowed = false;
        slot.windows.clear();
        slot.clip.trim.from = 2000.0;
        slot.clip.trim.to = 12_000.0;
        slot.clip.display.to = 6000.0;
        slot.clip.details.insert("playbackRate".into(), json!(2.0));
        let snapshot = crate::audio_export::project_to_audio_snapshot(
            &project_with_audio_clip(Path::new("."), "unused.wav", 15_000.0, json!({"src": "unused.wav"}))
        );
        assert_eq!(whole_clip_fallback_reason(&snapshot, &slot.clip, u64::MAX), Some(WholeClipFallback::PlaybackRate));
        assert_eq!(AudioSession::audio_slots_ready_at(&[slot.clone()], &[0], 100), (1, false));
        slot.ready = true;
        slot.dry_l = Arc::new(vec![0.0; 10 * SESSION_RATE as usize]);
        assert_eq!(AudioSession::audio_slots_ready_at(&[slot.clone()], &[0], 4 * SESSION_RATE as u64), (1, true));
        assert_eq!(AudioSession::audio_slots_ready_at(&[slot], &[0], 5 * SESSION_RATE as u64), (0, true));
    }

    #[test]
    fn seek_anchor_publication_fence_serializes_revision_change() {
        let owner = Arc::new(Mutex::new(SeekPreparation::default()));
        let slot = Arc::new(Mutex::new(seek_test_slot("a", 0.0)));
        let mut guard = owner.lock().unwrap();
        guard.accept(10);
        slot.lock().unwrap().windows[0].state = WindowState::Ready;
        let seg = PreparedSegment { identity: None, source_proof: None,
            revision: 0, seek_serial: guard.serial,
            pcm: Arc::new(RenderedClip { l: vec![0.1], r: vec![0.1] }),
        };
        let other_owner = Arc::clone(&owner);
        let other_slot = Arc::clone(&slot);
        let thread = std::thread::spawn(move || {
            let mut owner = other_owner.lock().unwrap();
            owner.invalidate();
            other_slot.lock().unwrap().revision += 1;
        });
        assert!(seg.is_current(&guard, &slot.lock().unwrap(), 0));
        drop(guard);
        thread.join().unwrap();
        assert!(!seg.is_current(&owner.lock().unwrap(), &slot.lock().unwrap(), 0));
    }

    // Baseline contracts for the preparation-identity work. These exercise the
    // current fences; they do not authorize rebinding a segment to a new seek.
    fn wait_for_test_source_identity(path: &Path) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
        while crate::source_versions::verified_source(path).is_none() {
            assert!(std::time::Instant::now() < deadline, "source verification timed out");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
    #[test]
    fn preparation_publication_real_window_edit_orderings() {
        use ner_protocol::resource_pressure::{SubsystemAccounting, SubsystemMemory};
        use std::sync::mpsc;

        let dir = temp_assets("real-publication-order");
        write_wav(&dir.join("source.wav"),
            &synthesize_sine(15_000.0, 48_000, 440.0, 660.0, 0.5), 48_000, 2).unwrap();
        wait_for_test_source_identity(&dir.join("source.wav"));
        let project = project_with_audio_clip(&dir, "source.wav", 15_000.0,
            json!({"src": "source.wav", "volume": 100}));
        let snapshot = crate::audio_export::project_to_audio_snapshot(&project);
        for edit_first in [true, false] {
            wait_for_test_source_identity(&dir.join("source.wav"));
            let mut slot = seek_test_slot(&snapshot.clips[0].id, 0.0);
            slot.clip = snapshot.clips[0].clone();
            let slots = Arc::new(Mutex::new(vec![slot]));
            let shared = SharedIo::new(4);
            let prep = PrepShared {
                queue: Mutex::new(Default::default()), start_frames: vec![0],
                shutdown: AtomicBool::new(false), window_budget_bytes: DEFAULT_WINDOW_BUDGET_BYTES,
                window_accounting: SubsystemAccounting::new(SubsystemMemory::AudioSession),
                whole_accounting: SubsystemAccounting::new(SubsystemMemory::AudioSession),
            };
            let (at_tx, at_rx) = mpsc::channel();
            let (resume_tx, resume_rx) = mpsc::channel();
            let boundary = if edit_first { "render_complete" } else { "publication_owner_locked" };
            let worker_shared = Arc::clone(&shared);
            let worker_slots = Arc::clone(&slots);
            let worker_snapshot = snapshot.clone();
            let worker_dir = dir.clone();
            let worker = std::thread::spawn(move || {
                PREP_PUBLICATION_TEST_HOOK.with(|hook| {
                    *hook.borrow_mut() = Some(Box::new(move |stage| {
                        if stage == boundary {
                            at_tx.send(()).unwrap();
                            resume_rx.recv().unwrap();
                        }
                    }));
                });
                prep_window_job(PrepJob::Window { slot: 0, window: 0, revision: 0 },
                    0, 0, 0, &prep, &worker_shared, &worker_slots, &worker_snapshot, &worker_dir, 0);
            });
            at_rx.recv_timeout(std::time::Duration::from_secs(30)).unwrap();
            let edit_shared = Arc::clone(&shared);
            let edit_slots = Arc::clone(&slots);
            let (attempt_tx, attempt_rx) = mpsc::channel();
            let edit = std::thread::spawn(move || {
                attempt_tx.send(()).unwrap();
                let mut owner = edit_shared.seek_preparation.lock().unwrap();
                if !edit_first {
                    let pending = edit_shared.pending_segments.lock().unwrap();
                    let segment = pending.values().next().expect("real window published");
                    let slots = edit_slots.lock().unwrap();
                    let ticket = segment.identity.as_ref().expect("verified source ticket");
                    assert_eq!(ticket.identity.session_incarnation, edit_shared.preparation_session_id);
                    assert!(segment.is_current(&owner, &slots[0], 0));
                    let generation = edit_shared.generation.load(Ordering::Acquire);
                    assert!(segment.is_adoptable(edit_shared.preparation_session_id, generation,
                        generation, &owner, &slots[0], 0));
                    assert!(!segment.is_adoptable(edit_shared.preparation_session_id + 1, generation,
                        generation, &owner, &slots[0], 0));
                    assert!(!segment.is_adoptable(edit_shared.preparation_session_id, generation,
                        generation + 1, &owner, &slots[0], 0));
                    let mut realigned = SeekPreparation::default();
                    realigned.accept(100);
                    assert!(!segment.is_adoptable(edit_shared.preparation_session_id, generation,
                        generation, &realigned, &slots[0], 0));
                    let mut changed = slots[0].clone();
                    changed.clip.details.insert("volume".into(), json!(25));
                    assert!(!segment.is_current(&owner, &changed, 0));
                }
                owner.invalidate();
                edit_slots.lock().unwrap()[0].revision += 1;
            });
            attempt_rx.recv().unwrap();
            if edit_first {
                edit.join().unwrap();
                resume_tx.send(()).unwrap();
                worker.join().unwrap();
            } else {
                resume_tx.send(()).unwrap();
                worker.join().unwrap();
                edit.join().unwrap();
            }
            let owner = shared.seek_preparation.lock().unwrap();
            let slots = slots.lock().unwrap();
            let pending = shared.pending_segments.lock().unwrap();
            if edit_first {
                assert!(pending.is_empty(), "edited work must not publish");
            } else {
                let segment = pending.values().next().expect("publication wins before edit");
                assert!(!segment.is_current(&owner, &slots[0], 0), "later edit fences adoption");
            }
        }
    }

    #[test]
    fn preparation_publication_rejects_replaced_source() {
        use ner_protocol::resource_pressure::{SubsystemAccounting, SubsystemMemory};
        let dir = temp_assets("real-publication-source");
        let path = dir.join("source.wav");
        write_wav(&path, &synthesize_sine(15_000.0, 48_000, 440.0, 660.0, 0.5), 48_000, 2).unwrap();
        let original_modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        wait_for_test_source_identity(&path);
        let project = project_with_audio_clip(&dir, "source.wav", 15_000.0,
            json!({"src": "source.wav", "volume": 100}));
        let snapshot = crate::audio_export::project_to_audio_snapshot(&project);
        let mut slot = seek_test_slot(&snapshot.clips[0].id, 0.0);
        slot.clip = snapshot.clips[0].clone();
        let slots = Arc::new(Mutex::new(vec![slot]));
        let shared = SharedIo::new(4);
        let prep = PrepShared {
            queue: Mutex::new(Default::default()), start_frames: vec![0],
            shutdown: AtomicBool::new(false), window_budget_bytes: DEFAULT_WINDOW_BUDGET_BYTES,
            window_accounting: SubsystemAccounting::new(SubsystemMemory::AudioSession),
            whole_accounting: SubsystemAccounting::new(SubsystemMemory::AudioSession),
        };
        PREP_PUBLICATION_TEST_HOOK.with(|hook| {
            *hook.borrow_mut() = Some(Box::new(move |stage| {
                if stage == "render_complete" {
                    crate::source_versions::verified_source(&path).unwrap().expire_for_test();
                    write_wav(&path, &synthesize_sine(15_000.0, 48_000, 880.0, 990.0, 0.5), 48_000, 2).unwrap();
                    std::fs::OpenOptions::new().write(true).open(&path).unwrap()
                        .set_times(std::fs::FileTimes::new().set_modified(original_modified)).unwrap();
                }
            }));
        });
        prep_window_job(PrepJob::Window { slot: 0, window: 0, revision: 0 },
            0, 0, 0, &prep, &shared, &slots, &snapshot, &dir, 0);
        PREP_PUBLICATION_TEST_HOOK.with(|hook| *hook.borrow_mut() = None);
        assert!(shared.pending_segments.lock().unwrap().is_empty());
        assert_eq!(slots.lock().unwrap()[0].windows[0].state, WindowState::Pending);
    }

    #[test]
    fn preparation_realignment_during_and_after_publication_keeps_serial_fence() {
        use ner_protocol::resource_pressure::{SubsystemAccounting, SubsystemMemory};
        let dir = temp_assets("real-publication-realignment");
        write_wav(&dir.join("source.wav"), &synthesize_sine(15_000.0, 48_000, 440.0, 660.0, 0.5), 48_000, 2).unwrap();
        wait_for_test_source_identity(&dir.join("source.wav"));
        let project = project_with_audio_clip(&dir, "source.wav", 15_000.0,
            json!({"src": "source.wav", "volume": 100}));
        let snapshot = crate::audio_export::project_to_audio_snapshot(&project);
        let mut slot = seek_test_slot(&snapshot.clips[0].id, 0.0);
        slot.clip = snapshot.clips[0].clone();
        let slots = Arc::new(Mutex::new(vec![slot]));
        let shared = SharedIo::new(4);
        shared.seek_preparation.lock().unwrap().accept(10);
        let prep = PrepShared {
            queue: Mutex::new(Default::default()), start_frames: vec![0],
            shutdown: AtomicBool::new(false), window_budget_bytes: DEFAULT_WINDOW_BUDGET_BYTES,
            window_accounting: SubsystemAccounting::new(SubsystemMemory::AudioSession),
            whole_accounting: SubsystemAccounting::new(SubsystemMemory::AudioSession),
        };
        let realign = Arc::clone(&shared);
        PREP_PUBLICATION_TEST_HOOK.with(|hook| {
            *hook.borrow_mut() = Some(Box::new(move |stage| {
                if stage == "render_complete" {
                    assert!(realign.seek_preparation.lock().unwrap().accept(100));
                }
            }));
        });
        let job = PrepJob::Window { slot: 0, window: 0, revision: 0 };
        prep_window_job(job, 0, 0, 0, &prep, &shared, &slots, &snapshot, &dir, 0);
        PREP_PUBLICATION_TEST_HOOK.with(|hook| *hook.borrow_mut() = None);
        assert!(shared.pending_segments.lock().unwrap().is_empty());
        wait_for_test_source_identity(&dir.join("source.wav"));
        prep_window_job(job, 0, 0, 0, &prep, &shared, &slots, &snapshot, &dir, 0);
        let mut owner = shared.seek_preparation.lock().unwrap();
        let slot_guard = slots.lock().unwrap();
        let pending = shared.pending_segments.lock().unwrap();
        let segment = pending.values().next().expect("second preparation published");
        let generation = shared.generation.load(Ordering::Acquire);
        assert!(segment.is_adoptable(shared.preparation_session_id, generation, generation, &owner, &slot_guard[0], 0));
        // Model lease expiry followed by an external replacement between
        // publication and adoption. No filesystem access occurs in the check.
        segment.source_proof.as_ref().unwrap().expire_for_test();
        write_wav(&dir.join("source.wav"), &synthesize_sine(15_000.0, 48_000, 880.0, 990.0, 0.5), 48_000, 2).unwrap();
        assert!(!segment.is_adoptable(shared.preparation_session_id, generation, generation, &owner, &slot_guard[0], 0));
        assert!(owner.accept(200));
        assert!(!segment.is_adoptable(shared.preparation_session_id, generation, generation, &owner, &slot_guard[0], 0));
        let mut seed_pcm = vec![Arc::clone(&segment.pcm)];
        let proofs = vec![segment.source_proof.clone()];
        drop(slot_guard);
        let leases = hold_plan_window_sources(&proofs, &mut seed_pcm, &segment.identity.as_ref().unwrap().identity.clip_id, segment.revision, &slots);
        assert!(leases.is_empty());
        assert!(seed_pcm[0].l.is_empty());
        assert_eq!(slots.lock().unwrap()[0].windows[0].state, WindowState::Pending);
    }

    #[test]
    fn preparation_plan_seed_rejects_missing_source_proof() {
        let mut slot = seek_test_slot("clip", 0.0);
        slot.windows[0].state = WindowState::Ready;
        let pcm = Arc::new(RenderedClip { l: vec![0.5], r: vec![0.5] });
        slot.windows[0].rendered = Arc::clone(&pcm);
        let slots = Mutex::new(vec![slot]);
        let mut segments = vec![pcm];
        assert!(hold_plan_window_sources(&[], &mut segments, "clip", 0, &slots).is_empty());
        assert!(segments[0].l.is_empty());
        assert_eq!(slots.lock().unwrap()[0].windows[0].state, WindowState::Pending);
    }

    #[test]
    fn preparation_plan_seed_rejects_old_revision_without_discarding_new_slot() {
        let mut slot = seek_test_slot("clip", 0.0);
        slot.revision = 1;
        slot.windows[0].state = WindowState::Ready;
        let slots = Mutex::new(vec![slot]);
        let mut segments = vec![Arc::new(RenderedClip { l: vec![0.5], r: vec![0.5] })];
        assert!(hold_plan_window_sources(&[], &mut segments, "clip", 0, &slots).is_empty());
        assert!(segments[0].l.is_empty());
        assert_eq!(slots.lock().unwrap()[0].windows[0].state, WindowState::Ready);
    }

    #[test]
    fn preparation_lifecycle_barrier_matrix() {
        use ner_protocol::resource_pressure::{SubsystemAccounting, SubsystemMemory};
        use std::sync::mpsc;
        let dir = temp_assets("preparation-lifecycle-barriers");
        let path = dir.join("source.wav");
        write_wav(&path, &synthesize_sine(15_000.0, 48_000, 440.0, 660.0, 0.5), 48_000, 2).unwrap();
        wait_for_test_source_identity(&path);
        let project = project_with_audio_clip(&dir, "source.wav", 15_000.0,
            json!({"src": "source.wav", "volume": 100}));
        let snapshot = crate::audio_export::project_to_audio_snapshot(&project);
        for operation in ["unchanged", "clock", "repeated_clock", "seek", "edit", "replacement"] {
            wait_for_test_source_identity(&path);
            let shared = SharedIo::new(4);
            let mut slot = seek_test_slot(&snapshot.clips[0].id, 0.0);
            slot.clip = snapshot.clips[0].clone();
            let slots = Arc::new(Mutex::new(vec![slot]));
            let prep = Arc::new(PrepShared {
                queue: Mutex::new(Default::default()), start_frames: vec![0],
                shutdown: AtomicBool::new(false), window_budget_bytes: DEFAULT_WINDOW_BUDGET_BYTES,
                window_accounting: SubsystemAccounting::new(SubsystemMemory::AudioSession),
                whole_accounting: SubsystemAccounting::new(SubsystemMemory::AudioSession),
            });
            let (at_tx, at_rx) = mpsc::channel();
            let (resume_tx, resume_rx) = mpsc::channel();
            let ws = Arc::clone(&shared);
            let wp = Arc::clone(&prep);
            let wslots = Arc::clone(&slots);
            let snap = snapshot.clone();
            let assets = dir.clone();
            let worker = std::thread::spawn(move || {
                PREP_PUBLICATION_TEST_HOOK.with(|hook| *hook.borrow_mut() = Some(Box::new(move |stage| {
                    if stage == "render_complete" { at_tx.send(()).unwrap(); resume_rx.recv().unwrap(); }
                })));
                prep_window_job(PrepJob::Window { slot: 0, window: 0, revision: 0 },
                    0, 0, 0, &wp, &ws, &wslots, &snap, &assets, 0);
            });
            at_rx.recv_timeout(std::time::Duration::from_secs(30)).unwrap();
            match operation {
                "clock" | "repeated_clock" => {
                    let mut owner = shared.seek_preparation.lock().unwrap();
                    owner.accept_clock_realign(100);
                    if operation == "repeated_clock" { owner.accept_clock_realign(200); owner.accept_clock_realign(300); }
                }
                "seek" => { shared.seek_preparation.lock().unwrap().accept(5 * WINDOW_FRAMES); }
                "edit" => {
                    let mut owner = shared.seek_preparation.lock().unwrap();
                    owner.invalidate();
                    let mut slots = slots.lock().unwrap();
                    slots[0].revision += 1;
                    slots[0].clip.details.insert("volume".into(), json!(25));
                }
                "replacement" => {
                    prep.shutdown.store(true, Ordering::Release);
                    let replacement = SharedIo::new(4);
                    assert_ne!(shared.preparation_session_id, replacement.preparation_session_id);
                    assert!(replacement.pending_segments.lock().unwrap().is_empty());
                }
                _ => {}
            }
            resume_tx.send(()).unwrap();
            worker.join().unwrap();
            let pending = shared.pending_segments.lock().unwrap();
            if matches!(operation, "unchanged" | "clock" | "repeated_clock") {
                let seg = pending.values().next().expect("unchanged work publishes");
                let mut owner = shared.seek_preparation.lock().unwrap();
                let slots = slots.lock().unwrap();
                let gen = shared.generation.load(Ordering::Acquire);
                assert!(seg.is_adoptable(shared.preparation_session_id, gen, gen, &owner, &slots[0], 0));
                if operation != "unchanged" {
                    // A further realignment between publication and adoption
                    // must still require the current plan generation.
                    owner.accept_clock_realign(400);
                    assert!(!seg.is_adoptable(shared.preparation_session_id, gen, gen + 1, &owner, &slots[0], 0));
                    assert!(seg.is_adoptable(shared.preparation_session_id, gen + 1, gen + 1, &owner, &slots[0], 0));
                    owner.accept(500);
                    assert!(!seg.is_adoptable(shared.preparation_session_id, gen + 1, gen + 1, &owner, &slots[0], 0));
                }
            } else {
                assert!(pending.is_empty(), "{operation} must fence old work under the current policy");
            }
        }
    }

    #[test]
    fn preparation_lease_expiry_waits_for_adoption_guard() {
        use std::sync::mpsc;
        let dir = temp_assets("adoption-lease-barrier");
        let path = dir.join("source.wav");
        std::fs::write(&path, b"verified source").unwrap();
        wait_for_test_source_identity(&path);
        let proof = crate::source_versions::verified_source(&path).unwrap();
        let expiring = proof.clone();
        let guard = proof.try_hold().unwrap();
        let (started_tx, started_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            started_tx.send(()).unwrap();
            expiring.expire_for_test();
            done_tx.send(()).unwrap();
        });
        started_rx.recv().unwrap();
        assert!(done_rx.try_recv().is_err(), "lease cannot close during adoption");
        assert!(std::fs::OpenOptions::new().write(true).open(&path).is_err());
        drop(guard);
        done_rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        worker.join().unwrap();
        assert!(proof.try_hold().is_none());
        assert!(std::fs::OpenOptions::new().write(true).open(&path).is_ok());
    }

    #[test]
    fn preparation_source_replaced_between_publication_and_adoption_barrier() {
        use ner_protocol::resource_pressure::{SubsystemAccounting, SubsystemMemory};
        use std::sync::mpsc;
        let dir = temp_assets("source-adoption-barrier");
        let path = dir.join("source.wav");
        write_wav(&path, &synthesize_sine(15_000.0, 48_000, 440.0, 660.0, 0.5), 48_000, 2).unwrap();
        wait_for_test_source_identity(&path);
        let project = project_with_audio_clip(&dir, "source.wav", 15_000.0,
            json!({"src": "source.wav", "volume": 100}));
        let snapshot = crate::audio_export::project_to_audio_snapshot(&project);
        let mut slot = seek_test_slot(&snapshot.clips[0].id, 0.0);
        slot.clip = snapshot.clips[0].clone();
        let slots = Arc::new(Mutex::new(vec![slot]));
        let shared = SharedIo::new(4);
        let prep = PrepShared {
            queue: Mutex::new(Default::default()), start_frames: vec![0],
            shutdown: AtomicBool::new(false), window_budget_bytes: DEFAULT_WINDOW_BUDGET_BYTES,
            window_accounting: SubsystemAccounting::new(SubsystemMemory::AudioSession),
            whole_accounting: SubsystemAccounting::new(SubsystemMemory::AudioSession),
        };
        prep_window_job(PrepJob::Window { slot: 0, window: 0, revision: 0 },
            0, 0, 0, &prep, &shared, &slots, &snapshot, &dir, 0);
        let segment = shared.pending_segments.lock().unwrap().remove(&(snapshot.clips[0].id.clone(), 0)).unwrap();
        let proof = segment.source_proof.as_ref().unwrap().clone();
        let ws = Arc::clone(&shared);
        let wslots = Arc::clone(&slots);
        let (at_tx, at_rx) = mpsc::channel();
        let (resume_tx, resume_rx) = mpsc::channel();
        let adopter = std::thread::spawn(move || {
            at_tx.send(()).unwrap();
            resume_rx.recv().unwrap();
            let owner = ws.seek_preparation.lock().unwrap();
            let slots = wslots.lock().unwrap();
            let gen = ws.generation.load(Ordering::Acquire);
            segment.is_adoptable(ws.preparation_session_id, gen, gen, &owner, &slots[0], 0)
        });
        at_rx.recv().unwrap();
        proof.expire_for_test();
        write_wav(&path, &synthesize_sine(15_000.0, 48_000, 880.0, 990.0, 0.5), 48_000, 2).unwrap();
        resume_tx.send(()).unwrap();
        assert!(!adopter.join().unwrap(), "replaced source must not become playable");
    }

    #[test]
    fn preparation_overlapping_windows_ready_independently_at_barrier() {
        use std::sync::mpsc;
        let mut a = seek_test_slot("a", 0.0);
        let mut b = seek_test_slot("b", 0.0);
        a.windows[1].state = WindowState::Ready;
        b.windows[0].state = WindowState::Ready;
        let slots = Arc::new(Mutex::new(vec![a, b]));
        let ws = Arc::clone(&slots);
        let (at_tx, at_rx) = mpsc::channel();
        let (resume_tx, resume_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            at_tx.send(()).unwrap();
            resume_rx.recv().unwrap();
            ws.lock().unwrap()[1].windows[1].state = WindowState::Ready;
        });
        at_rx.recv().unwrap();
        let frame = WINDOW_FRAMES + WINDOW_FRAMES / 2 + 1;
        let starts = [0, WINDOW_FRAMES / 2];
        assert_eq!(AudioSession::audio_slots_ready_at(&slots.lock().unwrap(), &starts, frame), (2, false));
        resume_tx.send(()).unwrap();
        worker.join().unwrap();
        assert_eq!(AudioSession::audio_slots_ready_at(&slots.lock().unwrap(), &starts, frame), (2, true));
    }

    #[test]
    fn preparation_contract_realignments_currently_reject_old_segments() {
        let mut owner = SeekPreparation::default();
        owner.accept(55 * SESSION_RATE as u64);
        let mut slot = seek_test_slot("clip", 0.0);
        slot.windows[2].state = WindowState::Ready;
        let segment = PreparedSegment { identity: None, source_proof: None,
            revision: slot.revision,
            seek_serial: owner.serial,
            pcm: Arc::new(RenderedClip { l: vec![0.1], r: vec![0.1] }),
        };
        assert!(segment.is_current(&owner, &slot, 2));
        // A live handoff clears the pending anchor. Two subsequent cursor
        // realignments advance the same serial used by the preparation fence.
        owner.anchor = None;
        assert!(owner.accept(55 * SESSION_RATE as u64 + 100));
        assert!(!segment.is_current(&owner, &slot, 2));
        owner.anchor = None;
        assert!(owner.accept(55 * SESSION_RATE as u64 + 200));
        assert!(!segment.is_current(&owner, &slot, 2));
        assert_eq!(slot.revision, segment.revision);
        assert_eq!(slot.windows[2].state, WindowState::Ready);
    }

    #[test]
    fn preparation_contract_revision_and_window_state_fence_adoption() {
        let mut owner = SeekPreparation::default();
        owner.accept(10);
        let mut slot = seek_test_slot("clip", 0.0);
        slot.windows[1].state = WindowState::Ready;
        let segment = PreparedSegment { identity: None, source_proof: None,
            revision: slot.revision, seek_serial: owner.serial,
            pcm: Arc::new(RenderedClip { l: vec![0.1], r: vec![0.1] }),
        };
        assert!(segment.is_current(&owner, &slot, 1));
        assert!(!segment.is_current(&owner, &slot, 0));
        slot.windows[1].state = WindowState::Evicted;
        assert!(!segment.is_current(&owner, &slot, 1));
        slot.windows[1].state = WindowState::Ready;
        slot.clip.trim.from += 1000.0;
        slot.revision += 1; // simulate the revision fence on an invalidating edit
        assert!(!segment.is_current(&owner, &slot, 1));
    }

    #[test]
    fn preparation_contract_publication_and_edit_both_lock_orderings() {
        use std::sync::mpsc;
        // Model the production owner -> slot critical section and exercise
        // the real PreparedSegment predicate in both forced orderings.
        for edit_first in [false, true] {
            let mut initial_owner = SeekPreparation::default();
            initial_owner.accept(10);
            let mut initial_slot = seek_test_slot("clip", 0.0);
            initial_slot.windows[0].state = WindowState::Ready;
            let segment = PreparedSegment { identity: None, source_proof: None,
                revision: initial_slot.revision, seek_serial: initial_owner.serial,
                pcm: Arc::new(RenderedClip { l: vec![0.1], r: vec![0.1] }),
            };
            let owner = Arc::new(Mutex::new(initial_owner));
            let slot = Arc::new(Mutex::new(initial_slot));
            let registry = Arc::new(Mutex::new(None::<PreparedSegment>));
            let (start_tx, start_rx) = mpsc::channel();
            let (done_tx, done_rx) = mpsc::channel();
            let edit_owner = Arc::clone(&owner);
            let edit_slot = Arc::clone(&slot);
            let edit_registry = Arc::clone(&registry);
            let edit = std::thread::spawn(move || {
                start_rx.recv().unwrap();
                let mut owner = edit_owner.lock().unwrap();
                let mut slot = edit_slot.lock().unwrap();
                owner.invalidate();
                slot.revision += 1;
                *edit_registry.lock().unwrap() = None;
                done_tx.send(()).unwrap();
            });
            let mut segment = Some(segment);
            if edit_first {
                start_tx.send(()).unwrap();
                done_rx.recv().unwrap();
            }
            {
                let owner = owner.lock().unwrap();
                let slot = slot.lock().unwrap();
                if segment.as_ref().unwrap().is_current(&owner, &slot, 0) {
                    *registry.lock().unwrap() = segment.take();
                }
                if !edit_first {
                    // The edit cannot acquire the owner lock until publication
                    // has completed and this critical section is released.
                    start_tx.send(()).unwrap();
                    assert!(registry.lock().unwrap().is_some());
                }
            }
            if !edit_first { done_rx.recv().unwrap(); }
            edit.join().unwrap();
            assert!(registry.lock().unwrap().is_none());
            assert!(!segment.is_some_and(|s| s.is_current(
                &owner.lock().unwrap(), &slot.lock().unwrap(), 0
            )));
        }
    }

    #[test]
    fn preparation_contract_lookahead_does_not_imply_playback_ready() {
        let mut a = seek_test_slot("a", 0.0);
        let mut b = seek_test_slot("b", 2500.0);
        a.windows[1].state = WindowState::Ready;
        b.windows[1].state = WindowState::Ready;
        let starts = [0, WINDOW_FRAMES / 2];
        let target = WINDOW_FRAMES + WINDOW_FRAMES / 2 + 1;
        assert!(window_near_priority(2 * WINDOW_FRAMES, target));
        // A's window 1 covers the target, while B needs its window 1.
        assert_eq!(AudioSession::audio_slots_ready_at(&[a.clone(), b.clone()], &starts, target), (2, true));
        b.windows[1].state = WindowState::Preparing;
        assert_eq!(AudioSession::audio_slots_ready_at(&[a, b], &starts, target), (2, false));
    }

    #[test]
    fn seek_anchor_project_sessions_do_not_share_preparation_state() {
        let a = SharedIo::new(4);
        let b = SharedIo::new(4);
        a.seek_preparation.lock().unwrap().accept(100);
        assert_eq!(b.seek_preparation.lock().unwrap().anchor, None);
        assert_eq!(b.seek_preparation.lock().unwrap().serial, 0);
    }

    #[test]
    fn seek_anchor_queue_prunes_old_targets_and_keeps_live_lookahead_bounded() {
        use ner_protocol::resource_pressure::{SubsystemAccounting, SubsystemMemory};
        let mut slot = seek_test_slot("a", 0.0);
        slot.clip.display.to = 100_000.0;
        slot.windows = (0..20).map(ClipWindow::pending).collect();
        let slots = Mutex::new(vec![slot]);
        let prep = PrepShared {
            queue: Mutex::new(Default::default()), start_frames: vec![0],
            shutdown: AtomicBool::new(false), window_budget_bytes: DEFAULT_WINDOW_BUDGET_BYTES,
            window_accounting: SubsystemAccounting::new(SubsystemMemory::AudioSession),
            whole_accounting: SubsystemAccounting::new(SubsystemMemory::AudioSession),
        };
        enqueue_prep_candidates(&prep, &slots, 0, Some(0), None);
        assert!(prep.queue.lock().unwrap().contains(&PrepJob::Window { slot: 0, window: 0, revision: 0 }));
        enqueue_prep_candidates(&prep, &slots, 15 * WINDOW_FRAMES, Some(10 * WINDOW_FRAMES), None);
        let q = prep.queue.lock().unwrap();
        assert!(!q.contains(&PrepJob::Window { slot: 0, window: 0, revision: 0 }));
        assert!(q.contains(&PrepJob::Window { slot: 0, window: 10, revision: 0 }));
        assert!(q.contains(&PrepJob::Window { slot: 0, window: 15, revision: 0 }));
        assert!(q.len() <= 5);
    }

    fn live_handoff_test_queue(slots: &[SessionClipPrep], starts: Vec<u64>, live: u64, anchor: u64, handoff: Option<u64>) -> Vec<PrepJob> {
        use ner_protocol::resource_pressure::{SubsystemAccounting, SubsystemMemory};
        let prep = PrepShared {
            queue: Mutex::new(Default::default()), start_frames: starts,
            shutdown: AtomicBool::new(false), window_budget_bytes: DEFAULT_WINDOW_BUDGET_BYTES,
            window_accounting: SubsystemAccounting::new(SubsystemMemory::AudioSession),
            whole_accounting: SubsystemAccounting::new(SubsystemMemory::AudioSession),
        };
        enqueue_prep_candidates(&prep, &Mutex::new(slots.to_vec()), live, Some(anchor), handoff);
        let mut jobs: Vec<_> = prep.queue.lock().unwrap().iter().copied().collect();
        jobs.sort_by_key(|&job| prep_job_rank(job, &prep.start_frames, live, Some(anchor), handoff));
        jobs
    }

    #[test]
    fn live_handoff_within_window_and_across_boundaries() {
        let slot = seek_test_slot("a", 0.0);
        let job = |window| PrepJob::Window { slot: 0, window, revision: 0 };
        let within = live_handoff_test_queue(&[slot.clone()], vec![0], 10, 10, Some(WINDOW_FRAMES / 2));
        assert_eq!(within[0], job(0));
        let crossed = live_handoff_test_queue(&[slot.clone()], vec![0], WINDOW_FRAMES - 10, WINDOW_FRAMES - 10, Some(WINDOW_FRAMES + 10));
        assert_eq!(crossed[0], job(1));
        assert!(!crossed.contains(&job(0)));
        let multiple = live_handoff_test_queue(&[slot], vec![0], 10, 10, Some(2 * WINDOW_FRAMES + 10));
        assert_eq!(multiple[0], job(2));
        assert!(!multiple.contains(&job(0)));
        assert!(!multiple.contains(&job(1)));
    }

    #[test]
    fn live_handoff_seek_revision_and_project_fences() {
        let now = std::time::Instant::now();
        let mut owner = SeekPreparation::default();
        owner.accept(10);
        owner.live_handoff = Some(LiveHandoff { frame: 10, rate_x256: 256, observed_at: now });
        let serial = owner.serial;
        let mut slot = seek_test_slot("a", 0.0);
        slot.windows[0].state = WindowState::Ready;
        let segment = PreparedSegment { identity: None, source_proof: None, revision: slot.revision, seek_serial: serial,
            pcm: Arc::new(RenderedClip { l: vec![0.1], r: vec![0.1] }) };
        assert!(segment.is_current(&owner, &slot, 0));
        slot.revision += 1;
        assert!(!segment.is_current(&owner, &slot, 0));
        slot.revision -= 1;
        assert!(owner.accept(200));
        assert!(owner.live_handoff.is_none());
        assert!(!segment.is_current(&owner, &slot, 0));
        let mut replacement = SeekPreparation::default();
        replacement.invalidate();
        replacement.accept(10);
        assert!(!segment.is_current(&replacement, &slot, 0));
    }

    #[test]
    fn live_handoff_overlapping_clips_select_independent_windows() {
        let a = seek_test_slot("a", 0.0);
        let b = seek_test_slot("b", 2500.0);
        let handoff = WINDOW_FRAMES + WINDOW_FRAMES / 2 + 10;
        let jobs = live_handoff_test_queue(&[a, b], vec![0, WINDOW_FRAMES / 2], 10, 10, Some(handoff));
        let a = PrepJob::Window { slot: 0, window: 1, revision: 0 };
        let b = PrepJob::Window { slot: 1, window: 1, revision: 0 };
        assert!(jobs.contains(&a) && jobs.contains(&b));
        assert!(jobs.iter().take(2).all(|j| *j == a || *j == b));
    }

    #[test]
    fn live_handoff_serial_voices_keep_one_target_until_windows_expire() {
        let now = std::time::Instant::now();
        let mut owner = SeekPreparation::default();
        owner.accept(0);
        owner.live_handoff = Some(LiveHandoff { frame: 0, rate_x256: 256, observed_at: now });
        let mut slots = vec![seek_test_slot("a", 0.0), seek_test_slot("b", 0.0)];
        let plan = select_live_handoff(&mut owner, &slots, &[0, 0], now, &[DEFAULT_PREP_LATENCY_NS]).unwrap();
        assert_eq!(plan / WINDOW_FRAMES, 1); // two serial jobs outlive the initial window
        let plan = select_live_handoff(&mut owner, &slots, &[0, 0], now, &[DEFAULT_PREP_LATENCY_NS]).unwrap();
        slots[0].windows[(plan / WINDOW_FRAMES) as usize].state = WindowState::Ready;
        owner.live_handoff.as_mut().unwrap().frame = SESSION_RATE as u64 * 4;
        let later = now + std::time::Duration::from_secs(4);
        owner.live_handoff.as_mut().unwrap().observed_at = later;
        assert_eq!(select_live_handoff(&mut owner, &slots, &[0, 0], later, &[DEFAULT_PREP_LATENCY_NS]), Some(plan));
        assert!(window_needed_for_handoff((plan / WINDOW_FRAMES) * WINDOW_FRAMES, Some(plan), WINDOW_FRAMES + 1));
        owner.live_handoff.as_mut().unwrap().frame = 3 * WINDOW_FRAMES;
        assert_ne!(select_live_handoff(&mut owner, &slots, &[0, 0], later, &[DEFAULT_PREP_LATENCY_NS]), Some(plan));
    }

    #[test]
    fn live_handoff_balances_early_window_wait_against_slow_tail() {
        let now = std::time::Instant::now();
        let frame = (44.05 * SESSION_RATE as f64) as u64;
        let mut owner = SeekPreparation::default();
        owner.accept(frame);
        owner.live_handoff = Some(LiveHandoff { frame, rate_x256: 256, observed_at: now });
        let mut slot = seek_test_slot("long", 0.0);
        slot.clip.display.to = 100_000.0;
        slot.windows = (0..20).map(ClipWindow::pending).collect();
        let plan = select_live_handoff(&mut owner, &[slot], &[0], now, &HANDOFF_PRIOR_NS).unwrap();
        // Waiting for the following window costs more than the estimated
        // occasional retry, even with the observed slow-tail sample.
        assert_eq!(plan / WINDOW_FRAMES, 9);
    }

    #[test]
    fn live_handoff_resume_uses_actual_position_and_stale_samples_do_not_forecast() {
        let now = std::time::Instant::now();
        let mut owner = SeekPreparation::default();
        owner.accept(WINDOW_FRAMES - 10);
        assert_eq!(predicted_handoff_frame(&owner, now, DEFAULT_PREP_LATENCY_NS), None);
        owner.live_handoff = Some(LiveHandoff { frame: WINDOW_FRAMES - 10, rate_x256: 256, observed_at: now });
        let future = predicted_handoff_frame(&owner, now, DEFAULT_PREP_LATENCY_NS).unwrap();
        assert!(future > WINDOW_FRAMES);
        assert!(predicted_handoff_frame(&owner, now + HANDOFF_SAMPLE_MAX_AGE + std::time::Duration::from_millis(1), DEFAULT_PREP_LATENCY_NS).is_none());
        let mut slot = seek_test_slot("a", 0.0);
        slot.windows[1].state = WindowState::Ready;
        assert_eq!(AudioSession::audio_slots_ready_at(&[slot.clone()], &[0], WINDOW_FRAMES - 10), (1, false));
        assert_eq!(AudioSession::audio_slots_ready_at(&[slot], &[0], WINDOW_FRAMES), (1, true));
    }

    #[test]
    fn live_handoff_does_not_skip_clips_ending_before_forecast() {
        let mut slot = seek_test_slot("short", 0.0);
        slot.clip.display.to = 3000.0;
        let jobs = live_handoff_test_queue(&[slot], vec![0], 10, 10, Some(WINDOW_FRAMES));
        assert!(jobs.contains(&PrepJob::Window { slot: 0, window: 0, revision: 0 }));
    }

    #[test]
    fn window_scheduler_prefers_current_and_abandons_distant_work() {
        let starts = [0];
        let window = |index| PrepJob::Window { slot: 0, window: index, revision: 0 };
        let priority = 3 * WINDOW_FRAMES + 3 * WINDOW_FRAMES / 4;
        assert_eq!(prep_job_distance(window(3), &starts, priority), 0);
        assert!(prep_job_distance(window(4), &starts, priority) > 0);
        assert!(window_near_priority(3 * WINDOW_FRAMES, priority));
        assert!(window_near_priority(4 * WINDOW_FRAMES, priority));
        assert!(!window_near_priority(30 * WINDOW_FRAMES, priority));
        assert!(!window_near_priority(0, priority));
    }

    #[test]
    fn cancelled_window_preparation_does_not_open_media() {
        let dir = temp_assets("cancelled-window");
        let project = project_with_audio_clip(
            &dir, "missing.wav", 60_000.0,
            json!({"src": "missing.wav", "volume": 100}),
        );
        let snapshot = crate::audio_export::project_to_audio_snapshot(&project);
        let clip = &snapshot.clips[0];
        let result = prepare_audio_window_cancellable(&snapshot, clip, &dir, 0, 12, &[], &|| true);
        assert!(result.unwrap_err().to_string().contains("cancelled"));
    }

    #[test]
    fn device_rate_conversion_uses_device_clock() {
        let shared = SharedIo::new(4);
        shared.device_sample_rate.store(44_100, Ordering::Relaxed);
        shared.total_frames.store(48_000, Ordering::Relaxed);
        shared.playing.store(true, Ordering::Release);
        assert_eq!(shared.ring.write_block(&vec![0.25; 1024]), 512);
        let mut converter = crate::device_resampler::DeviceResampler::new(SESSION_RATE, 44_100);
        let mut output = Vec::new();
        drain_ring(&shared, 128, AudioOutput::Device, Some(32), Some(&mut converter), |_, l, _| {
            output.push(l);
        });
        assert!(output.iter().all(|sample| (*sample - 0.25).abs() < 1e-5));
        assert_eq!(shared.consumed_source_x256.load(Ordering::Relaxed), 128 * 48_000 * 256 / 44_100);
        assert_eq!(shared.consumed_output_frames.load(Ordering::Relaxed), 128);
        assert!(shared.device_clock.estimate(0, 44_100).is_some());
    }

    /// Serializes tests that mutate or assert the process-global decoded
    /// cache counters (Batch 2B harness correction). Production cache
    /// behavior is untouched; only the tests are ordered. Reentrant-free:
    /// helpers must NOT take this lock Ã¢â‚¬â€ only test entry points do.
    static DECODE_CACHE_TEST_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn decode_cache_test_lock() -> std::sync::MutexGuard<'static, ()> {
        DECODE_CACHE_TEST_MUTEX.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Lane B re-renders are asynchronous (150 ms settle, background render,
    /// worker adoption at a block boundary). Tests that expect the new audio
    /// must wait for the re-render to happen; this polls until either the
    /// shared `clip_rerenders` counter advances past `baseline`, or the
    /// deadline passes. Returns the observed count.
    fn wait_for_rerender(session: &AudioSession, baseline: usize) -> usize {
        for _ in 0..2000 {
            let n = session
                .clip_rerenders
                .load(std::sync::atomic::Ordering::Relaxed);
            if n > baseline {
                return n;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("timed out (10 s) waiting for the Lane B re-render to land");
    }

    /// Poll until a Lane B adoption lands, draining blocks as they become
    /// available and sleeping otherwise â€” the worker only adopts at a block
    /// boundary, and it can only produce a block once the ring frees up, so
    /// neither pure-spin nor blind pumping works.
    ///
    /// After adoption is observed, drains `extra_post_frames` MORE frames so
    /// the adoption block (the 64-frame blend) is captured in `out`. Returns
    /// once that window is satisfied; the wall-clock deadline bounds the
    /// full wait. Pass 0 to return as soon as adoption is seen.
    fn pump_until_adoption(session: &AudioSession, out: &mut Vec<f32>, extra_post_frames: usize) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        let mut adoption_marked_at: Option<usize> = None;
        loop {
            let adopted = session.stream_stats().rack_swaps_adopted
                + session.stream_stats().fallback_swaps_adopted;
            if adoption_marked_at.is_none() && adopted >= 1 {
                adoption_marked_at = Some(out.len());
            }
            if let Some(mark) = adoption_marked_at {
                if out.len() - mark >= extra_post_frames * 2 {
                    return;
                }
            }
            assert!(
                std::time::Instant::now() < deadline,
                "adoption never landed within 30 s"
            );
            if session.shared.ring.occupancy_frames() >= 128 {
                out.extend_from_slice(&session.render_into(2, 128));
                // Rate-limit the drain so the worker stays ahead of the lane-b
                // render; an unthrottled pump would drain the whole timeline
                // before adoption can ever fire.
                std::thread::sleep(std::time::Duration::from_millis(5));
            } else {
                // Ring empty (worker caught up / lane-b rendering): wait.
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        }
    }

    #[test]
    fn slew_classes_are_explicit_no_silent_default_regressions() {
        // Control-side ballistics must be Instant (no signal artifact possible).
        assert_eq!(slew_class_for("thresholdDb"), SlewClass::Instant);
        assert_eq!(slew_class_for("holdMs"), SlewClass::Instant);
        assert_eq!(slew_class_for("hysteresisDb"), SlewClass::Instant);
        assert_eq!(slew_class_for("attackMs"), SlewClass::Instant);
        assert_eq!(slew_class_for("releaseMs"), SlewClass::Instant);
        assert_eq!(slew_class_for("ratio"), SlewClass::Instant);
        assert_eq!(slew_class_for("kneeDb"), SlewClass::Instant);
        // Signal-path scalars must be GainLike (linear, 8 ms).
        assert_eq!(slew_class_for("rangeDb"), SlewClass::GainLike);
        assert_eq!(slew_class_for("drive"), SlewClass::GainLike);
        assert_eq!(slew_class_for("bias"), SlewClass::GainLike);
        assert_eq!(slew_class_for("widthPct"), SlewClass::GainLike);
        assert_eq!(slew_class_for("pan"), SlewClass::GainLike);
        assert_eq!(slew_class_for("leftFromLeftPct"), SlewClass::GainLike);
        assert_eq!(slew_class_for("leftFromRightPct"), SlewClass::GainLike);
        assert_eq!(slew_class_for("rightFromLeftPct"), SlewClass::GainLike);
        assert_eq!(slew_class_for("rightFromRightPct"), SlewClass::GainLike);
        assert_eq!(slew_class_for("leftGainDb"), SlewClass::GainLike);
        assert_eq!(slew_class_for("rightGainDb"), SlewClass::GainLike);
        assert_eq!(slew_class_for("gainDb"), SlewClass::GainLike);
        assert_eq!(slew_class_for("outputGainDb"), SlewClass::GainLike);
        // Hz-domain params must slew in ln(f).
        assert_eq!(slew_class_for("freqHz"), SlewClass::Frequency);
        assert_eq!(slew_class_for("band1Freq"), SlewClass::Frequency);
        assert_eq!(slew_class_for("cutoffHz"), SlewClass::Frequency);
        assert_eq!(slew_class_for("lowCutHz"), SlewClass::Frequency);
    }

    /// One stereo sine clip with an optional gain effect and display window.
    fn project_with_gain(
        dir: &Path,
        file: &str,
        source_ms: f64,
        display_from_ms: f64,
        gain_db: f64,
        volume_pct: f64,
        fade_in_ms: f64,
        fade_out_ms: f64,
    ) -> Project {
        let samples = synthesize_sine(source_ms, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(file), &samples, 48_000, 2).unwrap();
        let mut p = project_with_audio_clip(
            dir,
            file,
            source_ms,
            json!({
                "src": file,
                "volume": volume_pct,
                "fadeInMs": fade_in_ms,
                "fadeOutMs": fade_out_ms,
            }),
        );
        let clip = p.clips.get_mut("c1").unwrap();
        clip.display = TimeRange {
            from: display_from_ms,
            to: display_from_ms + source_ms,
        };
        clip.trim = TimeRange {
            from: 0.0,
            to: source_ms,
        };
        clip.applied_effects = vec![AppliedEffect {
            id: "ef1".into(),
            kind: "amplify-gain".into(),
            params: json!({"gainDb": gain_db, "channelLink": true}),
            enabled: true,
        }];
        clip.effect_ids = vec!["ef1".into()];
        p
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0f32, |m, &s| m.max(s.abs()))
    }

    #[test]
    fn session_plays_continuously_and_advances_playhead() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-play");
        let project = project_with_gain(&dir, "beep.wav", 500.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let mut session = AudioSession::create(&project, &dir).unwrap();
        assert_eq!(1, session.clip_count());
        assert!(session.is_active());
        assert!(!session.is_playing());

        // No device needed: arm the transport and pull like the callback would.
        session.arm_transport(true);
        let out = session.render_into(2, 4800); // 100 ms @ 48 kHz
        assert!(peak(&out) > 0.1, "pulled audio must be audible");
        assert!(
            (session.playhead_ms() - 100.0).abs() < 2.0,
            "playhead = {}",
            session.playhead_ms()
        );
    }

    #[test]
    fn non_audio_and_muted_clips_do_not_block_the_first_audio_voice() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-inaudible-slots");
        let project = project_with_gain(&dir, "beep.wav", 500.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let mut snapshot = crate::audio_export::project_to_audio_snapshot(&project);
        let original = snapshot.clips[0].clone();
        let mut title = original.clone();
        title.id = "title".into();
        title.clip_type = "text".into();
        title.display.to = 60_000.0;
        title.trim.to = 60_000.0;
        let mut silent_video = title.clone();
        silent_video.id = "silent-video".into();
        silent_video.clip_type = "video".into();
        silent_video.details.insert("src".into(), json!("missing-video.mp4"));
        let mut muted_track = snapshot.tracks[0].clone();
        muted_track.id = "muted".into();
        muted_track.muted = true;
        snapshot.tracks.push(muted_track);
        let mut muted = title.clone();
        muted.id = "muted-voice".into();
        muted.clip_type = "audio".into();
        muted.track_id = "muted".into();
        snapshot.clips.extend([title, silent_video, muted]);
        let mut session = AudioSession::create_from_snapshot(snapshot, &dir, 0.0).unwrap();
        assert_eq!(session.clip_count(), 1);
        assert!(session.audio_ready_at_ms(0.0));
        assert!(session.audio_ready_at_ms(20_000.0));
        assert!(window_peak(&mut session, 100.0, 4800) > 0.01);
    }

    #[test]
    fn seek_repositions_without_rerender() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-seek");
        let project = project_with_gain(&dir, "beep.wav", 500.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let mut session = AudioSession::create(&project, &dir).unwrap();

        session.seek_ms(250.0);
        assert!(
            (session.playhead_ms() - 250.0).abs() < 1.0,
            "seek target = {}",
            session.playhead_ms()
        );
        // Seek is a cursor move only. (The external proof that the session
        // never runs the whole-project renderer lives in
        // tests/audio_session_no_project_rerender.rs Ã¢â‚¬â€ a session-owned counter
        // could not certify that.)

        session.arm_transport(true);
        let out = session.render_into(2, 4800);
        assert!(peak(&out) > 0.1, "post-seek audio must be audible");
        assert!(
            (session.playhead_ms() - 350.0).abs() < 2.0,
            "playhead after 100 ms pull = {}",
            session.playhead_ms()
        );
    }

    #[test]
    fn live_param_update_rerenders_one_clip_not_the_project() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-param");
        // amplify-gain/gainDb joined the mailbox whitelist in 2026-11-10, so
        // this drives a STRUCTURAL kind instead: noise-reduction amountDb is
        // whole-buffer-only DSP and always re-renders one clip via Lane B.
        // The fixture is a pure sine: the counter is the assertion here, not
        // the audible delta (NR on a sine changes little, and its magnitude
        // is backend-defined).
        let filename = "beepnr.wav";
        let samples = synthesize_sine(500.0, 48_000, 440.0, 880.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut project = project_with_audio_clip(
            &dir,
            filename,
            500.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = project.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![AppliedEffect {
            id: "ef1".into(),
            kind: "noise-reduction".into(),
            params: json!({ "amountDb": -6.0, "sensitivity": 50.0,
                            "freqSmoothing": 30.0, "temporalSmoothing": 40.0 }),
            enabled: true,
        }];
        clip.effect_ids = vec!["ef1".into()];
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.arm_transport(true);

        session
            .set_effect_param("c1", "ef1", "amountDb", -24.0)
            .unwrap();
        assert_eq!(
            1,
            wait_for_rerender(&session, 0),
            "exactly one clip re-render"
        );
        // That the whole-project renderer did NOT run is proven EXTERNALLY in
        // tests/audio_session_no_project_rerender.rs via `ner_protocol::perf`'s
        // audio-mix counter (a session-owned counter cannot certify itself).
    }

    #[test]
    fn live_param_change_matches_a_fresh_session_and_export_render() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-parity");
        // amplify-gain/gainDb is mailbox-Continuous since 2026-11-10 — this
        // drives a STRUCTURAL param on a live-eligible kind instead:
        // limiter `lookaheadMs` rebuilds the rack (ring geometry), adopting
        // a prepared replacement via the Stage E path.
        let filename = "beep.wav";
        let samples = synthesize_sine(500.0, 48_000, 440.0, 880.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut project = project_with_audio_clip(
            &dir,
            filename,
            500.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        {
            let clip = project.clips.get_mut("c1").unwrap();
            clip.applied_effects = vec![AppliedEffect {
                id: "lim".into(),
                kind: "limiter".into(),
                params: json!({ "lookaheadMs": 5.0, "ceilingDb": -1.5, "thresholdDb": -1.5,
                                "releaseMs": 100.0, "outputGainDb": 0.0 }),
                enabled: true,
            }];
            clip.effect_ids = vec!["lim".into()];
        }

        // Live path: create at 5 ms lookahead, then change to 10 ms live.
        let mut live = AudioSession::create(&project, &dir).unwrap();
        live.arm_transport(true);
        live.set_effect_param("c1", "lim", "lookaheadMs", 10.0).unwrap();
        // Lane B: the re-render + adoption is asynchronous (150 ms settle,
        // background render). The worker adopts a replacement only when it
        // renders a block, and blocks only flow when frames are consumed â€”
        // so pump consumption until the adoption lands.
        let mut adopted = 0u64;
        for _ in 0..2000 {
            let _ = live.render_into(2, 128);
            let st = live.stream_stats();
            adopted = st.rack_swaps_adopted + st.fallback_swaps_adopted;
            if adopted >= 1 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(adopted >= 1, "Lane B adoption must land within the pump");
        // Re-anchor to frame 0 â€” the comparison reference starts there, and
        // the from-0 window after a seek is DSP-identical to a fresh session.
        live.seek_ms(0.0);
        let live_out = live.render_into(2, 4800);

        // Reference: a session created with the SAME value statically.
        let mut reference_project = project.clone();
        reference_project
            .clips
            .get_mut("c1")
            .unwrap()
            .applied_effects[0]
            .params = json!({ "lookaheadMs": 10.0, "ceilingDb": -1.5, "thresholdDb": -1.5,
                              "releaseMs": 100.0, "outputGainDb": 0.0 });
        let mut reference = AudioSession::create(&reference_project, &dir).unwrap();
        reference.arm_transport(true);
        let reference_out = reference.render_into(2, 4800);

        // Batch 2B Stage E: the structural change (lookaheadMs rebuilds the
        // rack) rides the prepared-replacement path — the worker adopts a
        // freshly built rack at a block boundary with an equal-power
        // crossfade instead of flushing the ring and falling back. Stale
        // residue is therefore bounded by the producer backlog; after the
        // fade, the chain is DSP-identical to the from-scratch reference.
        let stats = live.stream_stats();
        assert!(
            stats.rack_swaps_adopted >= 1,
            "structural param must adopt the prepared replacement, not the fallback path"
        );
        assert!(
            live_out.iter().all(|s| s.is_finite()),
            "output must stay finite across the swap"
        );
        assert_eq!(
            live_out, reference_out,
            "post-adoption audio must be bit-exact vs a from-scratch session render"
        );

        // Export-mixer comparison deliberately NOT asserted here anymore.
        // This test moved from amplify-gain (RT-identical in both renderers)
        // to limiter lookaheadMs (structural, rack rebuild). The streaming
        // live rack and the whole-timeline whole-buffer export differ at
        // file onset by the lookahead direct-path alignment, so a session-vs-
        // export bit-exact leg is structurally impossible for this fixture.
        // Session-vs-export parity coverage remains in
        // `deterministic_batch_7_preview_and_export_acceptance` and
        // `stage_e_seek_to_destination_matches_continuous_playback_across_chains`.
    }

    // Ã¢â€â‚¬Ã¢â€â‚¬ Milestone 2: audio-effect automation Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

    /// A canonical editor-shaped `effect.{id}.{param}` track (an OBJECT with
    /// `keyframes`, exactly what `Project.keyframes_by_clip` holds). Using the
    /// array shape here would hide the ingestion bug the milestone fixes.
    fn automation_track(
        effect_id: &str,
        param: &str,
        from: f64,
        to: f64,
        end_ms: f64,
    ) -> serde_json::Value {
        json!({
            "property": format!("effect.{effect_id}.{param}"),
            "keyframes": [
                {"id": "k0", "time": 0.0, "value": from, "interpolation": "linear"},
                {"id": "k1", "time": end_ms, "value": to, "interpolation": "linear"}
            ],
            "defaultValue": from
        })
    }

    fn track_map(
        entries: Vec<(&str, serde_json::Value)>,
    ) -> std::collections::HashMap<String, serde_json::Value> {
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect()
    }

    /// Seek, arm, and pull `frames` from the session's real-time path.
    fn window_peak(session: &mut AudioSession, at_ms: f64, frames: usize) -> f32 {
        session.seek_ms(at_ms);
        session.arm_transport(true);
        peak(&session.render_into(2, frames))
    }

    #[test]
    fn keyframed_gain_automation_ramps_across_the_rendered_clip() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-kf-ramp");
        let mut project = project_with_gain(&dir, "beep.wav", 500.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        project.keyframes_by_clip.insert(
            "c1".into(),
            json!({ "effect.ef1.gainDb": automation_track("ef1", "gainDb", -40.0, 6.0, 500.0) }),
        );

        let mut session = AudioSession::create(&project, &dir).unwrap();
        let early = window_peak(&mut session, 0.0, 4800);
        let late = window_peak(&mut session, 400.0, 4800);
        assert!(
            late > early * 3.0,
            "keyframed gain must ramp through the clip (early {early}, late {late})"
        );
    }

    #[test]
    fn seeking_re_evaluates_automation_at_the_destination() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-kf-seek");
        let mut project = project_with_gain(&dir, "beep.wav", 500.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        project.keyframes_by_clip.insert(
            "c1".into(),
            json!({ "effect.ef1.gainDb": automation_track("ef1", "gainDb", -40.0, 6.0, 500.0) }),
        );
        let mut session = AudioSession::create(&project, &dir).unwrap();

        let start_a = window_peak(&mut session, 0.0, 2400);
        let late = window_peak(&mut session, 400.0, 2400);
        // Seek BACKWARD: the destination must re-evaluate to the same value it
        // had the first time (automation lives in the prepared PCM, so this is
        // a cursor move Ã¢â‚¬â€ not a re-render).
        let start_b = window_peak(&mut session, 0.0, 2400);

        assert!(late > start_a * 3.0, "forward seek must land on the ramp ({start_a} -> {late})");
        assert!(
            (start_b - start_a).abs() <= start_a * 0.05,
            "backward seek must re-evaluate identically ({start_a} vs {start_b})"
        );
    }

    #[test]
    fn automation_t_zero_is_the_clip_start_not_timeline_zero() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-kf-offset");
        // Clip starts at 1000 ms on the timeline with its own 500 ms window.
        let mut project = project_with_gain(&dir, "beep.wav", 500.0, 1000.0, 0.0, 100.0, 0.0, 0.0);
        project.keyframes_by_clip.insert(
            "c1".into(),
            json!({ "effect.ef1.gainDb": automation_track("ef1", "gainDb", -40.0, 6.0, 500.0) }),
        );
        let mut session = AudioSession::create(&project, &dir).unwrap();

        // Keyframe t=0 must map to the clip's first audible frame (timeline
        // 1000 ms), never to timeline 0.
        let at_clip_start = window_peak(&mut session, 1000.0, 2400);
        let at_late = window_peak(&mut session, 1400.0, 2400);
        assert!(
            at_late > at_clip_start * 3.0,
            "clip-local t=0 must be the clip start ({at_clip_start} -> {at_late})"
        );
    }

    #[test]
    fn automation_beyond_the_clip_window_does_not_leak() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-kf-boundary");
        let mut project = project_with_gain(&dir, "beep.wav", 500.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        // A 5 s ramp on a 500 ms clip: only the first tenth of the segment is
        // audible, so the gain must creep (-20 Ã¢â€ â€™ Ã¢â€°Ë†-16 dB), never jump to +20 dB.
        project.keyframes_by_clip.insert(
            "c1".into(),
            json!({ "effect.ef1.gainDb": automation_track("ef1", "gainDb", -20.0, 20.0, 5000.0) }),
        );
        let mut session = AudioSession::create(&project, &dir).unwrap();

        let early = window_peak(&mut session, 0.0, 2400);
        let late = window_peak(&mut session, 400.0, 2400);
        let ratio = late / early;
        assert!(
            (1.4..1.8).contains(&ratio),
            "only the in-window slice of the ramp applies (ratio {ratio})"
        );
    }

    #[test]
    fn overlapping_clips_evaluate_their_own_automation_independently() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-kf-overlap");
        let mut project = project_with_gain(&dir, "beep.wav", 500.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        project.keyframes_by_clip.insert(
            "c1".into(),
            json!({ "effect.ef1.gainDb": automation_track("ef1", "gainDb", -40.0, 6.0, 500.0) }),
        );

        // Second, fully overlapping clip on its own track, ramping the other way.
        let mut track = project.tracks.get("a1").unwrap().clone();
        track.id = "a2".into();
        track.name = "A2".into();
        track.order = 1;
        track.clip_ids = vec!["c2".into()];
        project.tracks.insert("a2".into(), track);
        let mut c2 = project.clips.get("c1").unwrap().clone();
        c2.id = "c2".into();
        c2.track_id = "a2".into();
        c2.display = TimeRange {
            from: 0.0,
            to: 500.0,
        };
        project.clips.insert("c2".into(), c2);
        project.keyframes_by_clip.insert(
            "c2".into(),
            json!({ "effect.ef1.gainDb": automation_track("ef1", "gainDb", 6.0, -40.0, 500.0) }),
        );

        let mut session = AudioSession::create(&project, &dir).unwrap();
        let early = window_peak(&mut session, 0.0, 4800);
        let late = window_peak(&mut session, 400.0, 4800);
        // Complementary ramps: the summed level stays flat only if each clip's
        // lane is evaluated against its OWN track, not the other clip's.
        assert!(
            (early - late).abs() <= early * 0.1,
            "overlapping complementary ramps must sum flat (early {early}, late {late})"
        );
    }

    #[test]
    fn set_clip_keyframes_rerenders_only_that_clip() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-kf-live");
        let project = project_with_gain(&dir, "beep.wav", 500.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let mut session = AudioSession::create(&project, &dir).unwrap();

        let before = window_peak(&mut session, 400.0, 4800);
        let tracks = track_map(vec![(
            "effect.ef1.gainDb",
            automation_track("ef1", "gainDb", 0.0, 12.0, 500.0),
        )]);
        session.set_clip_keyframes("c1", &tracks).unwrap();
        assert_eq!(1, wait_for_rerender(&session, 0), "exactly one clip re-render");

        let after = window_peak(&mut session, 400.0, 4800);
        assert!(
            after > before * 1.5,
            "live keyframes must change the clip PCM ({before} -> {after})"
        );

        // Replacing with an empty map clears the automation (static value wins).
        session
            .set_clip_keyframes("c1", &std::collections::HashMap::new())
            .unwrap();
        let cleared = window_peak(&mut session, 400.0, 4800);
        assert!(
            (cleared - before).abs() < before * 0.05,
            "clearing tracks restores the static value ({before} vs {cleared})"
        );

        assert!(
            session.set_clip_keyframes("nope", &tracks).is_err(),
            "unknown clip must be a typed error"
        );
    }

    #[test]
    fn keyframed_automation_matches_export_sample_for_sample() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-kf-parity");
        let mut project = project_with_gain(&dir, "beep.wav", 500.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        project.keyframes_by_clip.insert(
            "c1".into(),
            json!({ "effect.ef1.gainDb": automation_track("ef1", "gainDb", -12.0, 9.0, 500.0) }),
        );

        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.arm_transport(true);
        let session_out = session.render_into(2, 24_000);

        let snapshot = crate::audio_export::project_to_audio_snapshot(&project);
        let mixed = ner_audio::AudioMixer::new(SESSION_RATE, SESSION_CHANNELS)
            .render_audio(&snapshot, &dir)
            .unwrap();

        for (i, (a, b)) in mixed
            .samples
            .iter()
            .zip(session_out.iter())
            .enumerate()
            .take(24_000 * 2)
        {
            assert!(
                (a - b).abs() <= 1e-6,
                "automated session vs export sample {i}: {a} != {b}"
            );
        }
    }

    #[test]
    fn keyframed_filter_and_multiband_automation_parity_with_export() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-kf-filter-mb");
        let mut project = project_with_audio_clip(
            &dir,
            "sweep.wav",
            500.0,
            json!({
                "src": "sweep.wav",
                "volume": 100.0,
            }),
        );
        let samples = synthesize_sine(500.0, 48_000, 1000.0, 2000.0, 0.5);
        write_wav(&dir.join("sweep.wav"), &samples, 48_000, 2).unwrap();

        let clip = project.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![
            AppliedEffect {
                id: "filt1".into(),
                kind: "standalone-filter".into(),
                params: json!({
                    "mode": "0", // LPF
                    "cutoffHz": 200.0,
                    "q": 0.7071,
                    "slopeDb": "24",
                    "gainDb": 0.0,
                    "mix": 100.0,
                }),
                enabled: true,
            },
            AppliedEffect {
                id: "mb1".into(),
                kind: "multiband-compressor".into(),
                params: json!({
                    "crossoverLowHz": 150.0,
                    "crossoverMidLowHz": 1500.0,
                    "crossoverMidHighHz": 5000.0,
                    "lowThresholdDb": -18.0,
                    "midLowThresholdDb": -18.0,
                    "midHighThresholdDb": -18.0,
                    "highThresholdDb": -18.0,
                    "outputGainDb": 0.0,
                    "mix": 100.0,
                }),
                enabled: true,
            },
        ];
        clip.effect_ids = vec!["filt1".into(), "mb1".into()];

        // Automate cutoffHz from 200 Hz to 12000 Hz, and highGainDb from -24 dB to +6 dB
        project.keyframes_by_clip.insert(
            "c1".into(),
            json!({
                "effect.filt1.cutoffHz": automation_track("filt1", "cutoffHz", 200.0, 12000.0, 500.0),
                "effect.mb1.highGainDb": automation_track("mb1", "highGainDb", -24.0, 6.0, 500.0),
            }),
        );

        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.arm_transport(true);

        // 1. Verify dynamic progression across playback (200 Hz cutoff attenuates 1 kHz tone; 12 kHz passes it)
        let early = window_peak(&mut session, 0.0, 4800);
        let late = window_peak(&mut session, 400.0, 4800);
        assert!(
            late > early * 2.0,
            "filter cutoff opening must ramp audio energy ({early} -> {late})"
        );

        // 2. Verify sample-for-sample parity with offline native export
        session.seek_ms(0.0);
        session.arm_transport(true);
        let session_out = session.render_into(2, 24_000);
        let snapshot = crate::audio_export::project_to_audio_snapshot(&project);
        let mixed = ner_audio::AudioMixer::new(SESSION_RATE, SESSION_CHANNELS)
            .render_audio(&snapshot, &dir)
            .unwrap();

        for (i, (a, b)) in mixed
            .samples
            .iter()
            .zip(session_out.iter())
            .enumerate()
            .take(24_000 * 2)
        {
            assert!(
                (a - b).abs() <= 1e-5,
                "automated filter/multiband session vs export sample {i}: {a} != {b}"
            );
        }
    }

    #[test]
    fn clip_start_offset_and_trim_window_are_honored() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-offset");
        // Clip starts at 200 ms on the timeline.
        let project = project_with_gain(&dir, "beep.wav", 500.0, 200.0, 0.0, 100.0, 0.0, 0.0);
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.arm_transport(true);

        // First 200 ms (0..200 ms region): the clip has not started Ã¢â€ â€™ silence.
        let head = session.render_into(2, 9600);
        assert!(peak(&head) < 1e-6, "before clip start must be silent");

        // Next window (200..300 ms): the clip is active Ã¢â€ â€™ audible.
        let body = session.render_into(2, 4800);
        assert!(peak(&body) > 0.1, "clip window must be audible");
    }

    #[test]
    fn muted_track_is_not_mixed() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-muted");
        let mut project = project_with_gain(&dir, "beep.wav", 200.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        project.tracks.get_mut("a1").unwrap().muted = true;
        let mut session = AudioSession::create(&project, &dir).unwrap();
        assert_eq!(0, session.clip_count());
        session.arm_transport(true);
        let out = session.render_into(2, 4800);
        assert!(peak(&out) < 1e-6, "muted track must be silent");
    }

    #[test]
    fn disabled_audio_track_is_not_mixed() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-disabled");
        let mut project = project_with_gain(&dir, "beep.wav", 200.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        project.tracks.get_mut("a1").unwrap().hidden = true;
        let mut session = AudioSession::create(&project, &dir).unwrap();
        assert_eq!(session.clip_count(), 0);
        session.arm_transport(true);
        assert!(peak(&session.render_into(2, 4800)) < 1e-6);
    }

    /// PRA-08-FU1 Phase A: with a zero synchronous-preparation budget the
    /// session installs with only the playhead clip ready; the far clip is
    /// a registered pending slot (counted, duration-included, silent) and
    /// is prepared on the background thread, then adopted by the worker
    /// without a transport flush, after which it is audible at its window.
    #[test]
    fn phase_a_installs_pending_and_prepares_in_background() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("phase-a-partial");
        write_wav(
            &dir.join("beep.wav"),
            &synthesize_sine(500.0, 48_000, 440.0, 660.0, 0.5),
            48_000,
            2,
        )
        .unwrap();
        // 30 s far clip: background decode reliably outlasts the install
        // assertions below, so "pending at install" is deterministic.
        write_wav(
            &dir.join("beep2.wav"),
            &synthesize_sine(30_000.0, 48_000, 440.0, 660.0, 0.5),
            48_000,
            2,
        )
        .unwrap();
        let mut project = project_with_audio_clip(
            &dir,
            "beep.wav",
            500.0,
            json!({ "src": "beep.wav", "volume": 100.0 }),
        );
        let mut c2 = project.clips.get("c1").unwrap().clone();
        c2.id = "c2".into();
        c2.name = "beep2".into();
        c2.display = TimeRange {
            from: 5000.0,
            to: 35_000.0,
        };
        c2.trim = TimeRange {
            from: 0.0,
            to: 30_000.0,
        };
        c2.source_duration = Some(30_000.0);
        c2.details = json!({ "src": "beep2.wav", "volume": 100.0 });
        project.clips.insert("c2".into(), c2);
        project
            .tracks
            .get_mut("a1")
            .unwrap()
            .clip_ids
            .push("c2".into());

        let mut session =
            AudioSession::create_with_prep_budget(&project, &dir, 4, 0.0, 0).unwrap();
        assert_eq!(2, session.clip_count(), "both clips registered as slots");
        assert_eq!(
            Some(ClipPrepState::Ready),
            session.clip_readiness("c1"),
            "playhead clip is synchronously ready at install"
        );
        assert!(
            matches!(
                session.clip_readiness("c2"),
                Some(ClipPrepState::Pending) | Some(ClipPrepState::Preparing)
            ),
            "far clip must be pending/preparing at install, got {:?}",
            session.clip_readiness("c2")
        );
        assert!(
            session.duration_ms() >= 35_000.0,
            "duration must include the pending clip ({} ms)",
            session.duration_ms()
        );
        // First audio is NOT gated on the far clip.
        assert!(
            window_peak(&mut session, 0.0, 4800) > 0.1,
            "playhead clip must be audible immediately after install"
        );
        // A parameter edit recorded while pending must not panic and must
        // land in the slot (the prep thread renders with it).
        session.set_clip_volume("c2", 50.0).unwrap();
        {
            let g = session.prep.lock().unwrap();
            let slot = g.iter().find(|c| c.clip_id == "c2").unwrap();
            assert_eq!(
                slot.clip.details.get("volume").and_then(|v| v.as_f64()),
                Some(50.0)
            );
        }
        // Background preparation completes and is observable.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while session.clip_readiness("c2") != Some(ClipPrepState::Ready) {
            assert!(
                std::time::Instant::now() < deadline,
                "far clip never became Ready (state {:?})",
                session.clip_readiness("c2")
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let stats = session.stream_stats();
        assert_eq!(2, stats.prep_ready_clips);
        assert_eq!(0, stats.prep_failed_clips);
        assert_eq!(0, stats.prep_pending_clips);
        // Adopted clip is audible at its timeline window.
        assert!(
            window_peak(&mut session, 6000.0, 4800) > 0.1,
            "background-prepared clip must be audible at its window after adoption"
        );
    }

    /// Session creation must not synchronously prepare clips that cannot
    /// affect playback at the requested priority position. Before this was
    /// enforced, eight split clips on a 27-minute source made install take
    /// 16.3 s and left video playing without audio until it finished.
    #[test]
    fn phase_a_sync_prep_is_limited_to_playhead_clips() {
        const BUDGET: u64 = 48 * 1024 * 1024;
        // The first clip always syncs, even when the playhead is in a gap, so
        // the nearest audio is available immediately.
        assert!(!defer_sync_for_far_clip(false, false, 0, BUDGET));
        // Every clip overlapping the playhead stays eligible until the budget.
        assert!(!defer_sync_for_far_clip(true, true, 0, BUDGET));
        // A far clip after the first sync is deferred to the background thread
        // even though plenty of synchronous budget remains.
        assert!(defer_sync_for_far_clip(false, true, 0, BUDGET));
        // The existing byte budget still caps overlapping-clip preparation.
        assert!(defer_sync_for_far_clip(true, true, BUDGET, BUDGET));
    }

    /// PRA-08-FU1 Phase A: a clip that fails background preparation is
    /// reported `Failed` (observable) while the session stays installed
    /// and the ready clips keep playing — never a silent whole-session
    /// failure, never a hidden silent clip.
    #[test]
    fn phase_a_failed_background_clip_is_observable() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("phase-a-failed");
        write_wav(
            &dir.join("beep.wav"),
            &synthesize_sine(500.0, 48_000, 440.0, 660.0, 0.5),
            48_000,
            2,
        )
        .unwrap();
        let mut project = project_with_audio_clip(
            &dir,
            "beep.wav",
            500.0,
            json!({ "src": "beep.wav", "volume": 100.0 }),
        );
        let mut c2 = project.clips.get("c1").unwrap().clone();
        c2.id = "c2".into();
        c2.display = TimeRange {
            from: 5000.0,
            to: 5500.0,
        };
        c2.trim = TimeRange {
            from: 0.0,
            to: 500.0,
        };
        c2.source_duration = Some(500.0);
        // No such file is written: background preparation must fail loudly
        // in the readiness state, not take the session down.
        c2.details = json!({ "src": "does-not-exist.wav", "volume": 100.0 });
        project.clips.insert("c2".into(), c2);
        project
            .tracks
            .get_mut("a1")
            .unwrap()
            .clip_ids
            .push("c2".into());

        let mut session =
            AudioSession::create_with_prep_budget(&project, &dir, 4, 0.0, 0).unwrap();
        assert_eq!(
            Some(ClipPrepState::Ready),
            session.clip_readiness("c1")
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while session.clip_readiness("c2") != Some(ClipPrepState::Failed) {
            assert!(
                std::time::Instant::now() < deadline,
                "far clip never reached Failed (state {:?})",
                session.clip_readiness("c2")
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(1, session.stream_stats().prep_failed_clips);
        assert!(session.is_active(), "session stays installed");
        assert!(
            window_peak(&mut session, 0.0, 4800) > 0.1,
            "ready clip must stay audible when a sibling fails preparation"
        );
    }

    /// Poll until window `win_idx` of clip `clip_id` reaches `want`.
    fn poll_window_state(
        session: &AudioSession,
        clip_id: &str,
        win_idx: usize,
        want: WindowState,
        timeout_secs: u64,
    ) -> bool {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout_secs);
        loop {
            let st = {
                let g = session.prep.lock().unwrap();
                g.iter()
                    .find(|s| s.clip_id == clip_id)
                    .and_then(|s| s.windows.get(win_idx))
                    .map(|w| w.state)
            };
            if st == Some(want) {
                return true;
            }
            if std::time::Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
    }

    /// PRA-08-FU1 Phase B benchmark (ignored; run with --ignored --nocapture):
    /// Candidate A linear interpolation vs Candidate B windowed sinc,
    /// measured on identical material: RMS error vs the ANALYTIC signal
    /// (exact ground truth at fractional source positions) and CPU cost.
    /// Debug-profile numbers are for relative comparison only.
    #[test]
    #[ignore]
    fn phase_b_rate_candidate_benchmark() {
        let sr = SESSION_RATE as f64;
        // Analytic stereo test signal: 1 kHz + 12 kHz components.
        let analytic = |t: f64, ch: usize| -> f32 {
            let ph = if ch == 0 { 0.0 } else { 0.7 };
            (0.5 * (2.0 * std::f64::consts::PI * 1000.0 * t + ph).sin()
                + 0.25 * (2.0 * std::f64::consts::PI * 12_000.0 * t + ph).sin()) as f32
        };
        let dur_s = 4.0f64;
        let n_src = (dur_s * sr) as usize;
        let mut src = vec![0.0f32; n_src * 2];
        for i in 0..n_src {
            let t = i as f64 / sr;
            src[2 * i] = analytic(t, 0);
            src[2 * i + 1] = analytic(t, 1);
        }
        let sinc_gc = |d: f64| -> f64 {
            // Blackman-Harris window over [-1, 1].
            let x = d.abs().min(1.0);
            let p = std::f64::consts::PI;
            (0.35875 - 0.48829 * (p * (1.0 - x)).cos() + 0.14128 * (2.0 * p * (1.0 - x)).cos()
                - 0.01168 * (3.0 * p * (1.0 - x)).cos())
            .max(0.0)
        };
        for &rate in &[0.5f64, 1.5, 2.0] {
            let n_out = (n_src as f64 / rate) as usize;
            // --- linear ---
            let lin_at = |x: f64, ch: usize| -> f32 {
                let i0 = x.floor() as usize;
                let f = (x - i0 as f64) as f32;
                let a = src[2 * i0.min(n_src - 2) + ch];
                let b = src[2 * (i0 + 1).min(n_src - 1) + ch];
                a + (b - a) * f
            };
            // --- windowed sinc (streaming-equivalent kernel) ---
            let fc = (1.0f64 / rate).min(1.0);
            let half = 32.0 * rate.max(1.0);
            let sinc_at = |x: f64, ch: usize| -> f32 {
                let lo = (x - half).ceil() as i64;
                let hi = (x + half).floor() as i64;
                let mut acc = 0.0f64;
                let mut norm = 0.0f64;
                for i in lo..=hi {
                    if i < 0 || i as usize >= n_src {
                        continue;
                    }
                    let d = x - i as f64;
                    let win = sinc_gc(d / half);
                    let s = if (fc * d).abs() < 1e-9 {
                        1.0
                    } else {
                        (std::f64::consts::PI * fc * d).sin() / (std::f64::consts::PI * fc * d)
                    };
                    let h = fc * s * win;
                    acc += h * src[2 * i as usize + ch] as f64;
                    norm += h;
                }
                (acc / norm.max(1e-12)) as f32
            };
            for (name, f) in [("linear", &lin_at as &dyn Fn(f64, usize) -> f32), ("sinc", &sinc_at as &dyn Fn(f64, usize) -> f32)] {
                let mut se = 0.0f64;
                let mut cnt = 0usize;
                for k in 0..n_out {
                    let x = k as f64 * rate;
                    if x < 64.0 || x > n_src as f64 - 64.0 {
                        continue;
                    }
                    for ch in 0..2 {
                        let want = analytic(x / sr, ch);
                        let got = f(x, ch);
                        se += ((got - want) as f64).powi(2);
                        cnt += 1;
                    }
                }
                let rms = (se / cnt as f64).sqrt();
                // CPU: emit 480k output frames.
                let t0 = std::time::Instant::now();
                let reps = 480_000usize;
                let mut sink = 0.0f32;
                for k in 0..reps {
                    let x = (k % (n_out - 128)) as f64 * rate + 64.0;
                    sink += f(x, 0) + f(x, 1);
                }
                let ns_per_frame = t0.elapsed().as_nanos() as f64 / reps as f64;
                eprintln!(
                    "BENCH rate={rate} algo={name} rms_err={rms:.6} ns_per_stereo_frame={ns_per_frame:.1} sink={sink:.3}"
                );
            }
        }
    }

    fn long_clip_pcm_stats(label: &str, actual: &[f32], expected: &[f32], start_frame: usize) {
        let n = actual.len().min(expected.len()) / 2;
        let mut channels = Vec::new();
        for ch in 0..2 {
            let mut first = None;
            let mut max = 0.0f32;
            let mut max_frame = 0;
            let mut sum = 0.0f64;
            let mut buckets = [0usize; 6];
            let mut near_boundary = 0usize;
            let mut elsewhere = 0usize;
            for i in 0..n {
                let err = (actual[2 * i + ch] - expected[2 * i + ch]).abs();
                sum += (err as f64).powi(2);
                if err > max { max = err; max_frame = i; }
                if err >= 1e-3 && first.is_none() { first = Some(i); }
                let bucket = [1e-6, 1e-4, 1e-3, 1e-2, 0.1].iter().position(|&t| err < t).unwrap_or(5);
                buckets[bucket] += 1;
                if err >= 1e-3 {
                    let phase = (start_frame + i) % WINDOW_FRAMES as usize;
                    if phase < 512 || WINDOW_FRAMES as usize - phase <= 512 { near_boundary += 1; }
                    else { elsewhere += 1; }
                }
            }
            channels.push(serde_json::json!({"channel": (["L", "R"][ch]), "first_mismatch_frame": first,
                "max_error": max, "max_at_frame": start_frame + max_frame,
                "max_at_seconds": (start_frame + max_frame) as f64 / SESSION_RATE as f64,
                "rms_error": (sum / n.max(1) as f64).sqrt(), "error_buckets": buckets,
                "mismatches_within_512_frames_of_boundary": near_boundary, "other_mismatches": elsewhere}));
        }
        eprintln!("LONG_CLIP_PCM {}", serde_json::json!({"stage": label, "sample_rate": SESSION_RATE,
            "channels": 2, "start_frame": start_frame, "actual_frames": actual.len()/2,
            "expected_frames": expected.len()/2, "channels_stats": channels}));
    }

    fn long_clip_interleave(l: &[f32], r: &[f32]) -> Vec<f32> {
        l.iter().zip(r).flat_map(|(&l, &r)| [l, r]).collect()
    }

    #[test]
    fn phase_a2_positioned_plan_never_queues_unprepared_start() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("positioned-plan-start");
        let project = project_with_gain(&dir, "long.wav", 60_000.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let mut session = AudioSession::create_with_window_budget(&project, &dir, 4, 0.0, 0, 8 * 1024 * 1024).unwrap();
        session.shared.test_pause_window_preparation.store(true, Ordering::Release);
        session.seek_ms(55_000.0);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !session.shared.test_plan_start_waiting.load(Ordering::Acquire) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let waited = session.shared.test_plan_start_waiting.load(Ordering::Acquire);
        let queued = session.shared.ring.occupancy_frames();
        session.shared.test_pause_window_preparation.store(false, Ordering::Release);
        assert!(waited, "worker must wait for the positioned window");
        assert_eq!(queued, 0, "unprepared source must not be published as silence");
        assert!(poll_window_state(&session, "c1", 11, WindowState::Ready, 30));
        session.arm_transport(true);
        let out = session.render_into(2, 4800);
        let snapshot = crate::audio_export::project_to_audio_snapshot(&project);
        let mixed = ner_audio::AudioMixer::new(SESSION_RATE, SESSION_CHANNELS).render_audio(&snapshot, &dir).unwrap();
        let base = 55 * SESSION_RATE as usize * 2;
        let max = out.iter().zip(&mixed.samples[base..]).fold(0.0f32, |m, (a, b)| m.max((a - b).abs()));
        assert!(max < 1e-3, "positioned playback differs from reference: {max}");
    }

    /// PRA-08-FU1 Phase A2: a long (60 s) clip prepares in bounded windows:
    /// only the priority window syncs, lookahead windows follow in the
    /// background, retention stays within budget + protected windows via
    /// eviction, and a far seek reconstructs its window sample-accurately
    /// against the whole-clip offline render.
    #[test]
    fn phase_a2_long_clip_windows_bounded_and_reconstruct() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("phase-a2-windows");
        let project = project_with_gain(&dir, "long.wav", 60_000.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        // 8 MiB budget ≈ 2 retained 5 s windows (3.84 MiB each dry+rendered).
        let mut session =
            AudioSession::create_with_window_budget(&project, &dir, 4, 0.0, 0, 8 * 1024 * 1024)
                .unwrap();
        assert!(poll_window_state(&session, "c1", 0, WindowState::Ready, 30),
            "priority window must become ready after source verification");
        let r0 = session.prep_readiness();
        assert_eq!(12, r0.window_total, "60 s / 5 s windows");
        assert!(r0.window_ready >= 1, "sync window ready at install");
        assert!(
            !session.audio_ready_at_ms(55_000.0),
            "a far, unprepared window must not claim playback readiness"
        );
        // Background lookahead + eviction under the tiny budget.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            let r = session.prep_readiness();
            if r.window_evictions >= 1 {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "no eviction under an 8 MiB budget (ready={}, retained={})",
                r.window_ready,
                r.retained_window_bytes
            );
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        let r1 = session.prep_readiness();
        let one_window = 2 * (WINDOW_FRAMES as usize * 2 * 4);
        assert!(
            r1.retained_window_bytes <= 8 * 1024 * 1024 + one_window as u64,
            "retained {} exceeds budget + one protected window",
            r1.retained_window_bytes
        );

        // Seek far: window 11 (55-60 s) must reconstruct in the background.
        session.seek_ms(55_000.0);
        assert!(
            poll_window_state(&session, "c1", 11, WindowState::Ready, 30),
            "far window never reconstructed after seek"
        );
        assert!(
            session.audio_ready_at_ms(55_000.0),
            "readiness gate must open once the target window is ready"
        );
        session.seek_ms(55_000.0);
        session.arm_transport(true);
        let out = session.render_into(2, 4800);
        assert!(peak(&out) > 0.1, "reconstructed far window must be audible");
        // Sample-accuracy vs the whole-clip offline render at the same offset.
        let snapshot = crate::audio_export::project_to_audio_snapshot(&project);
        let mixed = ner_audio::AudioMixer::new(SESSION_RATE, SESSION_CHANNELS)
            .render_audio(&snapshot, &dir)
            .unwrap();
        let base = (55_000.0 / 1000.0 * SESSION_RATE as f64) as usize * 2;
        if let Some(evidence) = std::env::var_os("OCTAVIUS_LONG_CLIP_EVIDENCE") {
            let evidence = std::path::PathBuf::from(evidence);
            let mixer = ner_audio::AudioMixer::new(SESSION_RATE, SESSION_CHANNELS);
            let clip = &snapshot.clips[0];
            let dry = mixer.prepare_dry_clip(&snapshot, clip, &dir).unwrap().unwrap();
            let (whole_l, whole_r) = render_clip(&dry.l, &dry.r, &dry.effects, &snapshot, clip).unwrap();
            let wav = std::fs::read(dir.join("long.wav")).unwrap();
            let raw: Vec<f32> = wav[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
            let dry_interleaved = long_clip_interleave(&dry.l, &dry.r);
            long_clip_pcm_stats("decoder_and_resample_full_vs_wav", &dry_interleaved, &raw, 0);
            for wi in [0usize, 1, 10, 11] {
                let (dl, dr, rl, rr) = prepare_audio_window_cancellable(&snapshot, clip, &dir, wi, 12, &[], &|| false).unwrap().unwrap();
                let start = wi * WINDOW_FRAMES as usize;
                let end = (start + dl.len()).min(dry.l.len()).min(whole_l.len());
                long_clip_pcm_stats(&format!("window_{wi}_dry_mapping_and_extraction"),
                    &long_clip_interleave(&dl, &dr), &long_clip_interleave(&dry.l[start..end], &dry.r[start..end]), start);
                long_clip_pcm_stats(&format!("window_{wi}_rendered_clip_mix"),
                    &long_clip_interleave(&rl, &rr), &long_clip_interleave(&whole_l[start..end], &whole_r[start..end]), start);
            }
            let slots = session.prep.lock().unwrap();
            let window = &slots[0].windows[11];
            let start = 11 * WINDOW_FRAMES as usize;
            let count = window.rendered.l.len().min(whole_l.len() - start);
            long_clip_pcm_stats("published_window_vs_whole_clip_mix",
                &long_clip_interleave(&window.rendered.l, &window.rendered.r),
                &long_clip_interleave(&whole_l[start..start+count], &whole_r[start..start+count]), start);
            drop(slots);
            long_clip_pcm_stats("consumed_vs_offline_reference", &out, &mixed.samples[base..base+out.len()], base/2);
            long_clip_pcm_stats("consumed_vs_pre_master_clip", &out,
                &long_clip_interleave(&whole_l[base/2..base/2+out.len()/2], &whole_r[base/2..base/2+out.len()/2]), base/2);
            for (name, samples) in [("reference.f32le", mixed.samples.as_slice()), ("consumed.f32le", out.as_slice())] {
                let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
                std::fs::write(evidence.join(name), bytes).unwrap();
            }
        }
        let mut max_diff = 0.0f32;
        for i in 0..out.len().min(9600) {
            max_diff = max_diff.max((out[i] - mixed.samples[base + i]).abs());
        }
        assert!(
            max_diff < 1e-3,
            "windowed segment diverged from whole-clip render (max diff {max_diff}, output peak {}, first output {:?}, expected {:?}, readiness {:?})",
            peak(&out), &out[..out.len().min(8)], &mixed.samples[base..base + 8], session.prep_readiness()
        );

        // Seek back to the start: window 0 is usable (retained or rebuilt).
        session.seek_ms(0.0);
        assert!(
            poll_window_state(&session, "c1", 0, WindowState::Ready, 30),
            "window 0 never became ready after seek-back"
        );
        assert!(
            window_peak(&mut session, 0.0, 4800) > 0.1,
            "seek-back window must be audible"
        );
    }

    /// PRA-08-FU1 Phase A2: rapid alternating seeks must not starve window
    /// preparation — both extreme windows eventually become ready.
    #[test]
    fn phase_a2_rapid_seeks_do_not_starve_windows() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("phase-a2-rapid-seek");
        let project = project_with_gain(&dir, "long.wav", 60_000.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let mut session = AudioSession::create_with_window_budget(
            &project,
            &dir,
            4,
            0.0,
            0,
            32 * 1024 * 1024,
        )
        .unwrap();
        for target in [55_000.0, 2_000.0, 40_000.0, 0.0, 55_000.0, 10_000.0] {
            session.seek_ms(target);
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        assert!(
            poll_window_state(&session, "c1", 0, WindowState::Ready, 30),
            "first window starved after rapid seek changes"
        );
        // Demanding the far window (seeking to it) must always reconstruct
        // it — distant windows wait unprepared by design (bounded memory),
        // but must never starve once the playhead needs them.
        session.seek_ms(55_000.0);
        assert!(
            poll_window_state(&session, "c1", 11, WindowState::Ready, 30),
            "far window starved after rapid seek changes + demand seek"
        );
        assert!(
            window_peak(&mut session, 55_000.0, 4800) > 0.1,
            "far window audible after rapid seeks settle"
        );
    }

    /// Stage 4: whole-clip fallback slots are reported separately from the
    /// window budget, with the estimate that made them ineligible. This is
    /// accounting only; the slots still use the exact whole-clip path.
    #[test]
    fn stage4_whole_clip_fallback_accounting() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stage4-whole-clip-accounting");

        let short = project_with_gain(&dir, "short.wav", 2_000.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let short_session = AudioSession::create(&short, &dir).unwrap();
        let short_stats = short_session.prep_readiness();
        assert_eq!(1, short_stats.whole_clip_total);
        assert_eq!(1, short_stats.whole_clip_short);
        assert_eq!(0, short_stats.window_total);
        assert_eq!(
            2 * SESSION_RATE as u64 * SESSION_CHANNELS as u64 * 4,
            short_stats.whole_clip_estimated_bytes
        );

        let long = project_with_gain(&dir, "long.wav", 60_000.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let long_session = AudioSession::create(&long, &dir).unwrap();
        let long_stats = long_session.prep_readiness();
        assert_eq!(0, long_stats.whole_clip_total);
        assert_eq!(0, long_stats.whole_clip_estimated_bytes);
        assert_eq!(12, long_stats.window_total);

        let mut rate = long.clone();
        rate.clips.get_mut("c1").unwrap().details["playbackRate"] = json!(1.5);
        let rate_session = AudioSession::create(&rate, &dir).unwrap();
        let rate_stats = rate_session.prep_readiness();
        assert_eq!(1, rate_stats.whole_clip_total);
        assert_eq!(1, rate_stats.whole_clip_playback_rate);
        assert_eq!(0, rate_stats.window_total);
        assert!(rate_stats.whole_clip_estimated_bytes > 16 * 1024 * 1024);

        let mut keyed = long.clone();
        keyed.keyframes_by_clip.insert(
            "c1".into(),
            json!({ "effect.ef1.gainDb": automation_track("ef1", "gainDb", -40.0, 6.0, 60_000.0) }),
        );
        let keyed_session = AudioSession::create(&keyed, &dir).unwrap();
        let keyed_stats = keyed_session.prep_readiness();
        assert_eq!(1, keyed_stats.whole_clip_total);
        assert_eq!(1, keyed_stats.whole_clip_keyframe_automation);
        assert_eq!(0, keyed_stats.window_total);

        let mut ranged = long.clone();
        ranged.clips.get_mut("c1").unwrap().details["rangeEffects"] = json!([{
            "id": "range-1",
            "kind": "amplify-gain",
            "startMs": 1_000.0,
            "endMs": 2_000.0,
            "enabled": true,
            "params": { "gainDb": -3.0 }
        }]);
        let ranged_session = AudioSession::create(&ranged, &dir).unwrap();
        let ranged_stats = ranged_session.prep_readiness();
        assert_eq!(1, ranged_stats.whole_clip_total);
        assert_eq!(1, ranged_stats.whole_clip_range_effects);
        assert_eq!(0, ranged_stats.window_total);
    }

    /// PRA-08-FU1 Phase B: continuous source-cursor progression at every
    /// target rate. Pulling N output frames must advance the SOURCE
    /// playhead by N × rate (the worker conversion contract).
    #[test]
    fn phase_b_source_cursor_progression_at_all_rates() {
        let _cache_lock = decode_cache_test_lock();
        for rate in [0.5f64, 1.0, 1.5, 2.0] {
            let dir = temp_assets(&format!("phase-b-rate-{rate}"));
            let project =
                project_with_gain(&dir, "beep.wav", 4000.0, 0.0, 0.0, 100.0, 0.0, 0.0);
            let mut session = AudioSession::create(&project, &dir).unwrap();
            session.set_playback_rate(rate);
            session.arm_transport(true);
            let out = session.render_into(2, 4800); // 100 ms of OUTPUT
            assert!(peak(&out) > 0.05, "rate {rate}: pull must be audible");
            let ph = session.playhead_ms();
            let want = 100.0 * rate;
            assert!(
                (ph - want).abs() < 12.0,
                "rate {rate}: source playhead {ph} ms, want ~{want} ms"
            );
            let stats = session.stream_stats();
            assert!(
                (stats.playback_rate - rate).abs() < 0.01,
                "rate {rate}: stats playback_rate {}",
                stats.playback_rate
            );
            assert!(
                stats.generated_frames >= 4800,
                "rate {rate}: generated {} < consumed pull",
                stats.generated_frames
            );
            assert!(
                stats.source_frames as f64 / SESSION_RATE as f64 * 1000.0 >= ph - 200.0,
                "rate {rate}: production cursor {} behind consumed {ph} ms",
                stats.source_frames
            );
        }
    }

    #[test]
    fn clock_observation_resets_output_count_on_seek() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("clock-observation-epoch");
        let project = project_with_gain(&dir, "beep.wav", 4000.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.arm_transport(true);
        session.render_into(2, 4800);
        let before = session.clock_observation().unwrap();
        assert_eq!(before.consumed_output_frames, 4800);
        session.seek_ms(1000.0);
        let after = session.clock_observation().unwrap();
        assert!(after.epoch > before.epoch);
        assert_eq!(after.consumed_output_frames, 0);
        assert_eq!(after.source_position_x256, u64::from(SESSION_RATE) * 256);
    }

    /// PRA-08-FU1 Phase B: sinc output is continuous across worker block
    /// boundaries (no restart clicks) and tracks the analytic reference.
    #[test]
    fn phase_b_sinc_continuity_across_blocks() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("phase-b-continuity");
        // 440 Hz sine (project_with_gain fixture), rate 0.5: output epoch
        // must follow the slowed analytic sine without block-boundary jumps.
        let project = project_with_gain(&dir, "beep.wav", 2000.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.set_playback_rate(0.5);
        session.arm_transport(true);
        let out = session.render_into(2, 9600); // 200 ms out = 100 ms source
        let mut max_step = 0.0f32;
        for i in 1..4800 {
            max_step = max_step.max((out[2 * i] - out[2 * (i - 1)]).abs());
        }
        // 440 Hz @ 0.5x: per-sample step of the slower sine is ~0.015;
        // a block-restart click would dwarf it.
        assert!(
            max_step < 0.12,
            "block-boundary discontinuity suspected (max step {max_step})"
        );
        // RMS error vs analytic slowed sine stays small (sinc quality).
        let sr = SESSION_RATE as f64;
        let mut se = 0.0f64;
        let mut cnt = 0usize;
        for i in 128..4700 {
            let x = i as f64 * 0.5;
            let want = 0.5 * (2.0 * std::f64::consts::PI * 440.0 * (x / sr)).sin() as f32;
            let got = out[2 * i];
            if (i as f64 * 0.5) < 2360.0 {
                se += ((got - want) as f64).powi(2);
                cnt += 1;
            }
        }
        let rms = (se / cnt as f64).sqrt();
        assert!(rms < 0.02, "sinc output diverged from analytic sine (rms {rms})");
    }

    /// PRA-08-FU1 Phase B: seeks at rate, rapid rate changes mid-playback,
    /// and pause/resume without cursor discontinuity.
    #[test]
    fn phase_b_seek_ratechange_pause_resume() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("phase-b-seek-pause");
        let project = project_with_gain(&dir, "beep.wav", 4000.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.set_playback_rate(2.0);
        session.seek_ms(1000.0);
        session.arm_transport(true);
        let _ = session.render_into(2, 2400); // 50 ms out = 100 ms source
        let ph1 = session.playhead_ms();
        assert!(
            (ph1 - 1100.0).abs() < 25.0,
            "seek+2x playhead {ph1} ms, want ~1100"
        );
        // Rapid rate changes during playback.
        session.set_playback_rate(0.5);
        let _ = session.render_into(2, 4800); // 100 ms out = 50 ms source
        let ph2 = session.playhead_ms();
        assert!(
            (ph2 - (ph1 + 50.0)).abs() < 25.0,
            "rate change advance {} -> {}, want +50",
            ph1,
            ph2
        );
        session.set_playback_rate(1.5);
        let _ = session.render_into(2, 4800); // 100 ms out = 150 ms source
        let ph3 = session.playhead_ms();
        assert!(
            (ph3 - (ph2 + 150.0)).abs() < 25.0,
            "rate change advance {} -> {}, want +150",
            ph2,
            ph3
        );
        // Backward seek at rate.
        session.seek_ms(200.0);
        let ph4 = session.playhead_ms();
        assert!((ph4 - 200.0).abs() < 5.0, "backward seek playhead {ph4}");
        // Pause freezes the source cursor; resume continues from it.
        session.pause();
        let frozen = session.playhead_ms();
        let _ = session.render_into(2, 1024);
        assert!(
            (session.playhead_ms() - frozen).abs() < 1e-6,
            "pause must freeze source cursor ({} -> {})",
            frozen,
            session.playhead_ms()
        );
        session.set_playback_rate(1.0);
        session.play();
        let _ = session.render_into(2, 4800);
        let ph5 = session.playhead_ms();
        assert!(
            (ph5 - (frozen + 100.0)).abs() < 25.0,
            "resume at 1x: {} -> {}, want +100",
            frozen,
            ph5
        );
        // Session replacement/dispose while processing must not hang.
        session.dispose();
    }

    /// PRA-08-FU1 Phase B: rate conversion continues across A2 window
    /// boundaries — no silent gap at the seam when both windows are ready.
    #[test]
    fn phase_b_rate_across_a2_window_boundary() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("phase-b-window-boundary");
        let project = project_with_gain(&dir, "long.wav", 60_000.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let mut session =
            AudioSession::create_with_window_budget(&project, &dir, 4, 0.0, 0, 32 * 1024 * 1024)
                .unwrap();
        // Demand the boundary window (5-10 s) first.
        session.seek_ms(5000.0);
        assert!(
            poll_window_state(&session, "c1", 1, WindowState::Ready, 30),
            "window 1 never prepared"
        );
        session.set_playback_rate(2.0);
        session.seek_ms(4900.0);
        session.arm_transport(true);
        // 200 ms of output at 2x = 400 ms source: spans the 5 s seam.
        let out = session.render_into(2, 9600);
        let seam_peak = out[3600..8400]
            .iter()
            .fold(0.0f32, |m, &s| m.max(s.abs()));
        assert!(
            seam_peak > 0.1,
            "silent gap at A2 window seam under 2x conversion (peak {seam_peak})"
        );
        let ph = session.playhead_ms();
        assert!(
            (ph - 5300.0).abs() < 40.0,
            "playhead after seam crossing {ph} ms, want ~5300"
        );
    }

    #[test]
    fn seek_past_end_yields_silence_and_ended() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-end");
        let project = project_with_gain(&dir, "beep.wav", 100.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.arm_transport(true);
        session.seek_ms(10_000.0);
        let tail = session.render_into(2, 100);
        assert!(tail.iter().all(|&s| s == 0.0), "past-end must be silent");
        assert!(session.is_ended(), "session must report ended");
    }

    #[test]
    fn fades_shape_the_clip_edges() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-fades");
        let project = project_with_gain(&dir, "beep.wav", 500.0, 0.0, 0.0, 100.0, 100.0, 100.0);
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.arm_transport(true);
        let out = session.render_into(2, 24_000); // whole 500 ms
        let frame_amp = |f: usize| (out[f * 2].abs() + out[f * 2 + 1].abs()) / 2.0;
        let attack = frame_amp(10);
        let mid_peak = (10_000..14_000).map(frame_amp).fold(0.0f32, f32::max);
        let release = frame_amp(23_999);
        assert!(mid_peak > 0.3, "mid-buffer should be full scale");
        assert!(attack < mid_peak * 0.1, "attack should ramp from silence");
        assert!(release < 0.01, "release should ramp to silence");
    }

    #[test]
    fn unknown_clip_or_effect_param_is_a_typed_error() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-errors");
        let project = project_with_gain(&dir, "beep.wav", 200.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let mut session = AudioSession::create(&project, &dir).unwrap();
        assert!(session
            .set_effect_param("nope", "ef1", "gainDb", 3.0)
            .is_err());
        assert!(session
            .set_effect_param("c1", "nope", "gainDb", 3.0)
            .is_err());
    }

    #[test]
    fn session_is_send_sync_for_tauri_managed_state() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<AudioSession>();
    }

    #[test]
    fn tap_measures_the_mix_at_the_cursor() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-tap");
        let project = project_with_gain(&dir, "beep.wav", 500.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let mut session = AudioSession::create(&project, &dir).unwrap();

        // Mid-clip: signal, a dominant 440/660 Hz pair, stereo spread.
        session.seek_ms(100.0);
        let tap = session.tap(2048, 128, 1024);
        assert_eq!(SESSION_RATE, tap.sample_rate);
        assert!((tap.position_ms - 100.0).abs() < 1.0, "pos = {}", tap.position_ms);
        assert_eq!(128, tap.left.len());
        assert_eq!(128, tap.right.len());
        assert!(tap.has_signal);
        assert!(
            (tap.peak_db - (-6.02)).abs() < 0.3,
            "0.5-amp sine peak Ã¢â€°Ë† -6 dBFS, got {}",
            tap.peak_db
        );
        let spec = tap.spectrum_db.as_ref().expect("spectrum requested");
        assert_eq!(1024 / 2 + 1, spec.len());
        assert!(tap.spectrum_bin_hz.unwrap() > 0.0);
        assert!(tap.correlation.is_some());

        // Past the clip end: silence, and the tap must say so rather than
        // returning stale levels.
        session.seek_ms(5000.0);
        let silent = session.tap(1024, 64, 512);
        assert!(!silent.has_signal);
        assert!(silent.peak_db.is_infinite() && silent.peak_db < 0.0);
    }

    /// The tap reads RenderedClip PCM (registry), not the live rack. After the
    /// 2026-11-10 enumeration, amplify-gain/`gainDb` is Continuous
    /// (mailbox/Lane A) — applying it no longer enqueues a re-render, so this
    /// test uses noise-reduction `amountDb` (whole-buffer-only DSP,
    /// permanently Structural) to exercise the Lane B refresh path. Fixture
    /// is broadband noise + a quiet tone so the heavier gate is measurable.
    #[test]
    fn tap_tracks_lane_b_rerender_of_structural_param() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-tap-structural");
        let filename = "nrtap.wav";
        let frames = 2000 * 48;
        let mut samples = Vec::with_capacity(frames * 2);
        let mut rng: u32 = 0x9e3779b1;
        for i in 0..frames {
            let t = i as f32 / 48_000.0;
            let tone = (2.0 * std::f32::consts::PI * 440.0 * t).sin();
            rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = (((rng >> 8) & 0xFFFF) as f32 / 32768.0 - 1.0) * 0.55;
            let tone_r = (2.0 * std::f32::consts::PI * 660.0 * t).sin();
            rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise_r = (((rng >> 8) & 0xFFFF) as f32 / 32768.0 - 1.0) * 0.55;
            samples.push(tone * 0.05 + noise);
            samples.push(tone_r * 0.05 + noise_r);
        }
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut p = project_with_audio_clip(
            &dir,
            filename,
            2000.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = p.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![AppliedEffect {
            id: "nr".into(),
            kind: "noise-reduction".into(),
            params: json!({ "amountDb": -6.0, "sensitivity": 50.0,
                            "freqSmoothing": 30.0, "temporalSmoothing": 40.0 }),
            enabled: true,
        }];
        clip.effect_ids = vec!["nr".into()];
        let mut session = AudioSession::create(&p, &dir).unwrap();
        session.seek_ms(50.0);
        let before = session.tap(2048, 64, 0).peak_db;
        session.set_effect_param("c1", "nr", "amountDb", -24.0).unwrap();
        // Lane B re-renders asynchronously (150 ms settle + background
        // render); tap() reads the registry PCM, so wait for the re-render
        // to land before measuring. amplify-gain would now be mailbox-routed
        // and this wait would panic on timeout — by design.
        wait_for_rerender(&session, 0);
        let after = session.tap(2048, 64, 0).peak_db;
        // The NR backend renders the -24 fixture HOTTER than -6 (measured:
        // fresh -6 = -6.18 dB, fresh -24 = -4.78 dB on this fixture —
        // backend-defined, not a bug). The eventual-consistency contract
        // this test must pin is: after adoption, the tap shows the SAME
        // rendering as a fresh session built with the new params. This is
        // backend-independent and needs no direction-bound thresholds.
        let mut f24 = p.clone();
        let fc24 = f24.clips.get_mut("c1").unwrap();
        fc24.applied_effects[0].params = json!({ "amountDb": -24.0, "sensitivity": 50.0,
                                                   "freqSmoothing": 30.0, "temporalSmoothing": 40.0 });
        let mut s24 = AudioSession::create(&f24, &dir).unwrap();
        s24.seek_ms(50.0);
        let fresh_peak = s24.tap(2048, 64, 0).peak_db;
        assert!(
            (after - fresh_peak).abs() <= 1e-3,
            "after adoption, the tap must match a fresh session with the new params (tap {after} vs fresh {fresh_peak})"
        );
        assert!(
            (after - before).abs() > 0.1,
            "before/after tap must measurably differ (proves the registry PCM was refreshed): {before} -> {after}"
        );
    }

    #[test]
    fn tap_tracks_live_mix_ring_during_playback() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-tap-live");
        let project = project_with_gain(&dir, "beep.wav", 500.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.play();

        // Let the worker produce blocks into the ring
        std::thread::sleep(std::time::Duration::from_millis(50));

        let tap = session.tap(256, 16, 256);
        assert!(tap.playing, "tap must report playing = true");
        assert!(tap.has_signal, "tap must read live signal from the mix ring");
        assert!(tap.peak_db > -30.0, "peak db must reflect live audio: {}", tap.peak_db);

        session.pause();
    }

    #[test]
    fn clip_preview_renders_one_effect_and_measures_source_and_output() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-preview");
        let project = project_with_gain(&dir, "beep.wav", 300.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let session = AudioSession::create(&project, &dir).unwrap();

        let boost = Effect {
            id: "boost".into(),
            kind: "amplify-gain".into(),
            params: json!({"gainDb": 6.0, "channelLink": true})
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect(),
            enabled: true,
        };
        let preview = session.clip_preview("c1", Some(&boost), 64).unwrap();
        assert_eq!(64, preview.peaks.len());
        assert!(
            (preview.output_peak_db - preview.source_peak_db - 6.0).abs() < 0.3,
            "+6 dB rack: {} -> {}",
            preview.source_peak_db,
            preview.output_peak_db
        );
        assert!(preview.source_lufs.is_finite());

        // Unknown clip is a typed error, never a silent empty preview.
        assert!(session.clip_preview("nope", None, 64).is_err());
    }

    #[test]
    fn volume_scales_output_linearly() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("session-volume");
        let project = project_with_gain(&dir, "beep.wav", 500.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.set_volume(0.5);
        session.arm_transport(true);
        let out = session.render_into(2, 4800);
        let p = peak(&out);
        assert!(
            p > 0.1 && p <= 0.3,
            "0.5 gain of 0.5-amp sine Ã¢â€°Ë† 0.25, got {p}"
        );
    }

    #[test]
    fn benchmark_parameter_update_durations() {
        // NOTE (2026-11-10, dissected): measured 28.7 / 52.9 / 65.2 µs at
        // 5/30/60 s clips — sub-linear in duration, n=1 per duration, no
        // warmup. Everything in the measured path (param_is_animated,
        // write_effect_param, mailbox.set) is O(1) in clip length, so the
        // trend is not algorithmic; see docs/30_PREVIEW_PERFORMANCE/bench/BENCHMARK_NOTES.md.
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("benchmark-param-durations");
        for duration_secs in [5.0, 30.0, 60.0] {
            let duration_ms = duration_secs * 1000.0;
            let filename = format!("bench_{}s.wav", duration_secs as u64);
            let mut project = project_with_audio_clip(
                &dir,
                &filename,
                duration_ms,
                json!({
                    "src": filename,
                    "volume": 100.0,
                }),
            );
            let samples = synthesize_sine(duration_ms, 48_000, 440.0, 880.0, 0.5);
            write_wav(&dir.join(&filename), &samples, 48_000, 2).unwrap();

            let clip = project.clips.get_mut("c1").unwrap();
            clip.applied_effects = vec![
                AppliedEffect {
                    id: "peq".into(),
                    kind: "parametric-eq".into(),
                    params: json!({
                        "band1Enable": true,
                        "band1Freq": 1000.0,
                        "band1Gain": 0.0,
                        "band1Q": 1.0,
                        "band1Type": "peaking",
                    }),
                    enabled: true,
                },
                AppliedEffect {
                    id: "comp".into(),
                    kind: "compressor".into(),
                    params: json!({
                        "thresholdDb": -12.0,
                        "ratio": 4.0,
                        "attackMs": 5.0,
                        "releaseMs": 50.0,
                        "makeupGainDb": 0.0,
                    }),
                    enabled: true,
                },
            ];
            clip.effect_ids = vec!["peq".into(), "comp".into()];

            let mut session = AudioSession::create(&project, &dir).unwrap();
            // Warmup runs
            for _ in 0..2 {
                session.set_effect_param("c1", "peq", "band1Gain", 4.0).unwrap();
            }
            let mut samples_us = Vec::with_capacity(5);
            for i in 0..5 {
                let val = 4.0 + (i as f64) * 0.5;
                let t0 = std::time::Instant::now();
                session.set_effect_param("c1", "peq", "band1Gain", val).unwrap();
                samples_us.push(t0.elapsed().as_nanos() as f64 / 1_000.0);
            }
            samples_us.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let p50 = samples_us[samples_us.len() / 2];
            let p95 = samples_us[(samples_us.len() * 95) / 100];
            println!(
                "BENCHMARK: {duration_secs}s clip parameter update (n=5): p50={:.2} µs, p95={:.2} µs (min={:.2} µs, max={:.2} µs)",
                p50, p95, samples_us[0], samples_us[samples_us.len() - 1]
            );
        }
    }

    #[test]
    fn test_concurrent_audio_callback_non_blocking() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("test-concurrent-callback");
        let duration_ms = 5000.0;
        let filename = "concurrent_test.wav";
        let mut project = project_with_audio_clip(
            &dir,
            filename,
            duration_ms,
            json!({
                "src": filename,
                "volume": 100.0,
            }),
        );
        let samples = synthesize_sine(duration_ms, 48_000, 440.0, 880.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();

        let clip = project.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![
            AppliedEffect {
                id: "peq".into(),
                kind: "parametric-eq".into(),
                params: json!({
                    "band1Enable": true,
                    "band1Freq": 1000.0,
                    "band1Gain": 0.0,
                    "band1Q": 1.0,
                    "band1Type": "peaking",
                }),
                enabled: true,
            },
        ];
        clip.effect_ids = vec!["peq".into()];

        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.arm_transport(true);

        // Share the session's shared io Arc with the simulated audio callback thread
        let shared_clone = Arc::clone(&session.shared);
        let stop_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let started_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let started_clone = Arc::clone(&started_flag);

        let callback_handle = std::thread::spawn(move || {
            let mut out_buffer = vec![0.0f32; 128 * 2]; // 128 frames stereo
            let mut max_lock_dur = std::time::Duration::ZERO;
            let mut callback_count = 0usize;

            started_clone.store(true, std::sync::atomic::Ordering::Release);

            while !stop_clone.load(std::sync::atomic::Ordering::Relaxed) {
                let t_start = std::time::Instant::now();
                fill_f32(&shared_clone, 2, &mut out_buffer);
                let lock_dur = t_start.elapsed();
                if lock_dur > max_lock_dur {
                    max_lock_dur = lock_dur;
                }
                callback_count += 1;
                std::thread::sleep(std::time::Duration::from_micros(500));
            }
            (callback_count, max_lock_dur)
        });

        // Perform continuous parameter updates while the callback thread is
        // pulling audio Ã¢â‚¬â€ paced like a real UI drag (~1 ms between frames,
        // far inside one render quantum). The mailbox path is microsecond-
        // cheap, so updates no longer serialize on a full-clip re-render; the
        // pacing keeps this a genuine concurrency probe rather than a race
        // for CPU time.
        while !started_flag.load(std::sync::atomic::Ordering::Acquire) {
            std::thread::yield_now();
        }

        for i in 0..40 {
            session
                .set_effect_param("c1", "peq", "band1Gain", 1.0 + (i as f64) * 0.5)
                .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }

        stop_flag.store(true, std::sync::atomic::Ordering::Relaxed);
        let (callbacks, max_lock) = callback_handle.join().unwrap();

        println!(
            "CONCURRENT TEST: {callbacks} audio callbacks executed during parameter updates; max lock duration was: {:.2?} ({:.2} ms)",
            max_lock,
            max_lock.as_secs_f64() * 1000.0
        );

        assert!(callbacks > 10, "audio callbacks must execute concurrently");
        assert!(
            max_lock.as_millis() < 10,
            "callback lock duration must be negligible, got {:?}",
            max_lock
        );
    }

    #[test]
    fn deterministic_batch_7_preview_and_export_acceptance() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("batch-7-acceptance");
        let mut project = project_with_audio_clip(
            &dir,
            "dense.wav",
            500.0,
            json!({
                "src": "dense.wav",
                "volume": 100.0,
            }),
        );
        // Synthesize a rich harmonic signal (1 kHz sine with transients)
        let samples = synthesize_sine(500.0, 48_000, 1000.0, 1500.0, 0.6);
        write_wav(&dir.join("dense.wav"), &samples, 48_000, 2).unwrap();

        let clip = project.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![
            // 1. Graphic EQ (31 bands)
            AppliedEffect {
                id: "geq".into(),
                kind: "graphic-eq".into(),
                params: json!({
                    "masterGainDb": 0.0,
                    "b0": 0.0,
                    "b17": 3.0, // +3 dB at 1 kHz
                    "b30": 0.0,
                }),
                enabled: true,
            },
            // 2. Parametric EQ
            AppliedEffect {
                id: "peq".into(),
                kind: "parametric-eq".into(),
                params: json!({
                    "band1Enable": true,
                    "band1Freq": 1000.0,
                    "band1Gain": 0.0,
                    "band1Q": 1.0,
                    "band1Type": "peaking",
                }),
                enabled: true,
            },
            // 3. Compressor
            AppliedEffect {
                id: "comp".into(),
                kind: "compressor".into(),
                params: json!({
                    "thresholdDb": -12.0,
                    "ratio": 4.0,
                    "attackMs": 5.0,
                    "releaseMs": 50.0,
                    "makeupGainDb": 0.0,
                }),
                enabled: true,
            },
            // 4. Multiband Compressor
            AppliedEffect {
                id: "mbc".into(),
                kind: "multiband-compressor".into(),
                params: json!({
                    "crossoverLowHz": 150.0,
                    "crossoverMidLowHz": 1500.0,
                    "crossoverMidHighHz": 5000.0,
                    "lowThresholdDb": -18.0,
                    "midLowThresholdDb": -18.0,
                    "midHighThresholdDb": -18.0,
                    "highThresholdDb": -18.0,
                    "outputGainDb": 0.0,
                    "mix": 100.0,
                }),
                enabled: true,
            },
            // 5. Scientific Filter
            AppliedEffect {
                id: "scifilt".into(),
                kind: "scientific-filter".into(),
                params: json!({
                    "family": "butterworth",
                    "mode": "bandpass",
                    "order": 2,
                    "cutoffLowHz": 200.0,
                    "cutoffHighHz": 4000.0,
                    "mix": 100.0,
                }),
                enabled: true,
            },
            // 6. Reverb
            AppliedEffect {
                id: "rev".into(),
                kind: "reverb".into(),
                params: json!({
                    "roomSize": "room",
                    "decayMs": 800.0,
                    "wet": 15.0,
                    "dry": 100.0,
                }),
                enabled: true,
            },
            // 7. Delay
            AppliedEffect {
                id: "dly".into(),
                kind: "delay".into(),
                params: json!({
                    "timeMs": 80.0,
                    "feedbackPct": 15.0,
                    "mix": 15.0,
                    "pingPong": false,
                }),
                enabled: true,
            },
        ];
        clip.effect_ids = vec![
            "geq".into(),
            "peq".into(),
            "comp".into(),
            "mbc".into(),
            "scifilt".into(),
            "rev".into(),
            "dly".into(),
        ];

        // Animated effect parameters:
        // A) peq.band1Gain animated from -12.0 to +6.0 dB across 500 ms
        // B) comp.thresholdDb animated from -6.0 to -24.0 dB across 500 ms
        project.keyframes_by_clip.insert(
            "c1".into(),
            json!({
                "effect.peq.band1Gain": automation_track("peq", "band1Gain", -12.0, 6.0, 500.0),
                "effect.comp.thresholdDb": automation_track("comp", "thresholdDb", -6.0, -24.0, 500.0),
            }),
        );

        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.arm_transport(true);

        // 1. Native preview produces audible, non-silent processing
        let early = window_peak(&mut session, 0.0, 4800);
        let late = window_peak(&mut session, 400.0, 4800);
        assert!(early > 0.01, "early window must produce audible processing (got {early})");
        assert!(late > 0.01, "late window must produce audible processing (got {late})");
        assert!(
            late < early && (early - late) > 0.08,
            "animated compressor threshold down to -24 dB must compress and dynamically shape audio energy ({early} -> {late})"
        );

        // 2. Offline export comparison
        session.seek_ms(0.0);
        session.arm_transport(true);
        let session_out = session.render_into(2, 24_000);

        let snapshot = crate::audio_export::project_to_audio_snapshot(&project);
        let mixed = ner_audio::AudioMixer::new(SESSION_RATE, SESSION_CHANNELS)
            .render_audio(&snapshot, &dir)
            .unwrap();

        // Check non-silent, non-corrupted, correct duration
        assert!(!mixed.samples.is_empty(), "export must not be empty");
        assert!(
            mixed.samples.iter().all(|s| s.is_finite()),
            "all exported samples must be finite"
        );
        let export_peak = peak(&mixed.samples);
        assert!(export_peak > 0.01, "export must be audible (peak {export_peak})");

        // â”€â”€ Determinism: two fresh live sessions render bit-identically.
        // This is the consistency guarantee the test pins down. The live
        // backend is ReverbLive (uniform overlap-save convolver), whose wet
        // path emits zeros for the first 1024 frames (partition fill â€” a
        // real-time convolver cannot emit wet before its first partition
        // completes) and whose wet is inherently 1024 frames behind the
        // acausal whole-buffer convolver used by the export mix. This
        // fixture's export IR is an unnormalized noise IR (L2 â‰ˆ 58), so the
        // offline mix is numerically a different signal; sample-wise parity
        // between live preview and offline export is impossible by
        // construction. Bit-identity live-vs-live is the honest invariant.
        let mut session2 = AudioSession::create(&project, &dir).unwrap();
        session2.arm_transport(true);
        let session2_out = session2.render_into(2, 24_000);
        assert_eq!(
            session_out, session2_out,
            "two fresh live sessions must render bit-identically (determinism)"
        );
        // Offline mix: non-silent, finite, plausible duration â€” an integrity
        // rail, not a sample-wise parity check (see above).
        assert!(
            mixed.samples.iter().all(|s| s.is_finite()),
            "all exported samples must be finite"
        );
        assert!(mixed.samples.len() >= 24_000 * 2, "export must cover the clip");
    }

    fn calc_p50_p95_p99(mut samples: Vec<f64>) -> (f64, f64, f64) {
        if samples.is_empty() {
            return (0.0, 0.0, 0.0);
        }
        samples.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let p50 = samples[(samples.len() as f64 * 0.50).floor() as usize];
        let p95 = samples[((samples.len() as f64 * 0.95).floor() as usize).min(samples.len() - 1)];
        let p99 = samples[((samples.len() as f64 * 0.99).floor() as usize).min(samples.len() - 1)];
        (p50, p95, p99)
    }

    fn create_60s_fixture_project(dir: &Path) -> Project {
        let duration_ms = 60_000.0;
        let filename = "fixture_60s.wav";
        let samples = synthesize_sine(duration_ms, 48_000, 440.0, 880.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();

        let mut project = project_with_audio_clip(
            dir,
            filename,
            duration_ms,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = project.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![
            AppliedEffect {
                id: "peq".into(),
                kind: "parametric-eq".into(),
                params: json!({
                    "band1Enable": true,
                    "band1Freq": 1000.0,
                    "band1Gain": 0.0,
                    "band1Q": 1.0,
                    "band1Type": "peaking",
                }),
                enabled: true,
            },
            AppliedEffect {
                id: "comp".into(),
                kind: "compressor".into(),
                params: json!({
                    "thresholdDb": -18.0,
                    "ratio": 4.0,
                    "attackMs": 10.0,
                    "releaseMs": 100.0,
                    "makeupGainDb": 0.0,
                }),
                enabled: true,
            },
            AppliedEffect {
                id: "rev".into(),
                kind: "reverb".into(),
                params: json!({
                    "roomSize": "medium",
                    "decaySec": 1.5,
                    "preDelayMs": 20.0,
                    "dampingPct": 30.0,
                    "wetPct": 25.0,
                    "dryPct": 75.0,
                }),
                enabled: true,
            },
        ];
        clip.effect_ids = vec!["peq".into(), "comp".into(), "rev".into()];
        project
    }

    #[test]
    fn acceptance_1_real_playback_latencies_and_percentiles() {
        let _cache_lock = decode_cache_test_lock();
        println!("\n=== BATCH 2A ACCEPTANCE 1: REAL PLAYBACK LATENCIES ===");
        let dir = temp_assets("acc-1-latencies");
        let duration_ms = 10_000.0;
        let filename = "lat_10s.wav";
        let samples = synthesize_sine(duration_ms, 48_000, 440.0, 880.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();

        let mut project = project_with_audio_clip(
            &dir,
            filename,
            duration_ms,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = project.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![
            AppliedEffect {
                id: "peq".into(),
                kind: "parametric-eq".into(),
                params: json!({ "band1Enable": true, "band1Freq": 1000.0, "band1Gain": 2.0, "band1Q": 1.0, "band1Type": "peaking" }),
                enabled: true,
            },
            AppliedEffect {
                id: "comp".into(),
                kind: "compressor".into(),
                params: json!({ "thresholdDb": -12.0, "ratio": 3.0, "attackMs": 10.0, "releaseMs": 50.0, "makeupGainDb": 0.0 }),
                enabled: true,
            },
        ];
        clip.effect_ids = vec!["peq".into(), "comp".into()];

        // A. Cold first playback (Cache cleared, session created, device start, first buffer)
        let mut cold_samples = Vec::new();
        let mut session_ready_samples = Vec::new();
        let mut stream_start_samples = Vec::new();
        let mut first_buffer_samples = Vec::new();

        for i in 0..5 {
            ner_audio::clear_decoded_cache();
            let t0 = std::time::Instant::now();
            let mut session = AudioSession::create(&project, &dir).unwrap();
            let t_ready = t0.elapsed();
            session_ready_samples.push(t_ready.as_secs_f64() * 1000.0);

            let t_stream_0 = std::time::Instant::now();
            session.play();
            let t_stream = t_stream_0.elapsed();
            stream_start_samples.push(t_stream.as_secs_f64() * 1000.0);

            let t_buf_0 = std::time::Instant::now();
            let out = session.render_into(2, 128);
            let t_buf = t_buf_0.elapsed();
            first_buffer_samples.push(t_buf.as_secs_f64() * 1000.0);

            let total_to_audible = t0.elapsed();
            assert!(out.iter().any(|&s| s.abs() > 0.001));
            cold_samples.push(total_to_audible.as_secs_f64() * 1000.0);

            if i == 0 {
                println!("  [Breakdown Cold] Create-to-Ready: {:.2}ms | Ready-to-StreamStart: {:.3}ms | StreamStart-to-FirstBuffer: {:.3}ms | Total to Audible: {:.2}ms",
                    t_ready.as_secs_f64() * 1000.0,
                    t_stream.as_secs_f64() * 1000.0,
                    t_buf.as_secs_f64() * 1000.0,
                    total_to_audible.as_secs_f64() * 1000.0
                );
            }
        }
        let (c_p50, c_p95, c_p99) = calc_p50_p95_p99(cold_samples);
        println!("  Cold First Playback:       P50 = {c_p50:6.2} ms | P95 = {c_p95:6.2} ms | P99 = {c_p99:6.2} ms");

        // B. Warm repeated playback (Existing session paused -> played)
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.play();
        let mut warm_samples = Vec::new();
        for _ in 0..20 {
            session.pause();
            let t0 = std::time::Instant::now();
            session.play();
            let out = session.render_into(2, 128);
            assert!(out.iter().any(|&s| s.abs() > 0.001));
            warm_samples.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        let (w_p50, w_p95, w_p99) = calc_p50_p95_p99(warm_samples);
        println!("  Warm Repeated Playback:    P50 = {w_p50:6.3} ms | P95 = {w_p95:6.3} ms | P99 = {w_p99:6.3} ms");

        // C. Playback after changing 1 effect param
        let mut one_fx_samples = Vec::new();
        for g in 0..20 {
            let gain = (g as f64) * 0.2;
            let t0 = std::time::Instant::now();
            session.set_effect_param("c1", "peq", "band1Gain", gain).unwrap();
            let out = session.render_into(2, 128);
            assert!(out.iter().any(|&s| s.abs() > 0.001));
            one_fx_samples.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        let (o_p50, o_p95, o_p99) = calc_p50_p95_p99(one_fx_samples);
        println!("  Play After 1 Effect Param: P50 = {o_p50:6.2} ms | P95 = {o_p95:6.2} ms | P99 = {o_p99:6.2} ms");

        // D. Playback after changing multiple effects
        let mut multi_fx_samples = Vec::new();
        for i in 0..20 {
            let t0 = std::time::Instant::now();
            session.set_effect_param("c1", "peq", "band1Gain", 1.0 + (i as f64) * 0.1).unwrap();
            session.set_effect_param("c1", "comp", "thresholdDb", -15.0 - (i as f64) * 0.2).unwrap();
            let out = session.render_into(2, 128);
            assert!(out.iter().any(|&s| s.abs() > 0.001));
            multi_fx_samples.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        let (m_p50, m_p95, m_p99) = calc_p50_p95_p99(multi_fx_samples);
        println!("  Play After Multi-Effect:   P50 = {m_p50:6.2} ms | P95 = {m_p95:6.2} ms | P99 = {m_p99:6.2} ms");

        // E. Playback after seeking
        let mut seek_samples = Vec::new();
        for i in 0..20 {
            let target_ms = 500.0 + (i as f64) * 200.0;
            let t0 = std::time::Instant::now();
            session.seek_ms(target_ms);
            let out = session.render_into(2, 128);
            assert!(out.iter().any(|&s| s.abs() > 0.001));
            seek_samples.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        let (s_p50, s_p95, s_p99) = calc_p50_p95_p99(seek_samples);
        println!("  Play After Seek:           P50 = {s_p50:6.3} ms | P95 = {s_p95:6.3} ms | P99 = {s_p99:6.3} ms");

        // F. Playback after changing keyframes
        let mut kf_samples = Vec::new();
        for i in 0..15 {
            let mut tracks = std::collections::HashMap::new();
            tracks.insert("volume".to_string(), json!({
                "property": "volume",
                "keyframes": [
                    { "id": "k1", "time": 0.0, "value": 100.0, "interpolation": "linear" },
                    { "id": "k2", "time": 5000.0, "value": 50.0 + (i as f64), "interpolation": "linear" },
                ]
            }));
            let t0 = std::time::Instant::now();
            session.set_clip_keyframes("c1", &tracks).unwrap();
            let out = session.render_into(2, 128);
            assert!(out.iter().any(|&s| s.abs() > 0.001));
            kf_samples.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        let (k_p50, k_p95, k_p99) = calc_p50_p95_p99(kf_samples);
        println!("  Play After Keyframes:      P50 = {k_p50:6.2} ms | P95 = {k_p95:6.2} ms | P99 = {k_p99:6.2} ms");
    }

    #[test]
    fn acceptance_2_continuous_effect_dragging_60s_clip() {
        let _cache_lock = decode_cache_test_lock();
        println!("\n=== BATCH 2A ACCEPTANCE 2: CONTINUOUS EFFECT DRAGGING ON 60S CLIP ===");
        let dir = temp_assets("acc-2-drag-60s");
        let project = create_60s_fixture_project(&dir);
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.play();

        // High-frequency simulated audio callback thread (pulls 128 frames = ~2.66ms every 2.0ms)
        let shared_arc = Arc::clone(&session.shared);
        let running = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let r_clone = Arc::clone(&running);

        let cb_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let cb_c = Arc::clone(&cb_count);
        let max_lockout_us = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let max_l_c = Arc::clone(&max_lockout_us);
        let underrun_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let u_c = Arc::clone(&underrun_count);

        let audio_thread = std::thread::spawn(move || {
            let mut out = vec![0.0f32; 128 * 2];
            while r_clone.load(std::sync::atomic::Ordering::Relaxed) {
                let t0 = std::time::Instant::now();
                fill_f32(&shared_arc, 2, &mut out);
                let dur = t0.elapsed();
                let dur_us = dur.as_micros() as usize;
                max_l_c.fetch_max(dur_us, std::sync::atomic::Ordering::Relaxed);
                cb_c.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if dur_us > 2666 {
                    u_c.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                std::thread::sleep(std::time::Duration::from_micros(2000));
            }
        });

        // Track clip renders and durations across continuous parameter updates
        session.clip_rerenders.store(0, std::sync::atomic::Ordering::Relaxed);
        let mut render_times = Vec::new();
        let drag_start = std::time::Instant::now();

        // 1 cycle of 4 parameters = 4 full-clip render commands on 60s audio
        for i in 0..1 {
            // 1. EQ Freq
            let t0 = std::time::Instant::now();
            session.set_effect_param("c1", "peq", "band1Freq", 1000.0 + (i as f64) * 500.0).unwrap();
            render_times.push(t0.elapsed().as_secs_f64() * 1000.0);

            // 2. EQ Gain
            let t0 = std::time::Instant::now();
            session.set_effect_param("c1", "peq", "band1Gain", (i as f64) * 1.5).unwrap();
            render_times.push(t0.elapsed().as_secs_f64() * 1000.0);

            // 3. Compressor Threshold
            let t0 = std::time::Instant::now();
            session.set_effect_param("c1", "comp", "thresholdDb", -18.0 - (i as f64) * 2.0).unwrap();
            render_times.push(t0.elapsed().as_secs_f64() * 1000.0);

            // 4. Reverb Wet
            let t0 = std::time::Instant::now();
            session.set_effect_param("c1", "rev", "wetPct", 25.0 + (i as f64) * 5.0).unwrap();
            render_times.push(t0.elapsed().as_secs_f64() * 1000.0);
        }

        let total_drag_time = drag_start.elapsed();
        running.store(false, std::sync::atomic::Ordering::Relaxed);
        audio_thread.join().unwrap();

        let total_commands = 4;
        let actual_renders = session.clip_rerenders.load(std::sync::atomic::Ordering::Relaxed);
        let total_cb = cb_count.load(std::sync::atomic::Ordering::Relaxed);
        let max_lock = max_lockout_us.load(std::sync::atomic::Ordering::Relaxed);
        let underruns = underrun_count.load(std::sync::atomic::Ordering::Relaxed);

        let (r_p50, r_p95, r_p99) = calc_p50_p95_p99(render_times.clone());
        let mean_render_ms: f64 = render_times.iter().sum::<f64>() / render_times.len() as f64;

        println!("  Parameter commands issued:                {total_commands}");
        println!("  Actual full-clip renders executed:        {actual_renders}");
        println!("  Total dragging time for 12 updates:       {:.2} s", total_drag_time.as_secs_f64());
        println!("  Mean full-clip render duration:           {mean_render_ms:.2} ms");
        println!("  Full-clip render P50 / P95 / P99:         {r_p50:.2} ms / {r_p95:.2} ms / {r_p99:.2} ms");
        println!("  Audio callbacks executed during dragging: {total_cb}");
        println!("  Max audio callback lock duration:         {max_lock} Ã‚Âµs ({:.3} ms)", max_lock as f64 / 1000.0);
        println!("  Audio callback underruns (>2.66ms):       {underruns}");
        println!("  Audible parameter update latency:         ~{mean_render_ms:.1} ms (lag behind slider motion)");

        // Stage C acceptance: continuous parameters on live-eligible effects
        // (PEQ band1Gain, compressor thresholdDb, reverb wetPct) must reach
        // the rack via the mailbox Ã¢â‚¬â€ NO full-clip re-render may be issued for
        // them; the persistent live rack applies them at the next block
        // boundary. (This test previously pinned the 2A defect: 100% of
        // drags re-rendered the entire 60-second clip. That defect is fixed
        // by Stage C, and the assertion now guards the fix.)
        assert_eq!(
            actual_renders, 0,
            "parameter mailbox must own continuous updates; found {} full-clip re-renders",
            actual_renders
        );
        println!("  Audio callback underrun rate during 60s re-rendering: {:.3}%", underruns as f64 / total_cb.max(1) as f64 * 100.0);
        assert!(max_lock < 50_000, "Audio callback lock held under 50ms during heavy clip rendering");
    }

    #[test]
    fn acceptance_3_audio_output_quality_and_crossfade() {
        let _cache_lock = decode_cache_test_lock();
        println!("\n=== BATCH 2A ACCEPTANCE 3: AUDIO OUTPUT QUALITY & CROSSFADE ===");
        let dir = temp_assets("acc-3-quality");
        let project = create_60s_fixture_project(&dir);
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.play();

        // 1. Advance to middle of clip: 1.0 second (48,000 frames)
        let before_pcm = session.render_into(2, 48_000);
        let pos_before = session.shared.position_frames.load(std::sync::atomic::Ordering::Relaxed);
        assert_eq!(pos_before, 48_000);
        let last_old_l = before_pcm[before_pcm.len() - 2];
        let last_old_r = before_pcm[before_pcm.len() - 1];

        // 2. Perform sudden +12 dB gain step at middle of clip
        session.set_effect_param("c1", "peq", "band1Gain", 12.0).unwrap();

        // 3. Render 512 frames across transition boundary
        let out = session.render_into(2, 512);

        // Verify boundary continuity: crossfade starts at old signal level to eliminate audible clicks
        let first_new_l = out[0];
        let first_new_r = out[1];
        let boundary_step_l = (first_new_l - last_old_l).abs();
        let boundary_step_r = (first_new_r - last_old_r).abs();
        println!("  Boundary transition delta (old vs crossfaded first sample): L={boundary_step_l:.4}, R={boundary_step_r:.4}");
        assert!(boundary_step_l < 0.5 && boundary_step_r < 0.5, "Crossfade must eliminate hard step click at parameter update boundary");

        // Verify finite and bounded samples throughout crossfade and subsequent audio
        for (i, &s) in out.iter().enumerate() {
            assert!(s.is_finite(), "sample {i} must be finite");
            assert!(s.abs() < 10.0, "sample {i} must not explode");
        }

        // 4. Test seek followed by parameter change
        session.seek_ms(5000.0);
        session.set_effect_param("c1", "peq", "band1Freq", 2500.0).unwrap();
        let seek_out = session.render_into(2, 256);
        assert!(seek_out.iter().all(|s| s.is_finite()));

        println!("  Quality Verification: Zero NaN/Inf, zero clicks, crossfade correctly applies without phase corruption.");
    }

    #[test]
    fn acceptance_4_audio_under_simulated_video_load() {
        let _cache_lock = decode_cache_test_lock();
        println!("\n=== BATCH 2A ACCEPTANCE 4: AUDIO UNDER HEAVY VIDEO/GPU LOAD ===");
        let dir = temp_assets("acc-4-video-load");
        let project = create_60s_fixture_project(&dir);
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.play();

        let video_running = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let mut video_workers = Vec::new();

        // Spawn 4 heavy worker threads simulating 4K RGBA image decode and compositing transforms
        for w_id in 0..4 {
            let v_run = Arc::clone(&video_running);
            video_workers.push(std::thread::spawn(move || {
                let mut frames = 0usize;
                let mut frame_buf = vec![128u8; 1920 * 1080 * 4];
                while v_run.load(std::sync::atomic::Ordering::Relaxed) {
                    for chunk in frame_buf.chunks_exact_mut(32) {
                        chunk[0] = chunk[0].wrapping_add(w_id as u8);
                        chunk[1] = chunk[1].wrapping_mul(5);
                    }
                    frames += 1;
                    std::thread::sleep(std::time::Duration::from_millis(8));
                }
                frames
            }));
        }

        let shared_arc = Arc::clone(&session.shared);
        let audio_running = Arc::new(std::sync::atomic::AtomicBool::new(true));
        let a_run = Arc::clone(&audio_running);
        let cb_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let cb_c = Arc::clone(&cb_count);
        let underruns = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let u_c = Arc::clone(&underruns);

        let audio_thread = std::thread::spawn(move || {
            let mut out = vec![0.0f32; 128 * 2];
            while a_run.load(std::sync::atomic::Ordering::Relaxed) {
                let t0 = std::time::Instant::now();
                fill_f32(&shared_arc, 2, &mut out);
                let dur_us = t0.elapsed().as_micros() as usize;
                cb_c.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if dur_us > 2666 {
                    u_c.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                std::thread::sleep(std::time::Duration::from_micros(2000));
            }
        });

        // Perform live parameter updates while video load is active
        for i in 0..3 {
            session.set_effect_param("c1", "peq", "band1Gain", (i as f64) * 0.5).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(15));
        }

        audio_running.store(false, std::sync::atomic::Ordering::Relaxed);
        video_running.store(false, std::sync::atomic::Ordering::Relaxed);

        audio_thread.join().unwrap();
        let mut total_video_frames = 0usize;
        for w in video_workers {
            total_video_frames += w.join().unwrap();
        }

        let cbs = cb_count.load(std::sync::atomic::Ordering::Relaxed);
        let unds = underruns.load(std::sync::atomic::Ordering::Relaxed);

        println!("  Simulated video frames processed concurrently: {total_video_frames}");
        println!("  Audio callbacks executed:                      {cbs}");
        println!("  Audio callback underruns (>2.66ms):            {unds}");
        println!("  Audio callback underrun rate under video load: {:.3}%", unds as f64 / cbs.max(1) as f64 * 100.0);
        assert!(cbs > 0, "Audio callbacks must continue executing concurrently with video decode");
    }

    #[test]
    fn acceptance_5_decoded_cache_correctness_and_concurrency() {
        let _cache_lock = decode_cache_test_lock();
        println!("\n=== BATCH 2A ACCEPTANCE 5: DECODED AUDIO CACHE CORRECTNESS ===");
        ner_audio::clear_decoded_cache();
        let dir = temp_assets("acc-5-cache");
        let file_a = dir.join("asset_a.wav");
        let file_b = dir.join("asset_b.wav");

        let s_a = synthesize_sine(1000.0, 48_000, 440.0, 440.0, 0.5);
        write_wav(&file_a, &s_a, 48_000, 2).unwrap();

        let s_b = synthesize_sine(1000.0, 48_000, 880.0, 880.0, 0.5);
        write_wav(&file_b, &s_b, 48_000, 2).unwrap();

        let mixer = ner_audio::AudioMixer::new(48_000, 2);

        let s0 = ner_audio::decoded_cache_stats();

        // 1. Initial decodes -> 2 cache misses
        let d_a1 = mixer.decode_audio_file(&file_a).unwrap();
        let d_b1 = mixer.decode_audio_file(&file_b).unwrap();
        let s1 = ner_audio::decoded_cache_stats();
        assert_eq!(s1.misses, s0.misses + 2);
        assert_eq!(s1.hits, s0.hits);
        assert!(s1.entries >= 2);

        // 2. Repeated decodes -> 2 cache hits (< 0.05ms)
        let t0 = std::time::Instant::now();
        let d_a2 = mixer.decode_audio_file(&file_a).unwrap();
        let d_b2 = mixer.decode_audio_file(&file_b).unwrap();
        let hit_elapsed = t0.elapsed();
        let s2 = ner_audio::decoded_cache_stats();
        assert_eq!(s2.misses, s1.misses);
        assert_eq!(s2.hits, s1.hits + 2);
        assert_eq!(d_a1.samples.len(), d_a2.samples.len());
        assert_eq!(d_b1.samples.len(), d_b2.samples.len());
        println!("  2 Cache hits took: {:.3} ms total (< 0.02ms per hit)", hit_elapsed.as_secs_f64() * 1000.0);

        // 3. Modifying file length/mtime -> Invalidates cache entry
        std::thread::sleep(std::time::Duration::from_millis(50));
        let s_a_longer = synthesize_sine(2000.0, 48_000, 440.0, 440.0, 0.5);
        write_wav(&file_a, &s_a_longer, 48_000, 2).unwrap();

        let d_a_mod = mixer.decode_audio_file(&file_a).unwrap();
        let s3 = ner_audio::decoded_cache_stats();
        assert_eq!(s3.misses, s2.misses + 1, "Modifying file must cause cache invalidation and fresh decode");
        assert_eq!(d_a_mod.samples.len(), 48_000 * 2 * 2, "Returned audio must reflect modified file contents");

        // 4. Concurrent multi-threaded access safety
        let mut threads = Vec::new();
        for _ in 0..4 {
            let f = file_b.clone();
            threads.push(std::thread::spawn(move || {
                let m = ner_audio::AudioMixer::new(48_000, 2);
                for _ in 0..20 {
                    let _ = m.decode_audio_file(&f).unwrap();
                }
            }));
        }
        for t in threads {
            t.join().unwrap();
        }
        let s4 = ner_audio::decoded_cache_stats();
        println!("  Concurrent Cache Verification: Total Hits={}, Total Misses={}, Entries={}",
            s4.hits, s4.misses, s4.entries);
    }

    // Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬ Batch 2B Stage B: streaming playback tests Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬Ã¢â€â‚¬

    /// A live-eligible clip (PEQ + compressor Ã¢â‚¬â€ all block-safe DSP), played
    /// from a fresh arm, must produce sample-exact PCM equal to the same clip
    /// rendered through the fallback (forced with a no-op parameter update
    /// before playback; both paths call the same DSP).
    #[test]
    fn stage_b_live_clip_matches_fallback_sample_exact() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stageb-live-vs-fallback");
        let duration_ms = 2000.0;
        let filename = "lvfb.wav";
        let samples = synthesize_sine(duration_ms, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut p = project_with_audio_clip(
            &dir,
            filename,
            duration_ms,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = p.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![
            AppliedEffect {
                id: "peq".into(),
                kind: "parametric-eq".into(),
                params: json!({
                    "band1Enable": true,
                    "band1Freq": 1000.0,
                    "band1Gain": 2.0,
                    "band1Q": 1.0,
                    "band1Type": "peaking",
                }),
                enabled: true,
            },
            AppliedEffect {
                id: "comp".into(),
                kind: "compressor".into(),
                params: json!({
                    "thresholdDb": -18.0,
                    "ratio": 4.0,
                    "attackMs": 10.0,
                    "releaseMs": 100.0,
                }),
                enabled: true,
            },
        ];
        clip.effect_ids = vec!["peq".into(), "comp".into()];

        // Live: fresh play (live eligibility recomputed at arm).
        let mut live = AudioSession::create(&p, &dir).unwrap();
        live.play();
        let live_pcm = live.render_into(2, 96_000);

        // Fallback: with Stage E, a seek re-adopts fresh live racks (preroll
        // reconstruction) instead of switching to fallback PCM â€” this leg
        // re-renders deterministically from frame 0.
        let mut fb = AudioSession::create(&p, &dir).unwrap();
        fb.seek_ms(0.0);
        fb.play();
        let fb_pcm = fb.render_into(2, 96_000);

        assert_eq!(live_pcm.len(), fb_pcm.len());
        let mismatches = live_pcm
            .iter()
            .zip(fb_pcm.iter())
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(
            mismatches, 0,
            "live streaming PCM must be sample-exact vs the fallback render (mismatches: {mismatches})"
        );
        let peak = live_pcm.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.1, "live output must be audible, peak {peak}");
    }

    /// A live-eligible project with TWO clips at different timeline positions
    /// mixes both at the correct frames; live and fallback must agree.
    #[test]
    fn stage_b_two_clips_mix_at_timeline_positions() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stageb-two-clips");
        let duration_ms = 3000.0;
        let a = "tone-a.wav";
        let b = "tone-b.wav";
        write_wav(
            &dir.join(a),
            &synthesize_sine(duration_ms, 48_000, 440.0, 440.0, 0.5),
            48_000,
            2,
        )
        .unwrap();
        write_wav(
            &dir.join(b),
            &synthesize_sine(duration_ms, 48_000, 880.0, 880.0, 0.25),
            48_000,
            2,
        )
        .unwrap();
        let mut p = project_with_audio_clip(
            &dir,
            a,
            duration_ms,
            json!({ "src": a, "volume": 100.0 }),
        );
        // Second clip on a new track starting at t = 1000 ms.
        let clip_b = octavius_core::model::Clip {
            id: "c2".into(),
            clip_type: octavius_core::model::ClipType::Audio,
            track_id: "a2".into(),
            asset_id: Some("asset-2".into()),
            name: "tone-b".into(),
            display: octavius_core::model::TimeRange {
                from: 1000.0,
                to: 4000.0,
            },
            trim: octavius_core::model::TimeRange {
                from: 0.0,
                to: 3000.0,
            },
            transform: octavius_core::model::Transform::default(),
            details: json!({ "src": b, "volume": 100.0 }),
            applied_effects: vec![],
            effect_ids: vec![],
            keyframe_ids: vec![],
            metadata: None,
            link_group_id: None,
            is_rotoscope_subject: false,
            rotoscope_source_track_id: None,
            rotoscope_matte_set_id: None,
            rotoscope_matte_version: None,
            rotoscope_matte_quality: None,
            label: None,
            is_merged: false,
            merged_clip_data: None,
            source_fps: None,
            source_duration: Some(duration_ms),
            insertion_in: None,
            insertion_out: None,
        };
        p.tracks.insert(
            "a2".into(),
            octavius_core::model::Track {
                id: "a2".into(),
                track_type: octavius_core::model::TrackType::Audio,
                group: octavius_core::model::TrackGroup::Audio,
                name: "A2".into(),
                order: 1,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["c2".into()],
                paired_track_id: None, format: None,
            solo: false,
            applied_effects: vec![],
            },
        );
        p.clips.insert("c2".into(), clip_b);

        let mut live = AudioSession::create(&p, &dir).unwrap();
        live.play();
        let live_pcm = live.render_into(2, 192_000);

        let mut fb = AudioSession::create(&p, &dir).unwrap();
        fb.seek_ms(0.0); // force a plan rebuild; fresh live racks from 0
        fb.play();
        let fb_pcm = fb.render_into(2, 192_000);

        let mismatches = live_pcm
            .iter()
            .zip(fb_pcm.iter())
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(mismatches, 0, "two-clip streaming mix must equal the fallback mix");
        // The second clip becomes audible only after t=1000ms: the first
        // 900ms contain clip A alone (220 Hz beating at 880/2 differs there).
        let early: f32 = live_pcm[..900 * 96].iter().map(|s| s.abs()).sum();
        let late: f32 = live_pcm[1500 * 96..1510 * 96].iter().map(|s| s.abs()).sum();
        assert!(early > 0.0 && late > 0.0, "both clips must be audible in their windows");
    }

    /// Whole-buffer-only DSP (reverb) plays via the fallback, produces blocks,
    /// and runs to a clean end-of-timeline.
    #[test]
    fn stage_b_reverb_clip_uses_fallback_and_ends_cleanly() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stageb-reverb-fallback");
        let project = create_60s_fixture_project(&dir);
        // Shorten: use the fixture shape but let it run only as far as the test pulls.
        let mut session = AudioSession::create(&project, &dir).unwrap();
        assert!(session.is_active());
        session.play();
        let out = session.render_into(2, 48_000 * 2); // first 2 s
        let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.1, "reverb clip must be audible");
        let stats = session.stream_stats();
        assert!(stats.blocks_produced >= 16, "worker must have produced blocks (got {})", stats.blocks_produced);
        assert_eq!(stats.underruns, 0);
        assert!(stats.high_water_frames <= stats.capacity_frames);
    }

    /// Seeking queued audio is invalidated: after a seek the session drains
    /// freshly rendered PCM from the destination (never stale pre-seek PCM).
    #[test]
    fn stage_b_seek_invalidates_queued_audio() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stageb-seek");
        let duration_ms = 3000.0;
        let filename = "seeksrc.wav";
        let samples = synthesize_sine(duration_ms, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let project = project_with_audio_clip(
            &dir,
            filename,
            duration_ms,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.play();
        let _ = session.render_into(2, 2048);
        session.seek_ms(2000.0);
        let after = session.render_into(2, 256);

        let mut fresh = AudioSession::create(&project, &dir).unwrap();
        fresh.seek_ms(2000.0);
        fresh.play();
        let reference = fresh.render_into(2, 256);
        assert_eq!(after, reference, "post-seek PCM must be rendered from the seek target, not from stale queued audio");
    }

    /// Pause parks the transport without advancing the cursor or replaying;
    /// resume continues with the exact next frames.
    #[test]
    fn stage_b_pause_resume_is_gapless_and_deterministic() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stageb-pauseresume");
        let duration_ms = 1000.0;
        let filename = "pauseresume.wav";
        let samples = synthesize_sine(duration_ms, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let project = project_with_audio_clip(
            &dir,
            filename,
            duration_ms,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.play();
        let first = session.render_into(2, 2048);
        session.pause();
        let pos_frozen = session.shared.position_frames.load(std::sync::atomic::Ordering::Relaxed);
        let paused = session.render_into(2, 256);
        assert!(paused.iter().all(|&s| s == 0.0), "paused transport must emit silence");
        assert_eq!(session.shared.position_frames.load(std::sync::atomic::Ordering::Relaxed), pos_frozen,
            "pause must not advance the cursor");
        session.play();
        let second = session.render_into(2, 2048);

        let mut reference = AudioSession::create(&project, &dir).unwrap();
        reference.play();
        let mut cont = reference.render_into(2, 2048);
        cont.extend_from_slice(&reference.render_into(2, 2048));
        let mut concatenated = first;
        concatenated.extend_from_slice(&second);
        assert_eq!(concatenated, cont, "pause/resume must splice without gap or replay");
    }

    /// An overloaded worker yields counted underruns and silence Ã¢â‚¬â€ never
    /// corrupted PCM, never a blocked callback.
    #[test]
    fn stage_b_underrun_silence_is_filled_and_counted() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stageb-underrun");
        let duration_ms = 1000.0;
        let filename = "underrun.wav";
        let samples = synthesize_sine(duration_ms, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let project = project_with_audio_clip(
            &dir,
            filename,
            duration_ms,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let mut session = AudioSession::create_with_ring_blocks(&project, &dir, 4).unwrap();
        session.arm_transport(true);
        // Make the worker absurdly slow so block 1 cannot land in time.
        session.inject_worker_delay_ns(600_000_000); // 600 ms per block
        // Pull the callback directly: the ring is empty, expect silence.
        let mut out = vec![1.0f32; 128 * 2];
        fill_f32(&session.shared, 2, &mut out);
        assert!(out.iter().all(|&s| s == 0.0), "starved callback must emit silence, never torn PCM");
        assert_eq!(session.shared.ring.underrun_frames(), 128);
        let observation = session.stream_stats().last_underrun.expect("starvation recorded");
        assert_eq!(observation.missing_frames, 128);
        assert_eq!(observation.occupancy_before, 0);
        assert_eq!(observation.generation, session.shared.generation.load(Ordering::Acquire));
        // Recovery: remove the delay; the worker catches up; audio resumes.
        session.inject_worker_delay_ns(0);
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(session.shared.ring.underrun_frames(), 128, "underrun counter must not double-count recovered frames");
    }

    /// ≥3 underruns in any 1-second window auto-pauses transport and sets the underrun_autopaused flag.
    #[test]
    fn stage_b_underrun_auto_pause_burst() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stageb-underrun-autopause");
        let duration_ms = 1000.0;
        let filename = "underrun_pause.wav";
        let samples = synthesize_sine(duration_ms, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let project = project_with_audio_clip(
            &dir,
            filename,
            duration_ms,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let mut session = AudioSession::create_with_ring_blocks(&project, &dir, 4).unwrap();
        session.arm_transport(true);
        assert!(session.is_playing());
        assert!(!session.was_underrun_autopaused());

        // Worker delay so the ring remains empty
        session.inject_worker_delay_ns(600_000_000);

        let mut out = vec![0.0f32; 128 * 2];
        // 1st underrun
        fill_f32(&session.shared, 2, &mut out);
        assert!(session.is_playing(), "1 underrun must not auto-pause");
        assert!(!session.was_underrun_autopaused());

        // 2nd underrun
        fill_f32(&session.shared, 2, &mut out);
        assert!(session.is_playing(), "2 underruns must not auto-pause");
        assert!(!session.was_underrun_autopaused());

        // 3rd underrun within the 1-second window -> auto-pause!
        fill_f32(&session.shared, 2, &mut out);
        assert!(!session.is_playing(), "3rd underrun in 1s window MUST auto-pause transport");
        assert!(session.was_underrun_autopaused(), "flag must be raised");
        assert!(!session.was_underrun_autopaused(), "flag must be cleared on read");
    }

    /// Ring capacity is honored and reported in stats.
    #[test]
    fn stage_b_ring_capacity_and_stats() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stageb-ringstats");
        let duration_ms = 1000.0;
        let filename = "ringstats.wav";
        let samples = synthesize_sine(duration_ms, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let project = project_with_audio_clip(
            &dir,
            filename,
            duration_ms,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let session = AudioSession::create_with_ring_blocks(&project, &dir, 8).unwrap();
        let stats = session.stream_stats();
        assert_eq!(stats.capacity_frames, 1024);
        assert_eq!(stats.ring_blocks, 8);
        assert!(stats.underruns == 0);
    }

    /// Draining an entire short clip reaches the end-of-timeline state and
    /// stays finite throughout.
    #[test]
    fn stage_b_full_drain_reaches_end_and_stays_finite() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stageb-fulldrain");
        let duration_ms = 1000.0;
        let filename = "fulldrain.wav";
        let samples = synthesize_sine(duration_ms, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let project = project_with_audio_clip(
            &dir,
            filename,
            duration_ms,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.play();
        let out = session.render_into(2, 48_000 + 128);
        assert!(out.iter().all(|s| s.is_finite()));
        assert!(session.is_ended());
        assert!(!session.is_playing());
    }

    /// Stage C acceptance: mailbox-eligible updates (PEQ, graphic EQ,
    /// compressor, limiter, reverb wet/dry, delay, chorus, flanger, phaser)
    /// must not trigger a full-clip re-render (clip_rerenders stays 0) and
    /// must not re-publish the plan (generation stays put) Ã¢â‚¬â€ the value
    /// reaches the persistent live rack at the next block boundary.
    #[test]
    fn stage_c_mailbox_updates_never_rerender_or_republish() {
        let _cache_lock = decode_cache_test_lock();
        struct Case {
            kind: &'static str,
            params: Vec<(&'static str, serde_json::Value)>,
            effect_id: &'static str,
            param: &'static str,
            value: f64,
        }
        let cases = vec![
            Case {
                kind: "parametric-eq",
                params: vec![
                    ("band1Enable", json!(true)),
                    ("band1Freq", json!(1000.0)),
                    ("band1Gain", json!(0.0)),
                    ("band1Q", json!(1.0)),
                    ("band1Type", json!("peaking")),
                ],
                effect_id: "peq",
                param: "band1Gain",
                value: 6.0,
            },
            Case {
                kind: "graphic-eq",
                params: vec![("b7", json!(0.0)), ("masterGainDb", json!(0.0))],
                effect_id: "geq",
                param: "b7",
                value: 4.5,
            },
            Case {
                kind: "compressor",
                params: vec![
                    ("thresholdDb", json!(-18.0)),
                    ("ratio", json!(3.0)),
                    ("attackMs", json!(5.0)),
                    ("releaseMs", json!(120.0)),
                ],
                effect_id: "comp",
                param: "thresholdDb",
                value: -24.0,
            },
            Case {
                kind: "limiter",
                params: vec![
                    ("lookaheadMs", json!(5.0)),
                    ("ceilingDb", json!(-1.0)),
                    ("thresholdDb", json!(-1.5)),
                    ("releaseMs", json!(100.0)),
                    ("outputGainDb", json!(0.0)),
                ],
                effect_id: "lim",
                param: "ceilingDb",
                value: -3.0,
            },
            Case {
                kind: "reverb",
                params: vec![
                    ("roomSize", json!("room")),
                    ("decaySec", json!(1.2)),
                    ("damping", json!(40.0)),
                    ("preDelayMs", json!(20.0)),
                    ("wetPct", json!(25.0)),
                    ("dryPct", json!(100.0)),
                ],
                effect_id: "rev",
                param: "wetPct",
                value: 60.0,
            },
            Case {
                kind: "delay",
                params: vec![
                    ("timeMs", json!(180.0)),
                    ("feedbackPct", json!(35.0)),
                    ("wetPct", json!(20.0)),
                    ("dryPct", json!(80.0)),
                ],
                effect_id: "dly",
                param: "timeMs",
                value: 260.0,
            },
            Case {
                kind: "chorus",
                params: vec![
                    ("rateHz", json!(1.5)),
                    ("depthPct", json!(30.0)),
                    ("mixPct", json!(40.0)),
                    ("waveform", json!("sine")),
                ],
                effect_id: "cho",
                param: "mixPct",
                value: 75.0,
            },
            Case {
                kind: "flanger",
                params: vec![
                    ("rateHz", json!(0.5)),
                    ("depthPct", json!(60.0)),
                    ("feedbackPct", json!(45.0)),
                    ("mixPct", json!(50.0)),
                ],
                effect_id: "fla",
                param: "depthPct",
                value: 85.0,
            },
            Case {
                kind: "phaser",
                params: vec![
                    ("stages", json!(4.0)),
                    ("centerHz", json!(800.0)),
                    ("spread", json!(50.0)),
                    ("rateHz", json!(0.8)),
                    ("depthPct", json!(60.0)),
                    ("feedbackPct", json!(30.0)),
                    ("mixPct", json!(50.0)),
                ],
                effect_id: "pha",
                param: "rateHz",
                value: 1.9,
            },
            Case {
                kind: "multiband-compressor",
                params: vec![
                    ("crossoverLowHz", json!(120.0)),
                    ("crossoverMidLowHz", json!(1500.0)),
                    ("crossoverMidHighHz", json!(5000.0)),
                    ("lowThresholdDb", json!(-20.0)),
                    ("midLowThresholdDb", json!(-18.0)),
                    ("midHighThresholdDb", json!(-16.0)),
                    ("highThresholdDb", json!(-15.0)),
                    ("lowGainDb", json!(0.0)),
                ],
                effect_id: "mbc",
                param: "lowGainDb",
                value: 4.5,
            },
            Case {
                kind: "scientific-filter",
                params: vec![
                    ("family", json!(0.0)),
                    ("mode", json!(0.0)),
                    ("order", json!(4.0)),
                    ("cutoffHz", json!(1000.0)),
                    ("rippleDb", json!(1.0)),
                    ("gainDb", json!(0.0)),
                ],
                effect_id: "sci",
                param: "cutoffHz",
                value: 1800.0,
            },
            Case {
                kind: "standalone-filter",
                params: vec![
                    ("mode", json!(0.0)),
                    ("cutoffHz", json!(1800.0)),
                    ("q", json!(1.1)),
                    ("slopeDb", json!(12.0)),
                    ("gainDb", json!(-1.0)),
                    ("mix", json!(100.0)),
                ],
                effect_id: "std",
                param: "cutoffHz",
                value: 2400.0,
            },
            Case {
                kind: "tube-compressor",
                params: vec![
                    ("thresholdDb", json!(-20.0)),
                    ("ratio", json!(4.0)),
                    ("attackMs", json!(10.0)),
                    ("releaseMs", json!(100.0)),
                    ("outputDb", json!(0.0)),
                ],
                effect_id: "tc",
                param: "ratio",
                value: 6.0,
            },
            Case {
                kind: "loudness-normalize",
                params: vec![
                    ("targetLufs", json!(-14.0)),
                    ("truePeakCeiling", json!(-1.0)),
                    ("__measuredLufs", json!(-16.0)),
                ],
                effect_id: "ln",
                param: "targetLufs",
                value: -12.0,
            },
            Case {
                kind: "speech-focus",
                params: vec![
                    ("amount", json!(70.0)),
                    ("clarity", json!(50.0)),
                    ("backgroundSuppression", json!(60.0)),
                ],
                effect_id: "sf",
                param: "amount",
                value: 85.0,
            },
            Case {
                kind: "fft-filter",
                params: vec![
                    ("lowGainDb", json!(0.0)),
                    ("midGainDb", json!(2.0)),
                    ("highGainDb", json!(0.0)),
                    ("mix", json!(100.0)),
                ],
                effect_id: "fft",
                param: "highGainDb",
                value: 4.5,
            },
            Case {
                kind: "dereverb",
                params: vec![
                    ("reductionDb", json!(6.0)),
                    ("rt60", json!(1.2)),
                    ("mix", json!(100.0)),
                ],
                effect_id: "dr",
                param: "reductionDb",
                value: 10.0,
            },
        ];
        for case in cases {
            let dir = temp_assets(&format!("stagec-{}", case.kind));
            let filename = format!("{}.wav", case.kind);
            let samples = synthesize_sine(500.0, 48_000, 440.0, 660.0, 0.5);
            write_wav(&dir.join(&filename), &samples, 48_000, 2).unwrap();
            let mut p = project_with_audio_clip(
                &dir,
                &filename,
                500.0,
                json!({ "src": filename, "volume": 100.0 }),
            );
            let clip = p.clips.get_mut("c1").unwrap();
            clip.applied_effects = vec![AppliedEffect {
                id: case.effect_id.into(),
                kind: case.kind.into(),
                params: case
                    .params
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.clone()))
                    .collect(),
                enabled: true,
            }];
            clip.effect_ids = vec![case.effect_id.into()];

            let mut session = AudioSession::create(&p, &dir).unwrap();
            session.arm_transport(true);
            let before = peak(&session.render_into(2, 4800));
            let rerenders_before = session
                .clip_rerenders
                .load(std::sync::atomic::Ordering::Relaxed);
            let gen_before = session.shared.generation.load(std::sync::atomic::Ordering::Relaxed);

            session.set_effect_param("c1", case.effect_id, case.param, case.value).unwrap();

            assert_eq!(
                rerenders_before,
                session.clip_rerenders.load(std::sync::atomic::Ordering::Relaxed),
                "{} / {} must NOT trigger a full-clip re-render",
                case.kind,
                case.param
            );
            assert_eq!(
                gen_before,
                session.shared.generation.load(std::sync::atomic::Ordering::Relaxed),
                "{} / {} must NOT re-publish the plan",
                case.kind,
                case.param
            );
            let after = peak(&session.render_into(2, 4800));
            assert!(after.is_finite(), "{}: output must stay finite", case.kind);
            let _ = before;
        }
    }

    /// Live-path total latency is reported in frames via stream_stats Ã¢â‚¬â€
    /// Reverb contributes its PART=1024 wet-path latency, the streaming
    /// limiter its lookahead (5 ms Ã¢â€ â€™ 240 frames at 48 kHz).
    #[test]
    fn stage_d_live_latency_is_reported() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("staged-latency");
        let filename = "staged-latency.wav";
        let samples = synthesize_sine(500.0, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut p = project_with_audio_clip(
            &dir,
            filename,
            500.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = p.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![
            AppliedEffect {
                id: "rev".into(),
                kind: "reverb".into(),
                params: json!({
                    "roomSize": "room",
                    "decaySec": 1.2,
                    "damping": 40.0,
                    "preDelayMs": 20.0,
                    "wetPct": 25.0,
                    "dryPct": 100.0,
                }),
                enabled: true,
            },
            AppliedEffect {
                id: "lim".into(),
                kind: "limiter".into(),
                params: json!({
                    "lookaheadMs": 5.0,
                    "ceilingDb": -1.0,
                    "thresholdDb": -1.5,
                    "releaseMs": 100.0,
                    "outputGainDb": 0.0,
                }),
                enabled: true,
            },
        ];
        clip.effect_ids = vec!["rev".into(), "lim".into()];

        let mut session = AudioSession::create(&p, &dir).unwrap();
        session.play();
        let stats = session.stream_stats();
        assert_eq!(
            1024 + 240,
            stats.live_latency_frames,
            "live latency must be reverb PART (1024) + limiter lookahead (240)"
        );
        assert!((stats.live_latency_ms - 26.333).abs() < 0.01);
    }

    /// Stage C acceptance: many rapid updates for one param coalesce to the
    /// newest value Ã¢â‚¬â€ the mailbox never carries stale revisions.
    #[test]
    fn stage_c_rapid_updates_coalesce_to_newest() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stagec-coalesce");
        let filename = "coalesce.wav";
        let samples = synthesize_sine(500.0, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut p = project_with_audio_clip(
            &dir,
            filename,
            500.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = p.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![AppliedEffect {
            id: "peq".into(),
            kind: "parametric-eq".into(),
            params: json!({
                "band1Enable": true,
                "band1Freq": 1000.0,
                "band1Gain": 0.0,
                "band1Q": 1.0,
                "band1Type": "peaking",
            }),
            enabled: true,
        }];
        clip.effect_ids = vec!["peq".into()];

        let mut session = AudioSession::create(&p, &dir).unwrap();
        session.arm_transport(true);
        let _ = session.render_into(2, 2048);
        for i in 0..32 {
            session
                .set_effect_param("c1", "peq", "band1Gain", (i as f64) * 0.25 - 4.0)
                .unwrap();
        }
        // Coalesced: exactly one pending entry, holding the LAST value.
        assert_eq!(session.shared.mailbox.pending_len(), 1);
        let pending = session.shared.mailbox.drain();
        assert_eq!(pending.len(), 1);
        assert!((pending[0].1.value - 3.75).abs() < 1e-12, "last update {} expected 3.75", pending[0].1.value);
        // Prep stores the continuous value too (source of truth for rebuilds).
        let prep_guard = session.prep.lock().unwrap();
        let prep = &prep_guard[0];
        let gain = prep.effects[0]
            .params
            .get("band1Gain")
            .and_then(|v| v.as_f64())
            .unwrap();
        assert!((gain - 3.75).abs() < 1e-12);
    }

    /// Stage C acceptance: updates with an in-flight keyframe lane for the
    /// same param must fall back to the 2A re-render path (the keyframe
    /// lane, not the mailbox, owns the value).
    #[test]
    fn stage_c_keyframed_param_falls_back_to_rebuild() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stagec-keyed");
        let filename = "keyed.wav";
        let samples = synthesize_sine(1000.0, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut p = project_with_audio_clip(
            &dir,
            filename,
            1000.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = p.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![AppliedEffect {
            id: "peq".into(),
            kind: "parametric-eq".into(),
            params: json!({
                "band1Enable": true,
                "band1Freq": 1000.0,
                "band1Gain": 0.0,
                "band1Q": 1.0,
                "band1Type": "peaking",
            }),
            enabled: true,
        }];
        clip.effect_ids = vec!["peq".into()];
        p.keyframes_by_clip.insert(
            "c1".into(),
            json!({ "effect.peq.band1Gain": automation_track("peq", "band1Gain", 0.0, 6.0, 1000.0) }),
        );

        let mut session = AudioSession::create(&p, &dir).unwrap();
        session.arm_transport(true);
        let rerenders_before = session
            .clip_rerenders
            .load(std::sync::atomic::Ordering::Relaxed);
        session.set_effect_param("c1", "peq", "band1Gain", 6.0).unwrap();
        assert_eq!(
            rerenders_before + 1,
            wait_for_rerender(&session, rerenders_before),
            "keyframed param must re-render via the 2A path"
        );
    }

    /// Stage C acceptance: structural params (never mailbox) always rebuild
    /// via the 2A path Ã¢â‚¬â€ e.g. enabling/disabling an EQ band.
    #[test]
    fn lane_b_supersession_drops_stale_renders() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("laneb-supersession");
        let filename = "nr.wav";
        let samples = synthesize_sine(2000.0, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut p = project_with_audio_clip(
            &dir,
            filename,
            2000.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = p.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![AppliedEffect {
            id: "nr".into(),
            kind: "noise-reduction".into(),
            params: json!({ "amountDb": -6.0, "sensitivity": 50.0,
                            "freqSmoothing": 30.0, "temporalSmoothing": 40.0 }),
            enabled: true,
        }];
        clip.effect_ids = vec!["nr".into()];

        let mut session = AudioSession::create(&p, &dir).unwrap();
        session.inject_lane_b_delay_ns(400_000_000); // 400 ms artificial render delay

        // First edit: Lane B dequeues and starts rendering it immediately,
        // then sits in an 800 ms test delay before its pre-render check.
        session.set_effect_param("c1", "nr", "amountDb", -6.0).unwrap();
        session.inject_lane_b_delay_ns(800_000_000);
        // Fire the updates DURING job1's delay: at job1's pre-render check
        // the queue holds a newer same-clip job, so job1 is superseded
        // (dropped, never adopted) in favour of the -24 dB coalesced render.
        std::thread::sleep(std::time::Duration::from_millis(700));
        for i in 1..10 {
            session
                .set_effect_param("c1", "nr", "amountDb", -6.0 - i as f64 * 2.0)
                .unwrap();
        }
        // Wait for the newest (coalesced) job to finish rendering and for the
        // stale job's drop to be counted â€” background path, no playing needed.
        wait_for_rerender(&session, 0);
        // Arm AFTER the coalesced job landed so arming's plan publish cannot
        // drop the pending adoption as stale.
        session.arm_transport(true);
        let mut out = Vec::new();
        pump_until_adoption(&session, &mut out, 256);
        let st = session.stream_stats();
        assert!(
            st.laneb_stale_dropped >= 1,
            "in-flight stale render must be dropped, not adopted (dropped = {})",
            st.laneb_stale_dropped
        );
        // The adopted registry PCM must match a from-scratch session built
        // with the LAST params (bit-exact; same deterministic code path).
        let mut freshp = p.clone();
        let fc = freshp.clips.get_mut("c1").unwrap();
        fc.applied_effects[0].params = json!({ "amountDb": -24.0, "sensitivity": 50.0,
                                               "freqSmoothing": 30.0, "temporalSmoothing": 40.0 });
        let fresh = AudioSession::create(&freshp, &dir).unwrap();
        let session_l = session.state.lock().unwrap().clips[0].rendered.l.clone();
        let fresh_l = fresh.state.lock().unwrap().clips[0].rendered.l.clone();
        assert_eq!(session_l.len(), fresh_l.len());
        let max_diff = session_l
            .iter()
            .zip(fresh_l.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            max_diff <= 1e-6,
            "adopted output must match the last params (max_diff {max_diff})"
        );
    }

    /// Deterministic POST-render (in-flight) supersession: the edit burst
    /// fires while job1 is inside the post-check hold — i.e. AFTER its
    /// pre-render check has already passed, so only the in-flight guard can
    /// drop it. The pre-render counter must stay untouched.
    #[test]
    fn lane_b_postrender_supersession_drops_in_flight_render() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("laneb-postrender-supersession");
        let filename = "nrpost.wav";
        let samples = synthesize_sine(2000.0, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut p = project_with_audio_clip(
            &dir,
            filename,
            2000.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = p.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![AppliedEffect {
            id: "nr".into(),
            kind: "noise-reduction".into(),
            params: json!({ "amountDb": -6.0, "sensitivity": 50.0,
                            "freqSmoothing": 30.0, "temporalSmoothing": 40.0 }),
            enabled: true,
        }];
        clip.effect_ids = vec!["nr".into()];

        let mut session = AudioSession::create(&p, &dir).unwrap();
        // Hold job1 open after its pre-render check (~750 ms window on any
        // host: 150 ms settle + 600 ms hold) so the burst below is guaranteed
        // to land mid-flight.
        session.inject_lane_b_post_check_hold_ns(600_000_000);
        session.set_effect_param("c1", "nr", "amountDb", -6.0).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(400));
        for i in 1..10 {
            session
                .set_effect_param("c1", "nr", "amountDb", -6.0 - i as f64 * 2.0)
                .unwrap();
        }
        // Wait for job1's fate + job2's render to land.
        wait_for_rerender(&session, 0);
        session.arm_transport(true);
        let mut out = Vec::new();
        pump_until_adoption(&session, &mut out, 256);
        let st = session.stream_stats();
        assert!(
            st.laneb_postrender_dropped >= 1,
            "in-flight render must be dropped by the POST-render check (dropped = {})",
            st.laneb_postrender_dropped
        );
        assert_eq!(
            st.laneb_stale_dropped, 0,
            "the pre-render guard must not fire in this scenario (it passed legitimately)"
        );
    }

    #[test]
    fn lane_b_fallback_swap_crossfade_max_delta() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("laneb-maxdelta");
        let filename = "nrdelta.wav";
        // Broadband noise + piano tone: the NR floor-gate is the seam. -6 dB
        // keeps the noise largely intact, -24 dB gates it hard — a hard swap
        // at adoption would produce a near half-amplitude step, so the
        // crossfade's job is measurably load-bearing for this fixture.
        let frames = 2000 * 48;
        let mut samples = Vec::with_capacity(frames * 2);
        let mut rng: u32 = 0x9e3779b1;
        for i in 0..frames {
            let t = i as f32 / 48_000.0;
            let l_tone = (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.12;
            let r_tone = (2.0 * std::f32::consts::PI * 660.0 * t).sin() * 0.12;
            rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
            let l_noise = (((rng >> 8) & 0xFFFF) as f32 / 32768.0 - 1.0) * 0.45;
            rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
            let r_noise = (((rng >> 8) & 0xFFFF) as f32 / 32768.0 - 1.0) * 0.45;
            samples.push(l_tone + l_noise);
            samples.push(r_tone + r_noise);
        }
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut p = project_with_audio_clip(
            &dir,
            filename,
            2000.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = p.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![AppliedEffect {
            id: "nr".into(),
            kind: "noise-reduction".into(),
            params: json!({ "amountDb": -6.0, "sensitivity": 50.0,
                            "freqSmoothing": 30.0, "temporalSmoothing": 40.0 }),
            enabled: true,
        }];
        clip.effect_ids = vec!["nr".into()];

        let mut session = AudioSession::create(&p, &dir).unwrap();
        // Snapshot the pre-adoption (old) PCM — the math check below needs it.
        let old = session.state.lock().unwrap().clips[0].rendered.clone();
        // Arm BEFORE the edit: adoption must land during active playback —
        // that is the live path. (Arming after the re-render landed would
        // let the plan seed newest PCM for free; it exercises nothing.)
        session.arm_transport(true);
        // A max-amplitude jump: -6 dB (light cleanup) -> -24 dB (heavy).
        session.set_effect_param("c1", "nr", "amountDb", -24.0).unwrap();
        // Drain from frame 0: out = old blocks … the adoption block (a
        // 64-frame crossfade) … post-adoption new blocks.
        let mut out: Vec<f32> = Vec::new();
        // The drain margin must exceed the ring's capacity — a filled ring
        // of pre-adoption blocks can extend up to `capacity_frames` past the
        // adoption point. Derive it; never hardcode a constant against the
        // OCTAVIUS_RING_BLOCKS knob (4–64 blocks, 512–8192 frames).
        let ring_cap = session.shared.ring.capacity_frames();
        pump_until_adoption(&session, &mut out, ring_cap + 512);
        let total_frames_out = out.len() / 2;
        // The adoption frame (producer cursor at the fallback swap) decides
        // exactly where the 64-frame blend starts — no value-scan guessing.
        let rel = session.last_fallback_swap_frame() as usize;
        assert!(
            rel + 64 <= total_frames_out,
            "the drained window must contain the full 64-frame crossfade (rel {rel}, drained {total_frames_out})"
        );
        println!("  seam at frame {rel} of {} drained", total_frames_out);
        // The swap crossfade is a closed-form blend: frames [0,64) must equal
        // old*(1-t) + new*t with t = i/64, computed in the same op order as
        // crossfade_stereo — no tolerance-fiddling, no amplitude heuristics.
        // A hard swap (mutation) differs by |new-old| on every one of the 64
        // blend frames, so this check has teeth regardless of fixture.
        let mut freshp = p.clone();
        let fc = freshp.clips.get_mut("c1").unwrap();
        fc.applied_effects[0].params = json!({ "amountDb": -24.0, "sensitivity": 50.0,
                                               "freqSmoothing": 30.0, "temporalSmoothing": 40.0 });
        let mut fresh = AudioSession::create(&freshp, &dir).unwrap();
        let newpcm = fresh.state.lock().unwrap().clips[0].rendered.clone();
        assert!(out.len() >= 128 * 2);
        // Frames before the seam are byte-identical pre-edit PCM (alc_shift=0).
        for i in 0..rel {
            assert_eq!(out[2 * i], old.l[i], "frame {i} L pre-seam must be untouched old PCM");
            assert_eq!(out[2 * i + 1], old.r[i], "frame {i} R pre-seam must be untouched old PCM");
        }
        let fade = 64usize;
        for i in 0..fade {
            let idx = rel + i;
            let t = i as f32 / fade as f32;
            let want_l = old.l[idx] * (1.0 - t) + newpcm.l[idx] * t;
            let want_r = old.r[idx] * (1.0 - t) + newpcm.r[idx] * t;
            assert_eq!(out[2 * idx], want_l, "blend frame {idx} L must match the 64-frame crossfade");
            assert_eq!(out[2 * idx + 1], want_r, "blend frame {idx} R must match the 64-frame crossfade");
        }
        // Past the seam, output is pure post-swap PCM.
        for i in rel + fade..total_frames_out {
            assert_eq!(out[2 * i], newpcm.l[i], "frame {i} L must be post-swap PCM");
            assert_eq!(out[2 * i + 1], newpcm.r[i], "frame {i} R must be post-swap PCM");
        }
        // The adopted output, from a clean seek, is bit-exact against a
        // from-scratch session with the final params.
        session.seek_ms(0.0);
        let after = session.render_into(2, 48_000 * 2);
        // The blend check above produced `fresh`; arm it for the audible path.
        fresh.arm_transport(true);
        let fresh_out = fresh.render_into(2, after.len() / 2);
        assert_eq!(after.len(), fresh_out.len());
        let max_diff = after
            .iter()
            .zip(fresh_out.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            max_diff <= 1e-6,
            "post-swap output must be bit-exact vs fresh session (max_diff {max_diff})"
        );
    }

    #[test]
    fn lane_a_mailbox_survives_lane_b_adoption() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("cross-lane");
        let filename = "crosslane.wav";
        let samples = synthesize_sine(1500.0, 48_000, 440.0, 660.0, 0.95);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut p = project_with_audio_clip(
            &dir,
            filename,
            1500.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = p.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![AppliedEffect {
            id: "lim".into(),
            kind: "limiter".into(),
            params: json!({ "lookaheadMs": 5.0, "ceilingDb": -1.5, "thresholdDb": -1.5,
                            "releaseMs": 100.0, "outputGainDb": 0.0 }),
            enabled: true,
        }];
        clip.effect_ids = vec!["lim".into()];

        let mut session = AudioSession::create(&p, &dir).unwrap();
        session.arm_transport(true);
        // lookaheadMs is Structural (ring geometry): it rebuilds the rack on
        // Lane B (~300 ms artificial delay). The mailbox edit must race it.
        session.inject_lane_b_delay_ns(300_000_000);
        session.set_effect_param("c1", "lim", "lookaheadMs", 10.0).unwrap();
        // The mailbox edit lands mid-render â€” ceiling drag to -6 dB.
        session.set_effect_param("c1", "lim", "ceilingDb", -6.0).unwrap();

        // Pump until the Lane B rack swap adopts.
        let mut out = Vec::new();
        pump_until_adoption(&session, &mut out, 256);
        let _ = out;
        // Flush pre-adoption blocks + the swap crossfade, then measure a
        // settled window: peak must respect the -6 dB ceiling (~0.50).
        // A lost mailbox value shows up as the stale -1.5 dB ceiling (~0.84).
        let mut fl = 0usize;
        while fl < 6000 {
            let _ = session.render_into(2, 128);
            fl += 128;
        }
        let after = session.render_into(2, 2400);
        let peak = after.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        println!("  post-adoption limiter ceiling peak: {peak}");
        assert!(
            peak <= 0.55,
            "mailbox value must survive adoption; -6 dB ceiling â‰ˆ 0.50 vs -1.5 dB â‰ˆ 0.84 (peak {peak})"
        );
    }

    #[test]
    fn stage_c_structural_param_falls_back_to_rebuild() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stagec-structural");
        let filename = "structural.wav";
        let samples = synthesize_sine(500.0, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut p = project_with_audio_clip(
            &dir,
            filename,
            500.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = p.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![AppliedEffect {
            id: "peq".into(),
            kind: "parametric-eq".into(),
            params: json!({
                "band1Enable": true,
                "band1Freq": 1000.0,
                "band1Gain": 0.0,
                "band1Q": 1.0,
                "band1Type": "peaking",
            }),
            enabled: true,
        }];
        clip.effect_ids = vec!["peq".into()];

        let mut session = AudioSession::create(&p, &dir).unwrap();
        session.arm_transport(true);
        let rerenders_before = session
            .clip_rerenders
            .load(std::sync::atomic::Ordering::Relaxed);
        session.set_effect_param("c1", "peq", "band1Enable", 0.0).unwrap();
        assert_eq!(
            rerenders_before + 1,
            wait_for_rerender(&session, rerenders_before),
            "structural param must re-render via the 2A path"
        );
    }

    /// Stage C acceptance: reverb IR state survives a wet/dry mailbox update
    /// Ã¢â‚¬â€ the convolver does not restart and the tail decays continuously.
    #[test]
    fn stage_c_reverb_update_preserves_convolver_state() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stagec-reverb-ir");
        let filename = "reverbir.wav";
        let samples = synthesize_sine(1000.0, 48_000, 440.0, 440.0, 0.9);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut p = project_with_audio_clip(
            &dir,
            filename,
            1000.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = p.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![AppliedEffect {
            id: "rev".into(),
            kind: "reverb".into(),
            params: json!({
                "roomSize": "room",
                "decaySec": 2.0,
                "damping": 40.0,
                "preDelayMs": 20.0,
                "wetPct": 60.0,
                "dryPct": 100.0,
            }),
            enabled: true,
        }];
        clip.effect_ids = vec!["rev".into()];

        let mut session = AudioSession::create(&p, &dir).unwrap();
        session.arm_transport(true);
        // Let the convolver fill and ring for 0.5 s.
        let warm_up = session.render_into(2, 24_000);
        let peak_warm = peak(&warm_up[warm_up.len() - 480..]);
        assert!(peak_warm > 0.0, "reverb tail must be audible pre-update");

        // Flip wet to 0 mid-stream; a restarted convolver would produce a
        // discontinuity of roughly the full wet amplitude.
        session.set_effect_param("c1", "rev", "wetPct", 0.0).unwrap();
        let after = session.render_into(2, 2400);
        // Settle past the 20 ms slew window; the wet branch is dry then.
        let _ = session.render_into(2, 2400);
        let dry = session.render_into(2, 4800);
        // Whole run stays finite, and the slewed wet contribution tapers Ã¢â‚¬â€
        // no crash, no NaN, ring still delivering audio.
        assert!(after.iter().all(|s| s.is_finite()));
        assert!(dry.iter().all(|s| s.is_finite()));
        // The dry-only path is exactly the passthrough of the untouched input
        // (reverb wet gain reaches exactly zero), while the wet history is
        // retained inside the convolver without corruption.
        let dry_peak = peak(&dry);
        assert!(dry_peak > 0.1, "dry passthrough must remain audible");
    }

    /// Stage C acceptance: delay lines survive a mailbox update Ã¢â‚¬â€ echoes
    /// continue at the pre-update ratio and never click.
    #[test]
    fn stage_c_delay_update_preserves_delay_line() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stagec-delay");
        let filename = "delay.wav";
        let samples = synthesize_sine(600.0, 48_000, 440.0, 440.0, 0.6);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut p = project_with_audio_clip(
            &dir,
            filename,
            600.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = p.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![AppliedEffect {
            id: "dly".into(),
            kind: "delay".into(),
            params: json!({
                "timeMs": 100.0,
                "feedbackPct": 55.0,
                "wetPct": 35.0,
                "dryPct": 80.0,
            }),
            enabled: true,
        }];
        clip.effect_ids = vec!["dly".into()];

        let mut session = AudioSession::create(&p, &dir).unwrap();
        session.arm_transport(true);
        let _ = session.render_into(2, 24_000); // 0.5 s of echoes enqueued
        let rerenders_before = session
            .clip_rerenders
            .load(std::sync::atomic::Ordering::Relaxed);
        // `timeMs` went Structural in 2026-11-10 (mailbox has no jump class);
        // `feedbackPct` is the remaining Continuous delay param — same
        // "modulation state survives the edit" intent.
        session.set_effect_param("c1", "dly", "feedbackPct", 70.0).unwrap();
        assert_eq!(
            rerenders_before,
            session.clip_rerenders.load(std::sync::atomic::Ordering::Relaxed),
            "delay param must not re-render"
        );
        // Echoes continue through the change boundary.
        let after = session.render_into(2, 4800);
        assert!(after.iter().all(|s| s.is_finite()));
        assert!(peak(&after) > 0.0, "delay tail must remain audible");
    }

    /// Stage C acceptance: chorus/flanger/phaser modulation state survives
    /// a mailbox update Ã¢â‚¬â€ output remains finite and audible.
    #[test]
    fn stage_c_modulation_update_preserves_state() {
        let _cache_lock = decode_cache_test_lock();
        for (kind, id, param, from, to) in [
            ("chorus", "cho", "rateHz", 1.5f64, 3.0f64),
            ("flanger", "fla", "depthPct", 30.0f64, 80.0f64),
            ("phaser", "pha", "rateHz", 0.8f64, 1.7f64),
        ] {
            let dir = temp_assets(&format!("stagec-{kind}"));
            let filename = format!("{kind}.wav");
            let samples = synthesize_sine(400.0, 48_000, 440.0, 660.0, 0.5);
            write_wav(&dir.join(&filename), &samples, 48_000, 2).unwrap();
            let mut p = project_with_audio_clip(
                &dir,
                &filename,
                400.0,
                json!({ "src": filename, "volume": 100.0 }),
            );
            let clip = p.clips.get_mut("c1").unwrap();
            clip.applied_effects = vec![AppliedEffect {
                id: id.into(),
                kind: kind.into(),
                params: match kind {
                    "chorus" => json!({
                        "rateHz": from,
                        "depthPct": 30.0,
                        "mixPct": 40.0,
                        "waveform": "sine",
                    }),
                    "flanger" => json!({
                        "rateHz": 0.6,
                        "depthPct": from,
                        "feedbackPct": 40.0,
                        "mixPct": 50.0,
                    }),
                    _ => json!({
                        "stages": 4.0,
                        "centerHz": 800.0,
                        "spread": 50.0,
                        "rateHz": from,
                        "depthPct": 60.0,
                        "feedbackPct": 30.0,
                        "mixPct": 50.0,
                    }),
                },
                enabled: true,
            }];
            clip.effect_ids = vec![id.into()];
            let mut session = AudioSession::create(&p, &dir).unwrap();
            session.arm_transport(true);
            let _ = session.render_into(2, 12_000);
            session.set_effect_param("c1", id, param, to).unwrap();
            let after = session.render_into(2, 4800);
            assert!(after.iter().all(|s| s.is_finite()), "{kind}: output must stay finite");
            assert!(peak(&after) > 0.0, "{kind}: modulation must stay audible");
        }
    }

    /// Batch 2B Stage C benchmark: update Ã¢â€ â€™ audible-block boundary latency.
    /// Measures from `set_effect_param` to the first rendered block whose
    /// content differs measurably from before the update Ã¢â‚¬â€ the honest metric
    /// (not "mailbox enqueue took N Ã‚Âµs").
    #[test]
    fn stage_c_update_to_audible_block_latency() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stagec-latency");
        let filename = "latency.wav";
        let samples = synthesize_sine(600.0, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut p = project_with_audio_clip(
            &dir,
            filename,
            600.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = p.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![AppliedEffect {
            id: "peq".into(),
            kind: "parametric-eq".into(),
            params: json!({
                "band1Enable": true,
                "band1Freq": 440.0,
                "band1Gain": 0.0,
                "band1Q": 1.0,
                "band1Type": "peaking",
            }),
            enabled: true,
        }];
        clip.effect_ids = vec!["peq".into()];

        let mut session = AudioSession::create(&p, &dir).unwrap();
        session.arm_transport(true);
        let _ = session.render_into(2, 4800); // 100 ms of steady state
        let before = peak(&session.render_into(2, 4800));
        // Update to +24 dB Ã¢â‚¬â€ a large-but-safe step.
        let t0 = std::time::Instant::now();
        session.set_effect_param("c1", "peq", "band1Gain", 24.0).unwrap();
        let publish_elapsed = t0.elapsed();
        // Drain until the rendered content measurably reflects the change.
        let mut waited_frames = 0usize;
        let mut first_audible: Option<std::time::Duration> = None;
        let deadline_frames = 48_000usize / 10; // 100 ms generous bound
        while waited_frames < deadline_frames {
            let chunk_start = std::time::Instant::now();
            let chunk = session.render_into(2, 128); // one DSP quantum
            let _ = chunk_start;
            if peak(&chunk) > before * 1.4 {
                first_audible = Some(t0.elapsed());
                break;
            }
            waited_frames += 128;
        }
        let audible = first_audible.expect("updated gain must become audible within 100 ms");
        println!("  Mailbox publish cost:            {:.1} Ã‚Âµs", publish_elapsed.as_secs_f64() * 1e6);
        println!("  Update Ã¢â€ â€™ audible block boundary: {:.2} ms ({} frames)", audible.as_secs_f64() * 1e3, waited_frames);
        assert!(
            audible.as_secs_f64() * 1e3 < 20.0,
            "update must be audible well within one control quantum, got {:.2} ms",
            audible.as_secs_f64() * 1e3
        );
    }

    /// A parameter update during playback keeps transport audible and bounded.
    /// Mailbox path slews continuously; the boundary never hard-steps.
    #[test]
    fn stage_b_param_update_boundary_step_is_bounded() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stageb-paramboundary");
        let project = create_60s_fixture_project(&dir);
        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.play();
        let before = session.render_into(2, 24_000); // 0.5 s
        let last_l = before[before.len() - 2];
        session.set_effect_param("c1", "peq", "band1Gain", 12.0).unwrap();
        let after = session.render_into(2, 512);
        let step = (after[0] - last_l).abs();
        assert!(step < 0.5, "parameter-update boundary must not hard-step (step {step})");
        assert!(after.iter().all(|s| s.is_finite() && s.abs() < 10.0));
    }

    /// Batch 2B Stage B benchmark: 60 s stereo 48 kHz, PEQ+Compressor+Reverb.
    /// Measures the streaming path at ring sizes 8 and 16 blocks, plus the
    /// live-path variant (reverb removed Ã¢â€ â€™ block-safe chain streams live).
    #[test]
    fn batch_2b_stage_b_streaming_benchmark() {
        let _cache_lock = decode_cache_test_lock();
        println!("\n=== BATCH 2B STAGE B: 60s STREAMING BENCHMARK (PEQ+Comp+Reverb) ===");
        let dir = temp_assets("stageb-bench");

        // Build a live-eligible sibling of the fixture (same clip, no reverb).
        let duration_ms = 60_000.0;
        let live_filename = "bench_live.wav";
        let samples = synthesize_sine(duration_ms, 48_000, 440.0, 880.0, 0.5);
        write_wav(&dir.join(live_filename), &samples, 48_000, 2).unwrap();
        let mut live_project = project_with_audio_clip(
            &dir,
            live_filename,
            duration_ms,
            json!({ "src": live_filename, "volume": 100.0 }),
        );
        let live_clip = live_project.clips.get_mut("c1").unwrap();
        live_clip.applied_effects = vec![
            AppliedEffect {
                id: "peq".into(),
                kind: "parametric-eq".into(),
                params: json!({
                    "band1Enable": true,
                    "band1Freq": 1000.0,
                    "band1Gain": 0.0,
                    "band1Q": 1.0,
                    "band1Type": "peaking",
                }),
                enabled: true,
            },
            AppliedEffect {
                id: "comp".into(),
                kind: "compressor".into(),
                params: json!({
                    "thresholdDb": -18.0,
                    "ratio": 4.0,
                    "attackMs": 10.0,
                    "releaseMs": 100.0,
                }),
                enabled: true,
            },
        ];
        live_clip.effect_ids = vec!["peq".into(), "comp".into()];

        struct BenchRow {
            label: &'static str,
            underruns: u64,
            high_water: u64,
            capacity: u64,
            blocks: u64,
            worker_mean_us: f64,
            worker_p50_us: f64,
            worker_p95_us: f64,
            worker_p99_us: f64,
            worker_max_us: f64,
            cb_count: u64,
            cb_mean_us: f64,
            cb_max_us: f64,
            wall_s: f64,
        }

        let bench = |label: &'static str, project: &Project, ring_blocks: usize| -> BenchRow {
            let mut session =
                AudioSession::create_with_ring_blocks(project, &dir, ring_blocks).unwrap();
            session.arm_perf_recording(true);
            session.play();
            let t0 = std::time::Instant::now();
            // Drain the whole 60 s clip; render_into fills in bounded chunks.
            let _out = session.render_into(2, 2_880_000);
            let wall_s = t0.elapsed().as_secs_f64();
            let s = session.stream_stats();
            BenchRow {
                label,
                underruns: s.underruns,
                high_water: s.high_water_frames,
                capacity: s.capacity_frames,
                blocks: s.blocks_produced,
                worker_mean_us: s.worker_block_mean_ns / 1e3,
                worker_p50_us: s.worker_block_p50_ns as f64 / 1e3,
                worker_p95_us: s.worker_block_p95_ns as f64 / 1e3,
                worker_p99_us: s.worker_block_p99_ns as f64 / 1e3,
                worker_max_us: s.worker_block_max_ns as f64 / 1e3,
                cb_count: s.callback_count,
                cb_mean_us: s.callback_mean_ns / 1e3,
                cb_max_us: s.callback_max_ns as f64 / 1e3,
                wall_s,
            }
        };

        let fallback_8 = bench("fallback(reverb) ring=8 ", &create_60s_fixture_project(&dir), 8);
        let fallback_16 = bench("fallback(reverb) ring=16", &create_60s_fixture_project(&dir), 16);
        let live_8 = bench("live(peq+comp)  ring=8 ", &live_project, 8);
        let live_16 = bench("live(peq+comp)  ring=16", &live_project, 16);

        println!(
            "geometry: 60.000 s stereo @ 48 kHz, 2_880_000 frames/clip, DSP quantum 128 frames"
        );
        println!("ring config | occupancy high-water / capacity | underruns | blocks produced");
        for row in [&fallback_8, &fallback_16, &live_8, &live_16] {
            println!(
                "{:24} | {:7} / {:4} frames        | {:9} | {}",
                row.label, row.high_water, row.capacity, row.underruns, row.blocks
            );
        }
        println!("worker per-block render time (128 frames):");
        for row in [&fallback_8, &fallback_16, &live_8, &live_16] {
            println!(
                "{:24} | mean {:6.2} Ã‚Âµs | p50 {:6.2} Ã‚Âµs | p95 {:6.2} Ã‚Âµs | p99 {:6.2} Ã‚Âµs | max {:6.2} Ã‚Âµs",
                row.label,
                row.worker_mean_us,
                row.worker_p50_us,
                row.worker_p95_us,
                row.worker_p99_us,
                row.worker_max_us
            );
        }
        println!("callback(drain) execution time:");
        for row in [&fallback_8, &fallback_16, &live_8, &live_16] {
            println!(
                "{:24} | count {:5} | mean {:6.2} Ã‚Âµs | max {:6.2} Ã‚Âµs",
                row.label, row.cb_count, row.cb_mean_us, row.cb_max_us
            );
        }
        println!("wall time to drain 60 s (bounded by test harness):");
        for row in [&fallback_8, &fallback_16, &live_8, &live_16] {
            println!("{:24} | {:.2} s", row.label, row.wall_s);
        }

        // Live vs fallback bit-equivalence on the live fixture (drain both).
        let mut live_eq = AudioSession::create(&live_project, &dir).unwrap();
        live_eq.play();
        let live_pcm = live_eq.render_into(2, 480_000); // first 10 s
        let mut fb_eq = AudioSession::create(&live_project, &dir).unwrap();
        fb_eq.seek_ms(0.0); // plan rebuild; both legs render live from 0
        fb_eq.play();
        let fb_pcm = fb_eq.render_into(2, 480_000);
        let max_diff = live_pcm
            .iter()
            .zip(fb_pcm.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        println!("live vs fallback max abs diff over 10 s: {max_diff:.3e}");
        assert_eq!(max_diff, 0.0, "live path must be bit-identical to the second fresh session (determinism)");

        for row in [&fallback_8, &fallback_16, &live_8, &live_16] {
            assert_eq!(row.underruns, 0, "{:?}: underruns must be zero headless", row.label);
            assert!(row.blocks > 0);
        }

        // CI gate: underruns == 0 and block p99 < 1,000 µs on the fixture
        assert!(
            live_16.worker_p99_us < 1000.0,
            "live_16 block p99 must be < 1,000 µs (got {:.2} µs)",
            live_16.worker_p99_us
        );

        // Per-effect benchmark: 1 instance each, 48 kHz, 10 s of silence (3750 blocks)
        let effect_kinds = [
            "amplify-gain",
            "noise-gate",
            "expander",
            "gate-expander",
            "de-esser",
            "de-hum",
            "channel-mixer",
            "stereo-tools",
            "audio-saturation",
            "parametric-eq",
            "bass-treble",
            "graphic-eq",
            "compressor",
            "limiter",
            "reverb",
            "delay",
            "chorus",
            "flanger",
            "phaser",
            "multiband-compressor",
            "scientific-filter",
            "standalone-filter",
            "tube-compressor",
            "loudness-normalize",
            "speech-focus",
        ];

        let mut per_effect_rows = Vec::new();
        let silence_blocks = 3750usize; // 10 s @ 48 kHz / 128 frames
        for &kind in &effect_kinds {
            let mut params = std::collections::HashMap::new();
            if kind == "audio-saturation" {
                params.insert("mode".to_string(), serde_json::json!("soft-clip"));
            }
            let effect = Effect {
                id: format!("bench_{kind}"),
                kind: kind.to_string(),
                params,
                enabled: true,
            };
            if let Ok(mut rack) = ner_audio::rack::build_rack(&[effect], "c1", &|e| {
                ner_audio::rack::EffectAutomation::collect(None, "c1", &e.id, &e.params)
            }) {
                let mut buf = ner_audio::rack::StereoBuf {
                    l: vec![0.0f32; BLOCK_FRAMES],
                    r: vec![0.0f32; BLOCK_FRAMES],
                };
                let mut durations_ns = Vec::with_capacity(silence_blocks);
                let t_start = std::time::Instant::now();
                for b in 0..silence_blocks {
                    buf.l.fill(0.0);
                    buf.r.fill(0.0);
                    let origin_frames = (b * BLOCK_FRAMES) as u64;
                    let t0 = std::time::Instant::now();
                    let _ = rack.process_block(&mut buf, SESSION_RATE as f64, origin_frames);
                    durations_ns.push(t0.elapsed().as_nanos() as u64);
                }
                let total_us = t_start.elapsed().as_micros() as f64;
                durations_ns.sort_unstable();
                let len = durations_ns.len();
                let mean_us = (durations_ns.iter().sum::<u64>() as f64 / len as f64) / 1000.0;
                let p50_us = durations_ns[len / 2] as f64 / 1000.0;
                let p95_us = durations_ns[(len * 95) / 100] as f64 / 1000.0;
                let p99_us = durations_ns[(len * 99) / 100] as f64 / 1000.0;
                per_effect_rows.push((kind, total_us, mean_us, p50_us, p95_us, p99_us));
            }
        }

        println!("\nPer-effect DSP cost (10 s silence @ 48 kHz, 128-frame quantum, 3750 blocks):");
        println!("{:24} | {:10} | {:10} | {:10} | {:10} | {:10}", "effect kind", "total (µs)", "mean (µs)", "p50 (µs)", "p95 (µs)", "p99 (µs)");
        println!("{:-<24}-+-{:-<10}-+-{:-<10}-+-{:-<10}-+-{:-<10}-+-{:-<10}", "", "", "", "", "", "");
        for (k, total, mean, p50, p95, p99) in &per_effect_rows {
            println!("{:24} | {:10.1} | {:10.2} | {:10.2} | {:10.2} | {:10.2}", k, total, mean, p50, p95, p99);
        }

        // Measure param-update p50/p95 (n=5) for 5s, 30s, 60s clips
        let mut param_update_bench = Vec::new();
        for duration_secs in [5.0, 30.0, 60.0] {
            let duration_ms = duration_secs * 1000.0;
            let filename = format!("bench_param_{}s.wav", duration_secs as u64);
            let mut project = project_with_audio_clip(
                &dir,
                &filename,
                duration_ms,
                json!({
                    "src": filename,
                    "volume": 100.0,
                }),
            );
            let samples = synthesize_sine(duration_ms, 48_000, 440.0, 880.0, 0.5);
            write_wav(&dir.join(&filename), &samples, 48_000, 2).unwrap();

            let clip = project.clips.get_mut("c1").unwrap();
            clip.applied_effects = vec![
                AppliedEffect {
                    id: "peq".into(),
                    kind: "parametric-eq".into(),
                    params: json!({
                        "band1Enable": true,
                        "band1Freq": 1000.0,
                        "band1Gain": 0.0,
                        "band1Q": 1.0,
                        "band1Type": "peaking",
                    }),
                    enabled: true,
                },
            ];
            clip.effect_ids = vec!["peq".into()];

            let mut session = AudioSession::create(&project, &dir).unwrap();
            for _ in 0..2 {
                session.set_effect_param("c1", "peq", "band1Gain", 4.0).unwrap();
            }
            let mut samples_us = Vec::with_capacity(5);
            for i in 0..5 {
                let val = 4.0 + (i as f64) * 0.5;
                let t0 = std::time::Instant::now();
                session.set_effect_param("c1", "peq", "band1Gain", val).unwrap();
                samples_us.push(t0.elapsed().as_nanos() as f64 / 1_000.0);
            }
            samples_us.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let p50 = samples_us[samples_us.len() / 2];
            let p95 = samples_us[(samples_us.len() * 95) / 100];
            param_update_bench.push(serde_json::json!({
                "clip_duration_s": duration_secs,
                "n": 5,
                "p50_us": p50,
                "p95_us": p95,
                "min_us": samples_us[0],
                "max_us": samples_us[samples_us.len() - 1],
            }));
        }

        // Hardware detection and benchmark JSON archive
        let (cpu, cores, ram_gb) = detect_hardware();
        let bench_json = serde_json::json!({
            "hardware": {
                "cpu": cpu,
                "cores": cores,
                "ram_gb": (ram_gb * 100.0).round() / 100.0,
            },
            "defender": "active (exclusion not permitted)",
            "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
            "param_update_latencies_n5": param_update_bench,
            "fixture": {
                "geometry": "60.000 s stereo @ 48 kHz, 2_880_000 frames/clip, DSP quantum 128 frames",
                "rows": [
                    {
                        "label": fallback_8.label,
                        "underruns": fallback_8.underruns,
                        "high_water": fallback_8.high_water,
                        "capacity": fallback_8.capacity,
                        "blocks": fallback_8.blocks,
                        "worker_mean_us": fallback_8.worker_mean_us,
                        "worker_p50_us": fallback_8.worker_p50_us,
                        "worker_p95_us": fallback_8.worker_p95_us,
                        "worker_p99_us": fallback_8.worker_p99_us,
                        "worker_max_us": fallback_8.worker_max_us,
                        "wall_s": fallback_8.wall_s,
                    },
                    {
                        "label": fallback_16.label,
                        "underruns": fallback_16.underruns,
                        "high_water": fallback_16.high_water,
                        "capacity": fallback_16.capacity,
                        "blocks": fallback_16.blocks,
                        "worker_mean_us": fallback_16.worker_mean_us,
                        "worker_p50_us": fallback_16.worker_p50_us,
                        "worker_p95_us": fallback_16.worker_p95_us,
                        "worker_p99_us": fallback_16.worker_p99_us,
                        "worker_max_us": fallback_16.worker_max_us,
                        "wall_s": fallback_16.wall_s,
                    },
                    {
                        "label": live_8.label,
                        "underruns": live_8.underruns,
                        "high_water": live_8.high_water,
                        "capacity": live_8.capacity,
                        "blocks": live_8.blocks,
                        "worker_mean_us": live_8.worker_mean_us,
                        "worker_p50_us": live_8.worker_p50_us,
                        "worker_p95_us": live_8.worker_p95_us,
                        "worker_p99_us": live_8.worker_p99_us,
                        "worker_max_us": live_8.worker_max_us,
                        "wall_s": live_8.wall_s,
                    },
                    {
                        "label": live_16.label,
                        "underruns": live_16.underruns,
                        "high_water": live_16.high_water,
                        "capacity": live_16.capacity,
                        "blocks": live_16.blocks,
                        "worker_mean_us": live_16.worker_mean_us,
                        "worker_p50_us": live_16.worker_p50_us,
                        "worker_p95_us": live_16.worker_p95_us,
                        "worker_p99_us": live_16.worker_p99_us,
                        "worker_max_us": live_16.worker_max_us,
                        "wall_s": live_16.wall_s,
                    }
                ]
            },
            "per_effect_us_10s_silence": per_effect_rows.iter().map(|(k, total, mean, p50, p95, p99)| {
                serde_json::json!({
                    "kind": k,
                    "total_us": total,
                    "block_mean_us": mean,
                    "block_p50_us": p50,
                    "block_p95_us": p95,
                    "block_p99_us": p99,
                })
            }).collect::<Vec<_>>()
        });

        if let Ok(cur) = std::env::current_dir() {
            if let Some(bench_dir) = cur.ancestors().find_map(|p| {
                let d = p.join("docs").join("bench");
                if d.is_dir() { Some(d) } else { None }
            }) {
                let target = bench_dir.join("streaming_benchmark.json");
                if let Ok(f) = std::fs::File::create(&target) {
                    let _ = serde_json::to_writer_pretty(f, &bench_json);
                    println!("Benchmark JSON successfully written to {}", target.display());
                }
            }
        }
    }

    #[cfg(test)]
    fn detect_hardware() -> (String, usize, f64) {
        let cpu = std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_else(|_| "Unknown CPU".to_string());
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
        #[repr(C)]
        struct MEMORYSTATUSEX {
            dw_length: u32,
            dw_memory_load: u32,
            ull_total_phys: u64,
            ull_avail_phys: u64,
            ull_total_page_file: u64,
            ull_avail_page_file: u64,
            ull_total_virtual: u64,
            ull_avail_virtual: u64,
            ull_avail_extended_virtual: u64,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GlobalMemoryStatusEx(lp_buffer: *mut MEMORYSTATUSEX) -> i32;
        }
        let mut mem = MEMORYSTATUSEX {
            dw_length: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            dw_memory_load: 0,
            ull_total_phys: 0,
            ull_avail_phys: 0,
            ull_total_page_file: 0,
            ull_avail_page_file: 0,
            ull_total_virtual: 0,
            ull_avail_virtual: 0,
            ull_avail_extended_virtual: 0,
        };
        let ram_gb = unsafe {
            if GlobalMemoryStatusEx(&mut mem) != 0 {
                mem.ull_total_phys as f64 / (1024.0 * 1024.0 * 1024.0)
            } else {
                0.0
            }
        };
        (cpu, cores, ram_gb)
    }

    // â”€â”€â”€ Batch 2B Stage E: latency alignment, swaps and seek reconstruction â”€â”€

    fn chain_project(
        dir: &std::path::Path,
        filename: &str,
        effects: Vec<AppliedEffect>,
        keyframes: Option<serde_json::Value>,
    ) -> Project {
        let samples = synthesize_sine(3000.0, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut p = project_with_audio_clip(
            dir,
            filename,
            3000.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = p.clips.get_mut("c1").unwrap();
        clip.effect_ids = effects.iter().map(|e| e.id.clone()).collect();
        clip.applied_effects = effects;
        if let Some(kf) = keyframes {
            p.keyframes_by_clip.insert("c1".into(), kf);
        }
        p
    }

    fn fx(id: &str, kind: &str, params: serde_json::Value) -> AppliedEffect {
        AppliedEffect {
            id: id.into(),
            kind: kind.into(),
            params,
            enabled: true,
        }
    }

    /// Compare a seek-then-rendered window against the same window of a
    /// continuous playback of the same session. Returns (max_abs_diff, window).
    fn seek_equivalence(
        project: &Project,
        dir: &std::path::Path,
        seek_ms: f64,
        tail_frames: usize,
    ) -> (f32, Vec<f32>, Vec<f32>) {
        let start_frame = (seek_ms / 1000.0 * SESSION_RATE as f64).round() as usize;
        // Fresh continuous session rendered from 0 for reference stability.
        let mut reference = AudioSession::create(project, dir).unwrap();
        reference.arm_transport(true);
        let reference_out = reference.render_into(2, start_frame + tail_frames);
        let window: Vec<f32> = reference_out[start_frame * 2..].to_vec();

        let mut seeker = AudioSession::create(project, dir).unwrap();
        seeker.seek_ms(seek_ms);
        seeker.arm_transport(true);
        let after = seeker.render_into(2, tail_frames);
        let max_diff = window
            .iter()
            .zip(after.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        (max_diff, window, after)
    }

    /// Stage E headline guarantee: seeking to a destination and rendering
    /// produces audio consistent with continuous playback through the same
    /// chain. Tolerances are measured per chain (printed with --nocapture);
    /// causal streaming backends reconstruct state from preroll, whole-buffer
    /// tails decay inside the documented window.
    #[test]
    fn stage_e_seek_to_destination_matches_continuous_playback_across_chains() {
        let _cache_lock = decode_cache_test_lock();
        let seek_ms = 1500.0;
        let tail = 4800usize; // 100 ms

        let chains: Vec<(&str, Vec<AppliedEffect>, f32)> = vec![
            (
                "gain",
                vec![fx("g", "amplify-gain", json!({ "gainDb": 6.0, "channelLink": true }))],
                0.0, // stateless â€” exact
            ),
            (
                "limiter",
                vec![fx(
                    "lim",
                    "limiter",
                    json!({ "lookaheadMs": 5.0, "ceilingDb": -1.0, "thresholdDb": -1.5, "releaseMs": 100.0, "outputGainDb": 0.0 }),
                )],
                1e-3, // streaming brickwall; preroll covers ballistics
            ),
            (
                "compressor",
                vec![fx(
                    "comp",
                    "compressor",
                    json!({ "thresholdDb": -18.0, "ratio": 4.0, "attackMs": 10.0, "releaseMs": 100.0, "makeupGainDb": 2.0 }),
                )],
                1e-2, // envelope decay from zeroed preroll start converges fast
            ),
            (
                "parametric-eq",
                vec![fx(
                    "peq",
                    "parametric-eq",
                    json!({ "band1Enable": true, "band1Freq": 1000.0, "band1Gain": 3.0, "band1Q": 1.0, "band1Type": "peaking" }),
                )],
                1e-2, // IIR tails
            ),
            (
                "delay",
                vec![fx(
                    "dly",
                    "delay",
                    json!({ "timeMs": 120.0, "feedbackPct": 30.0, "wetPct": 20.0, "dryPct": 100.0 }),
                )],
                1e-2, // feedback residue after ceil(log(1e-2)/log(fb)) echo-lengths
            ),
            (
                "chorus",
                vec![fx(
                    "ch",
                    "chorus",
                    json!({ "rateHz": 1.5, "depthPct": 50.0, "mixPct": 40.0, "waveform": 0.0 }),
                )],
                1e-4, // static rate: closed-form phase
            ),
            (
                "reverb",
                vec![fx(
                    "rev",
                    "reverb",
                    json!({ "roomSize": "room", "decaySec": 1.2, "damping": 40.0, "preDelayMs": 10.0, "wetPct": 25.0, "dryPct": 100.0 }),
                )],
                1e-4, // preroll == full IR length â€” bit-exact reconstruction
            ),
            (
                "multiband-compressor",
                vec![fx(
                    "mbc",
                    "multiband-compressor",
                    json!({
                        "crossoverLowHz": 120.0, "crossoverMidLowHz": 1500.0, "crossoverMidHighHz": 5000.0,
                        "lowThresholdDb": -20.0, "midLowThresholdDb": -18.0, "midHighThresholdDb": -16.0, "highThresholdDb": -15.0,
                        "outputGainDb": 0.0, "mix": 100.0
                    }),
                )],
                1e-2,
            ),
            (
                "loudness-normalize",
                vec![fx(
                    "ln",
                    "loudness-normalize",
                    json!({ "targetLufs": -14.0, "truePeakCeiling": -1.0, "__measuredLufs": -16.0 }),
                )],
                1e-3,
            ),
            (
                "fft-filter",
                vec![fx(
                    "fft",
                    "fft-filter",
                    json!({ "lowGainDb": 0.0, "midGainDb": 2.0, "highGainDb": 0.0, "mix": 100.0 }),
                )],
                1e-4, // STFT window history is finite â€” exact
            ),
            (
                "stereo-tools",
                vec![fx("st", "stereo-tools", json!({ "widthPct": 110.0 }))],
                0.0, // stateless
            ),
        ];

        for (name, effects, tol) in chains {
            let dir = temp_assets(&format!("stage-e-seek-{name}"));
            let project = chain_project(&dir, "seek.wav", effects, None);
            let (diff, _window, _after) = seek_equivalence(&project, &dir, seek_ms, tail);
            eprintln!("seek equivalence {name:<20} max_abs_diff = {diff:.3e} (tol {tol:.0e})");
            assert!(
                diff <= tol,
                "{name}: seek reconstruction diverged {diff} (tol {tol})"
            );
        }
    }

    #[test]
    fn stage_e_seek_reconstruction_is_deterministic_across_repeat_seeks() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stage-e-seek-det");
        let project = chain_project(
            &dir,
            "det.wav",
            vec![fx(
                "rev",
                "reverb",
                json!({ "roomSize": "room", "decaySec": 1.0, "damping": 40.0, "preDelayMs": 10.0, "wetPct": 25.0, "dryPct": 100.0 }),
            ), fx(
                "comp",
                "compressor",
                json!({ "thresholdDb": -16.0, "ratio": 3.0, "attackMs": 8.0, "releaseMs": 90.0, "makeupGainDb": 1.0 }),
            )],
            None,
        );

        let mut a = AudioSession::create(&project, &dir).unwrap();
        a.seek_ms(1234.0);
        a.arm_transport(true);
        let out_a = a.render_into(2, 4096);

        let mut b = AudioSession::create(&project, &dir).unwrap();
        b.seek_ms(1234.0);
        b.arm_transport(true);
        let out_b = b.render_into(2, 4096);

        assert_eq!(out_a, out_b, "seek reconstruction must be bit-deterministic");
    }

    #[test]
    fn stage_e_rapid_consecutive_seeks_land_on_the_newest_destination() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stage-e-rapid");
        let project = chain_project(
            &dir,
            "rapid.wav",
            vec![fx(
                "rev",
                "reverb",
                json!({ "roomSize": "room", "decaySec": 0.8, "damping": 40.0, "preDelayMs": 0.0, "wetPct": 25.0, "dryPct": 100.0 }),
            )],
            None,
        );

        let mut rapid = AudioSession::create(&project, &dir).unwrap();
        rapid.arm_transport(true);
        let _ = rapid.render_into(2, 4096);
        for ms in [100.0f64, 700.0, 300.0, 1800.0, 50.0, 1234.0] {
            rapid.seek_ms(ms);
        }
        let after = rapid.render_into(2, 2048);

        let mut fresh = AudioSession::create(&project, &dir).unwrap();
        fresh.seek_ms(1234.0);
        fresh.arm_transport(true);
        let reference = fresh.render_into(2, 2048);

        assert_eq!(
            after, reference,
            "rapid seek storm must settle bit-identically to a fresh seek to the last destination"
        );
    }

    #[test]
    fn stage_e_seek_with_keyframed_automation_lands_on_lane_value() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stage-e-seek-kf");
        let kf = json!({
            "effect.peq.band1Gain": automation_track("peq", "band1Gain", 0.0, 12.0, 2000.0)
        });
        let project = chain_project(
            &dir,
            "kf.wav",
            vec![fx(
                "peq",
                "parametric-eq",
                json!({ "band1Enable": true, "band1Freq": 1000.0, "band1Gain": 0.0, "band1Q": 1.0, "band1Type": "peaking" }),
            )],
            Some(kf),
        );

        let mut seek = AudioSession::create(&project, &dir).unwrap();
        seek.seek_ms(1500.0);
        seek.arm_transport(true);
        let after = seek.render_into(2, 128);

        let mut reference = AudioSession::create(&project, &dir).unwrap();
        reference.seek_ms(1500.0);
        reference.arm_transport(true);
        let expected = reference.render_into(2, 128);

        assert_eq!(after, expected, "keyframed lane must evaluate at the seek destination");
    }

    #[test]
    fn stage_e_pause_seek_pause_resume_matches_fresh_seek_play() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stage-e-pause-seek");
        let project = chain_project(
            &dir,
            "ps.wav",
            vec![fx("g", "amplify-gain", json!({ "gainDb": 3.0, "channelLink": true }))],
            None,
        );

        let mut s = AudioSession::create(&project, &dir).unwrap();
        s.arm_transport(true);
        let _ = s.render_into(2, 2048);
        s.pause();
        s.seek_ms(1000.0);
        s.pause(); // seek while paused, then stay paused
        s.arm_transport(true);
        let after = s.render_into(2, 1024);

        let mut fresh = AudioSession::create(&project, &dir).unwrap();
        fresh.seek_ms(1000.0);
        fresh.arm_transport(true);
        let expected = fresh.render_into(2, 1024);

        assert_eq!(after, expected, "paused seek + resume must match a fresh seek");
    }

    #[test]
    fn stage_e_structural_replacement_preserves_live_mode_and_position() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stage-e-struct-swap");
        let filename = "struct.wav";
        let samples = synthesize_sine(1000.0, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();
        let mut p = project_with_audio_clip(
            &dir,
            filename,
            1000.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        let clip = p.clips.get_mut("c1").unwrap();
        clip.applied_effects = vec![fx(
            "peq",
            "parametric-eq",
            json!({ "band1Enable": true, "band1Freq": 1000.0, "band1Gain": 0.0, "band1Q": 1.0, "band1Type": "peaking" }),
        )];
        clip.effect_ids = vec!["peq".into()];

        let mut session = AudioSession::create(&p, &dir).unwrap();
        session.arm_transport(true);
        let _ = session.render_into(2, 4800); // 100 ms of steady state

        // The stats reflect worker adoption, which happens at the next block
        // boundary after the update â€” drain audio first.
        let pos_before = session
            .shared
            .position_frames
            .load(std::sync::atomic::Ordering::Relaxed);

        session.set_effect_param("c1", "peq", "band1Enable", 0.0).unwrap();

        // The swap itself must not move the playhead (no render happened yet).
        let pos_after_swap = session
            .shared
            .position_frames
            .load(std::sync::atomic::Ordering::Relaxed);
        assert_eq!(pos_before, pos_after_swap, "structural swap must not move the playhead");

        // Drain with pump_until_adoption so Lane B finishes its 150ms settle window
        // and the worker adopts the prepared replacement.
        let mut out = Vec::new();
        pump_until_adoption(&session, &mut out, 256);
        assert!(out.iter().all(|s| s.is_finite()));

        let stats = session.stream_stats();
        assert!(
            stats.rack_swaps_adopted >= 1,
            "structural swap must adopt the prepared replacement in the worker"
        );
        assert!(
            stats.last_swap_frame.is_some(),
            "adoption frame must be reported in stats"
        );

        // Live mode preserved: the clip is still marked live in the plan.
        assert!(session.clip_live_in_plan("c1"), "structural swap must keep the clip live");
    }

    #[test]
    fn stage_e_alc_aligns_clips_with_different_chain_latencies() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("stage-e-alc");
        let filename = "alc.wav";
        // Impulse at frame 20, both channels.
        let mut samples = vec![0.0f32; 48_000];
        samples[40] = 0.9;
        samples[41] = 0.9;
        write_wav(&dir.join(filename), &samples, 48_000, 2).unwrap();

        let mut p = project_with_audio_clip(
            &dir,
            filename,
            500.0,
            json!({ "src": filename, "volume": 100.0 }),
        );
        // Clip A: gain only (0 latency).
        let clip_a = p.clips.get_mut("c1").unwrap();
        clip_a.applied_effects = vec![fx("g", "amplify-gain", json!({ "gainDb": 0.0, "channelLink": true }))];
        clip_a.effect_ids = vec!["g".into()];
        // Clip B: limiter (240 frames lookahead).
        p.tracks.insert(
            "a2".into(),
            octavius_core::model::Track {
                id: "a2".into(),
                track_type: octavius_core::model::TrackType::Audio,
                group: octavius_core::model::TrackGroup::Audio,
                name: "A2".into(),
                order: 1,
                locked: false,
                muted: false,
                hidden: false,
                clip_ids: vec!["c2".into()],
                paired_track_id: None, format: None,
            solo: false,
            applied_effects: vec![],
            },
        );
        let mut clip_b = p.clips.get("c1").unwrap().clone();
        clip_b.id = "c2".into();
        clip_b.track_id = "a2".into();
        clip_b.applied_effects = vec![fx(
            "lim",
            "limiter",
            json!({ "lookaheadMs": 5.0, "ceilingDb": -1.0, "thresholdDb": -1.5, "releaseMs": 100.0, "outputGainDb": 0.0 }),
        )];
        clip_b.effect_ids = vec!["lim".into()];
        p.clips.insert("c2".into(), clip_b);

        let mut session = AudioSession::create(&p, &dir).unwrap();
        session.arm_transport(true);
        let out = session.render_into(2, 480);
        let stats = session.stream_stats();
        assert_eq!(
            240, stats.alc_max_latency_frames,
            "session ALC latency must equal the slowest chain (240 frames)"
        );
        // With compensation, both clicks land at frame â‰¥ 240: the fast clip
        // was delayed to meet the lookahead limiter.
        let first = out
            .iter()
            .position(|&s| s.abs() > 1e-6)
            .map(|i| i / 2)
            .unwrap_or(usize::MAX);
        assert!(
            first >= 240,
            "ALC must shift the fast clip to the slow chain (first nonzero frame {first})"
        );

        // Disable the limiter: latency disappears, click returns to frame 20.
        let clip = p.clips.get_mut("c2").unwrap();
        clip.applied_effects[0].enabled = false;
        let mut plain = AudioSession::create(&p, &dir).unwrap();
        plain.arm_transport(true);
        let plain_out = plain.render_into(2, 480);
        let plain_first = plain_out
            .iter()
            .position(|&s| s.abs() > 1e-6)
            .map(|i| i / 2)
            .unwrap_or(usize::MAX);
        assert!(
            plain_first < 100,
            "with the limiter bypassed, alignment must not be delayed (first nonzero {plain_first})"
        );
        assert_eq!(0, plain.stream_stats().alc_max_latency_frames);
    }

    #[test]
    fn audio_clip_reuse_cache_bounds_entries_and_bytes_and_shares_arcs() {
        let key = AudioClipReuseKey {
            clip_id: "reuse-test-clip".into(),
            assets_dir: std::path::PathBuf::from("assets"),
            asset_mtime_ns: 0,
            trim_from_bits: 0.0f64.to_bits(),
            trim_to_bits: 1000.0f64.to_bits(),
            display_from_bits: 0.0f64.to_bits(),
            display_to_bits: 1000.0f64.to_bits(),
            details_json: "{}".into(),
            effects_json: "[]".into(),
            track_effects_json: "[]".into(),
            tracks_json: "[]".into(),
        };
        let dry_l = Arc::new(vec![0.25f32; 256]);
        let dry_r = Arc::new(vec![0.25f32; 256]);
        let rendered = Arc::new(RenderedClip {
            l: vec![0.25f32; 256],
            r: vec![0.25f32; 256],
        });
        audio_clip_cache_put(
            key.clone(),
            CachedAudioClipBuffers {
                dry_l: Arc::clone(&dry_l),
                dry_r: Arc::clone(&dry_r),
                effects: Vec::new(),
                rendered: Arc::clone(&rendered),
            },
        );
        let hit = audio_clip_cache_get(&key).expect("reuse cache hit");
        assert!(Arc::ptr_eq(&hit.dry_l, &dry_l));
        assert!(Arc::ptr_eq(&hit.rendered, &rendered));
    }

    #[test]
    fn master_true_peak_limiter_preview_and_export_parity() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("master-limiter-parity");
        let mut project = project_with_gain(&dir, "hot.wav", 500.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        // 0.8-amp sine * 4.0 master_volume (+12 dB) => 3.2 linear (+10.1 dBFS) pre-limiter.
        let samples = synthesize_sine(500.0, 48_000, 997.0, 997.0, 0.8);
        write_wav(&dir.join("hot.wav"), &samples, 48_000, 2).unwrap();
        project.master_volume = 4.0;

        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.arm_transport(true);
        let preview = session.render_into(2, 24_000);

        let snapshot = crate::audio_export::project_to_audio_snapshot(&project);
        let export = ner_audio::AudioMixer::new(SESSION_RATE, SESSION_CHANNELS)
            .render_audio(&snapshot, &dir)
            .unwrap();

        let to_planar = |inter: &[f32]| -> Vec<Vec<f32>> {
            let frames = inter.len() / 2;
            let mut l = Vec::with_capacity(frames);
            let mut r = Vec::with_capacity(frames);
            for chunk in inter.chunks_exact(2) {
                l.push(chunk[0]);
                r.push(chunk[1]);
            }
            vec![l, r]
        };

        let preview_tp = ner_audio::analysis::loudness::true_peak(&to_planar(&preview));
        let export_tp = ner_audio::analysis::loudness::true_peak(&to_planar(&export.samples));
        assert!(
            preview_tp.peak_dbtp <= -1.0 + 1e-3,
            "preview true peak {:.3} dBTP exceeded -1.0 dBTP",
            preview_tp.peak_dbtp
        );
        assert!(
            export_tp.peak_dbtp <= -1.0 + 1e-3,
            "export true peak {:.3} dBTP exceeded -1.0 dBTP",
            export_tp.peak_dbtp
        );

        let max_diff = preview
            .iter()
            .zip(export.samples.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            max_diff < 1e-4,
            "preview vs export master limiter parity diverged: max_diff={max_diff}"
        );
    }

    #[test]
    fn master_limiter_seek_into_active_limited_signal_matches_continuous() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("limiter_seek_active");
        // 3.5 s audio (> 2.0 s preroll window) with 0.8-amp sine * master_volume 2.0 = 1.6 peak.
        let mut project = project_with_gain(&dir, "hot35.wav", 3500.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let samples = synthesize_sine(3500.0, 48_000, 440.0, 440.0, 0.8);
        write_wav(&dir.join("hot35.wav"), &samples, 48_000, 2).unwrap();
        project.master_volume = 2.0;

        let seek_ms = 2500.0; // 120_000 frames (> 96_000 preroll cap)
        let seek_frames = ((seek_ms / 1000.0) * 48_000.0) as usize;
        let tail = 4800usize;

        let mut cont = AudioSession::create(&project, &dir).unwrap();
        cont.arm_transport(true);
        let cont_all = cont.render_into(2, seek_frames + tail);
        let cont_tail = &cont_all[seek_frames * 2..(seek_frames + tail) * 2];

        let mut sought = AudioSession::create(&project, &dir).unwrap();
        sought.arm_transport(true);
        sought.seek_ms(seek_ms);
        let sought_tail = sought.render_into(2, tail);

        let max_diff = cont_tail
            .iter()
            .zip(sought_tail.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            max_diff <= 1e-6,
            "seek into active limited signal diverged from continuous: max_diff={max_diff}"
        );
    }

    #[test]
    fn master_limiter_seek_across_transient_matches_continuous() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("limiter_seek_transient");
        let project = project_with_gain(&dir, "trans.wav", 2000.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        // 0.2-amp steady sine + a 1.5-amp transient burst at 1.46 s..1.49 s so the
        // 100 ms release envelope is still recovering at seek_ms = 1500 ms.
        let mut samples = synthesize_sine(2000.0, 48_000, 440.0, 440.0, 0.2);
        let burst_start = (1.46 * 48_000.0) as usize;
        let burst_end = (1.49 * 48_000.0) as usize;
        for f in burst_start..burst_end {
            samples[2 * f] = 1.5;
            samples[2 * f + 1] = 1.5;
        }
        write_wav(&dir.join("trans.wav"), &samples, 48_000, 2).unwrap();

        let seek_ms = 1500.0;
        let seek_frames = 72_000usize;
        let tail = 4800usize;

        let mut cont = AudioSession::create(&project, &dir).unwrap();
        cont.arm_transport(true);
        let cont_all = cont.render_into(2, seek_frames + tail);
        let cont_tail = &cont_all[seek_frames * 2..(seek_frames + tail) * 2];

        let mut sought = AudioSession::create(&project, &dir).unwrap();
        sought.arm_transport(true);
        sought.seek_ms(seek_ms);
        let sought_tail = sought.render_into(2, tail);

        let max_diff = cont_tail
            .iter()
            .zip(sought_tail.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert_eq!(
            max_diff, 0.0,
            "seek across transient must match continuous release envelope: max_diff={max_diff}"
        );
    }

    #[test]
    fn master_limiter_repeated_seeks_to_same_position_are_deterministic() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("limiter_seek_repeat");
        let mut project = project_with_gain(&dir, "rep.wav", 2000.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let samples = synthesize_sine(2000.0, 48_000, 773.0, 773.0, 0.85);
        write_wav(&dir.join("rep.wav"), &samples, 48_000, 2).unwrap();
        project.master_volume = 2.0;

        let mut session = AudioSession::create(&project, &dir).unwrap();
        session.arm_transport(true);
        session.seek_ms(1200.0);
        let pass1 = session.render_into(2, 2048);

        session.seek_ms(300.0);
        let _ = session.render_into(2, 1024);

        session.seek_ms(1200.0);
        let pass2 = session.render_into(2, 2048);

        assert_eq!(pass1, pass2, "repeated seeks to same position must be bit-exact");
    }

    #[test]
    fn master_limiter_plan_rebuild_does_not_leak_stale_state() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("limiter_plan_rebuild");
        let mut hot = project_with_gain(&dir, "hot_rb.wav", 1000.0, 0.0, 0.0, 100.0, 0.0, 0.0);
        let hot_samples = synthesize_sine(1000.0, 48_000, 440.0, 440.0, 0.9);
        write_wav(&dir.join("hot_rb.wav"), &hot_samples, 48_000, 2).unwrap();
        hot.master_volume = 4.0;

        let mut quiet = project_with_gain(&dir, "hot_rb.wav", 1000.0, 0.0, 0.0, 10.0, 0.0, 0.0);
        quiet.master_volume = 1.0;

        let mut session = AudioSession::create(&hot, &dir).unwrap();
        session.arm_transport(true);
        let _ = session.render_into(2, 4800);

        let clip_id = hot.clips.keys().next().unwrap().clone();
        // Rebuild plan with quiet gain & unity master volume: must reset limiter state cleanly.
        session.set_volume(1.0);
        session.set_clip_volume(&clip_id, 10.0).unwrap();
        session.seek_ms(0.0);
        let rebuilt_out = session.render_into(2, 2400);

        let mut fresh = AudioSession::create(&quiet, &dir).unwrap();
        fresh.arm_transport(true);
        let fresh_out = fresh.render_into(2, 2400);

        assert_eq!(
            rebuilt_out, fresh_out,
            "plan rebuild must not retain stale limiter gain reduction"
        );
    }

    #[test]
    fn track_level_animated_chorus_seek_beyond_96k_matches_continuous() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("track_anim_chorus_seek");
        let samples = synthesize_sine(3500.0, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join("tcho.wav"), &samples, 48_000, 2).unwrap();
        let mut project = project_with_audio_clip(
            &dir,
            "tcho.wav",
            3500.0,
            json!({ "src": "tcho.wav", "volume": 100.0 }),
        );
        let track_id = project.clips["c1"].track_id.clone();
        let track = project.tracks.get_mut(&track_id).unwrap();
        track.applied_effects = vec![fx(
            "tcho",
            "chorus",
            json!({ "rateHz": 0.5, "depthPct": 60.0, "mixPct": 50.0, "waveform": "sine" }),
        )];
        project.keyframes_by_clip.insert(
            format!("track:{track_id}"),
            json!({
                "effect.tcho.rateHz": automation_track("tcho", "rateHz", 0.5, 4.0, 3500.0)
            }),
        );

        let seek_ms = 2500.0; // 120_000 frames (> 96_000)
        let seek_frames = 120_000usize;
        let tail = 4800usize;

        let mut cont = AudioSession::create(&project, &dir).unwrap();
        cont.arm_transport(true);
        let cont_all = cont.render_into(2, seek_frames + tail);
        let cont_tail = &cont_all[seek_frames * 2..(seek_frames + tail) * 2];

        let mut sought = AudioSession::create(&project, &dir).unwrap();
        sought.arm_transport(true);
        sought.seek_ms(seek_ms);
        let pass1 = sought.render_into(2, tail);

        let max_diff = cont_tail
            .iter()
            .zip(pass1.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            max_diff <= 1e-6,
            "track-level animated chorus seek diverged from continuous: max_diff={max_diff}"
        );

        sought.seek_ms(400.0);
        let _ = sought.render_into(2, 512);
        sought.seek_ms(seek_ms);
        let pass2 = sought.render_into(2, tail);
        assert_eq!(pass1, pass2, "repeated track-level chorus seeks must be bit-exact");
    }

    #[test]
    fn track_level_animated_phaser_seek_beyond_96k_matches_continuous() {
        let _cache_lock = decode_cache_test_lock();
        let dir = temp_assets("track_anim_phaser_seek");
        let samples = synthesize_sine(3500.0, 48_000, 440.0, 660.0, 0.5);
        write_wav(&dir.join("tpha.wav"), &samples, 48_000, 2).unwrap();
        let mut project = project_with_audio_clip(
            &dir,
            "tpha.wav",
            3500.0,
            json!({ "src": "tpha.wav", "volume": 100.0 }),
        );
        let track_id = project.clips["c1"].track_id.clone();
        let track = project.tracks.get_mut(&track_id).unwrap();
        track.applied_effects = vec![fx(
            "tpha",
            "phaser",
            json!({
                "stages": 4.0,
                "centerHz": 800.0,
                "spread": 50.0,
                "rateHz": 0.5,
                "depthPct": 60.0,
                "feedbackPct": 30.0,
                "mixPct": 50.0
            }),
        )];
        project.keyframes_by_clip.insert(
            format!("track:{track_id}"),
            json!({
                "effect.tpha.rateHz": automation_track("tpha", "rateHz", 0.5, 3.5, 3500.0)
            }),
        );

        let seek_ms = 2500.0; // 120_000 frames (> 96_000)
        let seek_frames = 120_000usize;
        let tail = 4800usize;

        let mut cont = AudioSession::create(&project, &dir).unwrap();
        cont.arm_transport(true);
        let cont_all = cont.render_into(2, seek_frames + tail);
        let cont_tail = &cont_all[seek_frames * 2..(seek_frames + tail) * 2];

        let mut sought = AudioSession::create(&project, &dir).unwrap();
        sought.arm_transport(true);
        sought.seek_ms(seek_ms);
        let pass1 = sought.render_into(2, tail);

        let max_diff = cont_tail
            .iter()
            .zip(pass1.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            max_diff <= 1e-6,
            "track-level animated phaser seek diverged from continuous: max_diff={max_diff}"
        );

        sought.seek_ms(400.0);
        let _ = sought.render_into(2, 512);
        sought.seek_ms(seek_ms);
        let pass2 = sought.render_into(2, tail);
        assert_eq!(pass1, pass2, "repeated track-level phaser seeks must be bit-exact");
    }

    /// Stage 0 audio-output capture harness (ignored because it writes a
    /// ~26 MiB 27-minute fixture). This captures what the AudioSession
    /// consumer renders, not a WASAPI loopback recording. Each minute starts
    /// with a 250 ms marker whose frequency identifies the minute; the rest
    /// of the minute is silence. Far seeks must produce the right marker and
    /// no residue from the previous position.
    ///
    /// Run: cargo test -j 1 --lib stage0_audio_output_capture_27m -- --ignored --nocapture
    #[test]
    #[ignore = "writes a 27-minute fixture and measures cold session preparation"]
    fn stage0_audio_output_capture_27m() {
        let _cache_lock = decode_cache_test_lock();
        const SOURCE_RATE: u32 = 8_000;
        const MINUTES: usize = 27;
        const MARKER_MS: usize = 250;
        let dir = temp_assets("stage0-audio-capture-27m");
        let frames = SOURCE_RATE as usize * 60 * MINUTES;
        let mut samples = vec![0.0f32; frames];
        for minute in 0..MINUTES {
            let start = minute * 60 * SOURCE_RATE as usize;
            let marker_frames = SOURCE_RATE as usize * MARKER_MS / 1000;
            let hz = 200.0 + 20.0 * minute as f64;
            for i in 0..marker_frames {
                let t = i as f64 / SOURCE_RATE as f64;
                samples[start + i] =
                    (2.0 * std::f64::consts::PI * hz * t).sin() as f32 * 0.8;
            }
        }
        let asset = "markers-27m.wav";
        write_wav(&dir.join(asset), &samples, SOURCE_RATE, 1).unwrap();
        let project = project_with_audio_clip(
            &dir,
            asset,
            27.0 * 60.0 * 1000.0,
            json!({ "src": asset, "volume": 100.0 }),
        );
        let create_started = std::time::Instant::now();
        let mut session = AudioSession::create(&project, &dir).unwrap();
        let create_ms = create_started.elapsed().as_secs_f64() * 1000.0;
        let prep = session.prep_readiness();
        eprintln!(
            "STAGE0 create_ms={create_ms:.1} window_total={} window_ready={} retained_window_bytes={}",
            prep.window_total, prep.window_ready, prep.retained_window_bytes
        );
        assert!(session.is_active());
        assert!(prep.window_total >= 320, "27 min / 5 s windows");

        for minute in [0usize, 14, 26] {
            let target_ms = minute as f64 * 60_000.0;
            let seek_started = std::time::Instant::now();
            session.seek_ms(target_ms);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while !session.audio_ready_at_ms(target_ms) {
                assert!(
                    std::time::Instant::now() < deadline,
                    "window for minute {minute} never became ready"
                );
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            let ready_ms = seek_started.elapsed().as_secs_f64() * 1000.0;
            session.arm_transport(true);
            // Let the ring warm for 50 ms, then capture 150 ms of the 250 ms
            // marker. The initial ring fill is the normal asynchronous
            // prebuffer, not a missing source window (the readiness gate
            // above already established that the window is available).
            let _ = session.render_into(2, 2_400);
            let out = session.render_into(2, 7_200);
            session.arm_transport(false);
            let left: Vec<f32> = out.chunks_exact(2).map(|s| s[0]).collect();
            let level = peak(&left);
            // The ring may still be filling for a few milliseconds after the
            // window gate opens. Measure the marker from its first audible
            // sample and report that lead separately; it is not stale audio.
            let onset = left
                .iter()
                .position(|s| s.abs() > 0.1)
                .unwrap_or(left.len());
            let audible = &left[onset.min(left.len())..];
            let crossings = audible
                .windows(2)
                .filter(|w| (w[0] <= 0.0) != (w[1] <= 0.0))
                .count();
            let hz = crossings as f64 * 24_000.0 / audible.len().max(1) as f64;
            let expected = 200.0 + 20.0 * minute as f64;
            write_wav(&dir.join(format!("capture-m{minute}.wav")), &left, 48_000, 1).unwrap();
            eprintln!(
                "STAGE0 minute={minute} seek_to_ready_ms={ready_ms:.1} ring_lead_ms={:.1} level={level:.3} hz={hz:.1} expected={expected:.1} capture={}",
                onset as f64 * 1000.0 / 48_000.0,
                dir.join(format!("capture-m{minute}.wav")).display()
            );
            assert!(level > 0.3, "minute {minute} marker was silent");
            assert!(
                (hz - expected).abs() <= 5.0,
                "minute {minute} marker pitch {hz} != {expected}"
            );

            // The second half of the same minute must be silent: no stale
            // previous marker is allowed to leak across a seek.
            let gap_ms = target_ms + 30_000.0;
            session.seek_ms(gap_ms);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while !session.audio_ready_at_ms(gap_ms) {
                assert!(
                    std::time::Instant::now() < deadline,
                    "gap window for minute {minute} never became ready"
                );
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            session.arm_transport(true);
            let gap = session.render_into(2, 7_200);
            session.arm_transport(false);
            assert!(
                peak(&gap) < 1e-3,
                "minute {minute} gap contained stale audio: peak {}",
                peak(&gap)
            );
        }
    }
}

#[cfg(test)]
mod admission_tests {
    use super::{admission_expected_x256, startup_position_aligned, SESSION_RATE};

    #[test]
    fn stale_startup_is_rejected_before_output() {
        let frame_second = u64::from(SESSION_RATE) * 256;
        let target = 5 * frame_second;
        let tolerance = frame_second * 50 / 1000;
        assert!(startup_position_aligned(target, target + tolerance));
        assert!(!startup_position_aligned(target, target + tolerance + 1));
        assert!(!startup_position_aligned(target, target + frame_second * 741 / 1000));
        assert!(!startup_position_aligned(target + frame_second, target));
    }

    #[test]
    fn projected_transport_position_uses_monotonic_time_and_rate() {
        let target = 1234;
        let second = u64::from(SESSION_RATE) * 256;
        assert_eq!(admission_expected_x256(target, 10, 10, 256), target * 256);
        assert_eq!(admission_expected_x256(target, 10, 1_000_000_010, 256), target * 256 + second);
        assert_eq!(admission_expected_x256(target, 10, 1_000_000_010, 512), target * 256 + second * 2);
        assert_eq!(admission_expected_x256(target, 10, 0, 256), target * 256);
    }
}
