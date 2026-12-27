use octavius_core::model::{Clip,create_empty_project,TrackType};
use octavius_core::{commands::EditorCommand,reduce};
use octavius_playback::scene::{clip_time_context,evaluate_scene,render_monitor_with_providers};
use ner_evaluation::clip_eval::source_time::resolve_source_time;
use serde_json::json;
use ner_decoder::{FrameProvider,GStreamerVideoProvider};
use std::{path::PathBuf,time::Duration};
use std::{collections::HashMap,sync::Arc};

fn main() {
    for (label, details, expected) in [
        ("normal",json!({}),1250.0),
        ("double",json!({"playbackRate":2.0}),1500.0),
        ("reverse",json!({"reverse":true}),2750.0),
        ("double-reverse",json!({"playbackRate":2.0,"reverse":true}),2500.0),
    ] {
        let mut project=create_empty_project("retime parity");
        let track=project.tracks.values().find(|t|t.track_type==TrackType::Video).unwrap().id.clone();
        let mut details=details;
        details["src"]=json!("audit://source");
        let clip:Clip=serde_json::from_value(json!({"id":"clip","type":"video","trackId":"v",
            "display":{"from":5000.0,"to":7000.0},"trim":{"from":1000.0,"to":3000.0},
            "details":details})).unwrap();
        let snapshot=ner_snapshot::Clip {
            id:"clip".into(),name:"clip".into(),clip_type:ner_snapshot::ClipType::Video,track_id:"v".into(),
            display:ner_protocol::snapshot::TimeRange{from:5000.0,to:7000.0},
            trim:ner_protocol::snapshot::TimeRange{from:1000.0,to:3000.0},
            transform:ner_protocol::snapshot::Transform{x:0.0,y:0.0,scale_x:1.0,scale_y:1.0,
                rotate:0.0,opacity:1.0,flip_x:false,flip_y:false,anchor_x:0.5,anchor_y:0.5},
            details:serde_snapshot_json::from_str(&serde_json::to_string(&details).unwrap()).unwrap(),
            effects:vec![],keyframe_ids:vec![],source_fps:None,source_duration:None,
            is_merged:false,merged_clip_data:vec![],colormatte_color:None,
        };
        let scene=clip_time_context(&clip,5250.0).source_ms;
        let evaluated=resolve_source_time(&snapshot,None,5250.0,false,5000.0,1000.0).local_ms;
        let mut clip=clip;
        clip.track_id=track.clone();
        project.tracks.get_mut(&track).unwrap().clip_ids.push("clip".into());
        project.clips.insert("clip".into(),clip);
        let frame=evaluate_scene(&project,5250.0);
        let actual=frame.clips.iter().find(|c|c.clip_id=="clip").unwrap()
            .media.as_ref().unwrap().local_time_ms;
        println!("retime_parity {label} scalar={scene} scene={actual} evaluator={evaluated} expected={expected}");
        assert!((actual-evaluated).abs()<1e-8);
        assert!((evaluated-expected).abs()<1e-8);
    }
    let mut project=create_empty_project("animated retime parity");
    let track=project.tracks.values().find(|t|t.track_type==TrackType::Video).unwrap().id.clone();
    let source=std::env::args_os().nth(1).map(PathBuf::from);
    let clip:Clip=serde_json::from_value(json!({"id":"ramp","type":"video","trackId":track,
        "display":{"from":0,"to":1001},"trim":{"from":0,"to":1000},
        "details":{"src":source.as_ref().map(|p|p.to_string_lossy().to_string()).unwrap_or_else(||"audit://source".into())}})).unwrap();
    project.clips.insert("ramp".into(),clip);
    project.tracks.get_mut(&track).unwrap().clip_ids.push("ramp".into());
    project.keyframes_by_clip.insert("ramp".into(),json!({"timeRemap":{
        "property":"timeRemap","defaultValue":100,"keyframes":[
        {"id":"a","time":0,"value":0,"interpolation":"ease-in-out"},
        {"id":"b","time":1000,"value":100,"interpolation":"linear"}]}}));
    // Independent integration of cubic-bezier(0.42,0,0.58,1).
    let bezier=|t:f64,a:f64,b:f64| 3.0*(1.0-t).powi(2)*t*a
        +3.0*(1.0-t)*t*t*b+t.powi(3);
    let speed=|x:f64| {
        let (mut lo,mut hi)=(0.0,1.0);
        for _ in 0..50 {let mid=(lo+hi)/2.0;if bezier(mid,0.42,0.58)<x {lo=mid} else {hi=mid}}
        bezier((lo+hi)/2.0,0.0,1.0)
    };
    for time in [250.0,500.0,750.0,1000.0] {
        let frame=evaluate_scene(&project,time);
        let actual=frame.clips.iter().find(|c|c.clip_id=="ramp").unwrap().media.as_ref().unwrap().local_time_ms;
        let n=10000usize;
        let step=time/1000.0/n as f64;
        let mut sum=speed(0.0)+speed(time/1000.0);
        for i in 1..n {sum+=if i%2==0 {2.0} else {4.0}*speed(i as f64*step);}
        let reference=sum*step/3.0*1000.0;
        println!("animated_retime time={time} scene={actual:.6} reference={reference:.6} error_ms={:.6}",actual-reference);
        if let Some(path)=&source {
            for (kind,requested) in [("scene",actual),("reference",reference)] {
                let provider=GStreamerVideoProvider::open_blocking_with_timeout(path,Duration::from_secs(20)).unwrap();
                let _=provider.get_canonical_frame(0.0);
                match provider.get_canonical_frame(requested) {
                    Ok(frame)=>{
                        let hash=frame.data.iter().fold(14695981039346656037u64,|h,b|(h ^ *b as u64).wrapping_mul(1099511628211));
                        println!("ramp_decoded time={time} kind={kind} requested={requested:.6} pts={:?} format={:?} hash={hash}",
                            frame.descriptor.timestamp.and_then(|t|t.to_ms()),frame.format());
                    },
                    Err(e)=>println!("ramp_decode_error time={time} kind={kind} {e:#}"),
                }
            }
        }
    }
    let mut edited=project.clone();
    assert!(reduce(&mut edited,EditorCommand::SplitClip {
        clipId:"ramp".into(),splitTimeMs:500.0,temporaryIds:None}));
    let tail=edited.clips.values().find(|c|c.display.from==500.0).unwrap().id.clone();
    assert!(reduce(&mut edited,EditorCommand::MoveClip {clipId:tail.clone(),newStart:1200.0,newTrackId:None}));
    let reopened:octavius_core::model::Project=serde_json::from_str(&serde_json::to_string(&edited).unwrap()).unwrap();
    if let Some(path)=std::env::var_os("OCTAVIUS_AUDIT_SPLIT_PROJECT") {
        std::fs::write(path,serde_json::to_vec(&reopened).unwrap()).unwrap();
    }
    println!("ramp_split_tail trim={:?} keys={:?} original_keys={:?}",
        edited.clips[&tail].trim,edited.keyframes_by_clip.get(&tail),project.keyframes_by_clip.get("ramp"));
    let source_at=|p:&octavius_core::model::Project,id:&str,t:f64| {
        evaluate_scene(p,t).clips.iter().find(|c|c.clip_id==id).unwrap()
            .media.as_ref().unwrap().local_time_ms
    };
    for original_time in [550.0,625.0,750.0,900.0,999.0] {
        let moved_time=1200.0+original_time-500.0;
        let before=source_at(&project,"ramp",original_time);
        let after=source_at(&edited,&tail,moved_time);
        let restored=source_at(&reopened,&tail,moved_time);
        println!("ramp_split original={original_time} moved={moved_time} before={before:.6} after={after:.6} reopened={restored:.6} delta={:.6}",after-before);
    }
    if let Some(path)=source {
        for sequence in project.sequences.values_mut() {
            sequence.canvas.width=320; sequence.canvas.height=180; sequence.fps=30.0; sequence.timebase=None;
        }
        let render=|p:&octavius_core::model::Project,t:f64| {
            let provider=GStreamerVideoProvider::open_blocking_with_timeout(&path,Duration::from_secs(20)).unwrap();
            let _=provider.get_frame(0.0);
            let providers:HashMap<String,Arc<dyn FrameProvider>>=HashMap::from([(
                path.to_string_lossy().to_string(),Arc::new(provider) as Arc<dyn FrameProvider>)]);
            render_monitor_with_providers(p,t,320,180,&providers).unwrap().rgba
        };
        let frame=render(&project,500.0);
        let mut plain=project.clone();
        plain.keyframes_by_clip.remove("ramp");
        let scene_reference=render(&plain,250.0);
        let independent_reference=render(&plain,85.625);
        let hash=|bytes:&[u8]|bytes.iter().fold(14695981039346656037u64,|h,b|(h ^ *b as u64).wrapping_mul(1099511628211));
        let mae=|a:&[u8],b:&[u8]|a.iter().zip(b).map(|(x,y)|(*x as f64-*y as f64).abs()).sum::<f64>()/a.len() as f64;
        println!("ramp_composition bytes={} scene_hash={} scene_time_hash={} reference_hash={} scene_mae={} reference_mae={}",
            frame.len(),hash(&frame),hash(&scene_reference),hash(&independent_reference),
            mae(&frame,&scene_reference),mae(&frame,&independent_reference));
        let before=render(&project,750.0);
        let after=render(&edited,1450.0);
        let restored=render(&reopened,1450.0);
        println!("ramp_split_composition before_hash={} after_hash={} reopened_hash={} edit_mae={} reopen_mae={}",
            hash(&before),hash(&after),hash(&restored),mae(&before,&after),mae(&after,&restored));
    }
}
