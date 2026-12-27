use ner_protocol::{export_config::ExportConfiguration, messages::{AudioCodec,Container,VideoCodec,ExportSettings},
    rendering_profile::RenderingProfile,snapshot::{ExportSnapshot,SNAPSHOT_VERSION}};
use ner_runtime::{run_export_job,EventSink,LogRecord,Outcome,PipelineInput,Progress,Stage,ExportError};
use ner_snapshot::ProjectState;
use serde_json::json;
use std::path::PathBuf;
use tokio_util::sync::CancellationToken;

struct CancelSink { token: CancellationToken, frame: u64 }
impl EventSink for CancelSink {
    fn on_progress(&self,p:Progress) {
        if p.stage==Stage::Rendering && p.message=="Rendering timeline" && p.frame_index==self.frame {
            println!("cancel at rendering frame {}",p.frame_index);
            self.token.cancel();
        }
    }
    fn on_log(&self,_:LogRecord) {}
    fn on_outcome(&self,_:Outcome) {}
}
#[tokio::main]
async fn main() {
    let dir=PathBuf::from(std::env::args_os().nth(1).unwrap());
    for mode in ["cancel","success"] {
        let settings=ExportSettings{width:320,height:180,fps:30,fps_num:30,fps_den:1,
            audio:AudioCodec::None,rendering_profile:RenderingProfile::Rgba8Fast,..Default::default()};
        let config=ExportConfiguration::from_settings(&settings,320,180);
        let snapshot:ExportSnapshot=serde_json::from_value(json!({
            "version":SNAPSHOT_VERSION,"evaluator_version":2,"scene_revision":1,"id":"destination",
            "fps":30,"width":320,"height":180,"duration_ms":1000,"start_frame":0,"end_frame":30,"total_frames":30,
            "tracks":[{"id":"v1","type":"video","clip_ids":["v"]}],
            "clips":[{"id":"v","type":"video","track_id":"v1","display":{"from":0,"to":1000},
              "trim":{"from":0,"to":1000},"details":{"src":dir.join("source.mkv").to_string_lossy()}}]
        })).unwrap();
        let state=ProjectState::from_snapshot(snapshot.clone()).unwrap();
        let output=dir.join(format!("{mode}.mp4"));
        let sentinel=b"previous output sentinel";
        std::fs::write(&output,sentinel).unwrap();
        let input=PipelineInput{job_id:format!("destination-{mode}"),snapshot,state,settings:config.to_settings(),
            config:Some(config),assets_dir:dir.clone(),output_path:output.clone(),diagnostic:false,matte_provider:None};
        let token=CancellationToken::new();
        let sink=CancelSink{token:token.clone(),frame:if mode=="cancel" {10} else {u64::MAX}};
        let result=run_export_job(input,&sink,&token).await;
        let bytes=std::fs::read(&output).unwrap();
        let parts:Vec<_>=std::fs::read_dir(&dir).unwrap().map(|x|x.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|x|x.contains(".part-") || x.contains(".previous.bak")).collect();
        println!("mode={mode} cancelled={} bytes={} sentinel={} leftovers={parts:?}",
            matches!(&result,Err(ExportError::Cancelled)),bytes.len(),bytes==sentinel);
        if mode=="cancel" {
            assert!(matches!(result,Err(ExportError::Cancelled)));
            assert_eq!(bytes,sentinel);
        } else {
            result.unwrap();
            assert_ne!(bytes,sentinel);
            assert!(bytes.len()>1000);
        }
    }
    // The default desktop submission supplies an empty output path. Its work
    // path is therefore derived as .mp4 regardless of the selected container.
    for (mode,container,codec) in [("mov",Container::Mov,VideoCodec::Prores422),
                                  ("png",Container::PngSequence,VideoCodec::Png)] {
        let settings=ExportSettings{width:320,height:180,fps:30,fps_num:30,fps_den:1,
            container,codec,audio:AudioCodec::None,rendering_profile:RenderingProfile::Rgba8Fast,..Default::default()};
        let config=ExportConfiguration::from_settings(&settings,320,180);
        let snapshot:ExportSnapshot=serde_json::from_value(json!({
            "version":SNAPSHOT_VERSION,"evaluator_version":2,"scene_revision":1,"id":"format-path",
            "fps":30,"width":320,"height":180,"duration_ms":1000,"start_frame":0,"end_frame":30,"total_frames":30,
            "tracks":[{"id":"v1","type":"video","clip_ids":["v"]}],
            "clips":[{"id":"v","type":"video","track_id":"v1","display":{"from":0,"to":1000},
              "trim":{"from":0,"to":1000},"details":{"src":dir.join("source.mkv").to_string_lossy()}}]
        })).unwrap();
        let state=ProjectState::from_snapshot(snapshot.clone()).unwrap();
        let input=PipelineInput{job_id:format!("format-{mode}"),snapshot,state,settings:config.to_settings(),
            config:Some(config),assets_dir:dir.clone(),output_path:dir.join(format!("format-{mode}.mp4")),
            diagnostic:false,matte_provider:None};
        let result=run_export_job(input,&ner_runtime::NullSink,&CancellationToken::new()).await;
        println!("format={mode} result={result:?}");
    }
    let settings=ExportSettings{width:320,height:180,fps:30,fps_num:30,fps_den:1,
        container:Container::PngSequence,codec:VideoCodec::Png,audio:AudioCodec::None,
        rendering_profile:RenderingProfile::Rgba8Fast,..Default::default()};
    let config=ExportConfiguration::from_settings(&settings,320,180);
    let snapshot:ExportSnapshot=serde_json::from_value(json!({
        "version":SNAPSHOT_VERSION,"evaluator_version":2,"scene_revision":1,"id":"sequence-cancel",
        "fps":30,"width":320,"height":180,"duration_ms":1000,"start_frame":0,"end_frame":30,"total_frames":30,
        "tracks":[{"id":"v1","type":"video","clip_ids":["v"]}],
        "clips":[{"id":"v","type":"video","track_id":"v1","display":{"from":0,"to":1000},
          "trim":{"from":0,"to":1000},"details":{"src":dir.join("source.mkv").to_string_lossy()}}]
    })).unwrap();
    let state=ProjectState::from_snapshot(snapshot.clone()).unwrap();
    let frame=dir.join("shot-999999.png"); let notes=dir.join("shot-notes.png");
    std::fs::write(&frame,b"previous frame").unwrap(); std::fs::write(&notes,b"unrelated notes").unwrap();
    let input=PipelineInput{job_id:"sequence-cancel".into(),snapshot,state,settings:config.to_settings(),
        config:Some(config),assets_dir:dir.clone(),output_path:dir.join("shot-%06d.png"),
        diagnostic:false,matte_provider:None};
    let token=CancellationToken::new(); let sink=CancelSink{token:token.clone(),frame:10};
    let result=run_export_job(input,&sink,&token).await;
    println!("sequence cancelled={} previous_frame_exists={} unrelated_notes_exists={}",
        matches!(&result,Err(ExportError::Cancelled)),frame.exists(),notes.exists());
    assert!(matches!(result,Err(ExportError::Cancelled)));
    assert!(!frame.exists() && !notes.exists());
}
