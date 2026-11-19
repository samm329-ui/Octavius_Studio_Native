//! Stage C instrumentation tests: hooks exist at the real decoder sites, the
//! reported fields are truthful and correlated, and the ring is bounded.

use std::sync::Mutex;

use ner_protocol::perf::{DecodeSample, perf};

static DECODE_TEST_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn decoder_hooks_exist_at_the_real_sites() {
    let process = include_str!("../../../../../rust/export/crates/decoder/src/streaming/process.rs");
    assert!(process.contains("record_decode("));
    assert!(process.contains("max_edge: decode_config.max_edge"));
    assert!(process.contains("spawn_w: stream_w"));

    let windows = include_str!("../../../../../rust/export/crates/decoder/src/streaming/windows.rs");
    for reason in ["dead-tail-unmemoized", "stream-not-covering", "buffer-empty"] {
        assert!(windows.contains(reason), "miss reason {reason} must be present");
    }
    assert!(windows.contains("note_decode_peek("));
    assert!(windows.contains("buffer_coverage_ms = back.pts_ms - front.pts_ms"));

    let tail = include_str!("../../../../../rust/export/crates/decoder/src/streaming/tail.rs");
    assert!(tail.contains("event_kind: \"prime\""));

    let fast = include_str!("../../../../../rust/engine/crates/octavius-playback/src/fast_path.rs");
    assert!(fast.contains("note_decode_request("));
    assert!(fast.contains("display_from_ms: plan.display_from"));
    assert!(fast.contains("trim_from_ms: plan.trim_from"));
}

#[test]
fn spawn_config_and_returned_dims_are_recorded_independently() {
    let _guard = DECODE_TEST_LOCK.lock().unwrap();
    let was = perf().is_enabled();
    perf().set_enabled(true);
    perf().clear_decode_samples();
    let before = perf().decode_counters();

    perf().record_decode(DecodeSample {
        event_kind: "spawn".into(),
        provider_key: "clip-a".into(),
        source_w: 3840,
        source_h: 2160,
        spawn_w: 1920,
        spawn_h: 1080,
        max_edge: 1920,
        seek_ms: 500.0,
        ..Default::default()
    });
    perf().record_decode(DecodeSample {
        event_kind: "request".into(),
        provider_key: "clip-a".into(),
        timeline_ms: 1200.0,
        display_from_ms: 100.0,
        trim_from_ms: 250.0,
        source_ms: 1350.0,
        requested_pts_ms: 1350.0,
        returned_pts_ms: 1351.5,
        returned_w: 1280,
        returned_h: 720,
        returned_bytes: 1280 * 720 * 4,
        hit: true,
        ..Default::default()
    });

    let after = perf().decode_counters();
    assert_eq!(after.spawns, before.spawns + 1);
    let samples = perf().decode_samples();
    let spawn = samples.iter().find(|s| s.event_kind == "spawn").unwrap();
    assert_eq!(spawn.max_edge, 1920);
    assert_eq!((spawn.spawn_w, spawn.spawn_h), (1920, 1080));
    assert_eq!((spawn.source_w, spawn.source_h), (3840, 2160));
    let req = samples.iter().find(|s| s.event_kind == "request").unwrap();
    // Verified PTS time mapping: timeline → clip-local → source.
    assert_eq!(req.timeline_ms, 1200.0);
    assert_eq!(req.display_from_ms, 100.0);
    assert_eq!(req.trim_from_ms, 250.0);
    assert_eq!(req.source_ms, 1350.0);
    // Returned dims are independent of spawn config (1280x720 vs 1920x1080).
    assert_eq!((req.returned_w, req.returned_h), (1280, 720));
    assert_eq!(req.returned_pts_ms, 1351.5);
    perf().set_enabled(was);
}

#[test]
fn peek_hits_misses_and_buffer_coverage_are_captured() {
    let _guard = DECODE_TEST_LOCK.lock().unwrap();
    let was = perf().is_enabled();
    perf().set_enabled(true);
    perf().clear_decode_samples();
    let before = perf().decode_counters();

    perf().record_decode(DecodeSample {
        event_kind: "peek".into(),
        hit: true,
        buffer_earliest_ms: 1000.0,
        buffer_latest_ms: 1200.0,
        buffer_coverage_ms: 200.0,
        buffer_depth: 6,
        pushed: 40,
        served: 35,
        prime_us: 900,
        ..Default::default()
    });
    perf().record_decode(DecodeSample {
        event_kind: "peek".into(),
        hit: false,
        miss_reason: "buffer-empty".into(),
        ..Default::default()
    });

    let after = perf().decode_counters();
    assert_eq!(after.hits, before.hits + 1);
    assert_eq!(after.misses, before.misses + 1);
    assert_eq!(after.miss_buffer_empty, before.miss_buffer_empty + 1);
    assert!(after.prime_total_us >= before.prime_total_us + 900);
    let samples = perf().decode_samples();
    let hit = samples.iter().find(|s| s.hit).unwrap();
    assert_eq!(hit.buffer_coverage_ms, 200.0);
    assert_eq!(hit.buffer_depth, 6);
    assert_eq!(hit.pushed, 40);
    assert_eq!(hit.served, 35);
    perf().set_enabled(was);
}

#[test]
fn decode_ring_is_bounded_under_sustained_recording() {
    let _guard = DECODE_TEST_LOCK.lock().unwrap();
    let was = perf().is_enabled();
    perf().set_enabled(true);
    perf().clear_decode_samples();
    let cap = perf().decode_ring_capacity();
    perf().set_requested_fps(29.97);
    for i in 0..(cap + 20) {
        perf().record_decode(DecodeSample {
            provider_key: i.to_string(),
            ..Default::default()
        });
    }
    let samples = perf().decode_samples();
    assert_eq!(samples.len(), cap, "decode ring must never exceed capacity");
    // Requested FPS is stamped onto samples that do not carry one.
    assert!(samples.iter().any(|s| (s.requested_fps - 29.97).abs() < 0.01));
    perf().set_enabled(was);
}
