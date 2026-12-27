//! Opt-in diagnostics for a caller-provided source. No device is opened.
use super::*;
use serde_json::json;
use std::time::{Duration, Instant};

fn source_snapshot(path: &Path, split: Option<f64>) -> ExportSnapshot {
    let duration = 1_630_754.0;
    let source = path.to_string_lossy();
    let clip = |id: &str, from: f64, to: f64| json!({
        "id": id, "type": "audio", "track_id": "a1",
        "display": {"from": from, "to": to}, "trim": {"from": from, "to": to},
        "details": {"src": source, "nativePath": source, "volume": 100.0}
    });
    let clips = match split {
        Some(at) => vec![clip("left", 0.0, at), clip("right", at, duration)],
        None => vec![clip("original", 0.0, duration)],
    };
    serde_json::from_value(json!({
        "version": 1, "evaluator_version": 1, "scene_revision": 1,
        "id": "audio-probe", "fps": 30.0, "width": 1920, "height": 1080,
        "duration_ms": duration, "start_frame": 0, "end_frame": 48923,
        "total_frames": 48923, "tracks": [{"id": "a1", "type": "audio"}], "clips": clips
    })).expect("probe snapshot")
}

fn source() -> std::path::PathBuf {
    let path = std::env::var_os("OCTAVIUS_AUDIO_PROBE").expect("set OCTAVIUS_AUDIO_PROBE to a local source");
    let path = std::path::PathBuf::from(path);
    assert!(path.is_file());
    path
}

fn observe(session: &AudioSession, label: &str, target_ms: f64, elapsed: Duration) {
    let s = session.stream_stats();
    eprintln!("{}", json!({
        "probe": label, "elapsed_ms": elapsed.as_secs_f64() * 1000.0,
        "target_ms": target_ms, "session_position_ms": session.playhead_ms(),
        "playing": session.is_playing(), "buffering": session.is_buffering(),
        "target_ready": session.audio_ready_at_ms(target_ms),
        "priority_frame": session.shared.prep_priority_frame.load(Ordering::Relaxed),
        "ready_windows": s.window_ready, "pending_windows": s.window_pending,
        "failed_windows": s.window_failed, "evicted_windows": s.window_evicted,
        "queue_frames": s.occupancy_frames, "underrun_frames": s.underruns,
        "last_window_prep_ms": s.last_window_prep_ms, "generation": s.plan_generation,
        "device_status": s.device_status, "callback_count": s.callback_count
    }));
}

/// Reproduces the transport's hold branch after a video clock has advanced
/// beyond the current audio cursor. The source remains read-only.
#[test]
#[ignore = "requires OCTAVIUS_AUDIO_PROBE local media"]
fn held_destination_must_eventually_prepare() {
    let path = source();
    let started = Instant::now();
    let mut session = AudioSession::create_from_snapshot(source_snapshot(&path, None), Path::new("."), 0.0).unwrap();
    observe(&session, "created", 0.0, started.elapsed());
    assert!(session.audio_ready_at_ms(0.0));
    session.arm_transport(true);
    let out = session.render_into(2, 4_800);
    eprintln!("{}", json!({"probe":"first_output", "frames": out.len()/2,
        "peak":out.iter().fold(0.0_f32, |a, b| a.max(b.abs()))}));
    let target = 60_000.0;
    assert!(!session.audio_ready_at_ms(target));
    // Same operations as follow_audio_session_readiness's unready branch.
    session.pause();
    session.set_buffering(true);
    let hold = Instant::now();
    while !session.audio_ready_at_ms(target) && hold.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(50));
    }
    observe(&session, "held_without_retarget", target, hold.elapsed());
    let ready_while_held = session.audio_ready_at_ms(target);
    // Exercise the same priority-only retarget as the corrected gate.
    session.request_preparation_at_ms(target);
    let retarget = Instant::now();
    while !session.audio_ready_at_ms(target) && retarget.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(20));
    }
    observe(&session, "after_priority_retarget", target, retarget.elapsed());
    assert!(session.audio_ready_at_ms(target), "retarget did not prepare destination");
    // A real seek also updates the plan. Record recovery.
    session.seek_ms(target);
    let seek = Instant::now();
    while !session.audio_ready_at_ms(target) && seek.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(20));
    }
    observe(&session, "after_seek", target, seek.elapsed());
    assert!(session.audio_ready_at_ms(target), "explicit seek did not prepare target");
    assert!(!ready_while_held, "unretargeted hold unexpectedly prepared the remote destination");
}

#[test]
#[ignore = "requires OCTAVIUS_AUDIO_PROBE local media"]
fn split_source_ranges_and_transport_probe() {
    let path = source();
    for split in [None, Some(60_000.0)] {
        let started = Instant::now();
        let mut session = AudioSession::create_from_snapshot(source_snapshot(&path, split), Path::new("."), 0.0).unwrap();
        observe(&session, "created_split_or_original", 0.0, started.elapsed());
        session.arm_transport(true);
        for i in 0..12 {
            let t = Instant::now();
            let out = session.render_into(2, 4_800);
            eprintln!("{}", json!({"probe":"output", "split_ms":split, "step":i,
                "frames":out.len()/2, "peak":out.iter().fold(0.0_f32, |a,b| a.max(b.abs()))}));
            std::thread::sleep(Duration::from_millis(100).saturating_sub(t.elapsed()));
        }
        session.pause();
        observe(&session, "paused", session.playhead_ms(), started.elapsed());
        session.arm_transport(true);
        let _ = session.render_into(2, 480);
        session.pause();
        let seek = Instant::now();
        session.seek_ms(61_000.0);
        while !session.audio_ready_at_ms(61_000.0) && seek.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(20));
        }
        observe(&session, "seek_after_split_or_original", 61_000.0, seek.elapsed());
    }
}

/// Compare the native per-channel analysis of adjacent source ranges with
/// the corresponding buckets from a single unsplit decode.
#[test]
#[ignore = "requires OCTAVIUS_AUDIO_PROBE local media"]
fn compare_split_waveform_to_unsplit() {
    use ner_audio::analysis::channel_waveform::decode_range_to_channel_waveform;
    let path = source();
    let decode = |from, to| decode_range_to_channel_waveform(&path, from, to, 100, &|| false).unwrap();
    let started = Instant::now();
    let whole = decode(0.0, 30.0);
    let left = decode(0.0, 13.2);
    let right = decode(13.2, 30.0);
    assert_eq!(whole.sample_rate, 44_100);
    assert_eq!(whole.channels, 2);
    assert_eq!(left.buckets.len(), 1320);
    assert_eq!(right.source_start_frame, 13 * 44_100 + 8_820);
    let joined: Vec<_> = left.buckets.iter().chain(&right.buckets).collect();
    assert_eq!(joined.len(), whole.buckets.len());
    let mut max_peak_diff = 0.0_f32;
    let mut max_rms_diff = 0.0_f32;
    let mut differing = 0usize;
    let mut differences = Vec::new();
    for (index, (a, b)) in whole.buckets.iter().zip(joined).enumerate() {
        for (channel, (a, b)) in a.iter().zip(b.iter()).enumerate() {
            let peak_diff = (a.min - b.min).abs().max((a.max - b.max).abs());
            let rms_diff = (a.rms() - b.rms()).abs();
            max_peak_diff = max_peak_diff.max(peak_diff);
            max_rms_diff = max_rms_diff.max(rms_diff);
            if peak_diff > 1e-4 || rms_diff > 1e-4 {
                differing += 1;
                differences.push((index, channel, peak_diff, rms_diff));
            }
        }
    }
    eprintln!("{}", json!({"probe":"waveform_split_comparison", "elapsed_ms":started.elapsed().as_secs_f64()*1000.0,
        "whole_buckets":whole.buckets.len(), "channel_buckets_over_1e_4":differing,
        "max_peak_difference":max_peak_diff, "max_rms_difference":max_rms_diff,
        "first_differences":differences.iter().take(12).collect::<Vec<_>>(),
        "last_differences":differences.iter().rev().take(12).collect::<Vec<_>>()}));
    assert_eq!(differing, 0, "split source buckets must match the unsplit analysis");
}

#[test]
#[ignore = "requires OCTAVIUS_AUDIO_PROBE local media and ffmpeg"]
fn compare_decoder_seek_alignment() {
    use ner_audio::{AudioDecoderPolicy, AudioMixer};
    let path = source();
    let mixer = AudioMixer::new(48_000, 2);
    for policy in [AudioDecoderPolicy::SymphoniaOnly, AudioDecoderPolicy::FfmpegOnly] {
        let (whole, origin, report) = mixer.decode_audio_range_with_policy(&path, 0.0, Some(16_000.0), policy).unwrap();
        let (part, part_origin, _) = mixer.decode_audio_range_with_policy(&path, 13_200.0, Some(15_000.0), policy).unwrap();
        let rate = whole.sample_rate as usize;
        let channels = usize::from(whole.channels);
        let offset = (13.2 * rate as f64).round() as usize;
        let score = |lag: i32| -> f64 {
            let mut xy = 0.0; let mut xx = 0.0; let mut yy = 0.0;
            for i in (8192..(rate / 2)).step_by(32) {
                let a = whole.samples[((offset + i) as i64 + i64::from(lag)) as usize * channels] as f64;
                let b = part.samples[i * channels] as f64;
                xy += a*b; xx += a*a; yy += b*b;
            }
            xy / (xx * yy).sqrt().max(1e-20)
        };
        let (lag, best) = (-8192..=8192).map(|lag| (lag, score(lag)))
            .max_by(|a,b| a.1.total_cmp(&b.1)).unwrap();
        eprintln!("{}", json!({"probe":"decoder_seek_alignment", "backend":report.backend,
            "whole_start_ms":origin, "part_start_ms":part_origin, "sample_rate":rate,
            "whole_frames":whole.samples.len()/channels, "part_frames":part.samples.len()/channels,
            "zero_lag_correlation":score(0), "best_lag_frames":lag, "best_correlation":best}));
        assert!(score(0) > 0.999, "range decode must align with the whole decode");
    }
}


/// Simulates the clock gate and device pulls across several preparation windows.
/// This exercises the real worker and ring without opening a physical device.
#[test]
#[ignore = "requires OCTAVIUS_AUDIO_PROBE local media"]
fn continuous_transport_window_probe() {
    let path = source();
    let start = Instant::now();
    let mut session = AudioSession::create_from_snapshot(source_snapshot(&path, None), Path::new("."), 0.0).unwrap();
    session.arm_transport(true);
    let priming = Instant::now();
    while session.shared.ring.occupancy_frames() < 1024 && priming.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(1));
    }
    let mut video_ms = 0.0;
    let mut hold_since: Option<Instant> = None;
    let mut tick = Instant::now();
    let mut next_callback = tick;
    let mut last_log = tick;
    let mut audible = 0usize;
    let mut holds = 0usize;
    let mut output = [0.0_f32; 1024]; // 512 stereo frames, as in the device configuration
    while start.elapsed() < Duration::from_secs(16) {
        let now = Instant::now();
        let dt = now.duration_since(tick).as_secs_f64() * 1000.0;
        tick = now;
        let ready = session.audio_ready_at_ms(video_ms);
        if !ready {
            let since = hold_since.get_or_insert(now);
            if now.duration_since(*since) >= Duration::from_secs(3) { video_ms += dt; }
            if session.is_playing() {
                session.pause();
                session.set_buffering(true);
                holds += 1;
                observe(&session, "continuous_held", video_ms, start.elapsed());
            }
            if session.is_buffering() { session.request_preparation_at_ms(video_ms); }
        } else {
            hold_since = None;
            if session.is_buffering() {
                session.play_at(video_ms);
                observe(&session, "continuous_resumed", video_ms, start.elapsed());
            }
            video_ms += dt;
        }
        output.fill(0.0);
        fill_f32(&session.shared, 2, &mut output);
        if output.iter().any(|v| v.abs() > 1e-5) { audible += 1; }
        if last_log.elapsed() >= Duration::from_secs(1) {
            observe(&session, "continuous_tick", video_ms, start.elapsed());
            last_log = Instant::now();
        }
        next_callback += Duration::from_secs_f64(512.0 / 48_000.0);
        std::thread::sleep(next_callback.saturating_duration_since(Instant::now()));
        if Instant::now().duration_since(next_callback) > Duration::from_millis(20) {
            next_callback = Instant::now();
        }
    }
    let stats = session.stream_stats();
    eprintln!("{}", json!({"probe":"continuous_summary", "elapsed_ms":start.elapsed().as_secs_f64()*1000.0,
        "video_ms":video_ms, "audio_ms":session.playhead_ms(), "audible_blocks":audible,
        "holds":holds, "underruns":stats.underruns, "callback_count":stats.callback_count,
        "callback_mean_ns":stats.callback_mean_ns, "callback_max_ns":stats.callback_max_ns}));
    assert!(audible > 10, "simulated output did not continue");
    assert!(session.playhead_ms() > 5_000.0, "audio did not cross a preparation window");
}


/// Run source analysis concurrently with the same audio worker and headless
/// output path. Records contention without opening an OS device.
#[test]
#[ignore = "requires OCTAVIUS_AUDIO_PROBE local media"]
fn concurrent_waveform_and_transport_probe() {
    use std::sync::{Arc, atomic::AtomicBool};
    use ner_audio::analysis::channel_waveform::decode_range_to_channel_waveform;
    let path = source();
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = Arc::clone(&stop);
    let worker_path = path.clone();
    let analysis = std::thread::spawn(move || {
        let start = Instant::now();
        let mut windows = 0;
        while windows < 10 && !worker_stop.load(Ordering::Relaxed) {
            let from = windows as f64 * 10.0;
            let result = decode_range_to_channel_waveform(&worker_path, from, from + 10.0, 100,
                &|| worker_stop.load(Ordering::Relaxed));
            if result.is_err() { break; }
            windows += 1;
        }
        (windows, start.elapsed())
    });
    let start = Instant::now();
    let mut session = AudioSession::create_from_snapshot(source_snapshot(&path, None), Path::new("."), 0.0).unwrap();
    let install_ms = start.elapsed().as_secs_f64() * 1000.0;
    session.arm_transport(true);
    let mut audible = 0;
    while start.elapsed() < Duration::from_secs(10) {
        let out = session.render_into(2, 4800);
        if out.iter().any(|v| v.abs() > 1e-5) { audible += 1; }
        std::thread::sleep(Duration::from_millis(100));
    }
    stop.store(true, Ordering::Relaxed);
    let (windows, analysis_elapsed) = analysis.join().unwrap();
    let stats = session.stream_stats();
    eprintln!("{}", json!({"probe":"concurrent_waveform_summary", "install_ms":install_ms,
        "analysis_windows":windows, "analysis_ms":analysis_elapsed.as_secs_f64()*1000.0,
        "audible_blocks":audible, "underruns":stats.underruns, "queue_frames":stats.occupancy_frames}));
    assert!(audible > 0);
    assert!(windows > 0);
}


/// Compare the shared streaming export mixer across the same source split.
#[test]
#[ignore = "requires OCTAVIUS_AUDIO_PROBE local media"]
fn split_export_audio_probe() {
    let path = source();
    let mixer = ner_audio::AudioMixer::new(48_000, 2);
    let render = |split| {
        let mut snapshot = source_snapshot(&path, split);
        snapshot.duration_ms = 30_000.0;
        snapshot.end_frame = 900;
        snapshot.total_frames = 900;
        let last = snapshot.clips.last_mut().unwrap();
        last.trim.to = 30_000.0;
        last.display.to = 30_000.0;
        let mut samples = Vec::new();
        let stats = mixer.render_audio_streaming(&snapshot, Path::new("."), None, 4800, &|| false,
            &mut |chunk| { samples.extend_from_slice(chunk); Ok(()) }).unwrap();
        assert!(stats.failures.is_empty());
        (samples, stats)
    };
    let (whole, _) = render(None);
    let (split, _) = render(Some(13_200.0));
    let n = whole.len().min(split.len());
    let boundary = (13.2 * 48_000.0 * 2.0) as usize;
    let mut square = 0.0_f64;
    let mut peak = 0.0_f32;
    let mut count = 0;
    for i in 0..n {
        if i.abs_diff(boundary) < 4096 { continue; }
        let d = (whole[i] - split[i]).abs();
        peak = peak.max(d);
        square += f64::from(d).powi(2);
        count += 1;
    }
    let rms = (square / count as f64).sqrt();
    eprintln!("{}", json!({"probe":"split_export", "whole_samples":whole.len(), "split_samples":split.len(),
        "rms_difference_outside_boundary":rms, "peak_difference_outside_boundary":peak}));
    assert!(n > 0 && rms < 0.002, "split export differs from unsplit away from the boundary");
}


/// Match the desktop's 48 kHz stereo PCM extraction and compare source ranges.
/// The short-lived fixture is written only to a newly created temporary folder.
#[test]
#[ignore = "requires OCTAVIUS_AUDIO_PROBE local media and ffmpeg"]
fn extracted_wav_waveform_probe() {
    use ner_audio::analysis::channel_waveform::decode_range_to_channel_waveform;
    let path = source();
    let dir = std::env::temp_dir().join(format!("octavius-waveform-probe-{}-{}",
        std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir(&dir).unwrap();
    let wav = dir.join("extracted.wav");
    let status = std::process::Command::new(ner_decoder::find_ffmpeg().unwrap())
        .args(["-hide_banner", "-loglevel", "error", "-n", "-i"]).arg(path)
        .args(["-t", "30", "-vn", "-af", ner_decoder::AUDIO_TIMESTAMP_FILTER, "-c:a", "pcm_s16le", "-ar", "48000", "-ac", "2"]).arg(&wav)
        .status().unwrap();
    assert!(status.success());
    let decode = |from, to| decode_range_to_channel_waveform(&wav, from, to, 100, &|| false).unwrap();
    let whole = decode(0.0, 30.0);
    let left = decode(0.0, 13.2);
    let right = decode(13.2, 30.0);
    let joined: Vec<_> = left.buckets.iter().chain(&right.buckets).collect();
    assert_eq!(whole.buckets.len(), joined.len());
    let mut max_diff = 0.0_f32;
    for (a, b) in whole.buckets.iter().zip(joined) {
        for (a, b) in a.iter().zip(b.iter()) {
            max_diff = max_diff.max((a.min - b.min).abs()).max((a.max - b.max).abs()).max((a.rms() - b.rms()).abs());
        }
    }
    eprintln!("{}", json!({"probe":"extracted_wav_split", "rate":whole.sample_rate,
        "channels":whole.channels, "max_difference":max_diff, "fixture":wav}));
    assert!(max_diff < 1e-4, "extracted WAV split must match source buckets");
}
