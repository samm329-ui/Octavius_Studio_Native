use octavius_core::{commands::EditorCommand, model::*, reduce};
use octavius_playback::scene::clip_time_context;
use ner_decoder::{FrameProvider,GStreamerVideoProvider};
use serde_json::json;
use std::{path::PathBuf,time::Duration};

fn main() {
    let path=PathBuf::from(std::env::args_os().nth(1).unwrap());
    let mut project=create_empty_project("footage edit scene audit");
    let track=project.tracks.values().find(|t|t.track_type==TrackType::Video).unwrap().id.clone();
    let clip:Clip=serde_json::from_value(json!({"id":"source","type":"video","trackId":track,
        "display":{"from":0.0,"to":2000.0},"trim":{"from":0.0,"to":2000.0},
        "details":{"src":path}})).unwrap();
    project.tracks.get_mut(&track).unwrap().clip_ids.push("source".into());
    project.clips.insert("source".into(),clip);
    let before=clip_time_context(&project.clips["source"],1500.0).source_ms;
    assert!(reduce(&mut project,EditorCommand::SplitClip {
        clipId:"source".into(),splitTimeMs:1000.0,temporaryIds:None}));
    let tail=project.clips.values().find(|c|c.display.from==1000.0).unwrap().id.clone();
    assert!(reduce(&mut project,EditorCommand::MoveClip {clipId:tail.clone(),newStart:1200.0,newTrackId:None}));
    let after=clip_time_context(&project.clips[&tail],1700.0).source_ms;
    let saved=serde_json::to_vec(&project).unwrap();
    let reopened:Project=serde_json::from_slice(&saved).unwrap();
    let restored=clip_time_context(&reopened.clips[&tail],1700.0).source_ms;
    println!("edit_source_times before={before} after={after} reopened={restored}");
    assert_eq!((before,after,restored),(1500.0,1500.0,1500.0));
    for (label,time) in [("before",before),("after",after),("reopened",restored)] {
        let provider=GStreamerVideoProvider::open_blocking_with_timeout(&path,Duration::from_secs(20)).unwrap();
        let _=provider.get_canonical_frame(0.0);
        match provider.get_canonical_frame(time) {
            Ok(frame)=>{
                let hash=frame.data.iter().fold(14695981039346656037u64,|h,b|(h ^ *b as u64).wrapping_mul(1099511628211));
                println!("edit_frame {label} format={:?} pts={:?} bytes={} hash={hash}",frame.format(),
                    frame.descriptor.timestamp.and_then(|t|t.to_ms()),frame.data.len());
            }
            Err(e)=>println!("edit_frame_error {label} {e:#}"),
        }
    }
}
