// Drive the native export pipeline with three different source representations.
use ner_protocol::{export_config::ExportConfiguration, messages::{AudioCodec, ExportSettings},
    rendering_profile::RenderingProfile, snapshot::{ExportSnapshot, SNAPSHOT_VERSION}};
use ner_runtime::{run_export_job, NullSink, PipelineInput};
use ner_snapshot::ProjectState;
use serde_json::json;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() {
    let dir=PathBuf::from(std::env::args_os().nth(1).expect("fixture directory"));
    let profile=match std::env::args().nth(2).as_deref() {
        Some("fp16") => RenderingProfile::Rgba16FloatQuality,
        Some("rgba8") => RenderingProfile::Rgba8Fast,
        _ => panic!("expected fp16 or rgba8"),
    };
    let videos_only=std::env::args().nth(3).as_deref()==Some("videos");
    let settings=ExportSettings {width:320,height:64,fps:30,fps_num:30,fps_den:1,
        audio:AudioCodec::None,rendering_profile:profile,..Default::default()};
    let config=ExportConfiguration::from_settings(&settings,320,64);
    config.validate().unwrap();
    let clip=|id:&str,kind:&str,source:&str,start:u32,end:u32| json!({
        "id":id,"name":id,"type":kind,"track_id":"v1",
        "display":{"from":start,"to":end},"trim":{"from":0,"to":end-start},
        "transform":{"x":0,"y":0,"scale_x":1,"scale_y":1,"rotate":0,"opacity":1,
            "flip_x":false,"flip_y":false,"anchor_x":0.5,"anchor_y":0.5},
        "details":{"src":dir.join(source).to_string_lossy()}
    });
    let mut clips=vec![clip("rgb8","video","source8.mp4",0,200),
                      clip("yuv10","video","source10.mkv",200,400)];
    if !videos_only { clips.push(clip("rgb16","image","rgb16.png",400,600)); }
    let frames=if videos_only {12} else {18};
    let clip_ids:Vec<&str>=if videos_only {vec!["rgb8","yuv10"]} else {vec!["rgb8","yuv10","rgb16"]};
    let snapshot:ExportSnapshot=serde_json::from_value(json!({
        "version":SNAPSHOT_VERSION,"evaluator_version":2,"scene_revision":1,
        "id":"mixed-audit","name":"mixed-audit","fps":30,"width":320,"height":64,
        "duration_ms":frames*1000/30,"start_frame":0,"end_frame":frames,"total_frames":frames,
        "tracks":[{"id":"v1","type":"video","clip_ids":clip_ids}],"clips":clips
    })).unwrap();
    let state=ProjectState::from_snapshot(snapshot.clone()).unwrap();
    let input=PipelineInput {job_id:"mixed-audit".into(),snapshot,state,settings:config.to_settings(),
        config:Some(config),assets_dir:dir.clone(),output_path:dir.join(format!("{}-{profile:?}.mp4",if videos_only {"videos"} else {"mixed"})),
        diagnostic:false,matte_provider:None};
    println!("profile={profile:?} result={:?}",run_export_job(input,&NullSink,&CancellationToken::new()).await);
}
