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
    let mode=std::env::args().nth(2).unwrap();
    let rate=match mode.as_str() {"ramp"|"split"=>1.0,"scene"=>0.5,"reference"=>0.17125,_=>panic!("mode")};
    let settings=ExportSettings{width:320,height:180,fps:30,fps_num:30,fps_den:1,
        audio:AudioCodec::None,rendering_profile:RenderingProfile::Rgba8Fast,..Default::default()};
    let config=ExportConfiguration::from_settings(&settings,320,180);
    let keys=if mode=="ramp" {json!({"v":{"timeRemap":{"property":"timeRemap","defaultValue":100,
        "keyframes":[{"id":"a","time":0,"value":0,"interpolation":"ease-in-out"},
                     {"id":"b","time":1000,"value":100,"interpolation":"linear"}]}}})} else {json!({})};
    let mut payload=json!({
        "version":SNAPSHOT_VERSION,"evaluator_version":2,"scene_revision":1,
        "id":"ramp-audit","fps":30,"width":320,"height":180,"duration_ms":1000,
        "start_frame":0,"end_frame":30,"total_frames":30,
        "tracks":[{"id":"v1","type":"video","clip_ids":["v"]}],
        "clips":[{"id":"v","name":"v","type":"video","track_id":"v1",
            "display":{"from":0,"to":1000},"trim":{"from":0,"to":1000},
            "transform":{"x":0,"y":0,"scale_x":1,"scale_y":1,"rotate":0,"opacity":1,
                "flip_x":false,"flip_y":false,"anchor_x":0.5,"anchor_y":0.5},
            "details":{"src":dir.join("source.mkv").to_string_lossy(),"playbackRate":rate}}],
        "keyframes_by_clip":keys
    });
    if mode=="split" {
        let project:serde_json::Value=serde_json::from_slice(&std::fs::read(dir.join("split-project.json")).unwrap()).unwrap();
        let template=payload["clips"][0].clone();
        let mut clips=Vec::new();
        let mut ids=Vec::new();
        let mut tracks=serde_json::Map::new();
        for (id,clip) in project["clips"].as_object().unwrap() {
            let mut c=template.clone();
            c["id"]=json!(id);
            c["display"]=clip["display"].clone();
            c["trim"]=clip["trim"].clone();
            ids.push(id.clone());
            clips.push(c);
            if let Some(bag)=project["keyframesByClip"].get(id) { tracks.insert(id.clone(),bag.clone()); }
        }
        payload["clips"]=json!(clips);
        payload["tracks"][0]["clip_ids"]=json!(ids);
        payload["keyframes_by_clip"]=json!(tracks);
        payload["duration_ms"]=json!(1700);
        payload["end_frame"]=json!(51);
        payload["total_frames"]=json!(51);
    }
    let snapshot:ExportSnapshot=serde_json::from_value(payload).unwrap();
    let state=ProjectState::from_snapshot(snapshot.clone()).unwrap();
    let input=PipelineInput{job_id:format!("ramp-{mode}"),snapshot,state,settings:config.to_settings(),
        config:Some(config),assets_dir:dir.clone(),output_path:dir.join(format!("{mode}.mp4")),
        diagnostic:false,matte_provider:None};
    println!("export {mode} {:?}",run_export_job(input,&NullSink,&CancellationToken::new()).await.unwrap());
}
