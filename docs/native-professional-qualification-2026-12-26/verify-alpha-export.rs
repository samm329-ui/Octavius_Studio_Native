use ner_protocol::{export_config::ExportConfiguration,messages::{AudioCodec,Container,VideoCodec,ExportSettings},
    rendering_profile::RenderingProfile,snapshot::{ExportSnapshot,SNAPSHOT_VERSION}};
use ner_runtime::{run_export_job,NullSink,PipelineInput};
use ner_snapshot::ProjectState;
use ner_decoder::AssetStore;
use ner_evaluation::{CancellationToken as EvalCancellationToken,EvaluationEngine,FrameContext};
use ner_renderer::RenderPipeline;
use serde_json::json;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() {
    let dir=PathBuf::from(std::env::args_os().nth(1).unwrap());
    let video=std::env::var_os("OCTAVIUS_ALPHA_VIDEO").is_some();
    let delivery=std::env::var_os("OCTAVIUS_ALPHA_DELIVERY").is_some();
    let top_file=if video {"red-alpha.mov"} else {"red-alpha.png"};
    for profile in [RenderingProfile::Rgba8Fast,RenderingProfile::Rgba16FloatQuality] {
        let mut settings=ExportSettings{width:100,height:50,fps:30,fps_num:30,fps_den:1,
            audio:AudioCodec::None,rendering_profile:profile,..Default::default()};
        if delivery {settings.container=Container::Mov;settings.codec=VideoCodec::Prores4444;}
        let config=ExportConfiguration::from_settings(&settings,100,50);
        let clip=|id:&str,track:&str,file:&str|json!({"id":id,"name":id,"type":if file.ends_with(".mov") {"video"} else {"image"},"track_id":track,
            "display":{"from":0,"to":1000},"trim":{"from":0,"to":1000},
            "transform":{"x":0,"y":0,"scale_x":1,"scale_y":1,"rotate":0,"opacity":1,
                "flip_x":false,"flip_y":false,"anchor_x":0.5,"anchor_y":0.5},
            "details":{"src":dir.join(file).to_string_lossy(),"width":100,"height":50}});
        let mut payload=json!({"version":SNAPSHOT_VERSION,
            "evaluator_version":2,"scene_revision":1,"id":"alpha","fps":30,"width":100,"height":50,
            "duration_ms":1000,"start_frame":0,"end_frame":30,"total_frames":30,
            "tracks":[{"id":"v1","type":"video","clip_ids":["bottom"]},
                      {"id":"v2","type":"video","clip_ids":["top"]}],
            "clips":[clip("bottom","v1","blue.png"),clip("top","v2",top_file)]});
        if delivery {
            payload["background"]=json!({"type":"color","value":"#00000000"});
            payload["tracks"]=json!([{"id":"v1","type":"video","clip_ids":["top"]}]);
            payload["clips"]=json!([clip("top","v1",top_file)]);
        }
        let snapshot:ExportSnapshot=serde_json::from_value(payload).unwrap();
        let state=ProjectState::from_snapshot(snapshot.clone()).unwrap();
        let mut assets=AssetStore::new(dir.clone());
        let providers=ner_runtime::provider_map::build_provider_map(&mut assets,&state).await;
        assert!(providers.failed.is_empty(),"{:?}",providers.failed);
        let source=dir.join(top_file).to_string_lossy().into_owned();
        let provider=providers.providers.get(&source).unwrap();
        let legacy=provider.get_frame(0.0).unwrap();
        let canonical=provider.get_canonical_frame(0.0).unwrap();
        let working=canonical.to_working().unwrap();
        for i in 0..5 {
            let pixel=25*100+i*20+10;
            let bpp=canonical.data.len()/(100*50);
            let alpha_offset=if bpp==4 {3} else {6};
            println!("profile={profile} band={i} decoded_alpha={} canonical_format={:?} canonical_alpha_mode={:?} canonical_alpha_bytes={:02x?} working_alpha_bits={:02x?}",
                legacy.data[pixel*4+3],canonical.descriptor.format,canonical.descriptor.alpha,
                &canonical.data[pixel*bpp+alpha_offset..pixel*bpp+alpha_offset+bpp/4],
                &working.data[pixel*8+6..pixel*8+8]);
        }
        let ctx=FrameContext{frame_index:0,time_ms:0.0,fps:30.0,width:100,height:50,
            cancellation:EvalCancellationToken::new(),measurer:None};
        let evaluated=EvaluationEngine::new().evaluate(&state,&ctx);
        let mut pipeline=RenderPipeline::with_backend_profile(100,50,None,profile).await.unwrap();
        if profile.is_quality() {pipeline.set_readback_enabled(false);}
        let (frame,_,backend)=pipeline.render_frame_timed(&evaluated,&providers.providers).unwrap();
        let frame=if profile.is_quality() {pipeline.export_boundary_rgba8(&frame).unwrap()} else {frame};
        for i in 0..5 {
            let offset=(25*100+i*20+10)*4;
            println!("profile={profile} backend={} band={i} pre_encoder={:?}",backend.as_str(),&frame.rgba[offset..offset+4]);
        }
        let name=profile.as_str();
        let ext=if delivery {"mov"} else {"mp4"};
        let input=PipelineInput{job_id:format!("alpha-{name}"),snapshot,state,settings:config.to_settings(),
            config:Some(config),assets_dir:dir.clone(),output_path:dir.join(format!("{name}.{ext}")),
            diagnostic:false,matte_provider:None};
        println!("profile={profile} export={:?}",run_export_job(input,&NullSink,&CancellationToken::new()).await.unwrap());
    }
}
