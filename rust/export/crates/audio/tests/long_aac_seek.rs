use ner_audio::{AudioDecoderPolicy, AudioMixer};
use std::process::Command;
use std::time::Instant;

struct Fixture(std::path::PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.0.join("long.m4a"));
        let _ = std::fs::remove_dir(&self.0);
    }
}

#[test]
#[ignore = "generates and decodes a ten-minute AAC fixture"]
fn long_aac_seek_matches_independent_decode() {
    let ffmpeg = ner_decoder::find_ffmpeg().expect("pinned ffmpeg");
    let name = format!("octavius-aac-{}-{}", std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
    let root = std::env::temp_dir().join(name);
    std::fs::create_dir(&root).unwrap();
    let dir = Fixture(root);
    let path = dir.0.join("long.m4a");
    let status = Command::new(&ffmpeg).args(["-v", "error", "-f", "lavfi", "-i",
        "aevalsrc=0.2*sin(2*PI*(440*t+0.07*t*t)):s=44100:d=600", "-c:a", "aac", "-b:a", "128k", "-n"])
        .arg(&path).status().unwrap();
    assert!(status.success());
    let started = Instant::now();
    let (decoded, origin, report) = AudioMixer::new(44_100, 1)
        .decode_audio_range_with_policy(&path, 590_000.0, Some(591_000.0), AudioDecoderPolicy::Auto).unwrap();
    let elapsed = started.elapsed();
    let reference = Command::new(&ffmpeg).args(["-v", "error", "-i"]).arg(&path)
        .args(["-ss", "590", "-t", "1", "-ac", "1", "-ar", "44100", "-f", "f32le", "-"])
        .output().unwrap();
    assert!(reference.status.success());
    let expected: Vec<f32> = reference.stdout.chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    assert_eq!((decoded.sample_rate, decoded.channels), (44_100, 1));
    assert_eq!(decoded.samples.len(), expected.len());
    let rmse = (decoded.samples.iter().zip(&expected).map(|(a, b)| f64::from(a - b).powi(2)).sum::<f64>()
        / expected.len() as f64).sqrt();
    println!("AAC 590s seek backend={} origin={origin} elapsed_ms={} samples={} rmse={rmse}",
        report.backend, elapsed.as_millis(), expected.len());
    assert!(rmse < 0.0001, "AAC seek sample mismatch {rmse}");
}
