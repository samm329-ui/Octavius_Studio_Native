//! Stage 0 device-side validation: capture the default Windows output endpoint
//! through WASAPI loopback while the real AudioSession streams to it.
//!
//! This is intentionally ignored and feature-gated. It needs a real output
//! device, the `audio-device` feature, and exclusive use of the machine's audio
//! output for the measurement window. It does not replace the session-consumer
//! capture test (`stage0_audio_output_capture_27m`); it answers the separate
//! question of whether correct PCM reaches the physical output endpoint.
//!
//! Run:
//!   cargo test -j 1 -p octavius-playback --features audio-device \
//!     --test wasapi_loopback_test -- --ignored --nocapture

#![cfg(all(feature = "audio-device", windows))]

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use octavius_playback::audio_chain::{
    project_with_audio_clip, synthesize_sine, temp_assets, write_wav,
};
use octavius_playback::audio_session::AudioSession;
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0f32, |m, &s| m.max(s.abs()))
}

fn dominant_hz(left: &[f32], sample_rate: u32) -> f64 {
    let crossings = left
        .windows(2)
        .filter(|w| (w[0] <= 0.0) != (w[1] <= 0.0))
        .count();
    crossings as f64 * (sample_rate as f64 / 2.0) / left.len().max(1) as f64
}

#[test]
#[ignore = "requires a real Windows output device and audible loopback capture"]
fn stage0_wasapi_loopback_captures_the_real_device_output() {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .expect("no default Windows output device");
    let supported = device
        .default_output_config()
        .expect("default output config unavailable");
    assert_eq!(
        supported.sample_format(),
        cpal::SampleFormat::F32,
        "this loopback harness supports the mixer's usual f32 endpoint; the \
         endpoint reported {:?}, so re-run on a default f32 device or extend \
         the harness",
        supported.sample_format()
    );
    let sample_rate = supported.sample_rate().0;
    let channels = supported.channels() as usize;
    let config: cpal::StreamConfig = supported.into();

    let captured = Arc::new(Mutex::new(Vec::<f32>::new()));
    let capture_error = Arc::new(Mutex::new(None::<String>));
    let captured_cb = Arc::clone(&captured);
    let error_cb = Arc::clone(&capture_error);

    // cpal's WASAPI host transparently enables AUDCLNT_STREAMFLAGS_LOOPBACK when
    // an output endpoint is passed to build_input_stream.
    let capture = device
        .build_input_stream(
            &config,
            move |data: &[f32], _| {
                if let Ok(mut out) = captured_cb.lock() {
                    out.extend_from_slice(data);
                }
            },
            move |error| {
                if let Ok(mut slot) = error_cb.lock() {
                    *slot = Some(error.to_string());
                }
            },
            None,
        )
        .expect("build WASAPI loopback input stream");
    capture.play().expect("start WASAPI loopback stream");

    let dir = temp_assets("stage0-wasapi-loopback");
    let samples = synthesize_sine(3_000.0, 48_000, 440.0, 440.0, 0.25);
    write_wav(&dir.join("loopback-tone.wav"), &samples, 48_000, 2).unwrap();
    let project = project_with_audio_clip(
        &dir,
        "loopback-tone.wav",
        3_000.0,
        json!({ "src": "loopback-tone.wav", "volume": 100.0 }),
    );

    let mut session = AudioSession::create(&project, &dir).expect("create AudioSession");
    session.play_at(500.0);
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut opened = false;
    while Instant::now() < deadline {
        if session.stream_stats().device_status == 1 {
            opened = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(opened, "the real cpal output stream never opened");
    std::thread::sleep(Duration::from_millis(1_500));
    session.pause();
    std::thread::sleep(Duration::from_millis(150));
    drop(session);
    drop(capture);

    assert!(
        capture_error.lock().unwrap().is_none(),
        "WASAPI loopback reported an error: {:?}",
        capture_error.lock().unwrap()
    );
    let raw = captured.lock().unwrap();
    assert!(
        raw.len() >= (sample_rate as usize / 2) * channels,
        "loopback captured only {} interleaved samples",
        raw.len()
    );
    let left: Vec<f32> = raw.chunks_exact(channels).map(|frame| frame[0]).collect();
    let level = peak(&left);
    assert!(
        level > 0.005,
        "WASAPI loopback captured silence (peak {level}); the output endpoint \
         may be muted, not the default device, or loopback capture is blocked"
    );

    let onset = left
        .iter()
        .position(|sample| sample.abs() > 0.005)
        .expect("level check found an onset");
    let start = (onset + sample_rate as usize / 25).min(left.len());
    let end = (start + sample_rate as usize / 4).min(left.len());
    let segment = &left[start..end];
    let hz = dominant_hz(segment, sample_rate);
    eprintln!(
        "STAGE0_WASAPI loopback rate={sample_rate} channels={channels} \
         captured_frames={} peak={level:.3} hz={hz:.1} expected=440.0",
        left.len()
    );
    assert!(
        (hz - 440.0).abs() <= 12.0,
        "WASAPI loopback tone was {hz:.1} Hz, expected 440.0 Hz"
    );
}
