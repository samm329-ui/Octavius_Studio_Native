use super::*;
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
        path: PathBuf::new(),
        cache: Mutex::new(HashMap::new()),
        cache_size: 0,
        decode_config: Mutex::new(crate::PreviewDecodeConfig::default()),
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
    }
}

/// A live child that was seeked to `seek_ms`, with nothing read yet.
fn shared_seeked_to(seek_ms: f64, frame_duration_ms: f64) -> Shared {
    Shared {
        buf: Mutex::new(VecDeque::new()),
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
        path: PathBuf::from("clip.mp4"),
        cache: Mutex::new(HashMap::new()),
        cache_size: 8,
        decode_config: Mutex::new(crate::PreviewDecodeConfig::default()),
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
    }
}

#[test]
fn peek_serves_a_proven_tail_without_spawning() {
    let provider = stream_tail_provider();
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
    // frame_index(60.0) = round(60 * 30 / 1000) = round(1.8) = 2.
    provider.memoize(2, tiny_frame(60.0));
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
    // Targets are far apart so `shared_covers` cannot claim the old window
    // covers them (forward cap 90 frames ~3 s): every call opens a new stream.
    let targets = [0.0, 5_000.0, 10_000.0, 15_000.0, 20_000.0];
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
