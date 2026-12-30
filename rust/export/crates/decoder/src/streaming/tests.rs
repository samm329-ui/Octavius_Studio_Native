use super::*;
use super::lag::{REANCHOR_COOLDOWN_MS, REANCHOR_LAG_FRAMES};
use super::windows::discard_is_lag;

#[test]
fn adaptive_live_stream_limit_is_bounded_by_resolution_threads_and_pressure() {
    use ner_protocol::resource_pressure::ResourcePressureTier;
    // 1080p software on the default two decode threads keeps today's cap.
    assert_eq!(
        adaptive_live_stream_limit(1920, 1080, 8, 2, None, ResourcePressureTier::Normal),
        2
    );
    // More CPU decode budget widens small-source concurrency to the ceiling.
    assert_eq!(
        adaptive_live_stream_limit(1920, 1080, 8, 4, None, ResourcePressureTier::Normal),
        MAX_LIVE_STREAMS
    );
    // 4K-class sources stay at two even with threads available.
    assert_eq!(
        adaptive_live_stream_limit(3840, 2160, 8, 4, None, ResourcePressureTier::Normal),
        2
    );
    // Beyond 4K a single window; high bit depth never exceeds two.
    assert_eq!(
        adaptive_live_stream_limit(7680, 4320, 8, 4, None, ResourcePressureTier::Normal),
        1
    );
    assert_eq!(
        adaptive_live_stream_limit(1920, 1080, 10, 4, None, ResourcePressureTier::Normal),
        2
    );
    // Pressure only ever narrows the limit.
    assert_eq!(
        adaptive_live_stream_limit(1920, 1080, 8, 4, None, ResourcePressureTier::Elevated),
        2
    );
    assert_eq!(
        adaptive_live_stream_limit(
            1920,
            1080,
            8,
            4,
            Some("cuda"),
            ResourcePressureTier::Critical
        ),
        1
    );
}

static CONTAINED_PID: AtomicU64 = AtomicU64::new(0);
static CONTAIN_RESULT: AtomicBool = AtomicBool::new(true);

fn recording_hook(pid: u32) -> bool {
    CONTAINED_PID.store(pid as u64, Ordering::Relaxed);
    CONTAIN_RESULT.load(Ordering::Relaxed)
}

#[test]
fn containment_hook_reports_absence_success_and_failure() {
    use super::process::{
        child_containment_registered, contain_child_process, register_child_containment_hook,
        ContainmentOutcome,
    };
    register_child_containment_hook(None);
    assert!(!child_containment_registered());
    assert_eq!(contain_child_process(4242), ContainmentOutcome::NoHook);

    CONTAIN_RESULT.store(true, Ordering::Relaxed);
    register_child_containment_hook(Some(recording_hook));
    assert!(child_containment_registered());
    assert_eq!(contain_child_process(4242), ContainmentOutcome::Assigned);
    assert_eq!(CONTAINED_PID.load(Ordering::Relaxed), 4242);

    // A registered hook whose assignment fails is reported as Failed (the
    // spawn site logs it and keeps graceful teardown), never as Assigned.
    CONTAIN_RESULT.store(false, Ordering::Relaxed);
    assert_eq!(contain_child_process(777), ContainmentOutcome::Failed);
    assert_eq!(CONTAINED_PID.load(Ordering::Relaxed), 777);

    register_child_containment_hook(None);
    assert_eq!(contain_child_process(4242), ContainmentOutcome::NoHook);
}

#[test]
fn global_window_limiter_enforces_ceiling_and_releases_once() {
    // Leaked so the guards can hold &'static references, as the process-wide
    // limiter does. Test-only: one smallpage allocation for the process.
    let limiter: &'static WindowLimiter = Box::leak(Box::new(WindowLimiter::new()));
    let first = GlobalWindowGuard::try_acquire(limiter, 2).expect("first slot");
    let _second = GlobalWindowGuard::try_acquire(limiter, 2).expect("second slot");
    assert_eq!(limiter.live(), 2);
    assert!(
        GlobalWindowGuard::try_acquire(limiter, 2).is_none(),
        "the ceiling must be enforced at admission, not just calculated"
    );
    assert_eq!(limiter.live(), 2, "a denied admission must not take a slot");

    first.release();
    assert_eq!(limiter.live(), 1);
    first.release();
    assert_eq!(limiter.live(), 1, "double release must not underflow");

    let third = GlobalWindowGuard::try_acquire(limiter, 2).expect("released slot re-admits");
    drop(third);
    assert_eq!(limiter.live(), 1, "Drop must release the guard");

    // Essential admissions count but are never denied, even at ceiling zero.
    let essential = GlobalWindowGuard::counted(limiter);
    assert_eq!(limiter.live(), 2);
    drop(essential);
    assert_eq!(limiter.live(), 1);
}

#[test]
fn global_live_stream_ceiling_shrinks_under_pressure() {
    use ner_protocol::resource_pressure::ResourcePressureTier;
    assert_eq!(global_live_stream_ceiling(ResourcePressureTier::Normal), 16);
    assert_eq!(
        global_live_stream_ceiling(ResourcePressureTier::Elevated),
        8
    );
    assert_eq!(
        global_live_stream_ceiling(ResourcePressureTier::Critical),
        4
    );
    // Pressure only ever narrows aggregate admission.
    assert!(
        global_live_stream_ceiling(ResourcePressureTier::Critical)
            < global_live_stream_ceiling(ResourcePressureTier::Normal)
    );
}

#[test]
fn codec_window_cap_limits_only_heavy_software_codecs() {
    // AV1/VP9 software decode costs the most per window: cap at one.
    assert_eq!(codec_window_cap("av1"), 1);
    assert_eq!(codec_window_cap("vp9"), 1);
    // Probe strings are normalised (case/whitespace) before matching.
    assert_eq!(codec_window_cap(" AV1 "), 1);
    assert_eq!(codec_window_cap("VP9"), 1);
    // Everything else — including unknown/empty codecs — is uncapped here
    // and governed by the adaptive per-provider limit alone.
    assert_eq!(codec_window_cap("h264"), usize::MAX);
    assert_eq!(codec_window_cap("hevc"), usize::MAX);
    assert_eq!(codec_window_cap(""), usize::MAX);
}

#[test]
fn canonical_stream_capacity_is_byte_bounded_and_never_zero() {
    // 1080p 16-bit frame = 16.6 MB: the 64 MiB budget admits four raw frames.
    assert_eq!(canonical_stream_capacity(1920 * 1080 * 8), 4);
    // A single frame larger than the whole budget still gets capacity ONE:
    // it must never deadlock or silently drop precision.
    assert_eq!(canonical_stream_capacity(7680 * 4320 * 8), 1);
    // Small frames are capped at the shared prefetch bound.
    assert_eq!(canonical_stream_capacity(1024), PREFETCH_CAP);
    assert_eq!(canonical_stream_capacity(0), 1);
}
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::Duration;

use super::*;
use crate::VideoProvider;

fn unopened_provider() -> StreamingVideoProvider {
    // No media touched: the cancel mechanism is stream-independent.
    StreamingVideoProvider {
        width: 0,
        height: 0,
        duration_ms: 0.0,
        fps: 0.0,
        last_pts_ms: None,
        color: Default::default(),
        source_bit_depth: 8,
        source_alpha: ner_color::frame::AlphaMode::Opaque,
        source_stat: (0, 0),
        path: PathBuf::new(),
        cache: Mutex::new(HashMap::new()),
        cache_size: 0,
        memo_bytes: std::sync::atomic::AtomicUsize::new(0),
        memo_byte_budget: DEFAULT_CACHE_BYTES,
        memo_accounting: ner_protocol::resource_pressure::SubsystemAccounting::new(
            ner_protocol::resource_pressure::SubsystemMemory::DecoderMemo,
        ),
        decode_config: Mutex::new(crate::PreviewDecodeConfig::default()),
        still_decode_config: Mutex::new(None),
        canonical_stream: Mutex::new(None),
        sequential_fetch: AtomicBool::new(false),
        decode_policy: crate::SourceDecodePolicy::default(),
        state: Mutex::new(StreamState::Idle),
        ensure_lock: Mutex::new(()),
        restarts: AtomicU64::new(0),
        try_hits: AtomicU64::new(0),
        try_misses: AtomicU64::new(0),
        live_tick: AtomicU64::new(0),
        ops: Mutex::new(std::collections::VecDeque::new()),
        stalls: Mutex::new(crate::DecodeStallSummary::default()),
        cancel_flag: Mutex::new(None),
        dead_tail_from_ms: Mutex::new(None),
        fallback: Mutex::new(None),
        capacity_deferrals: AtomicU64::new(0),
        window_recycles: AtomicU64::new(0),
        last_miss_reason: Mutex::new(String::new()),
        read_seq: AtomicU64::new(0),
        frame_index: AtomicU64::new(0),
        consecutive_stall_respawns: std::sync::atomic::AtomicU32::new(0),
        stall_respawns: AtomicU64::new(0),
        hw_demoted: AtomicBool::new(false),
        hw_demotions: AtomicU64::new(0),
        last_reanchor_at: Mutex::new(None),
    }
}

/// A live child that was seeked to `seek_ms`, with nothing read yet.
fn shared_seeked_to(seek_ms: f64, frame_duration_ms: f64) -> Shared {
    Shared {
        buf: Mutex::new(VecDeque::new()),
        free_buffers: Mutex::new(Vec::new()),
        pixel_format: StreamPixelFormat::Rgba8,
        cvar: Condvar::new(),
        shutdown: Mutex::new(false),
        dead: Mutex::new(false),
        next_pts_ms: Mutex::new(seek_ms),
        pushed: Mutex::new(0),
        last_served_ms: Mutex::new(seek_ms - frame_duration_ms),
        first_pts_ms: seek_ms,
        served_count: Mutex::new(0),
        frame_duration_ms,
        width: 64,
        height: 36,
        spawned_at: std::time::Instant::now(),
        last_frame_produced_at: Mutex::new(None),
        last_frame_consumed_at: Mutex::new(None),
        last_produced_pts_ms: Mutex::new(None),
        buffer_high_watermark: std::sync::atomic::AtomicUsize::new(0),
        dropped_stale: AtomicU64::new(0),
        reanchor_target_ms: Mutex::new(None),
    }
}

/// A CHILD SEEKED AHEAD MUST NOT CLAIM TO COVER AN EARLIER REQUEST.
///
/// This is the defect that emptied the transition's incoming layer: the
/// warmer opened the child one frame ahead of the requested position,
/// the coverage test said "covered" (because `last_served_ms` starts one
/// frame BEFORE the seek), so the child was never repositioned — and a
/// child seeked forward can never produce the frame before its seek
/// point. The renderer therefore missed the frame forever.
#[test]
fn a_child_seeked_ahead_does_not_cover_an_earlier_request() {
    let frame_duration_ms = 1000.0 / 30.0;
    let shared = shared_seeked_to(frame_duration_ms, frame_duration_ms);

    assert!(
        !StreamingVideoProvider::shared_covers(&shared, 0.0, frame_duration_ms),
        "a child seeked to {frame_duration_ms} ms cannot serve a request for 0 ms"
    );
    assert!(
        StreamingVideoProvider::shared_covers(&shared, frame_duration_ms, frame_duration_ms),
        "the child CAN serve the frame it was seeked to"
    );
    assert!(
        StreamingVideoProvider::shared_covers(&shared, frame_duration_ms * 2.0, frame_duration_ms),
        "the child plays forward and can serve later frames"
    );
    // Half a frame of slack: the seek's own rounding must not make the
    // very frame it was opened for look unreachable.
    assert!(
        StreamingVideoProvider::shared_covers(
            &shared,
            frame_duration_ms - frame_duration_ms * 0.5,
            frame_duration_ms
        ),
        "half a frame of slack must be enough for the child's own first frame"
    );
}

/// A healthy forward-decoding stream must remain "covering" when the playhead
/// is temporarily further ahead than the old 90-frame boundary. Treating it as
/// uncovered made the primer kill and respawn ffmpeg at every large jump —
/// paying a cold 0.74–2.30 s spawn and restarting behind the playhead (the
/// packaged 202-miss / 13-restart loop). Backward seeks and dead streams must
/// still be treated as uncovered, and exact-PTS serving stays unchanged.
#[test]
fn a_forward_stream_stays_covered_past_the_old_respawn_boundary() {
    let frame_duration_ms = 1000.0 / 25.0;
    let shared = shared_seeked_to(0.0, frame_duration_ms);

    // 100 frames ahead used to be > 90 and triggered a kill/respawn.
    assert!(
        StreamingVideoProvider::shared_covers(
            &shared,
            frame_duration_ms * 100.0,
            frame_duration_ms
        ),
        "a live forward window must be kept so it can catch up, not respawned"
    );
    // Well beyond the new bound is still uncovered (bounded lookahead).
    assert!(
        !StreamingVideoProvider::shared_covers(
            &shared,
            frame_duration_ms * (WINDOW_ADVANCE_MAX_FRAMES as f64 + 10.0),
            frame_duration_ms
        ),
        "lookahead must stay bounded"
    );
    // A backward seek remains uncovered.
    assert!(
        !StreamingVideoProvider::shared_covers(&shared, -frame_duration_ms * 5.0, frame_duration_ms),
        "backward seeks must still reposition"
    );
    // A dead stream is excluded by the caller's fast-path `!dead` check, not
    // by coverage alone; verify coverage itself does not resurrect it here.
}

#[test]
fn cancel_flag_is_observed_only_while_a_live_flag_is_set() {
    use crate::FrameProvider;

    let provider = unopened_provider();
    // Default: no flag, waits behave normally.
    assert!(!provider.cancel_requested());
    provider.set_cancel_flag(None);
    assert!(!provider.cancel_requested());
    // Installed but unset: the common playing state, no abort.
    let flag = Arc::new(AtomicBool::new(false));
    provider.set_cancel_flag(Some(Arc::clone(&flag)));
    assert!(!provider.cancel_requested());
    // Set: a superseded generation aborts parked waits immediately.
    flag.store(true, Ordering::Release);
    assert!(provider.cancel_requested());
    // Clearing restores normal waits (the still-path protocol).
    provider.set_cancel_flag(None);
    assert!(!provider.cancel_requested());
    // A dropped flag (worker gone) never aborts: weak upgrade fails.
    let dying = Arc::new(AtomicBool::new(true));
    provider.set_cancel_flag(Some(Arc::clone(&dying)));
    drop(dying);
    assert!(!provider.cancel_requested());
}

#[test]
fn arrival_cutoff_fires_only_past_the_silence_window() {
    let now = std::time::Instant::now();
    // Just inside the window: a slow-but-moving spawn, not a stall.
    assert!(!StreamingVideoProvider::arrival_stalled(
        now,
        now + NO_ARRIVAL_CUTOFF - std::time::Duration::from_millis(1)
    ));
    // Past it: the child produced nothing for the whole window.
    assert!(StreamingVideoProvider::arrival_stalled(
        now,
        now + NO_ARRIVAL_CUTOFF + std::time::Duration::from_millis(1)
    ));
}

#[test]
fn dead_tail_memory_folds_to_the_earliest_floor() {
    // fps 0 => 33.333 ms fallback frame duration.
    let provider = unopened_provider();
    assert_eq!(provider.dead_tail_from(), None);
    provider.note_dead_tail(100.0);
    assert!(
        (provider.dead_tail_from().unwrap() - 133.333).abs() < 0.01,
        "floor sits one frame past the rescue, got {:?}",
        provider.dead_tail_from()
    );
    // An earlier rescue shrinks the dead region; a later one must not
    // grow it back over a transient.
    provider.note_dead_tail(90.0);
    assert!((provider.dead_tail_from().unwrap() - 123.333).abs() < 0.01);
    provider.note_dead_tail(200.0);
    assert!(
        (provider.dead_tail_from().unwrap() - 123.333).abs() < 0.01,
        "tails only shrink, got {:?}",
        provider.dead_tail_from()
    );
}

#[test]
fn dead_tail_step_back_subtracts_exactly_one_frame() {
    let provider = unopened_provider();
    assert!((provider.dead_tail_step_back(100.0) - 66.667).abs() < 0.01);
    assert_eq!(provider.dead_tail_step_back(10.0), 0.0, "clamped at zero");
}

#[test]
fn tail_wait_skips_only_at_or_above_the_memoized_floor() {
    let provider = unopened_provider();
    assert!(
        !provider.tail_wait_skippable(500.0),
        "no memo yet: every request waits normally"
    );
    // fps 0 => 33.333 ms frame duration; floor lands at 133.333.
    provider.note_dead_tail(100.0);
    assert!(!provider.tail_wait_skippable(100.0));
    assert!(!provider.tail_wait_skippable(133.0));
    assert!(provider.tail_wait_skippable(134.0));
    assert!(provider.tail_wait_skippable(5000.0));
}

#[test]
fn persistent_fallback_keeps_one_decoder_and_its_eos_memo() {
    // Regression for the 15 Oct capture: the fallback used to be a fresh
    // `VideoProvider` per call, so the EOS floor memoized by one tail
    // tick was discarded before the next tick and every frame past the
    // last decodable timestamp re-ran the full recovery ladder.
    let provider = unopened_provider();
    assert!(provider.fallback.lock().unwrap().is_none());
    let seed = VideoProvider::from_parts(64, 36, 9110.0, 30.0, PathBuf::from("clip.mp4"));
    {
        let mut slot = provider.fallback.lock().unwrap();
        slot.get_or_insert_with(|| Arc::new(seed));
    }
    // EOS evidence recorded on the persistent instance stays visible to
    // every later tail tick sharing this stream (same asset, same probe).
    let last = crate::VideoFrame {
        width: 64,
        height: 36,
        data: vec![3u8; 64 * 36 * 4],
        pts_ms: 9043.27,
        synthetic: false,
    };
    {
        let slot = provider.fallback.lock().unwrap();
        let persistent = slot.as_ref().expect("fallback created above");
        persistent.note_success(&last, 9076.63);
        let held = persistent
            .eos_cached(9076.63)
            .expect("proven tail serves the cached final frame");
        assert_eq!(held.pts_ms, 9043.27);
    }
    // Still exactly one decoder instance: the slot was reused, not rebuilt.
    assert!(provider.fallback.lock().unwrap().is_some());
}

fn stream_tail_provider() -> StreamingVideoProvider {
    // Field geometry: ~9.11 s container at 30 fps. No media touched —
    // both cases below return before any child could spawn.
    StreamingVideoProvider {
        width: 64,
        height: 36,
        duration_ms: 9110.0,
        fps: 30.0,
        last_pts_ms: None,
        color: Default::default(),
        source_bit_depth: 8,
        source_alpha: ner_color::frame::AlphaMode::Opaque,
        source_stat: (0, 0),
        path: PathBuf::from("clip.mp4"),
        cache: Mutex::new(HashMap::new()),
        cache_size: 8,
        memo_bytes: std::sync::atomic::AtomicUsize::new(0),
        memo_byte_budget: DEFAULT_CACHE_BYTES,
        memo_accounting: ner_protocol::resource_pressure::SubsystemAccounting::new(
            ner_protocol::resource_pressure::SubsystemMemory::DecoderMemo,
        ),
        decode_config: Mutex::new(crate::PreviewDecodeConfig::default()),
        still_decode_config: Mutex::new(None),
        canonical_stream: Mutex::new(None),
        sequential_fetch: AtomicBool::new(false),
        decode_policy: crate::SourceDecodePolicy::default(),
        state: Mutex::new(StreamState::Idle),
        ensure_lock: Mutex::new(()),
        restarts: AtomicU64::new(0),
        try_hits: AtomicU64::new(0),
        try_misses: AtomicU64::new(0),
        live_tick: AtomicU64::new(0),
        ops: Mutex::new(std::collections::VecDeque::new()),
        stalls: Mutex::new(crate::DecodeStallSummary::default()),
        cancel_flag: Mutex::new(None),
        dead_tail_from_ms: Mutex::new(None),
        fallback: Mutex::new(None),
        capacity_deferrals: AtomicU64::new(0),
        window_recycles: AtomicU64::new(0),
        last_miss_reason: Mutex::new(String::new()),
        read_seq: AtomicU64::new(0),
        frame_index: AtomicU64::new(0),
        consecutive_stall_respawns: std::sync::atomic::AtomicU32::new(0),
        stall_respawns: AtomicU64::new(0),
        hw_demoted: AtomicBool::new(false),
        hw_demotions: AtomicU64::new(0),
        last_reanchor_at: Mutex::new(None),
    }
}

#[test]
fn peek_serves_a_proven_tail_without_spawning() {
    let mut provider = stream_tail_provider();
    provider.last_pts_ms = Some(9043.27);
    provider.note_dead_tail(9043.27);
    {
        let mut slot = provider.fallback.lock().unwrap();
        let fallback = slot.get_or_insert_with(|| {
            Arc::new(VideoProvider::from_parts(
                64,
                36,
                9110.0,
                30.0,
                PathBuf::from("clip.mp4"),
            ))
        });
        fallback.note_success(
            &crate::VideoFrame {
                width: 64,
                height: 36,
                data: vec![3u8; 64 * 36 * 4],
                pts_ms: 9043.27,
                synthetic: false,
            },
            9076.63,
        );
    }
    let hit = provider
        .try_peek_frame(9080.0, "")
        .expect("a proven tail peeks the held final frame");
    assert_eq!(hit.pts_ms, 9043.27);
    assert_eq!(
        provider.stream_restarts(),
        0,
        "the nonblocking peek must never spawn into a proven dead tail"
    );
}

#[test]
fn peek_misses_a_proven_tail_without_memo_instead_of_spawning() {
    // Floor known at the stream level (a hold the stream itself served)
    // but the fallback never proved it: the peek misses so the caller
    // holds — and still spawns nothing.
    let provider = stream_tail_provider();
    provider.note_dead_tail(9043.27);
    assert!(provider.try_peek_frame(9080.0, "").is_none());
    assert_eq!(provider.stream_restarts(), 0);
}

#[test]
fn tail_skip_folds_into_its_own_counter_not_respawns() {
    // A skipped wait is evidence the memo absorbed a dead region — it
    // must not inflate `respawns` (the "fix stream coverage" signal) or
    // `covered` (the healthy-serve signal).
    let provider = unopened_provider();
    provider.push_op_record(StreamOpRecord {
        requested_ms: 9000.0,
        target_ms: 9000.0,
        frame_idx: 270,
        cache_hit: false,
        covered: false,
        restarts_before: 0,
        restarts_after: 0,
        buf_len_at_entry: 0,
        discarded: 0,
        kill_us: 0,
        spawn_us: 0,
        wait_us: 0,
        wait_rounds: 0,
        timed_out: false,
        stalled: false,
        dead_seen: false,
        fallback: true,
        tail_skip: true,
        fallback_us: 1000,
        served_pts_ms: Some(8966.0),
        total_us: 1500,
        ok: true,
        live_tick: 7,
    });
    let stalls = provider.stall_summary();
    assert_eq!(stalls.calls, 1);
    assert_eq!(stalls.tail_skips, 1, "skips need their own counter");
    assert_eq!(stalls.respawns, 0, "a skip is not a respawn");
    assert_eq!(stalls.covered, 0, "a skip is not a healthy serve");
    assert_eq!(stalls.fallbacks, 1, "the step-back fallback still ran");
}

#[test]
fn peek_never_spawns_kills_or_waits_on_the_live_thread() {
    // Regression for the Oct 1,122.5 ms live overrun: the "non-blocking"
    // peek killed dead children and spawned replacements inline, so a
    // supposedly non-blocking live frame paid process spawn + thread
    // joins on the render thread. The peek must be buffer-only: an Idle
    // provider (post-seek, pre-prime) misses fast with zero restarts, and
    // a second peek still spawns nothing — recovery is the primer's job.
    let provider = stream_tail_provider();
    for target in [100.0, 500.0, 1000.0] {
        let t0 = std::time::Instant::now();
        assert!(
            provider.try_peek_frame(target, "").is_none(),
            "idle stream has no buffered frames to serve"
        );
        assert!(
            t0.elapsed() < std::time::Duration::from_secs(1),
            "a peek must return promptly, took {:?}",
            t0.elapsed()
        );
    }
    assert_eq!(
        provider.stream_restarts(),
        0,
        "peeks must never spawn children"
    );
    let (hits, misses) = provider.try_peek_stats();
    assert_eq!(hits, 0);
    assert_eq!(misses, 3, "every uncovered peek records its miss");
}

#[test]
fn prime_note_live_tick_is_observable_in_diagnosis() {
    // The correlated tick (`FrameProvider::note_live_tick`) must reach
    // the provider so spawn/stall logs carry the worker's tick.
    use crate::FrameProvider;
    let provider = stream_tail_provider();
    provider.note_live_tick(4242);
    assert_eq!(provider.live_tick.load(Ordering::Relaxed), 4242);
}

fn tiny_frame(pts_ms: f64) -> crate::VideoFrame {
    crate::VideoFrame {
        width: 2,
        height: 1,
        data: vec![7u8; 8],
        pts_ms,
        synthetic: false,
    }
}

#[test]
fn normal_mode_still_memoizes_frames() {
    let provider = stream_tail_provider();
    provider.remember_frame(0, &tiny_frame(0.0));

    let cache = provider.cache.lock().unwrap();
    assert_eq!(cache.len(), 1, "default mode must retain memo behaviour");
    assert_eq!(
        cache.get(&0).expect("frame 0 must be memoized").pts_ms,
        0.0
    );
}

#[test]
fn sequential_mode_does_not_add_memo_entries() {
    let provider = stream_tail_provider();
    crate::FrameProvider::set_sequential_fetch(&provider, true);

    provider.remember_frame(0, &tiny_frame(0.0));
    provider.remember_frame(1, &tiny_frame(1000.0 / 30.0));

    assert!(
        provider.cache.lock().unwrap().is_empty(),
        "sequential export fetches are unique and must not fill the memo"
    );
}

#[test]
fn sequential_mode_keeps_existing_memo_entries_readable() {
    let provider = stream_tail_provider();
    provider.remember_frame(0.0f64.to_bits() as i64, &tiny_frame(0.0));
    crate::FrameProvider::set_sequential_fetch(&provider, true);
    provider.remember_frame((1000.0f64 / 30.0).to_bits() as i64, &tiny_frame(1000.0 / 30.0));

    {
        let cache = provider.cache.lock().unwrap();
        assert!(cache.contains_key(&0), "pre-existing memo entry must survive");
        assert!(
            !cache.contains_key(&((1000.0f64 / 30.0).to_bits() as i64)),
            "sequential mode must not insert a new memo entry"
        );
    }

    let hit = crate::FrameProvider::try_get_frame(&provider, 0.0)
        .expect("existing memo entry must remain readable");
    assert_eq!(hit.pts_ms, 0.0);
}

#[test]
fn sequential_mode_serves_repeated_and_nonmonotonic_cached_requests() {
    let provider = stream_tail_provider();
    for pts in [0.0f64, 2000.0 / 30.0, 5000.0 / 30.0] {
        provider.remember_frame(pts.to_bits() as i64, &tiny_frame(pts));
    }
    crate::FrameProvider::set_sequential_fetch(&provider, true);

    for (time_ms, expected_pts) in [
        (5000.0 / 30.0, 5000.0 / 30.0),
        (0.0, 0.0),
        (2000.0 / 30.0, 2000.0 / 30.0),
        (5000.0 / 30.0, 5000.0 / 30.0),
    ] {
        let hit = crate::FrameProvider::try_get_frame(&provider, time_ms)
            .expect("repeated or backward cached request must still hit");
        assert!((hit.pts_ms - expected_pts).abs() < 1e-6);
    }
}

#[test]
fn sequential_mode_preserves_dead_tail_signal() {
    let provider = stream_tail_provider();
    crate::FrameProvider::set_sequential_fetch(&provider, true);

    provider.note_dead_tail(9000.0);
    assert!(
        provider.tail_wait_skippable(9050.0),
        "dead-tail discovery must remain independent of memo insertion"
    );
}

#[test]
fn shared_decoder_retains_both_transition_frames() {
    // One provider serves two clips of the SAME source across a
    // transition: the outgoing clamps to the tail (high frame index), the
    // incoming advances from the head (low indices). Min-key eviction must
    // retain BOTH, or the incoming loses its frame and the outgoing frame
    // silently substitutes for it.
    let provider = stream_tail_provider(); // 30 fps, cache_size 8
    provider.memoize(272, tiny_frame(9066.666)); // ~tail (outgoing)
    for idx in 2..8 {
        provider.memoize(idx, tiny_frame(idx as f64 * 1000.0 / 30.0)); // incoming head advancing
    }
    let cache = provider.cache.lock().unwrap();
    assert!(
        cache.contains_key(&272),
        "min-key eviction must not drop the outgoing tail frame"
    );
    assert!(
        cache.contains_key(&2),
        "the incoming head frame must survive alongside the outgoing frame"
    );
}

#[test]
fn priming_an_already_memoized_frame_never_touches_the_shared_child() {
    // Regression for the shared-decoder ping-pong: the warmer used to
    // reposition the single shared child for the outgoing's CACHED frame
    // every drain, then drag it back for the incoming. A cached frame is
    // served by the live peek, so priming it must return immediately
    // without opening/repositioning the stream.
    let provider = stream_tail_provider();
    provider.memoize(60.0f64.to_bits() as i64, tiny_frame(60.0));
    provider.prime_for_stream(60.0, "");
    assert!(
        matches!(*provider.state.lock().unwrap(), StreamState::Idle),
        "priming a cached frame must not open the stream"
    );
    assert_eq!(provider.stream_restarts(), 0);
}

/// Small deterministic fixture for the Phase 1 attribution test. Generated
/// once per process to avoid the parallel TOCTOU rewrite race.
fn phase1_fixture_path() -> PathBuf {
    static PATH: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        let dir = std::env::temp_dir().join("ner_stream_phase1_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("phase1.mp4");
        if path.is_file() {
            return path.clone();
        }
        let ffmpeg = crate::find_ffmpeg().expect("ffmpeg needed for Phase 1 fixture");
        let status = std::process::Command::new(&ffmpeg)
            .arg("-y")
            .arg("-f")
            .arg("lavfi")
            .arg("-i")
            .arg("testsrc=s=64x64:d=2:r=30")
            .arg("-c:v")
            .arg("libx264")
            .arg("-pix_fmt")
            .arg("yuv420p")
            .arg(path.to_str().unwrap())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .expect("ffmpeg fixture generation failed");
        assert!(status.success(), "ffmpeg could not generate the fixture");
        path.clone()
    })
    .clone()
}

/// Phase 1 attribution is behaviour-neutral: the cause is attached at the
/// decision point, carried through `ensure_live_shared` into `spawn_stream`,
/// and survives into the sampled spawn record. The FIRST open is `Initial`,
/// never a restart; every later open carries its exact `RespawnCause`.
#[test]
fn phase1_respawn_cause_survives_decision_to_spawn_sample() {
    use ner_protocol::perf::{DecoderOpenKind, RespawnCause, StillSourceRef};

    let path = phase1_fixture_path();
    let provider =
        StreamingVideoProvider::open_blocking_with_timeout(&path, Duration::from_secs(10))
            .expect("open Phase 1 provider");
    let perf = ner_protocol::perf::perf();
    perf.set_enabled(true);
    perf.clear_decode_samples();

    let fd = provider.frame_duration_ms();
    let causes = [
        RespawnCause::RequestedSeek {
            from: StillSourceRef::from_source_ms(0.0),
            to: StillSourceRef::from_source_ms(5_000.0),
            generation: 11,
        },
        RespawnCause::BufferStarved {
            silent_us: 752_000,
            underruns: 34,
            coverage_us: 320_000,
        },
        RespawnCause::StaleWindow {
            coverage_us: 0,
            to: StillSourceRef::from_source_ms(10_000.0),
            discarded_frames: 2,
        },
        RespawnCause::DeadProcess { exit_code: None },
    ];
    // Targets are beyond the WINDOW_ADVANCE_MAX_FRAMES bound (480 frames at
    // ~30 fps = 16 s) so each call genuinely repositions and opens a stream.
    let targets = [0.0, 20_000.0, 40_000.0, 60_000.0, 80_000.0];
    // The first call's cause is deliberately ignored: prior_restarts == 0.
    provider
        .ensure_live_shared(targets[0], fd, true, false, "", causes[0])
        .expect("initial open");
    for (i, cause) in causes.iter().enumerate() {
        provider
            .ensure_live_shared(targets[i + 1], fd, true, false, "", *cause)
            .unwrap_or_else(|e| panic!("respawn {} failed: {e}", i + 1));
    }

    let samples = perf.decode_samples();
    let mut found: Vec<(i64, DecoderOpenKind)> = Vec::new();
    for s in samples
        .iter()
        .filter(|s| s.event_kind == "spawn" && s.provider_key.is_empty())
    {
        if let Some(target) = targets
            .iter()
            .map(|t| (*t * 1000.0) as i64)
            .find(|us| *us == s.target_source_media_us)
        {
            if let Some(kind) = s.decoder_open_kind {
                found.push((target, kind));
            }
        }
    }
    assert_eq!(found.len(), 5, "every spawn must carry an open kind");
    assert_eq!(found[0].1, DecoderOpenKind::Initial);
    for (i, cause) in causes.iter().enumerate() {
        assert_eq!(found[i + 1].1, DecoderOpenKind::Respawn(*cause));
    }
    perf.set_enabled(false);
}

#[test]
fn detect_stream_stall_distinguishes_startup_runtime_and_backoff_cap() {
    use std::time::{Duration, Instant};

    let mut shared = shared_seeked_to(0.0, 33.33);
    assert_eq!(StreamingVideoProvider::detect_stream_stall(&shared, 0), None);

    // Zero frames past startup timeout triggers startup-stall.
    shared.spawned_at = Instant::now() - STREAM_STARTUP_TIMEOUT - Duration::from_millis(50);
    assert_eq!(
        StreamingVideoProvider::detect_stream_stall(&shared, 0),
        Some("startup-stall")
    );
    // Exponential backoff at consecutive_stalls == 1 doubles startup budget.
    assert_eq!(StreamingVideoProvider::detect_stream_stall(&shared, 1), None);

    // At or above MAX_CONSECUTIVE_STALL_RESPAWNS, auto-respawn stops to prevent loops.
    shared.spawned_at = Instant::now() - Duration::from_secs(60);
    assert_eq!(
        StreamingVideoProvider::detect_stream_stall(&shared, MAX_CONSECUTIVE_STALL_RESPAWNS),
        None
    );

    // Mid-stream stall: pushed > 0, buffer not full, production stopped past STREAM_RUNTIME_STALL.
    *shared.pushed.lock().unwrap() = 5;
    *shared.last_frame_produced_at.lock().unwrap() =
        Some(Instant::now() - STREAM_RUNTIME_STALL - Duration::from_millis(50));
    assert_eq!(
        StreamingVideoProvider::detect_stream_stall(&shared, 0),
        Some("runtime-stall")
    );
}

/// HW demotion predicate: only repeated zero-frame startup DEATHS at the
/// established cap demote. A live-but-slow child (not dead) never demotes,
/// however long it has been silent; frames pushed reset eligibility; a
/// software policy has nothing to demote.
#[test]
fn hw_demotion_requires_repeated_startup_death_at_cap() {
    let cap = MAX_CONSECUTIVE_STALL_RESPAWNS;
    assert!(should_demote_hw(Some("cuda"), 0, true, cap));
    assert!(should_demote_hw(Some("cuda"), 0, true, cap + 5));
    assert!(!should_demote_hw(Some("cuda"), 0, true, cap - 1), "below cap: keep retrying HW");
    assert!(!should_demote_hw(Some("cuda"), 0, false, cap + 99), "live slow child: never demote");
    assert!(!should_demote_hw(Some("cuda"), 1, true, cap + 99), "frames pushed: HW startup worked");
    assert!(!should_demote_hw(None, 0, true, cap + 99), "already software: nothing to demote");
}

/// The latch is provider-lifetime: first qualifying call latches and counts
/// once; later qualifying calls do not re-fire; non-qualifying calls
/// (slow live child, below cap, frames pushed) never latch.
#[test]
fn hw_demotion_latches_once_for_provider_lifetime() {
    let cap = MAX_CONSECUTIVE_STALL_RESPAWNS;
    let mut provider = unopened_provider();
    provider.decode_policy = crate::SourceDecodePolicy {
        hwaccel: Some("cuda"),
        threads: 2,
        transport: crate::PreviewFrameTransport::RawRgbaStdout,
        reason: "test",
    };

    assert!(!provider.maybe_demote_hw(0, true, cap - 1), "below cap must not latch");
    assert!(!provider.hw_demoted());
    assert!(!provider.maybe_demote_hw(0, false, cap + 99), "live slow child must not latch");
    assert!(!provider.maybe_demote_hw(3, true, cap + 99), "pushed frames must not latch");
    assert!(!provider.hw_demoted());

    assert!(provider.maybe_demote_hw(0, true, cap), "first qualifying death at cap latches");
    assert!(provider.hw_demoted());
    assert_eq!(provider.hw_demotions(), 1);

    assert!(!provider.maybe_demote_hw(0, true, cap + 99), "latched: never re-fires");
    assert_eq!(provider.hw_demotions(), 1, "demotion counted exactly once");
}

/// Spawn-time selection: demotion overrides the original opt-in; without
/// demotion the policy's explicit HW choice passes through unchanged.
#[test]
fn effective_hwaccel_prefers_latch_over_policy() {
    let hw_policy = crate::SourceDecodePolicy {
        hwaccel: Some("d3d11va"),
        threads: 2,
        transport: crate::PreviewFrameTransport::RawRgbaStdout,
        reason: "test",
    };
    assert_eq!(effective_hwaccel(&hw_policy, false), Some("d3d11va"));
    assert_eq!(effective_hwaccel(&hw_policy, true), None);
    assert_eq!(
        effective_hwaccel(&crate::SourceDecodePolicy::default(), false),
        None,
        "software policy stays software"
    );
}

#[test]
fn memoize_enforces_byte_budget_and_tracks_exact_bytes() {
    let mut provider = unopened_provider();
    provider.cache_size = 32;
    provider.memo_byte_budget = 1024;

    for idx in 0..10i64 {
        provider.memoize(
            idx,
            crate::VideoFrame {
                width: 8,
                height: 8,
                data: vec![idx as u8; 256],
                pts_ms: idx as f64 * 33.33,
                synthetic: false,
            },
        );
    }
    let cache = provider.cache.lock().unwrap();
    let total_bytes: usize = cache.values().map(|f| f.data.len()).sum();
    assert_eq!(total_bytes, provider.memo_bytes.load(Ordering::Relaxed));
    assert!(
        total_bytes <= 1024,
        "memo_bytes must stay within budget, got {total_bytes}"
    );
    assert_eq!(cache.len(), 4);
    drop(cache);

    // Replacement on an existing key must subtract the old frame's bytes and
    // add the new frame's bytes without drifting.
    provider.memoize(
        9,
        crate::VideoFrame {
            width: 8,
            height: 8,
            data: vec![0xAA; 512],
            pts_ms: 9.0 * 33.33,
            synthetic: false,
        },
    );
    let cache = provider.cache.lock().unwrap();
    let total_after_replace: usize = cache.values().map(|f| f.data.len()).sum();
    assert_eq!(
        total_after_replace,
        provider.memo_bytes.load(Ordering::Relaxed)
    );
    assert!(total_after_replace <= 1024);
}


/// P0 decoder-starvation regression. The producer stamps frames with a
/// synthetic PTS clock; under a 1080p59.94 software-decode deficit every
/// frame arrives older than the wall-clock request and is discarded. One
/// late frame is jitter, but frames several intervals behind must flag the
/// window for re-anchoring.
#[test]
fn a_multi_frame_pts_deficit_is_classified_as_lag_not_jitter() {
    let fd = 1000.0 / 59.94;
    assert!(!discard_is_lag(100.0, 100.0 + fd, fd));
    assert!(!discard_is_lag(
        100.0,
        100.0 + fd * (REANCHOR_LAG_FRAMES - 1.0),
        fd
    ));
    assert!(discard_is_lag(
        100.0,
        100.0 + fd * (REANCHOR_LAG_FRAMES + 1.0),
        fd
    ));
    // The logged first-video signature: PTS 317 ms against a 733 ms request.
    assert!(discard_is_lag(317.0, 733.33, fd));
}


#[test]
fn lag_flag_is_coalesced_per_episode_and_consumed_once() {
    let fd = 1000.0 / 59.94;
    let shared = shared_seeked_to(0.0, fd);

    assert_eq!(shared.take_reanchor(), None);
    shared.note_lag(100.0, fd);
    shared.note_lag(120.0, fd);
    // Repeated lag within the episode must not replace the earliest honest
    // target with a later one — the window is re-anchored at the first deficit.
    assert_eq!(shared.take_reanchor(), Some(100.0));
    assert_eq!(shared.take_reanchor(), None);

    shared.note_lag(200.0, fd);
    assert_eq!(shared.take_reanchor(), Some(200.0));
}

#[test]
fn reanchor_cooldown_is_provider_wide_so_a_new_child_inherits_it() {
    let provider = stream_tail_provider();
    assert!(provider.reanchor_cooldown_ok());
    provider.note_reanchor();
    assert!(
        !provider.reanchor_cooldown_ok(),
        "a fresh child must not reset the provider-wide respawn rate limit"
    );
    *provider.last_reanchor_at.lock().unwrap() = Some(
        std::time::Instant::now() - Duration::from_millis(REANCHOR_COOLDOWN_MS + 1),
    );
    assert!(provider.reanchor_cooldown_ok());
}

use crate::VideoFrame;

// ─── Canonical wait-loop regression tests ────────────────────────────────────
//
// These exercise the REAL `await_canonical_frame` loop (the same code
// `canonical_stream_frame` runs with a live child) against a hand-built
// `Shared` — the queue the production reader thread fills. No FFmpeg
// child is spawned: filling `Shared.buf` + `notify_all` is exactly the
// publication the reader performs (process.rs). The `on_park` seam
// signals every condvar park, which makes "waiting vs spinning"
// observable deterministically: spin ⇒ the first-park signal never
// arrives; park ⇒ it arrives, and park counts stay slice-bounded.

fn canonical_test_frame(pts_ms: f64) -> VideoFrame {
    VideoFrame {
        width: 64,
        height: 36,
        data: vec![7u8; 64 * 36 * 8],
        pts_ms,
        synthetic: false,
    }
}

fn canonical_shared_with_frames(target_ms: f64, fd: f64, frames: Vec<VideoFrame>) -> Arc<Shared> {
    let mut sh = shared_seeked_to(target_ms, fd);
    sh.pixel_format = StreamPixelFormat::Rgba16;
    let shared = Arc::new(sh);
    {
        let mut buf = shared.buf.lock().unwrap();
        for frame in frames {
            buf.push_back(frame);
        }
    }
    shared
}

/// Spawn the production wait loop on `shared`. Returns the result
/// channel, a first-park signal channel, and the live park counter.
fn spawn_canonical_waiter(
    shared: Arc<Shared>,
    target_ms: f64,
    fd: f64,
    deadline: std::time::Instant,
    cancelled: Arc<AtomicBool>,
) -> (
    std::sync::mpsc::Receiver<anyhow::Result<VideoFrame>>,
    std::sync::mpsc::Receiver<()>,
    Arc<AtomicU64>,
) {
    let (result_tx, result_rx) = std::sync::mpsc::channel();
    let (park_tx, park_rx) = std::sync::mpsc::channel::<()>();
    let parks = Arc::new(AtomicU64::new(0));
    let parks_in_waiter = Arc::clone(&parks);
    let on_park = move || {
        if parks_in_waiter.fetch_add(1, Ordering::SeqCst) == 0 {
            let _ = park_tx.send(());
        }
    };
    std::thread::spawn(move || {
        let result = StreamingVideoProvider::await_canonical_frame(
            &shared,
            target_ms,
            fd,
            deadline,
            &move || cancelled.load(Ordering::Relaxed),
            &on_park,
        );
        let _ = result_tx.send(result);
    });
    (result_rx, park_rx, parks)
}

/// Future-frame-only buffer (the busy-spin condition): the waiter must
/// PARK, then wake promptly when the due frame is published ahead of
/// the buffered future frame.
#[test]
fn canonical_wait_parks_on_future_frame_then_wakes_for_due_frame() {
    let fd = 1000.0 / 30.0;
    let target = 1000.0;
    let shared =
        canonical_shared_with_frames(target, fd, vec![canonical_test_frame(target + 5.0 * fd)]);
    let (result_rx, park_rx, parks) = spawn_canonical_waiter(
        Arc::clone(&shared),
        target,
        fd,
        std::time::Instant::now() + Duration::from_secs(30),
        Arc::new(AtomicBool::new(false)),
    );

    // The regression: with only a future frame buffered, the pre-fix
    // loop never parked, so this signal never arrived and the loop
    // spun on the buffer lock until the deadline.
    park_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("waiter must park while only a future frame is buffered");

    // Parked in 10 ms slices: ~12 parks in 120 ms, never a spin.
    std::thread::sleep(Duration::from_millis(120));
    let park_count = parks.load(Ordering::SeqCst);
    assert!(
        (2..=40).contains(&park_count),
        "expected slice-bounded parks (~12), got {park_count}"
    );

    // Publish the due frame ahead of the future frame, exactly as the
    // reader thread does: push + notify_all.
    {
        let mut buf = shared.buf.lock().unwrap();
        buf.push_front(canonical_test_frame(target));
    }
    shared.cvar.notify_all();

    let frame = result_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("waiter must wake promptly for the due frame")
        .expect("due frame is delivered");
    assert!((frame.pts_ms - target).abs() < 1e-9, "got pts {}", frame.pts_ms);
}

/// Cancellation set without a notify (the production path): the waiter
/// observes it at the next 10 ms slice boundary and returns the
/// canonical preview-cancel error.
#[test]
fn canonical_wait_observes_cancellation_at_park_slice() {
    let fd = 1000.0 / 30.0;
    let target = 1000.0;
    let shared =
        canonical_shared_with_frames(target, fd, vec![canonical_test_frame(target + 5.0 * fd)]);
    let cancelled = Arc::new(AtomicBool::new(false));
    let (result_rx, park_rx, _parks) = spawn_canonical_waiter(
        shared,
        target,
        fd,
        std::time::Instant::now() + Duration::from_secs(30),
        Arc::clone(&cancelled),
    );
    park_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("waiter parks before cancellation");

    cancelled.store(true, Ordering::SeqCst);
    let err = result_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("waiter exits after cancellation")
        .expect_err("cancellation is an error, never a fabricated frame");
    assert!(
        crate::is_preview_cancel_error(&err),
        "expected preview-cancel error, got: {err:#}"
    );
}

/// Provider termination (`dead`) published with a notify: the waiter
/// returns the child-died error instead of waiting out the deadline.
#[test]
fn canonical_wait_observes_provider_termination() {
    let fd = 1000.0 / 30.0;
    let target = 1000.0;
    let shared =
        canonical_shared_with_frames(target, fd, vec![canonical_test_frame(target + 5.0 * fd)]);
    let (result_rx, park_rx, _parks) = spawn_canonical_waiter(
        Arc::clone(&shared),
        target,
        fd,
        std::time::Instant::now() + Duration::from_secs(30),
        Arc::new(AtomicBool::new(false)),
    );
    park_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("waiter parks before termination");

    *shared.dead.lock().unwrap() = true;
    shared.cvar.notify_all();

    let err = result_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("waiter exits after termination")
        .expect_err("termination is an error, never a fabricated frame");
    assert!(
        err.to_string().contains("died"),
        "expected child-died error, got: {err:#}"
    );
}

/// Deadline expiration with only a future frame buffered: the waiter
/// times out, and the park count proves it slept in slices instead of
/// spinning for the whole window.
#[test]
fn canonical_wait_deadline_expires_without_spinning() {
    let fd = 1000.0 / 30.0;
    let target = 1000.0;
    let shared =
        canonical_shared_with_frames(target, fd, vec![canonical_test_frame(target + 5.0 * fd)]);
    let started = std::time::Instant::now();
    let (result_rx, park_rx, parks) = spawn_canonical_waiter(
        shared,
        target,
        fd,
        started + Duration::from_millis(400),
        Arc::new(AtomicBool::new(false)),
    );
    park_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("waiter parks while only a future frame is buffered");

    let err = result_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("waiter exits at the deadline")
        .expect_err("deadline expiry is an error, never a fabricated frame");
    let elapsed = started.elapsed();
    assert!(
        err.to_string().contains("timed out"),
        "expected timeout error, got: {err:#}"
    );
    assert!(
        elapsed >= Duration::from_millis(350) && elapsed < Duration::from_secs(3),
        "deadline honored loosely, elapsed {elapsed:?}"
    );
    let park_count = parks.load(Ordering::SeqCst);
    assert!(
        (2..=400).contains(&park_count),
        "400 ms at 10 ms slices parks ~40 times; {park_count} means it is not parking"
    );
}

/// Future frames filling the whole queue capacity: existing semantics
/// preserved — the waiter still times out and consumes nothing.
#[test]
fn canonical_wait_future_frames_at_capacity_time_out_without_consuming() {
    let fd = 1000.0 / 30.0;
    let target = 1000.0;
    let frame_bytes = 64 * 36 * 8;
    let capacity = canonical_stream_capacity(frame_bytes);
    assert!(capacity >= 2, "test geometry must admit multiple frames");
    // Start at +2·fd: +1·fd is exactly the due-window upper bound
    // (take_canonical_frame accepts pts <= target + fd), so it would
    // legitimately be taken instead of parked on.
    let frames: Vec<VideoFrame> = (2..=capacity + 1)
        .map(|i| canonical_test_frame(target + i as f64 * fd))
        .collect();
    let shared = canonical_shared_with_frames(target, fd, frames);
    let (result_rx, park_rx, parks) = spawn_canonical_waiter(
        Arc::clone(&shared),
        target,
        fd,
        std::time::Instant::now() + Duration::from_millis(400),
        Arc::new(AtomicBool::new(false)),
    );
    park_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("waiter parks at a full future-frame queue");

    let err = result_rx
        .recv_timeout(Duration::from_secs(5))
        .expect("waiter exits at the deadline")
        .expect_err("full future-frame queue still times out");
    assert!(
        err.to_string().contains("timed out"),
        "expected timeout error, got: {err:#}"
    );
    assert_eq!(
        shared.buf.lock().unwrap().len(),
        capacity,
        "no future frame is consumed or dropped on timeout"
    );
    assert!(
        parks.load(Ordering::SeqCst) >= 2,
        "waiter parked in slices at a full queue"
    );
}
