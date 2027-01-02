//! Headless AudioSession qualification. This does not open an audio device.
//! Set OCTAVIUS_LIVE_AUDIO_READER=gstreamer and OCTAVIUS_AUDIO_DIAGNOSTICS=1
//! before launch to capture publication, cancellation and adoption events.
use anyhow::{bail, Result};
use octavius_playback::{
    audio_chain::{project_with_audio_clip, synthesize_sine, temp_assets, write_wav},
    audio_session::AudioSession,
};
use serde_json::json;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

struct Fixture(PathBuf);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.0.join("source.wav"));
        let _ = std::fs::remove_dir(&self.0);
    }
}

fn wait_ready(session: &AudioSession, ms: f64) -> Option<f64> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(10) {
        if session.audio_ready_at_ms(ms) {
            return Some(start.elapsed().as_secs_f64() * 1000.0);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let iterations: usize = args.first().map(|s| s.parse()).transpose()?.unwrap_or(100);
    let clips: usize = args.get(1).map(|s| s.parse()).transpose()?.unwrap_or(1);
    if iterations == 0 || clips == 0 || clips > 16 {
        bail!("use positive iterations and 1..16 clips");
    }
    let fixture = Fixture(temp_assets("live-reader-stress"));
    // Optional independent, read-only source files, each at least 60 s long.
    let sources: Vec<PathBuf> = match std::env::var("OCTAVIUS_STRESS_SOURCES") {
        Ok(value) => {
            let paths: Vec<PathBuf> = serde_json::from_str(&value)?;
            if paths.is_empty() { bail!("OCTAVIUS_STRESS_SOURCES must not be empty"); }
            let cwd = std::env::current_dir()?;
            let paths = paths.into_iter().map(|p| if p.is_absolute() { p } else { cwd.join(p) }).collect::<Vec<_>>();
            if paths.iter().any(|p| !p.is_file()) { bail!("stress source does not exist"); }
            paths
        }
        Err(_) => {
            let samples = synthesize_sine(60_000.0, 48_000, 440.0, 660.0, 0.25);
            write_wav(&fixture.0.join("source.wav"), &samples, 48_000, 2)?;
            vec![fixture.0.join("source.wav")]
        }
    };
    let first = sources[0].to_string_lossy().into_owned();
    let mut project = project_with_audio_clip(
        &fixture.0,
        &first,
        60_000.0,
        json!({"src":first, "nativePath":first, "volume":100}),
    );
    let template = project.clips["c1"].clone();
    for i in 1..clips {
        let id = format!("c{}", i + 1);
        let mut clip = template.clone();
        clip.id = id.clone();
        let src = sources[i % sources.len()].to_string_lossy().into_owned();
        clip.details = json!({"src":src, "nativePath":src, "volume":100});
        project.clips.insert(id.clone(), clip);
        project.tracks.get_mut("a1").unwrap().clip_ids.push(id);
    }
    let began = Instant::now();
    let mut session = AudioSession::create_at(&project, &fixture.0, 0.0)?;
    println!(
        "{}",
        json!({"event":"session_created", "clips":clips,
        "elapsed_ms":began.elapsed().as_secs_f64()*1000.0, "readiness":session.prep_readiness()})
    );
    let mut failures = 0;
    let expect_deferred = std::env::var_os("OCTAVIUS_STRESS_EXPECT_DEFERRED").is_some();
    if expect_deferred {
        let dir = PathBuf::from(std::env::var_os("OCTAVIUS_STRESS_RECOVERY_DIR")
            .expect("recovery controller required"));
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if ner_protocol::resource_pressure::last_allocation_pressure()
                .is_some_and(|p| p.tag == "gst_live_reader_job_limit") { break; }
            if Instant::now() > deadline { bail!("reader did not report deferred pressure"); }
            std::thread::sleep(Duration::from_millis(10));
        }
        std::fs::write(dir.join("pressure-observed"), "0")?;
        while !dir.join("pressure-released").is_file() {
            if Instant::now() > deadline { bail!("recovery controller timed out"); }
            std::thread::sleep(Duration::from_millis(10));
        }
        println!("{}", json!({"event":"deferred_pressure_released"}));
    }
    for i in 0..iterations {
        // Alternate distant and adjacent windows, then replace some requests
        // before they finish. Edits exercise the same session ownership path.
        let target = match i % 4 {
            0 => 55_000.0,
            1 => 2_000.0,
            2 => 40_000.0,
            _ => 7_000.0,
        };
        let t = Instant::now();
        session.seek_ms(target);
        if i % 3 == 0 {
            session.set_clip_volume("c1", 80.0 + (i % 20) as f64)?;
        }
        if i % 5 == 0 {
            std::thread::sleep(Duration::from_millis(2));
            session.seek_ms(target + 500.0);
        }
        let final_target = if i % 5 == 0 { target + 500.0 } else { target };
        let ready_ms = wait_ready(&session, final_target);
        if ready_ms.is_none() {
            failures += 1;
        }
        println!(
            "{}",
            json!({"event":"seek", "iteration":i, "target_ms":final_target,
            "ready_ms":ready_ms, "elapsed_ms":t.elapsed().as_secs_f64()*1000.0,
            "readiness":session.prep_readiness()})
        );
        // Qualification-only rendezvous. The controller raises the Windows job
        // limit before releasing us, so subsequent seeks use the same session.
        if i == 1 && !expect_deferred {
            if let Some(dir) = std::env::var_os("OCTAVIUS_STRESS_RECOVERY_DIR") {
                let dir = PathBuf::from(dir);
                std::fs::write(dir.join("pressure-observed"), failures.to_string())?;
                let deadline = Instant::now() + Duration::from_secs(30);
                while !dir.join("pressure-released").is_file() {
                    if Instant::now() > deadline {
                        bail!("recovery controller timed out");
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                println!("{}", json!({"event":"pressure_released"}));
            }
        }
    }
    println!(
        "{}",
        json!({"event":"summary", "iterations":iterations,"failures":failures})
    );
    drop(session);
    if failures > 0 {
        bail!("{failures} seek readiness timeouts");
    }
    Ok(())
}
