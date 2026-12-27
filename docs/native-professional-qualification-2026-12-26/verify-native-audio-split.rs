// Render a synthetic stereo fixture through the native streaming mixer.
use ner_audio::AudioMixer;
use ner_protocol::snapshot::ExportSnapshot;
use serde_json::json;
use std::path::Path;

fn write_fixture(path: &Path, rate: u32) {
    let frames = rate as usize;
    let mut bytes = Vec::with_capacity(44 + frames * 4);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + frames as u32 * 4).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&rate.to_le_bytes());
    bytes.extend_from_slice(&(rate * 4).to_le_bytes());
    bytes.extend_from_slice(&4u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(frames as u32 * 4).to_le_bytes());
    for n in 0..frames {
        let t = n as f64 / rate as f64;
        let l = if n == frames / 2 { 24000 } else { (9000.0 * (t * 440.0 * std::f64::consts::TAU).sin()) as i16 };
        let r = if n == frames / 2 + 1 { -24000 } else { (7000.0 * (t * 713.0 * std::f64::consts::TAU).sin()) as i16 };
        bytes.extend_from_slice(&l.to_le_bytes());
        bytes.extend_from_slice(&r.to_le_bytes());
    }
    std::fs::write(path, bytes).unwrap();
}

fn render(path: &Path, split: Option<f64>, fades: bool) -> Vec<f32> {
    let clip = |id: &str, from: f64, to: f64| {
        let mut clip = json!({
            "id": id, "type": "audio", "track_id": "a1",
            "display": {"from": from, "to": to}, "trim": {"from": from, "to": to},
            "details": {"src": path.to_string_lossy(), "nativePath": path.to_string_lossy(), "volume": 100.0}
        });
        if fades {
            clip["details"]["fadeInMs"] = json!(100.0);
            clip["details"]["fadeOutMs"] = json!(100.0);
        }
        clip
    };
    let clips = match split {
        Some(at) => vec![clip("left", 0.0, at), clip("right", at, 1000.0)],
        None => vec![clip("whole", 0.0, 1000.0)],
    };
    let snapshot: ExportSnapshot = serde_json::from_value(json!({
        "version":1,"evaluator_version":1,"scene_revision":1,"id":"audit",
        "fps":30.0,"width":1920,"height":1080,"duration_ms":1000.0,
        "start_frame":0,"end_frame":30,"total_frames":30,
        "tracks":[{"id":"a1","type":"audio"}],"clips":clips
    })).unwrap();
    let mut output = Vec::new();
    let stats = AudioMixer::new(48_000, 2).render_audio_streaming(
        &snapshot, Path::new("."), None, 1024, &|| false,
        &mut |chunk| { output.extend_from_slice(chunk); Ok(()) },
    ).unwrap();
    assert!(stats.failures.is_empty(), "{:?}", stats.failures);
    output
}

fn main() {
    let dir = std::path::PathBuf::from(std::env::args_os().nth(1).expect("new fixture directory"));
    std::fs::create_dir(&dir).unwrap();
    for rate in [44_100, 48_000] {
        let path = dir.join(format!("stereo-{rate}.wav"));
        write_fixture(&path, rate);
        let whole = render(&path, None, false);
        let signal_peak = whole.iter().fold(0.0_f32, |p, v| p.max(v.abs()));
        assert_eq!(whole.len(), 96_000);
        assert!(signal_peak > 0.01, "fixture must produce audible signal");
        for split in [500.0, 503.0] {
            let pieces = render(&path, Some(split), false);
            assert_eq!(whole.len(), pieces.len());
            let boundary = (split * 48.0) as usize * 2;
            let mut peak = 0.0_f32;
            let mut square = 0.0_f64;
            let mut boundary_peak = 0.0_f32;
            let count = whole.len().min(pieces.len());
            for i in 0..count {
                let d = (whole[i] - pieces[i]).abs();
                peak = peak.max(d);
                square += f64::from(d).powi(2);
                if i.abs_diff(boundary) < 1024 { boundary_peak = boundary_peak.max(d); }
            }
            println!("source={rate} split_ms={split} signal_peak={signal_peak:.8} whole_samples={} split_samples={} peak={peak:.8} rms={:.8} boundary_peak={boundary_peak:.8}",
                whole.len(), pieces.len(), (square / count as f64).sqrt());
            assert!(!whole.is_empty() && !pieces.is_empty());
        }
        let faded_whole = render(&path, None, true);
        let faded_pieces = render(&path, Some(500.0), true);
        assert_eq!(faded_whole.len(), faded_pieces.len());
        let boundary = 48_000usize;
        let peak = (boundary-2048..boundary+2048).fold(0.0_f32, |p,i| p.max((faded_whole[i]-faded_pieces[i]).abs()));
        println!("source={rate} copied_fades boundary_peak_difference={peak:.8}");
        assert!(peak > 0.01, "copied fades should reveal the split boundary behavior");
    }
}
