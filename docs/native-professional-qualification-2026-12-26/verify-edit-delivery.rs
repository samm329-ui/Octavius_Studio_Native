use ner_protocol::{export_config::ExportConfiguration, messages::{AudioCodec, Container, ExportSettings, VideoCodec},
    rendering_profile::RenderingProfile, snapshot::{ExportSnapshot, SNAPSHOT_VERSION}};
use ner_snapshot::ProjectState;
use ner_decoder::{AssetStore, CanonicalFrame, DecodedColorMetadata, FrameProvider, VideoFrame};
use ner_evaluation::{CancellationToken as EvalCancellationToken, EvaluationEngine, FrameContext};
use ner_renderer::RenderPipeline;
use ner_runtime::{run_export_job, NullSink, PipelineInput};
use serde_json::json;
use std::path::PathBuf;
use std::{collections::HashMap, sync::Arc};
use tokio_util::sync::CancellationToken;

struct TraceProvider { key:String, inner:Arc<dyn FrameProvider>, dir:PathBuf, depth:u32 }
impl FrameProvider for TraceProvider {
    fn dimensions(&self)->(u32,u32) { self.inner.dimensions() }
    fn canonical_source_bits(&self)->Option<u8> { self.inner.canonical_source_bits() }
    fn decoded_color(&self)->DecodedColorMetadata { self.inner.decoded_color() }
    fn duration_ms(&self)->f64 { self.inner.duration_ms() }
    fn fps(&self)->f64 { self.inner.fps() }
    fn get_frame(&self,t:f64)->anyhow::Result<VideoFrame> { self.inner.get_frame(t) }
    fn get_canonical_frame(&self,t:f64)->anyhow::Result<CanonicalFrame> {
        let result=self.inner.get_canonical_frame(t);
        match &result {
            Ok(frame)=>{
                let clip=self.key.rsplit('\u{1}').next().unwrap_or("");
                if clip == "a" || clip == "b" {
                    std::fs::write(self.dir.join(format!("trace-{}-{clip}.bin",self.depth)),&frame.data).unwrap();
                }
                println!("edit_source_trace key={} requested_ms={t} returned_ms={:?} format={:?}",
                    self.key,frame.descriptor.timestamp.and_then(|v|v.to_ms()),frame.descriptor.format);
            },
            Err(e)=>println!("edit_source_trace key={} requested_ms={t} error={e:#}",self.key),
        }
        result
    }
}

#[tokio::main(worker_threads = 2)]
async fn main() {
    let dir = PathBuf::from(std::env::args_os().nth(1).unwrap());
    let depth: u32 = std::env::args().nth(2).unwrap().parse().unwrap();
    let incoming = if depth == 8 { 10 } else { 8 };
    let profile = if std::env::var("OCTAVIUS_EDIT_PROFILE").as_deref() == Ok("fast") {
        RenderingProfile::Rgba8Fast
    } else { RenderingProfile::Rgba16FloatQuality };
    let settings = ExportSettings {width:320,height:180,fps:30,fps_num:30,fps_den:1,
        codec:VideoCodec::Prores422Hq,container:Container::Mov,audio:AudioCodec::None,
        rendering_profile:profile,..Default::default()};
    let config = ExportConfiguration::from_settings(&settings,320,180);
    config.validate().unwrap();
    let snapshot:ExportSnapshot = serde_json::from_value(json!({
        "version":SNAPSHOT_VERSION,"evaluator_version":2,"scene_revision":1,
        "id":"edit-delivery","fps":30,"width":320,"height":180,"duration_ms":1000,
        "start_frame":15,"end_frame":16,"total_frames":1,
        "tracks":[{"id":"v1","type":"video","clip_ids":["a","b"]}],
        "clips":[{"id":"a","name":"a","type":"video","track_id":"v1",
            "display":{"from":0,"to":500},"trim":{"from":0,"to":1000},
            "transform":{"x":10,"y":0,"scale_x":0.8,"scale_y":0.8,"rotate":0,"opacity":1,
                "flip_x":false,"flip_y":false,"anchor_x":0.5,"anchor_y":0.5},
            "details":{"src":dir.join(format!("source{depth}.mkv")).to_string_lossy(),"playbackRate":0.5,
                "masks":{"masks":[{"id":"mask","type":"rectangle","x":0.5,"y":0.5,
                    "width":0.8,"height":0.8,"enabled":true}]}},
            "applied_effects":[{"id":"fx","kind":"brightness","params":{"brightness":55},"enabled":true}]},
            {"id":"b","name":"b","type":"video","track_id":"v1",
             "display":{"from":500,"to":1000},"trim":{"from":0,"to":500},
             "transform":{"x":0,"y":0,"scale_x":1,"scale_y":1,"rotate":0,"opacity":1,
                "flip_x":false,"flip_y":false,"anchor_x":0.5,"anchor_y":0.5},
             "details":{"src":dir.join(format!("source{incoming}-b.mkv")).to_string_lossy()}}],
        "keyframes_by_clip":{"a":{"opacity":{"property":"opacity","defaultValue":1,"keyframes":[
            {"id":"k1","time":0,"value":0.8,"interpolation":"linear"},
            {"id":"k2","time":1000,"value":1,"interpolation":"linear"}]}}},
        "transitions":[{"id":"tr","kind":"ocx-cross-dissolve","family":"dissolve",
            "shader":"ocx-cross-dissolve","outgoing_clip_id":"a","incoming_clip_id":"b",
            "duration_ms":500,"alignment":"center","easing":"linear","reverse":false,"placement":"BETWEEN"}]
    })).unwrap();
    let state = ProjectState::from_snapshot(snapshot.clone()).unwrap();
    {
        let mut assets=AssetStore::new(dir.clone());
        let providers=ner_runtime::provider_map::build_provider_map(&mut assets,&state).await;
        assert!(providers.failed.is_empty(),"{:?}",providers.failed);
        let traced:HashMap<String,Arc<dyn FrameProvider>>=providers.providers.iter().map(|(key,inner)| {
            let p:Arc<dyn FrameProvider>=Arc::new(TraceProvider{key:key.clone(),inner:inner.clone(),dir:dir.clone(),depth});
            (key.clone(),p)
        }).collect();
        let render_providers=if std::env::var_os("OCTAVIUS_EDIT_MOTION").is_some() ||
            std::env::var_os("OCTAVIUS_EDIT_TRACE").is_some() { &traced } else { &providers.providers };
        let ctx=FrameContext{frame_index:15,time_ms:500.0,fps:30.0,width:320,height:180,
            cancellation:EvalCancellationToken::new(),measurer:None};
        let frame=EvaluationEngine::new().evaluate(&state,&ctx);
        let layers:Vec<_>=frame.clips.iter().map(|c| (c.clip_id.as_str(),c.effects.len(),c.masks.len(),
            c.media.as_ref().map(|m|m.local_time_ms),c.transition_opacity)).collect();
        println!("edit_delivery depth={depth} layers={layers:?}");
        assert_eq!(layers.len(),2);
        let mut pipeline=RenderPipeline::with_backend_profile(320,180,None,profile).await.unwrap();
        if profile.is_quality() { pipeline.set_readback_enabled(false); }
        let (rendered,_,backend)=pipeline.render_frame_timed(&frame,render_providers).unwrap();
        let boundary=if profile.is_quality() { pipeline.export_boundary_rgba8(&rendered).unwrap() } else { rendered };
        println!("edit_delivery depth={depth} backend={}",backend.as_str());
        std::fs::write(dir.join(format!("delivery{depth}.rgba")),boundary.rgba).unwrap();
    }
    let input=PipelineInput{job_id:format!("edit-delivery-{depth}"),snapshot,state,settings:config.to_settings(),
        config:Some(config),assets_dir:dir.clone(),output_path:dir.join(format!("delivery{depth}.mov")),
        diagnostic:false,matte_provider:None};
    let result=run_export_job(input,&NullSink,&CancellationToken::new()).await;
    println!("edit_delivery_export depth={depth} result={result:?}");
    if result.is_err() {std::process::exit(2);}
}
