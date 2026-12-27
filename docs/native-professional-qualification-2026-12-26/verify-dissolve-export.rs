use ner_protocol::{export_config::ExportConfiguration, messages::{AudioCodec, ExportSettings},
    rendering_profile::RenderingProfile, snapshot::{ExportSnapshot, SNAPSHOT_VERSION}};
use ner_runtime::{run_export_job, NullSink, PipelineInput};
use ner_snapshot::ProjectState;
use ner_decoder::AssetStore;
use ner_evaluation::{CancellationToken as EvalCancellationToken, EvaluationEngine, FrameContext};
use ner_renderer::RenderPipeline;
use serde_json::json;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() {
    let dir = PathBuf::from(std::env::args_os().nth(1).unwrap());
    let profile = if std::env::var_os("OCTAVIUS_DISSOLVE_QUALITY").is_some() {
        RenderingProfile::Rgba16FloatQuality
    } else { RenderingProfile::Rgba8Fast };
    let settings = ExportSettings { width:64, height:36, fps:24, fps_num:24, fps_den:1,
        audio:AudioCodec::None, rendering_profile:profile, ..Default::default() };
    let config = ExportConfiguration::from_settings(&settings,64,36);
    config.validate().unwrap();
    let clip = |id:&str, from:f64, to:f64, trim_from:f64, trim_to:f64| json!({
        "id":id,"name":id,"type":"video","track_id":"v1",
        "display":{"from":from,"to":to},"trim":{"from":trim_from,"to":trim_to},
        "transform":{"x":0,"y":0,"scale_x":1,"scale_y":1,"rotate":0,"opacity":1,
            "flip_x":false,"flip_y":false,"anchor_x":0.5,"anchor_y":0.5},
        "details":{"src":dir.join(format!("{id}.mkv")).to_string_lossy()}
    });
    let snapshot:ExportSnapshot = serde_json::from_value(json!({
        "version":SNAPSHOT_VERSION,"evaluator_version":2,"scene_revision":1,
        "id":"dissolve-audit","fps":24,"width":64,"height":36,"duration_ms":4000,
        "start_frame":0,"end_frame":96,"total_frames":96,
        "tracks":[{"id":"v1","type":"video","clip_ids":["a","b"]}],
        "clips":[clip("a",0.0,2000.0,0.0,4700.0),clip("b",2000.0,4000.0,1500.0,4000.0)],
        "transitions":[{"id":"tr1","kind":"ocx-cross-dissolve","family":"dissolve",
            "shader":"ocx-cross-dissolve","outgoing_clip_id":"a","incoming_clip_id":"b",
            "duration_ms":500,"alignment":"center","easing":"linear","reverse":false,"placement":"BETWEEN"}]
    })).unwrap();
    let mut snapshot = snapshot;
    if std::env::var_os("OCTAVIUS_DISSOLVE_SINGLE").is_some() {
        snapshot.start_frame = 45;
        snapshot.end_frame = 46;
        snapshot.total_frames = 1;
    }
    let state = ProjectState::from_snapshot(snapshot.clone()).unwrap();
    if std::env::var_os("OCTAVIUS_DISSOLVE_DECODE_ONLY").is_some() {
        use ner_decoder::{FrameProvider, StreamingVideoProvider};
        {
            let reference = StreamingVideoProvider::open_blocking(&dir.join("b.mkv")).unwrap();
            let frame = reference.get_canonical_frame(1500.0).unwrap();
            println!("fresh_reference requested_ms=1500 pts_us={:?} first_pixel={:?}",
                frame.descriptor.timestamp.map(|t| t.pts), &frame.data[..8]);
        }
        let provider = StreamingVideoProvider::open_blocking(&dir.join("b.mkv")).unwrap();
        for index in 0..96 {
            let ctx = FrameContext { frame_index:index, time_ms:index as f64 * 1000.0 / 24.0,
                fps:24.0, width:64, height:36, cancellation:EvalCancellationToken::new(), measurer:None };
            let frame = EvaluationEngine::new().evaluate(&state, &ctx);
            let Some(media) = frame.clips.iter().find(|c| c.clip_id == "b").and_then(|c| c.media.as_ref()) else { continue };
            let time = media.local_time_ms;
            let start = std::time::Instant::now();
            match provider.get_canonical_frame(time) {
                Ok(frame) => println!("index={index} source_ms={time:.3} returned_pts_us={:?} format={:?} bytes={} first_pixel={:?} elapsed_ms={:.2}",
                    frame.descriptor.timestamp.map(|t| t.pts), frame.descriptor.format, frame.data.len(),
                    &frame.data[..8], start.elapsed().as_secs_f64()*1000.0),
                Err(e) => { eprintln!("index={index} source_ms={time:.3} error={e}"); std::process::exit(3); }
            }
        }
        return;
    }
    if std::env::var_os("OCTAVIUS_DISSOLVE_SINGLE").is_some() {
        let ctx = FrameContext { frame_index:0, time_ms:1875.0, fps:24.0, width:64, height:36,
            cancellation:EvalCancellationToken::new(), measurer:None };
        let frame = EvaluationEngine::new().evaluate(&state, &ctx);
        for clip in &frame.clips {
            println!("evaluated_clip={} opacity={} transition_kind={:?}",
                clip.clip_id, clip.transition_opacity, clip.transition_kind);
        }
        let mut assets = AssetStore::new(dir.clone());
        let providers = ner_runtime::provider_map::build_provider_map(&mut assets, &state).await;
        assert!(providers.failed.is_empty(), "provider errors: {:?}", providers.failed);
        let mut pipeline = RenderPipeline::with_backend_profile(64, 36, None, profile).await.unwrap();
        if profile.is_quality() { pipeline.set_readback_enabled(false); }
        let graph = pipeline.graph_for(&frame).unwrap();
        std::fs::write(dir.join("graph.json"), serde_json::to_vec_pretty(&graph).unwrap()).unwrap();
        let (rendered, _, backend) = pipeline.render_frame_timed(&frame, &providers.providers).unwrap();
        let rendered = if profile.is_quality() { pipeline.export_boundary_rgba8(&rendered).unwrap() } else { rendered };
        let center = (18 * 64 + 32) * 4;
        println!("reconstructed_backend={} pre_encoder_rgba={:?}", backend.as_str(), &rendered.rgba[center..center+4]);
    }
    let input = PipelineInput { job_id:"dissolve-audit".into(), snapshot, state,
        settings:config.to_settings(), config:Some(config), assets_dir:dir.clone(),
        output_path:dir.join("output.mp4"), diagnostic:false, matte_provider:None };
    let result = run_export_job(input,&NullSink,&CancellationToken::new()).await;
    println!("export_result={result:?}");
    for counter in ner_runtime::profile::counter_snapshot() {
        if counter.name.starts_with("backend.") {
            println!("{}={}", counter.name, counter.value);
        }
    }
    if result.is_err() { std::process::exit(2); }
}
