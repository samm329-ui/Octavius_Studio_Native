use super::*;

/// Provider whose frames are colored by whole-second bucket: second k →
/// (40·(k+1) mod 256, 80, 120). Lets tests assert WHICH source frame the
/// temporal pipeline fetched (posterize quantization, echo offsets).
struct SteppedTimeProvider {
    frames: HashMap<i64, ner_decoder::VideoFrame>,
    decode_log: std::sync::Mutex<Vec<i64>>,
}
impl SteppedTimeProvider {
    fn new(seconds: i64) -> Self {
        let mut frames = HashMap::new();
        for k in 0..=seconds {
            let mut data = vec![0u8; 4 * 4 * 4];
            let c = [((40 * (k + 1)) % 256) as u8, 80u8, 120u8, 255u8];
            for px in data.chunks_exact_mut(4) {
                px.copy_from_slice(&c);
            }
            frames.insert(
                k,
                ner_decoder::VideoFrame {
                    width: 4,
                    height: 4,
                    data,
                    pts_ms: k as f64 * 1000.0,
                    synthetic: false,
                },
            );
        }
        Self {
            frames,
            decode_log: std::sync::Mutex::new(Vec::new()),
        }
    }
    fn decode_count(&self, t_s: i64) -> usize {
        self.decode_log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|&&k| k == t_s)
            .count()
    }
}
impl FrameProvider for SteppedTimeProvider {
    fn dimensions(&self) -> (u32, u32) {
        (4, 4)
    }
    fn duration_ms(&self) -> f64 {
        (self.frames.len() as f64) * 1000.0
    }
    fn get_frame(&self, time_ms: f64) -> Result<ner_decoder::VideoFrame> {
        let k = (time_ms / 1000.0).floor() as i64;
        self.decode_log
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(k);
        self.frames
            .get(&k)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("no frame for second {k}"))
    }
}

/// Media clip carrying the given effects, evaluated at local_time_ms.
fn temporal_media_clip(
    src: &str,
    local_time_ms: f64,
    effects: Vec<EvaluatedEffect>,
) -> EvaluatedClip {
    EvaluatedClip {
        clip_id: "temporal".to_string(),
        clip_type: ClipType::Video,
        visible: true,
        z_index: 0,
        transform: EvaluatedTransform {
            x: 0.0,
            y: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotate: 0.0,
            anchor_x: 0.5,
            anchor_y: 0.5,
            width: 4.0,
            height: 4.0,
            flip_x: false,
            flip_y: false,
        },
        compositing: EvaluatedCompositing {
            opacity: 1.0,
            blend_mode: BlendMode::Normal,
            blend_mode_param: None,
        },
        effects,
        crop: None,
        typography: None,
        media: Some(MediaRef {
            src: src.to_string(),
            provider_key: src.to_string(),
            local_time_ms,
            width: 4.0,
            height: 4.0,
            frame_blend: 0.0,
            time_interpolation: Default::default(),
            speed_changed: false,
            source_reversed: false,
            trim_from_ms: 0.0,
            trim_to_ms: 0.0,
        }),
        transition_opacity: 1.0,
        additive_blend: false,
        is_adjustment: false,
        is_colormatte: false,
        colormatte_color: None,
        shape: None,
        merged_clip_data: None,
        track_type: "video".to_string(),
        track_order: 0,
        masks: vec![],
        transition_kind: None,
        transition_params: HashMap::new(),
        transition_pair_clip_id: None,
        transition_progress: 0.0,
        transition_is_incoming: false,
    }
}

fn _media_frame_at(local_time_ms: f64) -> EvaluatedFrame {
    EvaluatedFrame {
        global_grading: Default::default(),
        clips: vec![temporal_media_clip(
            "test://stepped.mp4",
            local_time_ms,
            vec![],
        )],
        frame_index: 0,
        time_ms: local_time_ms,
        background_color: Some([0, 0, 0, 255]),
    }
}

#[test]
fn test_temporal_cache_dedupes_identical_seeks() {
    let provider = SteppedTimeProvider::new(10);
    let renderer = TimelineRenderer::new(4, 4);
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "test://stepped.mp4".to_string(),
        Arc::new(SteppedTimeProvider::new(10)) as Arc<dyn FrameProvider>,
    );
    drop(provider);
    // Same seek twice: the second must come from the cache, not decode.
    let f1 = renderer
        .temporal_frame(&providers, "test://stepped.mp4", 2500.0)
        .unwrap();
    let f2 = renderer
        .temporal_frame(&providers, "test://stepped.mp4", 2500.0)
        .unwrap();
    assert_eq!(f1.data, f2.data);
    let _ = f1;
    let _ = f2;
    // (Direct cache assertion: the provider inside Arc cannot be borrowed
    // mutably; a dedicated provider instance below logs its decodes.)
    let logging = Arc::new(LoggingProvider::default());
    let mut providers2: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers2.insert(
        "log://x.mp4".to_string(),
        logging.clone() as Arc<dyn FrameProvider>,
    );
    let _ = renderer
        .temporal_frame(&providers2, "log://x.mp4", 1000.0)
        .unwrap();
    let _ = renderer
        .temporal_frame(&providers2, "log://x.mp4", 1000.0)
        .unwrap();
    assert_eq!(
        logging.decodes(),
        1,
        "identical seek must hit the cache once"
    );
}
#[test]
fn transition_warm_peeks_both_sides_without_blocking_fetches() {
    // Both overlap sides must be positioned through the NON-BLOCKING
    // peek before the sequential blocking fetches run; unknown sources
    // and non-media clips are silent no-ops, and the warm itself must
    // never issue a blocking fetch.
    #[derive(Default)]
    struct PeekLogger {
        peeks: std::sync::Mutex<Vec<(String, f64)>>,
        fetches: std::sync::Mutex<usize>,
    }
    impl FrameProvider for PeekLogger {
        fn dimensions(&self) -> (u32, u32) {
            (4, 4)
        }
        fn get_frame(&self, _time_ms: f64) -> Result<ner_decoder::VideoFrame> {
            *self.fetches.lock().unwrap_or_else(|e| e.into_inner()) += 1;
            Ok(ner_decoder::VideoFrame {
                width: 4,
                height: 4,
                data: vec![0u8; 64],
                pts_ms: 0.0,
                synthetic: false,
            })
        }
        fn try_get_frame(&self, time_ms: f64) -> Option<ner_decoder::VideoFrame> {
            // The logger cannot know its own src; record the timestamp —
            // per-side identity is asserted via separate instances below.
            self.peeks
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(("side".to_string(), time_ms));
            None
        }
    }
    let outgoing_log = Arc::new(PeekLogger::default());
    let incoming_log = Arc::new(PeekLogger::default());
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "warm://outgoing.mp4".to_string(),
        outgoing_log.clone() as Arc<dyn FrameProvider>,
    );
    providers.insert(
        "warm://incoming.mp4".to_string(),
        incoming_log.clone() as Arc<dyn FrameProvider>,
    );
    let outgoing = temporal_media_clip("warm://outgoing.mp4", 9076.0, vec![]);
    let incoming = temporal_media_clip("warm://incoming.mp4", 100.0, vec![]);

    TimelineRenderer::warm_transition_side(&providers, &outgoing);
    TimelineRenderer::warm_transition_side(&providers, &incoming);
    // Unknown source and media-less clip: silent no-ops, never an error.
    TimelineRenderer::warm_transition_side(
        &providers,
        &temporal_media_clip("warm://missing.mp4", 0.0, vec![]),
    );
    let mut no_media = temporal_media_clip("warm://outgoing.mp4", 0.0, vec![]);
    no_media.media = None;
    TimelineRenderer::warm_transition_side(&providers, &no_media);

    let out_peeks = outgoing_log.peeks.lock().unwrap().clone();
    let in_peeks = incoming_log.peeks.lock().unwrap().clone();
    assert_eq!(
        out_peeks,
        vec![("side".to_string(), 9076.0)],
        "outgoing tail must be peek-positioned at its own timestamp"
    );
    assert_eq!(
        in_peeks,
        vec![("side".to_string(), 100.0)],
        "incoming head must be peek-positioned at its own timestamp"
    );
    assert_eq!(
        *outgoing_log.fetches.lock().unwrap(),
        0,
        "the warm must never issue a blocking fetch"
    );
    assert_eq!(*incoming_log.fetches.lock().unwrap(), 0);
}

#[derive(Default)]
struct LoggingProvider {
    decodes: std::sync::Mutex<usize>,
}
impl LoggingProvider {
    fn decodes(&self) -> usize {
        *self.decodes.lock().unwrap_or_else(|e| e.into_inner())
    }
}
impl FrameProvider for LoggingProvider {
    fn dimensions(&self) -> (u32, u32) {
        (4, 4)
    }
    fn get_frame(&self, _time_ms: f64) -> Result<ner_decoder::VideoFrame> {
        *self.decodes.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        let data = vec![255u8; 4 * 4 * 4];
        Ok(ner_decoder::VideoFrame {
            width: 4,
            height: 4,
            data,
            pts_ms: 0.0,
            synthetic: false,
        })
    }
}

fn temporal_effect(kind: &str) -> EvaluatedEffect {
    EvaluatedEffect {
        effect_id: format!("fx-{kind}"),
        kind: kind.to_string(),
        params: {
            let mut p = EffectParams::default();
            if kind == "echo" {
                p.echo_op_time = -2.0; // echo the previous second
                p.echo_op_count = 1.0;
                p.echo_op_start = 1.0;
                p.echo_op_decay = 1.0;
                p.echo_op_operator = 0.0; // Add
            }
            p
        },
        text: String::new(),
        order: 0,
        technology_family: TechnologyFamily::WebGl,
        pipeline_stage: PipelineStage::PreCrop,
        masks: Vec::new(),
    }
}

#[test]
fn test_posterize_time_replaces_frame_with_quantized_seek() {
    // Current source time 2500 ms sits inside second 2 (blue-ish 120).
    // Posterize at 1 fps quantizes 2.5 s → 2.0 s — same bucket here, so
    // instead seek 7500 ms inside second 7 (color 40·8=320 mod 256 = 64).
    // Use local_time 7500: quantized boundary at 1 fps keeps 7.0 s.
    let renderer = TimelineRenderer::new(4, 4);
    let provider = Arc::new(SteppedTimeProvider::new(10));
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "test://stepped.mp4".to_string(),
        provider.clone() as Arc<dyn FrameProvider>,
    );

    let mut fx = temporal_effect("posterize-time");
    fx.params.posterize_rate = 1.0; // 1 fps: hold each whole second
    fx.params.posterize_seek_delta_ms = 0.0; // t=7.5 → q=7.0? no: floor(7.5)/1=7 → delta −500
                                             // Emulate evaluation at clip-local 7.5 s:
    fx.params.posterize_seek_delta_ms = (7.0f64 - 7.5) * 1000.0;

    let clip = temporal_media_clip("test://stepped.mp4", 7500.0, vec![fx]);
    let frame = providers
        .get("test://stepped.mp4")
        .unwrap()
        .get_frame(7500.0)
        .unwrap();
    let mut working = frame.data.clone();
    renderer
        .apply_temporal_effects(&mut working, &frame, &clip, &providers, 0, false)
        .unwrap();

    // The quantized seek (7000 ms) and the current decode (7500 ms) fall
    // in the SAME whole-second bucket, so both are bucket-7 decodes: the
    // test's direct fetch (1) + the temporal seek (2).
    assert_eq!(
        provider.decode_count(7),
        2,
        "first temporal pass decodes once"
    );
    // A second pass over the same frame must be served entirely from the
    // shared cache — no third decode.
    renderer
        .apply_temporal_effects(&mut working, &frame, &clip, &providers, 0, false)
        .unwrap();
    assert_eq!(
        provider.decode_count(7),
        2,
        "second temporal pass must hit the cache"
    );
}

#[test]
fn test_echo_composites_previous_second() {
    let renderer = TimelineRenderer::new(4, 4);
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "test://stepped.mp4".to_string(),
        Arc::new(SteppedTimeProvider::new(10)) as Arc<dyn FrameProvider>,
    );

    // Current = second 9 (r = 40·10 mod 256 = 144); echo −2 s = second 7
    // (r = 40·8 mod 256 = 64). Add at weight 1 each: linear premult sum.
    let clip = temporal_media_clip("test://stepped.mp4", 9500.0, vec![temporal_effect("echo")]);
    let frame = providers
        .get("test://stepped.mp4")
        .unwrap()
        .get_frame(9500.0)
        .unwrap();
    let mut working = frame.data.clone();
    renderer
        .apply_temporal_effects(&mut working, &frame, &clip, &providers, 0, false)
        .unwrap();

    // Add of two saturated colors: output differs from BOTH inputs and is
    // brighter than each (clamped toward white in linear space).
    let (r, g, b, _) = pixel_at(&working, 4, 2, 2); // Add combines in LINEAR light (donor convention): sRGB 80 → linear
                                                    // ≈ 0.082, sum ≈ 0.164 → back to sRGB ≈ 111 (not 160). The output
                                                    // must differ from the plain current frame and stay sub-white.
    assert!((g as i32 - 111).abs() <= 4, "linear-light add, got g={g}");
    assert!(r != 144 || b != 120, "echo must change the frame");
}

/// A provider whose fetches always fail (corrupt media, dead-zone seek).
struct FailingProvider;
impl FrameProvider for FailingProvider {
    fn dimensions(&self) -> (u32, u32) {
        (4, 4)
    }
    fn get_frame(&self, time_ms: f64) -> Result<ner_decoder::VideoFrame> {
        Err(anyhow::anyhow!("synthetic decode failure at {time_ms}ms"))
    }
}

/// A provider that serves every fetch EXCEPT one timestamp (a missing
/// optional neighbour: trimmed edge, evicted cache, corrupt GOP).
struct FailAtProvider {
    fail_at_ms: f64,
}
impl FrameProvider for FailAtProvider {
    fn dimensions(&self) -> (u32, u32) {
        (4, 4)
    }
    fn get_frame(&self, time_ms: f64) -> Result<ner_decoder::VideoFrame> {
        if (time_ms - self.fail_at_ms).abs() < 1e-6 {
            return Err(anyhow::anyhow!("synthetic neighbour failure"));
        }
        let v = ((time_ms / 1000.0).floor() as u8).wrapping_mul(40);
        Ok(ner_decoder::VideoFrame {
            width: 4,
            height: 4,
            data: vec![v, 120, 200, 255].repeat(16),
            pts_ms: time_ms,
            synthetic: false,
        })
    }
}

/// A provider that smuggles a fabricated placeholder through `Ok`.
///
/// The placeholder is DECLARED, not sniffed: the producer sets
/// `synthetic: true`. The retired contract inferred it from the pixel
/// pattern (all bytes `== 16`), which mistook a legitimately flat frame
/// for a broken decoder.
struct SyntheticPlaceholderProvider;
impl FrameProvider for SyntheticPlaceholderProvider {
    fn dimensions(&self) -> (u32, u32) {
        (4, 4)
    }
    fn get_frame(&self, time_ms: f64) -> Result<ner_decoder::VideoFrame> {
        Ok(ner_decoder::VideoFrame {
            width: 4,
            height: 4,
            data: vec![16u8; 4 * 4 * 4],
            pts_ms: time_ms,
            synthetic: true,
        })
    }
}

#[test]
fn test_synthetic_fallback_primary_is_recorded_as_decode_error() {
    // A fabricated placeholder PRIMARY must be recorded, not composited:
    // without the backstop it sails through every success check as valid
    // pixels and publishes a placeholder as a good frame.
    let renderer = TimelineRenderer::new(4, 4);
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "test://gray.mp4".to_string(),
        Arc::new(SyntheticPlaceholderProvider) as Arc<dyn FrameProvider>,
    );
    let mut clip = temporal_media_clip("test://gray.mp4", 2500.0, vec![]);
    clip.clip_id = "clip-gray".to_string();
    let frame = EvaluatedFrame {
        global_grading: Default::default(),
        clips: vec![clip],
        frame_index: 7,
        time_ms: 2500.0,
        background_color: Some([0, 0, 0, 255]),
    };
    let (rendered, _timings) = renderer
        .render_frame_timed(&frame, &providers)
        .expect("a rejected fallback degrades the frame, it must not fail the render itself");
    let failures = renderer.take_fetch_failures();
    assert_eq!(
        failures.len(),
        1,
        "exactly one fallback rejection must be recorded"
    );
    assert_eq!(failures[0].clip_id, "clip-gray");
    assert_eq!(failures[0].src, "test://gray.mp4");
    assert_eq!(failures[0].reason, FrameFetchFailureReason::DecodeError);
    // The canvas was never written: background shows through, not gray-16.
    assert!(
        rendered.rgba.iter().all(|&b| b != 16),
        "rejected fallback pixels must never reach the canvas"
    );
}

/// A provider whose blocking decode is deliberately slow (the
/// hundreds-of-milliseconds ffmpeg recovery seen in the 15 Oct capture)
/// and whose peek always misses because the frame is not decoded yet.
/// Live playback must pay NEITHER cost.
struct LateProvider {
    get_calls: std::sync::Mutex<usize>,
    peeks: std::sync::Mutex<usize>,
}
impl FrameProvider for LateProvider {
    fn dimensions(&self) -> (u32, u32) {
        (4, 4)
    }
    fn get_frame(&self, _time_ms: f64) -> Result<ner_decoder::VideoFrame> {
        *self.get_calls.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        std::thread::sleep(std::time::Duration::from_millis(400));
        Ok(ner_decoder::VideoFrame {
            width: 4,
            height: 4,
            data: vec![255, 255, 255, 255].repeat(16),
            pts_ms: _time_ms,
            synthetic: false,
        })
    }
    fn try_get_frame(&self, _time_ms: f64) -> Option<ner_decoder::VideoFrame> {
        *self.peeks.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        None
    }
}

/// The frame that IS decoded: the peek hits, so live playback publishes
/// real pixels instead of holding.
struct ReadyProvider {
    get_calls: std::sync::Mutex<usize>,
}
impl FrameProvider for ReadyProvider {
    fn dimensions(&self) -> (u32, u32) {
        (4, 4)
    }
    fn get_frame(&self, time_ms: f64) -> Result<ner_decoder::VideoFrame> {
        *self.get_calls.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        Ok(ner_decoder::VideoFrame {
            width: 4,
            height: 4,
            data: vec![200, 100, 50, 255].repeat(16),
            pts_ms: time_ms,
            synthetic: false,
        })
    }
    fn try_get_frame(&self, time_ms: f64) -> Option<ner_decoder::VideoFrame> {
        Some(ner_decoder::VideoFrame {
            width: 4,
            height: 4,
            data: vec![200, 100, 50, 255].repeat(16),
            pts_ms: time_ms,
            synthetic: false,
        })
    }
}

/// A provider stalled for a full half-second (the Oct 750 ms
/// no-frame-arrival signature at reduced scale): its blocking fetch
/// sleeps 500 ms, its peek misses immediately. The live render must
/// complete promptly on EVERY tick — the playback clock advances by
/// ticking, and a tick that waits is a tick the clock lost.
struct StalledProvider;
impl FrameProvider for StalledProvider {
    fn dimensions(&self) -> (u32, u32) {
        (4, 4)
    }
    fn get_frame(&self, _time_ms: f64) -> Result<ner_decoder::VideoFrame> {
        std::thread::sleep(std::time::Duration::from_millis(500));
        Ok(ner_decoder::VideoFrame {
            width: 4,
            height: 4,
            data: vec![255, 255, 255, 255].repeat(16),
            pts_ms: _time_ms,
            synthetic: false,
        })
    }
    fn try_get_frame(&self, _time_ms: f64) -> Option<ner_decoder::VideoFrame> {
        None
    }
}

#[test]
fn live_render_survives_a_500ms_decoder_stall_on_consecutive_ticks() {
    // Task-2 acceptance: a 500 ms decoder stall must cost the live path
    // nothing on ANY tick. Two consecutive stalled ticks both complete
    // promptly (the clock keeps ticking), each records its underrun (the
    // worker holds the last valid frame instead of a hole), and the
    // blocking fetch is never issued.
    let renderer = TimelineRenderer::new(4, 4);
    renderer.set_live_nonblocking(true);
    renderer.set_live_tick(99);
    let provider = Arc::new(StalledProvider);
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "live://stalled.mp4".to_string(),
        provider.clone() as Arc<dyn FrameProvider>,
    );
    let mut clip = temporal_media_clip("live://stalled.mp4", 2500.0, vec![]);
    clip.clip_id = "clip-stalled".to_string();
    let frame = EvaluatedFrame {
        global_grading: Default::default(),
        clips: vec![clip],
        frame_index: 7,
        time_ms: 2500.0,
        background_color: Some([0, 0, 0, 255]),
    };
    for tick in [100u64, 101] {
        renderer.set_live_tick(tick);
        let started = std::time::Instant::now();
        renderer
            .render_frame_timed(&frame, &providers)
            .expect("a stalled live tick degrades, it must not fail");
        let elapsed = started.elapsed();
        assert!(
            elapsed < std::time::Duration::from_millis(100),
            "stalled live tick {tick} must complete promptly: took {elapsed:?}",
        );
        assert_eq!(
            renderer.take_live_underruns(),
            1,
            "stalled tick {tick} must record exactly one underrun",
        );
    }
}

#[test]
fn live_playback_never_waits_for_a_late_frame() {
    // Acceptance #3 + "playback continues when the decoder deliberately
    // fails to deliver a frame on time": a 400 ms decode must cost the
    // live path nothing, and the miss must be counted as an underrun
    // (which is what makes the worker hold its last frame rather than
    // compositing a hole).
    let renderer = TimelineRenderer::new(4, 4);
    renderer.set_live_nonblocking(true);
    let provider = Arc::new(LateProvider {
        get_calls: std::sync::Mutex::new(0),
        peeks: std::sync::Mutex::new(0),
    });
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "live://late.mp4".to_string(),
        provider.clone() as Arc<dyn FrameProvider>,
    );
    let mut clip = temporal_media_clip("live://late.mp4", 2500.0, vec![]);
    clip.clip_id = "clip-late".to_string();
    let frame = EvaluatedFrame {
        global_grading: Default::default(),
        clips: vec![clip],
        frame_index: 7,
        time_ms: 2500.0,
        background_color: Some([0, 0, 0, 255]),
    };
    let started = std::time::Instant::now();
    let (rendered, _timings) = renderer
        .render_frame_timed(&frame, &providers)
        .expect("a live underrun degrades the frame, it must not fail the render");
    let elapsed = started.elapsed();
    assert!(
        elapsed < std::time::Duration::from_millis(50),
        "live render must not wait on the decoder: took {elapsed:?}",
    );
    assert_eq!(
        *provider.get_calls.lock().unwrap_or_else(|e| e.into_inner()),
        0,
        "live mode must never issue the blocking fetch",
    );
    assert_eq!(
        *provider.peeks.lock().unwrap_or_else(|e| e.into_inner()),
        1,
        "live mode must acquire through the non-blocking peek",
    );
    assert_eq!(
        renderer.take_live_underruns(),
        1,
        "the miss must be recorded as an underrun",
    );
    assert_eq!(
        renderer.take_live_underruns(),
        0,
        "the underrun record is drained, never accumulated across frames",
    );
    // Nothing was composited: the canvas is the background, so publishing
    // it would paint a hole — which is exactly why the worker holds.
    assert!(rendered.rgba.iter().all(|&b| b == 0 || b == 255));
}

#[test]
fn live_playback_publishes_a_ready_frame_without_blocking() {
    // The non-blocking path must not just refuse to wait: when the frame
    // IS decoded it has to composite real pixels, byte-identical to the
    // still path's output for the same frame.
    let renderer = TimelineRenderer::new(4, 4);
    renderer.set_live_nonblocking(true);
    let live_provider = Arc::new(ReadyProvider {
        get_calls: std::sync::Mutex::new(0),
    });
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "live://ready.mp4".to_string(),
        live_provider.clone() as Arc<dyn FrameProvider>,
    );
    let mut clip = temporal_media_clip("live://ready.mp4", 2500.0, vec![]);
    clip.clip_id = "clip-ready".to_string();
    clip.transform.width = 4.0;
    clip.transform.height = 4.0;
    let frame = EvaluatedFrame {
        global_grading: Default::default(),
        clips: vec![clip],
        frame_index: 7,
        time_ms: 2500.0,
        background_color: Some([0, 0, 0, 255]),
    };
    let (live, _timings) = renderer
        .render_frame_timed(&frame, &providers)
        .expect("a live hit must render normally");
    assert_eq!(
        renderer.take_live_underruns(),
        0,
        "a hit is not an underrun"
    );
    assert_eq!(
        *live_provider
            .get_calls
            .lock()
            .unwrap_or_else(|e| e.into_inner()),
        0,
        "a live hit must come from the peek, never the blocking fetch",
    );
    assert_eq!(
        &live.rgba[..4],
        &[200, 100, 50, 255],
        "the decoded frame must actually reach the canvas",
    );
    // Same renderer, still mode, same input: identical pixels.
    renderer.set_live_nonblocking(false);
    let still_provider = Arc::new(ReadyProvider {
        get_calls: std::sync::Mutex::new(0),
    });
    let mut still_providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    still_providers.insert(
        "live://ready.mp4".to_string(),
        still_provider.clone() as Arc<dyn FrameProvider>,
    );
    let (still, _timings) = renderer
        .render_frame_timed(&frame, &still_providers)
        .expect("the still path renders the same frame");
    assert_eq!(
        *still_provider
            .get_calls
            .lock()
            .unwrap_or_else(|e| e.into_inner()),
        1,
        "the still path still uses the exact (blocking) fetch",
    );
    assert_eq!(
        live.rgba, still.rgba,
        "live and still pixels must agree for the same frame",
    );
}

/// A transition in live mode must read BOTH participating clips through
/// the non-blocking peek. The 15 Oct capture's 662 ms / 883 ms frames
/// were exactly this: a transition frame whose outgoing tail ran the
/// blocking recovery ladder inline.
#[test]
fn live_transition_reads_both_clips_without_blocking() {
    struct SidedProvider {
        src: &'static str,
        get_calls: std::sync::Mutex<usize>,
        peeks: std::sync::Mutex<Vec<f64>>,
    }
    impl FrameProvider for SidedProvider {
        fn dimensions(&self) -> (u32, u32) {
            (4, 4)
        }
        fn get_frame(&self, time_ms: f64) -> Result<ner_decoder::VideoFrame> {
            *self.get_calls.lock().unwrap_or_else(|e| e.into_inner()) += 1;
            // The stall being avoided.
            std::thread::sleep(std::time::Duration::from_millis(400));
            Ok(ner_decoder::VideoFrame {
                width: 4,
                height: 4,
                data: vec![
                    if self.src.ends_with("a.mp4") { 200 } else { 50 },
                    100,
                    50,
                    255,
                ]
                .repeat(16),
                pts_ms: time_ms,
                synthetic: false,
            })
        }
        fn try_get_frame(&self, time_ms: f64) -> Option<ner_decoder::VideoFrame> {
            self.peeks
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(time_ms);
            Some(ner_decoder::VideoFrame {
                width: 4,
                height: 4,
                data: vec![
                    if self.src.ends_with("a.mp4") { 200 } else { 50 },
                    100,
                    50,
                    255,
                ]
                .repeat(16),
                pts_ms: time_ms,
                synthetic: false,
            })
        }
    }
    let outgoing_provider = Arc::new(SidedProvider {
        src: "live://a.mp4",
        get_calls: std::sync::Mutex::new(0),
        peeks: std::sync::Mutex::new(Vec::new()),
    });
    let incoming_provider = Arc::new(SidedProvider {
        src: "live://b.mp4",
        get_calls: std::sync::Mutex::new(0),
        peeks: std::sync::Mutex::new(Vec::new()),
    });
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "live://a.mp4".to_string(),
        outgoing_provider.clone() as Arc<dyn FrameProvider>,
    );
    providers.insert(
        "live://b.mp4".to_string(),
        incoming_provider.clone() as Arc<dyn FrameProvider>,
    );
    // Halfway through a BETWEEN transition: progress 0.5, both sides real.
    let mut outgoing = temporal_media_clip("live://a.mp4", 9076.6, vec![]);
    outgoing.clip_id = "clip-out".to_string();
    outgoing.transition_kind = Some("ocx-cross-dissolve".to_string());
    outgoing.transition_progress = 0.5;
    outgoing.transition_pair_clip_id = Some("clip-in".to_string());
    let mut incoming = temporal_media_clip("live://b.mp4", 16.6, vec![]);
    incoming.clip_id = "clip-in".to_string();
    incoming.transition_kind = Some("ocx-cross-dissolve".to_string());
    incoming.transition_progress = 0.5;
    incoming.transition_pair_clip_id = Some("clip-out".to_string());
    incoming.transition_is_incoming = true;
    let frame = EvaluatedFrame {
        global_grading: Default::default(),
        clips: vec![outgoing, incoming],
        frame_index: 300,
        time_ms: 9093.0,
        background_color: Some([0, 0, 0, 255]),
    };

    let renderer = TimelineRenderer::new(4, 4);
    renderer.set_live_nonblocking(true);
    let started = std::time::Instant::now();
    let (rendered, _timings) = renderer
        .render_frame_timed(&frame, &providers)
        .expect("a transition with both sides decodable must render");
    assert!(
        started.elapsed() < std::time::Duration::from_millis(50),
        "a live transition must not run the blocking recovery ladder",
    );
    let out_calls = *outgoing_provider
        .get_calls
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let in_calls = *incoming_provider
        .get_calls
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    assert_eq!(
        out_calls, 0,
        "the outgoing tail must be peeked, not fetched"
    );
    assert_eq!(in_calls, 0, "the incoming head must be peeked, not fetched");
    let out_peeks = outgoing_provider
        .peeks
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let in_peeks = incoming_provider
        .peeks
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    assert!(
        out_peeks.iter().any(|t| (*t - 9076.6).abs() < 1e-6),
        "the outgoing side must be peeked at its tail time, got {out_peeks:?}",
    );
    assert!(
        in_peeks.iter().any(|t| (*t - 16.6).abs() < 1e-6),
        "the incoming side must be peeked at its head time, got {in_peeks:?}",
    );
    assert_eq!(renderer.take_live_underruns(), 0, "both sides were ready");
    // Halfway cross-dissolve of (200,100,50) and (50,100,50) is a
    // real blend, not either side alone and not a hole.
    let r = rendered.rgba[0];
    assert!(
        (50..=200).contains(&r),
        "both clips must contribute at progress 0.5, got r={r}",
    );
}

#[test]
fn live_transition_holds_when_the_outgoing_tail_is_not_decoded_yet() {
    // Same shape, but the outgoing tail is NOT decoded: the frame must
    // hold (underrun recorded) rather than blend against a hole — and
    // the blocking ladder must still never run.
    struct MissingTailProvider {
        tail_ms: f64,
        get_calls: std::sync::Mutex<usize>,
    }
    impl FrameProvider for MissingTailProvider {
        fn dimensions(&self) -> (u32, u32) {
            (4, 4)
        }
        fn get_frame(&self, time_ms: f64) -> Result<ner_decoder::VideoFrame> {
            *self.get_calls.lock().unwrap_or_else(|e| e.into_inner()) += 1;
            std::thread::sleep(std::time::Duration::from_millis(400));
            Ok(ner_decoder::VideoFrame {
                width: 4,
                height: 4,
                data: vec![200, 100, 50, 255].repeat(16),
                pts_ms: time_ms,
                synthetic: false,
            })
        }
        fn try_get_frame(&self, time_ms: f64) -> Option<ner_decoder::VideoFrame> {
            if (time_ms - self.tail_ms).abs() < 1e-6 {
                return None;
            }
            Some(ner_decoder::VideoFrame {
                width: 4,
                height: 4,
                data: vec![200, 100, 50, 255].repeat(16),
                pts_ms: time_ms,
                synthetic: false,
            })
        }
    }
    let outgoing_provider = Arc::new(MissingTailProvider {
        tail_ms: 9076.6,
        get_calls: std::sync::Mutex::new(0),
    });
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "live://tail.mp4".to_string(),
        outgoing_provider.clone() as Arc<dyn FrameProvider>,
    );
    let mut outgoing = temporal_media_clip("live://tail.mp4", 9076.6, vec![]);
    outgoing.clip_id = "clip-out".to_string();
    outgoing.transition_kind = Some("additive-dissolve".to_string());
    outgoing.transition_progress = 0.5;
    let frame = EvaluatedFrame {
        global_grading: Default::default(),
        clips: vec![outgoing],
        frame_index: 300,
        time_ms: 9093.0,
        background_color: Some([0, 0, 0, 255]),
    };
    let renderer = TimelineRenderer::new(4, 4);
    renderer.set_live_nonblocking(true);
    let started = std::time::Instant::now();
    let (_rendered, _timings) = renderer
        .render_frame_timed(&frame, &providers)
        .expect("a live transition hold must still complete the frame");
    assert!(
        started.elapsed() < std::time::Duration::from_millis(50),
        "an un-decoded tail must not trigger the blocking ladder",
    );
    assert_eq!(
        *outgoing_provider
            .get_calls
            .lock()
            .unwrap_or_else(|e| e.into_inner()),
        0,
    );
    assert_eq!(
        renderer.take_live_underruns(),
        1,
        "the missing tail must be counted so the worker holds its last frame",
    );
}

/// R1: a BETWEEN (two-layer) dissolve must not publish a darkened blend when
/// one layer has no frame.
///
/// The live worker only holds its last complete composite if the renderer
/// RECORDS the miss, so a missing INCOMING side must record exactly one live
/// underrun and must never run the blocking recovery ladder.
///
/// This is the symmetric partner of
/// `live_transition_holds_when_the_outgoing_tail_is_not_decoded_yet`, but it
/// exercises the REAL two-layer opacity path: both clips are present and the
/// clip deliberately carries NO `transition_kind`, matching `transition_eval`,
/// which "never stamps" BETWEEN dissolves (`core.rs`: "BETWEEN dissolves are
/// never stamped").
#[test]
fn live_two_layer_dissolve_holds_when_the_incoming_head_is_missing() {
    struct ProbeProvider {
        ready: bool,
        get_calls: std::sync::Mutex<usize>,
        peeks: std::sync::Mutex<Vec<f64>>,
    }
    impl FrameProvider for ProbeProvider {
        fn dimensions(&self) -> (u32, u32) {
            (4, 4)
        }
        fn get_frame(&self, time_ms: f64) -> Result<ner_decoder::VideoFrame> {
            *self.get_calls.lock().unwrap_or_else(|e| e.into_inner()) += 1;
            // The stall this test proves is avoided.
            std::thread::sleep(std::time::Duration::from_millis(400));
            Ok(ner_decoder::VideoFrame {
                width: 4,
                height: 4,
                data: vec![50, 100, 50, 255].repeat(16),
                pts_ms: time_ms,
                synthetic: false,
            })
        }
        fn try_get_frame(&self, time_ms: f64) -> Option<ner_decoder::VideoFrame> {
            self.peeks
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push(time_ms);
            if !self.ready {
                return None;
            }
            Some(ner_decoder::VideoFrame {
                width: 4,
                height: 4,
                data: vec![50, 100, 50, 255].repeat(16),
                pts_ms: time_ms,
                synthetic: false,
            })
        }
    }
    let outgoing_provider = Arc::new(ProbeProvider {
        ready: true,
        get_calls: std::sync::Mutex::new(0),
        peeks: std::sync::Mutex::new(Vec::new()),
    });
    let incoming_provider = Arc::new(ProbeProvider {
        ready: false, // the incoming head has not been decoded yet
        get_calls: std::sync::Mutex::new(0),
        peeks: std::sync::Mutex::new(Vec::new()),
    });
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "live://a.mp4".to_string(),
        outgoing_provider.clone() as Arc<dyn FrameProvider>,
    );
    providers.insert(
        "live://b.mp4".to_string(),
        incoming_provider.clone() as Arc<dyn FrameProvider>,
    );

    // Halfway through a BETWEEN cross-dissolve: two opacity-0.5 layers, and no
    // `transition_kind` (the evaluator never stamps it for BETWEEN dissolves).
    let mut outgoing = temporal_media_clip("live://a.mp4", 500.0, vec![]);
    outgoing.clip_id = "clip-out".to_string();
    outgoing.transition_opacity = 0.5;
    let mut incoming = temporal_media_clip("live://b.mp4", 500.0, vec![]);
    incoming.clip_id = "clip-in".to_string();
    incoming.transition_opacity = 0.5;
    let frame = EvaluatedFrame {
        global_grading: Default::default(),
        clips: vec![outgoing, incoming],
        frame_index: 300,
        time_ms: 1000.0,
        background_color: Some([0, 0, 0, 255]),
    };

    let renderer = TimelineRenderer::new(4, 4);
    renderer.set_live_nonblocking(true);
    let started = std::time::Instant::now();
    let _ = renderer
        .render_frame_timed(&frame, &providers)
        .expect("a dissolve with one missing layer must still complete the frame");
    assert!(
        started.elapsed() < std::time::Duration::from_millis(50),
        "an un-decoded dissolve layer must not trigger the blocking ladder",
    );
    assert_eq!(
        *incoming_provider
            .get_calls
            .lock()
            .unwrap_or_else(|e| e.into_inner()),
        0,
        "the missing incoming layer must be peeked, never fetched",
    );
    assert_eq!(
        renderer.take_live_underruns(),
        1,
        "one missing dissolve layer must record exactly one live underrun so \
         the worker holds its last complete composite instead of publishing a \
         darkened blend",
    );
}

#[test]
fn live_temporal_neighbour_never_blocks() {
    // A temporal effect looks at ANOTHER frame. In live mode that
    // neighbour must come from the peek too, or one echo/posterize clip
    // reintroduces the whole stall we just removed.
    let renderer = TimelineRenderer::new(4, 4);
    renderer.set_live_nonblocking(true);
    let provider = Arc::new(LateProvider {
        get_calls: std::sync::Mutex::new(0),
        peeks: std::sync::Mutex::new(0),
    });
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "live://temporal.mp4".to_string(),
        provider.clone() as Arc<dyn FrameProvider>,
    );
    let clip = temporal_media_clip("live://temporal.mp4", 2500.0, vec![temporal_effect("echo")]);
    let started = std::time::Instant::now();
    let (_rendered, _timings) = renderer
        .render_frame_timed(
            &EvaluatedFrame {
                global_grading: Default::default(),
                clips: vec![clip],
                frame_index: 7,
                time_ms: 2500.0,
                background_color: Some([0, 0, 0, 255]),
            },
            &providers,
        )
        .expect("a missing temporal neighbour must not fail the render");
    assert!(
        started.elapsed() < std::time::Duration::from_millis(50),
        "the temporal neighbour must not be fetched synchronously in live mode",
    );
    assert_eq!(
        *provider.get_calls.lock().unwrap_or_else(|e| e.into_inner()),
        0,
        "no blocking fetch may run for a live temporal neighbour",
    );
}

#[test]
fn test_failed_primary_fetch_is_recorded_not_silent() {
    // A failed PRIMARY must be recorded with clip + source + timestamp:
    // the still path turns this record into a loud error instead of
    // publishing black pixels as a valid frame.
    let renderer = TimelineRenderer::new(4, 4);
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "test://broken.mp4".to_string(),
        Arc::new(FailingProvider) as Arc<dyn FrameProvider>,
    );
    let mut clip = temporal_media_clip("test://broken.mp4", 2500.0, vec![]);
    clip.clip_id = "clip-broken".to_string();
    let frame = EvaluatedFrame {
        global_grading: Default::default(),
        clips: vec![clip],
        frame_index: 7,
        time_ms: 2500.0,
        background_color: Some([0, 0, 0, 255]),
    };
    let (_rendered, _timings) = renderer
        .render_frame_timed(&frame, &providers)
        .expect("a failed fetch degrades the frame, it must not fail the render itself");
    let failures = renderer.take_fetch_failures();
    assert_eq!(
        failures.len(),
        1,
        "exactly one primary failure must be recorded"
    );
    assert_eq!(failures[0].clip_id, "clip-broken");
    assert_eq!(failures[0].src, "test://broken.mp4");
    assert!((failures[0].local_time_ms - 2500.0).abs() < 1e-6);
    assert_eq!(failures[0].reason, FrameFetchFailureReason::DecodeError);
    // Drained: the next frame starts clean.
    assert!(renderer.take_fetch_failures().is_empty());
}

/// A provider that fails exactly like a superseded stream wait (the
/// canonical preview-cancellation sentinel).
struct CancelledWaitProvider;
impl FrameProvider for CancelledWaitProvider {
    fn dimensions(&self) -> (u32, u32) {
        (4, 4)
    }
    fn get_frame(&self, _time_ms: f64) -> Result<ner_decoder::VideoFrame> {
        Err(ner_decoder::preview_cancel_error())
    }
}

#[test]
fn test_superseded_fetch_propagates_cancellation_not_decode_error() {
    // Request 12's shape: the stream wait aborted because a newer preview
    // generation superseded it. That must exit as cancellation (upstream
    // drops the render as superseded) — never as a recorded DecodeError
    // that fails the frame loudly for a frame nobody will display.
    // Case (a): renderer flag set + genuine provider error.
    let mut renderer = TimelineRenderer::new(4, 4);
    let flag = Arc::new(AtomicBool::new(true));
    renderer.set_cancel_flag(flag);
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "test://superseded.mp4".to_string(),
        Arc::new(FailingProvider) as Arc<dyn FrameProvider>,
    );
    let mut clip = temporal_media_clip("test://superseded.mp4", 2500.0, vec![]);
    clip.clip_id = "clip-superseded".to_string();
    let frame = EvaluatedFrame {
        global_grading: Default::default(),
        clips: vec![clip],
        frame_index: 7,
        time_ms: 2500.0,
        background_color: Some([0, 0, 0, 255]),
    };
    let err = renderer
        .render_frame_timed(&frame, &providers)
        .expect_err("a superseded fetch must propagate cancellation, not degrade");
    assert!(
        err.is::<PreviewRenderCancelled>(),
        "must be the cancellation type upstream drops as superseded, got: {err:#}"
    );
    assert!(
        renderer.take_fetch_failures().is_empty(),
        "cancellation must never record a decode failure"
    );
    // Case (b): the sentinel error itself, even with the renderer flag
    // clear (provider-side flag only, as installed per render).
    let renderer = TimelineRenderer::new(4, 4);
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "test://cancelled.mp4".to_string(),
        Arc::new(CancelledWaitProvider) as Arc<dyn FrameProvider>,
    );
    let mut clip = temporal_media_clip("test://cancelled.mp4", 2500.0, vec![]);
    clip.clip_id = "clip-cancelled".to_string();
    let frame = EvaluatedFrame {
        global_grading: Default::default(),
        clips: vec![clip],
        frame_index: 7,
        time_ms: 2500.0,
        background_color: Some([0, 0, 0, 255]),
    };
    let err = renderer
        .render_frame_timed(&frame, &providers)
        .expect_err("the sentinel must propagate as cancellation");
    assert!(
        err.is::<PreviewRenderCancelled>(),
        "sentinel must map to cancellation, got: {err:#}"
    );
    assert!(
        renderer.take_fetch_failures().is_empty(),
        "sentinel must never record a decode failure"
    );
}

/// A provider serving one solid opaque frame.
struct SolidProvider([u8; 4]);
impl FrameProvider for SolidProvider {
    fn dimensions(&self) -> (u32, u32) {
        (4, 4)
    }
    fn get_frame(&self, time_ms: f64) -> Result<ner_decoder::VideoFrame> {
        let mut data = Vec::with_capacity(4 * 4 * 4);
        for _ in 0..16 {
            data.extend_from_slice(&self.0);
        }
        Ok(ner_decoder::VideoFrame {
            width: 4,
            height: 4,
            data,
            pts_ms: time_ms,
            synthetic: false,
        })
    }
}

#[test]
fn test_effect_free_media_composites_source_pixels_exactly() {
    // The effect-free fast path must paint the decoded pixels, not black:
    // a solid source over an identity transform composites byte-exactly
    // (fast texel-center sampling), with no fetch failure recorded.
    let renderer = TimelineRenderer::new(4, 4);
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "test://solid.mp4".to_string(),
        Arc::new(SolidProvider([200, 100, 50, 255])) as Arc<dyn FrameProvider>,
    );
    let mut clip = temporal_media_clip("test://solid.mp4", 2500.0, vec![]);
    clip.clip_id = "clip-solid".to_string();
    let frame = EvaluatedFrame {
        global_grading: Default::default(),
        clips: vec![clip],
        frame_index: 7,
        time_ms: 2500.0,
        background_color: Some([0, 0, 0, 255]),
    };
    let (rendered, _timings) = renderer
        .render_frame_timed(&frame, &providers)
        .expect("an effect-free fetch must render");
    assert!(
        renderer.take_fetch_failures().is_empty(),
        "a clean fetch records nothing"
    );
    for (i, px) in rendered.rgba.chunks_exact(4).enumerate() {
        assert_eq!(
            px,
            &[200, 100, 50, 255],
            "pixel {i} must be the source color, not background"
        );
    }
}

fn invert_effect_for_test() -> ner_evaluation::types::EvaluatedEffect {
    ner_evaluation::types::EvaluatedEffect {
        effect_id: "e-invert".to_string(),
        kind: "invert".to_string(),
        params: ner_evaluation::types::EffectParams {
            invert: 1.0,
            ..Default::default()
        },
        order: 0,
        technology_family: ner_evaluation::types::TechnologyFamily::CssFilter,
        pipeline_stage: ner_evaluation::types::PipelineStage::PreCrop,
        masks: Vec::new(),
        text: String::new(),
    }
}

/// BETWEEN additive-dissolve renders through the two-layer opacity path
/// (not `render_transition_clip`): the outgoing clip composites normally
/// at `transition_opacity` 1.0, the incoming clip adds on top with
/// `additive_blend` and `transition_opacity` = progress. This pins the
/// required semantics on rendered pixels: clip effects run BEFORE the
/// blend (both sides), so an effect on either clip changes the mixed
/// pixel, and the additive layer always publishes alpha coverage.
#[test]
fn test_additive_dissolve_blends_effected_images() {
    fn expected_additive(out: [u8; 3], incoming: [u8; 3], progress: f64) -> (u8, u8, u8) {
        let mix = |a: u8, b: u8| {
            (linear_to_srgb_lut(
                (srgb_byte_to_linear(a) + srgb_byte_to_linear(b) * progress).clamp(0.0, 1.0),
            ) * 255.0) as u8
        };
        (
            mix(out[0], incoming[0]),
            mix(out[1], incoming[1]),
            mix(out[2], incoming[2]),
        )
    }
    // Invert is a byte-exact mirror (255 - v) with no masks attached.
    let inv = |v: u8| 255 - v;

    let out_raw = [200u8, 60, 30];
    let in_raw = [40u8, 150, 220];
    let out_inv = [inv(200), inv(60), inv(30)];
    let in_inv = [inv(40), inv(150), inv(220)];
    let progress = 0.5;

    for (label, out_fx, in_fx, want_out, want_in) in [
        ("no effects", false, false, out_raw, in_raw),
        ("effect on outgoing", true, false, out_inv, in_raw),
        ("effect on incoming", false, true, out_raw, in_inv),
        ("effects on both", true, true, out_inv, in_inv),
    ] {
        let renderer = TimelineRenderer::new(4, 4);
        let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
        providers.insert(
            "test://out.mp4".to_string(),
            Arc::new(SolidProvider([out_raw[0], out_raw[1], out_raw[2], 255]))
                as Arc<dyn FrameProvider>,
        );
        providers.insert(
            "test://in.mp4".to_string(),
            Arc::new(SolidProvider([in_raw[0], in_raw[1], in_raw[2], 255]))
                as Arc<dyn FrameProvider>,
        );
        let mut outgoing = temporal_media_clip(
            "test://out.mp4",
            1000.0,
            if out_fx {
                vec![invert_effect_for_test()]
            } else {
                vec![]
            },
        );
        outgoing.clip_id = "clip-out".to_string();
        outgoing.transition_opacity = 1.0;
        let mut incoming = temporal_media_clip(
            "test://in.mp4",
            500.0,
            if in_fx {
                vec![invert_effect_for_test()]
            } else {
                vec![]
            },
        );
        incoming.clip_id = "clip-in".to_string();
        incoming.transition_opacity = progress;
        incoming.additive_blend = true;
        let frame = EvaluatedFrame {
            global_grading: Default::default(),
            clips: vec![outgoing, incoming],
            frame_index: 3,
            time_ms: 1500.0,
            background_color: Some([0, 0, 0, 255]),
        };
        let (rendered, _timings) = renderer
            .render_frame_timed(&frame, &providers)
            .expect("dissolve frame must render");
        assert!(
            renderer.take_fetch_failures().is_empty(),
            "{label}: clean fetches record nothing"
        );
        let (r, g, b, a) = pixel_at(&rendered.rgba, 4, 2, 2);
        let (er, eg, eb) = expected_additive(want_out, want_in, progress);
        assert_eq!(
            (r, g, b),
            (er, eg, eb),
            "{label}: blended pixel must mix the effected sides"
        );
        assert_eq!(
            a, 255,
            "{label}: additive dissolve of opaque sides stays opaque"
        );
    }
}

#[test]
fn test_additive_dissolve_missing_outgoing_still_publishes_coverage() {
    // Dead-zone decode failure on the outgoing side (see the decoder
    // hold-last-frame path): the incoming additive layer is the only
    // paint. It must publish nonzero alpha — RGB without coverage reads
    // as transparent black downstream and the transition looks "not
    // working" even though the pixels are correct.
    let renderer = TimelineRenderer::new(4, 4);
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "test://dead.mp4".to_string(),
        Arc::new(FailingProvider) as Arc<dyn FrameProvider>,
    );
    providers.insert(
        "test://in.mp4".to_string(),
        Arc::new(SolidProvider([40, 150, 220, 255])) as Arc<dyn FrameProvider>,
    );
    let mut outgoing = temporal_media_clip("test://dead.mp4", 9076.0, vec![]);
    outgoing.clip_id = "clip-out".to_string();
    outgoing.transition_opacity = 1.0;
    let mut incoming = temporal_media_clip("test://in.mp4", 500.0, vec![]);
    incoming.clip_id = "clip-in".to_string();
    incoming.transition_opacity = 0.5;
    incoming.additive_blend = true;
    let frame = EvaluatedFrame {
        global_grading: Default::default(),
        clips: vec![outgoing, incoming],
        frame_index: 9,
        time_ms: 1500.0,
        background_color: Some([0, 0, 0, 255]),
    };
    let (rendered, _timings) = renderer
        .render_frame_timed(&frame, &providers)
        .expect("partial dissolve must still render");
    let (_, _, _, a) = pixel_at(&rendered.rgba, 4, 2, 2);
    assert!(
        a > 0,
        "incoming-only additive paint must publish alpha coverage, got {a}"
    );
}

#[test]
fn test_missing_provider_is_recorded_as_no_provider() {
    // Offline media (no provider at all) records NoProvider — the skip
    // list's case, which stills stay tolerant of.
    let renderer = TimelineRenderer::new(4, 4);
    let providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    let mut clip = temporal_media_clip("test://offline.mp4", 1000.0, vec![]);
    clip.clip_id = "clip-offline".to_string();
    let frame = EvaluatedFrame {
        global_grading: Default::default(),
        clips: vec![clip],
        frame_index: 3,
        time_ms: 1000.0,
        background_color: Some([0, 0, 0, 255]),
    };
    let (_rendered, _timings) = renderer
        .render_frame_timed(&frame, &providers)
        .expect("a missing provider must not fail the render itself");
    let failures = renderer.take_fetch_failures();
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].reason, FrameFetchFailureReason::NoProvider);
}

#[test]
fn test_failed_optional_neighbour_leaves_the_primary_untouched() {
    // Frame Blend's neighbour is OPTIONAL: when only the neighbour fetch
    // fails, the primary must render exactly as if blending were off —
    // never black, never partial.
    let src = "test://blend.mp4";
    let local_time = 5000.0;
    // Forward playback: neighbour is one source-frame step back. Provider
    // fps is unknown here (0.0), so the step is 1000/30 ms.
    let neighbour_time = local_time - 1000.0 / 30.0;

    let render_with = |blend: f64| {
        let renderer = TimelineRenderer::new(4, 4);
        let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
        providers.insert(
            src.to_string(),
            Arc::new(FailAtProvider {
                fail_at_ms: neighbour_time,
            }) as Arc<dyn FrameProvider>,
        );
        let mut clip = temporal_media_clip(src, local_time, vec![]);
        clip.media.as_mut().expect("media clip").frame_blend = blend;
        let frame = EvaluatedFrame {
            global_grading: Default::default(),
            clips: vec![clip],
            frame_index: 9,
            time_ms: local_time,
            background_color: Some([0, 0, 0, 255]),
        };
        let (rendered, _timings) = renderer
            .render_frame_timed(&frame, &providers)
            .expect("a failed neighbour must not fail the render");
        // The neighbour path never records: only primaries can blacken.
        assert!(
            renderer.take_fetch_failures().is_empty(),
            "optional neighbour failures must not pollute the primary record"
        );
        rendered.rgba
    };

    let blended = render_with(50.0);
    let plain = render_with(0.0);
    assert_eq!(
        blended, plain,
        "with the neighbour unavailable, blending must leave the primary pixel-identical"
    );
    // And the primary actually rendered (not a black canvas): bucket 5
    // decodes to a non-zero red channel.
    assert_ne!(blended[0], 0, "the primary frame must contain real pixels");
}

#[test]
fn test_time_interpolation_modes_render_donor_parity() {
    use ner_evaluation::types::TimeInterpolation as Mode;
    // 2 fps: 750 ms sits halfway between source frames at 500 and 1000 ms.
    struct HalfFrameProvider;
    impl FrameProvider for HalfFrameProvider {
        fn dimensions(&self) -> (u32, u32) {
            (4, 4)
        }
        fn fps(&self) -> f64 {
            2.0
        }
        fn get_frame(&self, time_ms: f64) -> Result<ner_decoder::VideoFrame> {
            let c = if time_ms >= 1000.0 {
                [200u8, 20, 20, 255] // later source frame: mostly red
            } else {
                [20u8, 20, 200, 255] // earlier source frame: mostly blue
            };
            let mut data = vec![0u8; 4 * 4 * 4];
            for px in data.chunks_exact_mut(4) {
                px.copy_from_slice(&c);
            }
            Ok(ner_decoder::VideoFrame {
                width: 4,
                height: 4,
                data,
                pts_ms: time_ms,
                synthetic: false,
            })
        }
    }

    let src = "test://interpolation.mp4";
    let render_with = |mode: Mode, speed_changed: bool| {
        let renderer = TimelineRenderer::new(4, 4);
        let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
        providers.insert(src.to_string(), Arc::new(HalfFrameProvider) as Arc<dyn FrameProvider>);
        let mut clip = temporal_media_clip(src, 750.0, vec![]);
        let media = clip.media.as_mut().expect("media clip");
        media.time_interpolation = mode;
        media.speed_changed = speed_changed;
        let frame = EvaluatedFrame {
            global_grading: Default::default(),
            clips: vec![clip],
            frame_index: 9,
            time_ms: 750.0,
            background_color: Some([0, 0, 0, 255]),
        };
        renderer
            .render_frame_timed(&frame, &providers)
            .expect("interpolation must not fail the render")
            .0
            .rgba
    };

    let sampled = render_with(Mode::FrameSampling, true);
    let blended = render_with(Mode::FrameBlending, true);
    assert!(blended[0] > sampled[0] + 20, "blend must mix in the later red frame");
    assert!(blended[2] < sampled[2] - 20, "blend must reduce the earlier blue frame");
    // FilmCraft's Optical Flow path is still frame blending: byte-for-byte
    // identical pixels, not a separate motion-compensated algorithm.
    assert_eq!(
        render_with(Mode::OpticalFlow, true),
        blended,
        "Optical Flow must reproduce the donor's frame-blend output"
    );
    // At 100 % speed the donor skips interpolation entirely.
    assert_eq!(
        render_with(Mode::FrameBlending, false),
        sampled,
        "100 % speed must leave the sampled frame untouched"
    );
}

// ─── C1: live decode outcome classification ──────────────────────────────
//
// The contract under test:
//   * a live peek miss is "not ready yet" → an UNDERRUN, never a hard
//     decode failure;
//   * a frame whose payload does not match its declared shape is a
//     genuine provider FAULT → a hard failure, distinct outcome;
//   * a frame the producer explicitly marks synthetic is rejected, while
//     a legitimately flat frame (all bytes equal) is accepted — pixel
//     content is never a transport status code.

/// A provider whose peek always misses (the decoder has not produced the
/// frame yet) and whose blocking fetch would succeed.
struct NeverReadyProvider {
    get_calls: std::sync::Mutex<usize>,
}
impl FrameProvider for NeverReadyProvider {
    fn dimensions(&self) -> (u32, u32) {
        (4, 4)
    }
    fn get_frame(&self, time_ms: f64) -> Result<ner_decoder::VideoFrame> {
        *self.get_calls.lock().unwrap_or_else(|e| e.into_inner()) += 1;
        Ok(ner_decoder::VideoFrame {
            width: 4,
            height: 4,
            data: vec![200, 100, 50, 255].repeat(16),
            pts_ms: time_ms,
            synthetic: false,
        })
    }
    fn try_get_frame(&self, _time_ms: f64) -> Option<ner_decoder::VideoFrame> {
        None
    }
}

/// A provider that hands back a frame with a chosen payload shape.
struct ShapedProvider {
    width: u32,
    height: u32,
    data: Vec<u8>,
    synthetic: bool,
}
impl FrameProvider for ShapedProvider {
    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }
    fn get_frame(&self, time_ms: f64) -> Result<ner_decoder::VideoFrame> {
        Ok(ner_decoder::VideoFrame {
            width: self.width,
            height: self.height,
            data: self.data.clone(),
            pts_ms: time_ms,
            synthetic: self.synthetic,
        })
    }
    fn try_get_frame(&self, time_ms: f64) -> Option<ner_decoder::VideoFrame> {
        self.get_frame(time_ms).ok()
    }
}

fn single_clip_frame(src: &str, local_time_ms: f64) -> EvaluatedFrame {
    let mut clip = temporal_media_clip(src, local_time_ms, vec![]);
    clip.clip_id = "clip-c1".to_string();
    EvaluatedFrame {
        global_grading: Default::default(),
        clips: vec![clip],
        frame_index: 11,
        time_ms: local_time_ms,
        background_color: Some([0, 0, 0, 255]),
    }
}

#[test]
fn live_peek_miss_is_an_underrun_and_never_a_hard_decode_failure() {
    // The single most important classification in the live path: a
    // non-blocking miss means "not ready yet". It must be counted as an
    // underrun and must NOT raise a hard fetch failure — a hard failure
    // would make the worker treat a healthy decoder as broken.
    let renderer = TimelineRenderer::new(4, 4);
    renderer.set_live_nonblocking(true);
    let provider = Arc::new(NeverReadyProvider {
        get_calls: std::sync::Mutex::new(0),
    });
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "live://never-ready.mp4".to_string(),
        provider.clone() as Arc<dyn FrameProvider>,
    );
    let frame = single_clip_frame("live://never-ready.mp4", 2500.0);

    renderer
        .render_frame_timed(&frame, &providers)
        .expect("a live miss degrades the frame, it must not fail the render");

    assert_eq!(
        renderer.take_live_underruns(),
        1,
        "a live peek miss must be counted as exactly one underrun",
    );
    let failures = renderer.take_fetch_failures();
    assert!(
        failures.is_empty(),
        "a live peek miss must NOT record a fetch failure (got {failures:?}) — \
             it is a timing outcome, not a decoder fault",
    );
    assert_eq!(
        *provider.get_calls.lock().unwrap_or_else(|e| e.into_inner()),
        0,
        "the live path must never issue the blocking fetch",
    );
}

#[test]
fn malformed_payloads_are_hard_failures_and_distinct_from_a_live_miss() {
    // Zero dimension, a short buffer and a long buffer are three
    // distinguishable malformed payloads. Each is a genuine provider
    // fault (a hard failure), NOT an underrun: the frame arrived, it is
    // simply unusable.
    for (label, width, height, len) in [
        ("zero width", 0u32, 4u32, 0usize),
        ("zero height", 4u32, 0u32, 0usize),
        ("short buffer", 4u32, 4u32, 63usize),
        ("long buffer", 4u32, 4u32, 65usize),
    ] {
        let renderer = TimelineRenderer::new(4, 4);
        let provider = Arc::new(ShapedProvider {
            width,
            height,
            data: vec![200u8; len],
            synthetic: false,
        });
        let src = format!("test://{}.mp4", label.replace(' ', "-"));
        let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
        providers.insert(src.clone(), provider.clone() as Arc<dyn FrameProvider>);
        let frame = single_clip_frame(&src, 100.0);

        renderer
            .render_frame_timed(&frame, &providers)
            .expect("a malformed frame skips the clip, it must not fail the render");

        assert_eq!(
            renderer.take_live_underruns(),
            0,
            "{label}: a malformed payload is NOT a live underrun",
        );
        let failures = renderer.take_fetch_failures();
        assert_eq!(
            failures.len(),
            1,
            "{label}: a malformed payload must record exactly one fetch failure (got {failures:?})",
        );
        assert_eq!(
            failures[0].reason,
            FrameFetchFailureReason::SizeMismatch,
            "{label}: a malformed payload is a size fault",
        );
    }
}

#[test]
fn a_flat_frame_is_valid_and_only_the_explicit_synthetic_flag_is_rejected() {
    // A uniformly-16 frame is a legitimate image. It must composite.
    let renderer = TimelineRenderer::new(4, 4);
    let provider = Arc::new(ShapedProvider {
        width: 4,
        height: 4,
        data: vec![16u8; 4 * 4 * 4],
        synthetic: false,
    });
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "test://flat.mp4".to_string(),
        provider.clone() as Arc<dyn FrameProvider>,
    );
    let frame = single_clip_frame("test://flat.mp4", 100.0);

    let (rendered, _timings) = renderer
        .render_frame_timed(&frame, &providers)
        .expect("a flat frame is a valid frame");
    assert!(
        renderer.take_fetch_failures().is_empty(),
        "a flat frame must not be recorded as a failure",
    );
    assert_eq!(
        rendered.rgba[3], 255,
        "a flat frame must composite (alpha is opaque)",
    );
    assert_ne!(
        rendered.rgba[0], 0,
        "a flat frame must composite its actual pixels, not the background \
             (the renderer converts through linear light, so the byte value is \
             not the source byte — but it must not be the background either)",
    );

    // The SAME pixels with the producer's explicit synthetic flag are a
    // placeholder and must be rejected as a hard failure.
    let renderer = TimelineRenderer::new(4, 4);
    let provider = Arc::new(ShapedProvider {
        width: 4,
        height: 4,
        data: vec![16u8; 4 * 4 * 4],
        synthetic: true,
    });
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "test://synthetic.mp4".to_string(),
        provider.clone() as Arc<dyn FrameProvider>,
    );
    let frame = single_clip_frame("test://synthetic.mp4", 100.0);

    renderer
        .render_frame_timed(&frame, &providers)
        .expect("a synthetic placeholder skips the clip, it must not fail the render");
    let failures = renderer.take_fetch_failures();
    assert_eq!(
        failures.len(),
        1,
        "a synthetic placeholder must record exactly one failure (got {failures:?})",
    );
    assert_eq!(
        failures[0].reason,
        FrameFetchFailureReason::DecodeError,
        "a synthetic placeholder is a decode fault",
    );
}

#[test]
fn a_cancelled_decode_is_not_reported_as_a_decode_failure() {
    // Cancellation is control flow: a superseded request must not be
    // reported to the editor as a broken decoder.
    let mut renderer = TimelineRenderer::new(4, 4);
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(true));
    renderer.set_cancel_flag(cancel);
    let provider = Arc::new(ShapedProvider {
        width: 4,
        height: 4,
        data: vec![200u8; 4 * 4 * 4],
        synthetic: false,
    });
    let mut providers: HashMap<String, Arc<dyn FrameProvider>> = HashMap::new();
    providers.insert(
        "test://cancelled.mp4".to_string(),
        provider.clone() as Arc<dyn FrameProvider>,
    );
    let frame = single_clip_frame("test://cancelled.mp4", 100.0);

    let result = renderer.render_frame_timed(&frame, &providers);
    assert!(
        result.is_err(),
        "a cancelled render must report cancellation",
    );
    let failures = renderer.take_fetch_failures();
    assert!(
        failures.is_empty(),
        "cancellation must not be recorded as a decode failure (got {failures:?})",
    );
}
