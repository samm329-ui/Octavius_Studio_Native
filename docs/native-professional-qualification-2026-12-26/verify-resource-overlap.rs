use ner_protocol::{export_config::ExportConfiguration, messages::{AudioCodec, ExportSettings},
    rendering_profile::RenderingProfile, snapshot::{ExportSnapshot, SNAPSHOT_VERSION}};
use ner_runtime::{run_export_job, NullSink, PipelineInput};
use ner_snapshot::ProjectState;
use serde_json::json;
use std::{path::PathBuf, time::Instant};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use tokio_util::sync::CancellationToken;

async fn job(dir: PathBuf, index: usize) {
    let settings = ExportSettings { width:640, height:360, fps:30, fps_num:30, fps_den:1,
        audio:AudioCodec::None, rendering_profile:RenderingProfile::Rgba8Fast, ..Default::default() };
    let config = ExportConfiguration::from_settings(&settings,640,360);
    let snapshot:ExportSnapshot = serde_json::from_value(json!({
        "version":SNAPSHOT_VERSION,"evaluator_version":2,"scene_revision":1,"id":"resource-audit",
        "fps":30,"width":640,"height":360,"duration_ms":4000,"start_frame":0,"end_frame":120,"total_frames":120,
        "tracks":[{"id":"v1","type":"video","clip_ids":["a"]}],
        "clips":[{"id":"a","name":"a","type":"video","track_id":"v1",
            "display":{"from":0,"to":4000},"trim":{"from":0,"to":4000},
            "details":{"src":dir.join("source.mp4").to_string_lossy()}}]
    })).unwrap();
    let state = ProjectState::from_snapshot(snapshot.clone()).unwrap();
    let input = PipelineInput { job_id:format!("resource-{index}"), snapshot, state,
        settings:config.to_settings(), config:Some(config), assets_dir:dir.clone(),
        output_path:dir.join(format!("output-{index}.mp4")), diagnostic:false, matte_provider:None };
    let start = Instant::now();
    let result = run_export_job(input,&NullSink,&CancellationToken::new()).await;
    println!("job={index} elapsed_ms={} result={result:?}", start.elapsed().as_millis());
    assert!(result.is_ok());
}

#[tokio::main]
async fn main() {
    let dir = PathBuf::from(std::env::args_os().nth(1).unwrap());
    let mode = std::env::args().nth(2).unwrap();
    let start = Instant::now();
    if mode == "mixed" {
        let stop = Arc::new(AtomicBool::new(false));
        let ready = Arc::new(AtomicBool::new(false));
        let wave_stop = stop.clone();
        let wave_ready = ready.clone();
        let path = dir.join("wave.wav");
        let wave = tokio::task::spawn_blocking(move || {
            let mut completed = 0;
            wave_ready.store(true, Ordering::Release);
            while !wave_stop.load(Ordering::Acquire) {
                let result = ner_audio::analysis::channel_waveform::decode_range_to_channel_waveform(
                    &path, 0.0, 60.0, 1000, &|| wave_stop.load(Ordering::Acquire));
                match result {
                    Ok(level) => { assert!(!level.buckets.is_empty()); completed += 1; }
                    Err(_) if wave_stop.load(Ordering::Acquire) => break,
                    Err(e) => panic!("waveform failed: {e}"),
                }
            }
            completed
        });
        while !ready.load(Ordering::Acquire) { tokio::task::yield_now().await; }
        job(dir,0).await;
        stop.store(true, Ordering::Release);
        println!("waveform_passes={}", wave.await.unwrap());
    } else if mode == "single" {
        job(dir,0).await;
    } else if mode == "concurrent" {
        let a = tokio::spawn(job(dir.clone(),0));
        let b = tokio::spawn(job(dir,1));
        a.await.unwrap(); b.await.unwrap();
    } else {
        job(dir.clone(),0).await; job(dir,1).await;
    }
    println!("total_elapsed_ms={} counters={:?}", start.elapsed().as_millis(), ner_runtime::profile::counter_snapshot());
}
