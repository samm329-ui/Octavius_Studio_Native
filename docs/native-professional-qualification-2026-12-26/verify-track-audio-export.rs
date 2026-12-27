use ner_protocol::{export_config::ExportConfiguration,messages::{AudioCodec,ExportSettings},
    rendering_profile::RenderingProfile,snapshot::{ExportSnapshot,SNAPSHOT_VERSION}};
use ner_runtime::{run_export_job,NullSink,PipelineInput};
use ner_snapshot::ProjectState;
use serde_json::json;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() {
    let dir=PathBuf::from(std::env::args_os().nth(1).unwrap());

    let settings=ExportSettings{width:320,height:180,fps:30,fps_num:30,fps_den:1,
        audio:AudioCodec::Aac,rendering_profile:RenderingProfile::Rgba8Fast,..Default::default()};
    let config=ExportConfiguration::from_settings(&settings,320,180);
    for mode in ["audible","muted","hidden"] {
        let payload=json!({"version":SNAPSHOT_VERSION,"evaluator_version":2,"scene_revision":1,
            "id":"track-audio","fps":30,"width":320,"height":180,"duration_ms":1000,
            "start_frame":0,"end_frame":30,"total_frames":30,
            "tracks":[{"id":"v1","type":"video","clip_ids":["v"]},
                {"id":"a1","type":"audio","clip_ids":["a"],"muted":mode=="muted","hidden":mode=="hidden"}],
            "clips":[{"id":"v","type":"video","track_id":"v1","display":{"from":0,"to":1000},
                "trim":{"from":0,"to":1000},"details":{"src":dir.join("source.mkv").to_string_lossy()}},
                {"id":"a","type":"audio","track_id":"a1","display":{"from":0,"to":1000},
                "trim":{"from":0,"to":1000},"details":{"src":dir.join("tone.wav").to_string_lossy(),
                "nativePath":dir.join("tone.wav").to_string_lossy(),"volume":100}}]});
        let snapshot:ExportSnapshot=serde_json::from_value(payload).unwrap();
        let state=ProjectState::from_snapshot(snapshot.clone()).unwrap();
        let input=PipelineInput{job_id:format!("track-audio-{mode}"),snapshot,state,
            settings:config.to_settings(),config:Some(config.clone()),assets_dir:dir.clone(),
            output_path:dir.join(format!("{mode}.mp4")),diagnostic:false,matte_provider:None};
        println!("export {mode} {:?}",run_export_job(input,&NullSink,&CancellationToken::new()).await.unwrap());
    }
}
