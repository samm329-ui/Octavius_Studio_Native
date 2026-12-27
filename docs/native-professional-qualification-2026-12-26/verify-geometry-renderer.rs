use ner_protocol::{rendering_profile::RenderingProfile,snapshot::{ExportSnapshot,SNAPSHOT_VERSION}};
use ner_snapshot::ProjectState;
use ner_evaluation::{CancellationToken,EvaluationEngine,FrameContext};
use ner_renderer::RenderPipeline;
use ner_decoder::AssetStore;
use serde_json::json;
use std::path::PathBuf;

#[tokio::main]
async fn main() {
    let dir=PathBuf::from(std::env::args_os().nth(1).unwrap());
    let quality=std::env::args().nth(2).as_deref()==Some("fp16");
    let profile=if quality {RenderingProfile::Rgba16FloatQuality} else {RenderingProfile::Rgba8Fast};
    for (label,x,y,sx,sy,flip,angle) in [
        ("base",0,0,1.0,1.0,false,0),("translate",40,-20,1.0,1.0,false,0),
        ("scale",0,0,0.5,0.5,false,0),("combined",40,-20,0.5,0.5,false,0),
        ("flip",0,0,1.0,1.0,true,0),("rotate",0,0,1.0,1.0,false,90),
        ("flip_y",0,0,1.0,1.0,false,0),("flip_xy",0,0,1.0,1.0,true,0)] {
        let snapshot:ExportSnapshot=serde_json::from_value(json!({
            "version":SNAPSHOT_VERSION,"evaluator_version":2,"scene_revision":1,
            "id":"geometry","fps":30,"width":320,"height":180,"duration_ms":1000,
            "start_frame":0,"end_frame":30,"total_frames":30,
            "tracks":[{"id":"v1","type":"video","clip_ids":["v"]}],
            "clips":[{"id":"v","name":"v","type":"video","track_id":"v1",
                "display":{"from":0,"to":1000},"trim":{"from":0,"to":1000},
                "transform":{"x":x,"y":y,"scale_x":sx,"scale_y":sy,"rotate":angle,"opacity":1,
                    "flip_x":flip,"flip_y":label=="flip_y" || label=="flip_xy","anchor_x":0.5,"anchor_y":0.5},
                "details":{"src":dir.join("source.mkv").to_string_lossy()}}]
        })).unwrap();
        let state=ProjectState::from_snapshot(snapshot).unwrap();
        let ctx=FrameContext{frame_index:0,time_ms:0.0,fps:30.0,width:320,height:180,
            cancellation:CancellationToken::new(),measurer:None};
        let frame=EvaluationEngine::new().evaluate(&state,&ctx);
        let mut assets=AssetStore::new(dir.clone());
        let providers=ner_runtime::provider_map::build_provider_map(&mut assets,&state).await;
        assert!(providers.failed.is_empty());
        let mut pipeline=RenderPipeline::with_backend_profile(320,180,None,profile).await.unwrap();
        if quality {pipeline.set_readback_enabled(false);}
        let (rendered,_,backend)=pipeline.render_frame_timed(&frame,&providers.providers).unwrap();
        let rendered=if quality {pipeline.export_boundary_rgba8(&rendered).unwrap()} else {rendered};
        std::fs::write(dir.join(format!("{label}.rgba")),&rendered.rgba).unwrap();
        println!("geometry_renderer {label} backend={} bytes={}",backend.as_str(),rendered.rgba.len());
    }
}
