use ner_protocol::{export_config::ExportConfiguration, messages::{AudioCodec, ColorRange, Container,
    ExportSettings, VideoCodec}, rendering_profile::RenderingProfile,
    snapshot::{ExportSnapshot, SNAPSHOT_VERSION}};
use ner_runtime::{run_export_job, NullSink, PipelineInput};
use ner_snapshot::ProjectState;
use ner_decoder::AssetStore;
use ner_evaluation::{CancellationToken as EvalCancellationToken, EvaluationEngine, FrameContext};
use ner_renderer::RenderPipeline;
use serde_json::json;
use std::{collections::HashSet, path::PathBuf};
use tokio_util::sync::CancellationToken;

#[tokio::main(worker_threads = 2)]
async fn main() {
    let dir=PathBuf::from(std::env::args_os().nth(1).unwrap());
    let codec=std::env::args().nth(2).unwrap();
    let height:u32=std::env::var("OCTAVIUS_DEPTH_HEIGHT").unwrap_or_else(|_|"128".into()).parse().unwrap();
    let (video,container,ext)=match codec.as_str() {
        "prores"|"prores_limited"=>(VideoCodec::Prores422Hq,Container::Mov,"mov"),
        "hevc"=>(VideoCodec::H265,Container::Mp4,"mp4"),
        "dnxhr"=>(VideoCodec::DnxHr,Container::Mov,"mov"),
        _=>panic!("unknown codec")
    };
    let profile=RenderingProfile::Rgba16FloatQuality;
    let mut settings=ExportSettings{width:1024,height,fps:30,fps_num:30,fps_den:1,
        codec:video,container,audio:AudioCodec::None,rendering_profile:profile,..Default::default()};
    if codec=="prores_limited" {settings.color_range=ColorRange::Limited;}
    let config=ExportConfiguration::from_settings(&settings,1024,height);
    println!("config {codec} validate={:?}",config.validate());
    println!("range requested={:?} roundtrip={:?}",settings.color_range,config.to_settings().color_range);
    if config.validate().is_err() { return; }
    if std::env::var_os("OCTAVIUS_DEPTH_CONFIG_ONLY").is_some() { return; }
    let snapshot:ExportSnapshot=serde_json::from_value(json!({
        "version":SNAPSHOT_VERSION,"evaluator_version":2,"scene_revision":1,
        "id":"depth","name":"depth","fps":30,"width":1024,"height":height,
        "duration_ms":100,"start_frame":0,"end_frame":3,"total_frames":3,
        "tracks":[{"id":"v1","type":"video","clip_ids":["ramp"]}],
        "clips":[{"id":"ramp","name":"ramp","type":"video","track_id":"v1",
            "display":{"from":0,"to":100},"trim":{"from":0,"to":100},
            "transform":{"x":0,"y":0,"scale_x":1,"scale_y":1,"rotate":0,"opacity":1,
                "flip_x":false,"flip_y":false,"anchor_x":0.5,"anchor_y":0.5},
            "details":{"src":dir.join("ramp.mkv").to_string_lossy()}}]
    })).unwrap();
    let state=ProjectState::from_snapshot(snapshot.clone()).unwrap();
    let mut assets=AssetStore::new(dir.clone());
    let providers=ner_runtime::provider_map::build_provider_map(&mut assets,&state).await;
    assert!(providers.failed.is_empty(),"{:?}",providers.failed);
    let source=dir.join("ramp.mkv").to_string_lossy().into_owned();
    let canonical=providers.providers[&source].get_canonical_frame(0.0).unwrap();
    let bpp=canonical.data.len()/(1024*height as usize);
    let levels:HashSet<_>=if bpp==8 {
        canonical.data.chunks_exact(8).map(|p|u16::from_le_bytes([p[0],p[1]])).collect()
    } else {
        canonical.data.chunks_exact(4).map(|p|p[0] as u16*257).collect()
    };
    println!("canonical format={:?} red_levels={}",canonical.descriptor.format,levels.len());
    let working=canonical.to_working().unwrap();
    let half:HashSet<_>=working.data.chunks_exact(8).map(|p|u16::from_le_bytes([p[0],p[1]])).collect();
    println!("working binary16_red_levels={}",half.len());
    let ctx=FrameContext{frame_index:0,time_ms:0.0,fps:30.0,width:1024,height,
        cancellation:EvalCancellationToken::new(),measurer:None};
    let evaluated=EvaluationEngine::new().evaluate(&state,&ctx);
    let mut pipeline=RenderPipeline::with_backend_profile(1024,height,None,profile).await.unwrap();
    pipeline.set_readback_enabled(false);
    let (frame,_,backend)=pipeline.render_frame_timed(&evaluated,&providers.providers).unwrap();
    let boundary=pipeline.export_boundary_rgba8(&frame).unwrap();
    let red:HashSet<_>=boundary.rgba.chunks_exact(4).map(|p|p[0]).collect();
    println!("reconstructed_encoder_boundary backend={} rgba8_red_levels={}",backend.as_str(),red.len());
    let boundary_row:Vec<_>=boundary.rgba.chunks_exact(4).take(1024).map(|p|p[0]).collect();
    std::fs::write(dir.join(format!("{codec}-boundary.json")),serde_json::to_vec(&boundary_row).unwrap()).unwrap();
    let rgb_samples:Vec<_>=[64,192,320,448,576,704,832,960].iter().map(|&x| {
        let offset=((height as usize/2)*1024+x)*4;
        boundary.rgba[offset..offset+3].to_vec()
    }).collect();
    std::fs::write(dir.join(format!("{codec}-boundary-rgb.json")),serde_json::to_vec(&rgb_samples).unwrap()).unwrap();
    drop(frame);
    drop(pipeline);
    drop(providers);
    drop(assets);
    drop(canonical);
    drop(working);
    let input=PipelineInput{job_id:format!("depth-{codec}"),snapshot,state,settings:config.to_settings(),
        config:Some(config),assets_dir:dir.clone(),output_path:dir.join(format!("{codec}.{ext}")),
        diagnostic:false,matte_provider:None};
    println!("export {codec} {:?}",run_export_job(input,&NullSink,&CancellationToken::new()).await);
}
