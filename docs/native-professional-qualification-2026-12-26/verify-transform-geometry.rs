use octavius_core::model::{create_empty_project,Clip,TrackType};
use octavius_playback::scene::{evaluate_scene,render_monitor_with_providers};
use ner_decoder::{FrameProvider,GStreamerVideoProvider};
use serde_json::json;
use std::{collections::HashMap,path::PathBuf,sync::Arc,time::Duration};
fn main() {
    let source=PathBuf::from(std::env::args_os().nth(1).unwrap());
    let mut project=create_empty_project("geometry audit");
    for s in project.sequences.values_mut(){s.canvas.width=320;s.canvas.height=180;s.fps=30.0;s.timebase=None;}
    let track=project.tracks.values().find(|t|t.track_type==TrackType::Video).unwrap().id.clone();
    let clip:Clip=serde_json::from_value(json!({"id":"v","type":"video","trackId":track,
        "display":{"from":0,"to":1000},"trim":{"from":0,"to":1000},"details":{"src":source}})).unwrap();
    project.clips.insert("v".into(),clip);
    project.tracks.get_mut(&track).unwrap().clip_ids.push("v".into());
    let mut base=Vec::new();
    for (label,x,y,sx,sy,flip,rotation,expected) in [
        ("base",0.0,0.0,1.0,1.0,false,0.0,(100,50,159,89)),
        ("translate",40.0,-20.0,1.0,1.0,false,0.0,(140,30,199,69)),
        ("scale",0.0,0.0,0.5,0.5,false,0.0,(130,70,159,89)),
        ("combined",40.0,-20.0,0.5,0.5,false,0.0,(170,50,199,69)),
        ("flip",0.0,0.0,1.0,1.0,true,0.0,(160,50,219,89)),
        ("rotate",0.0,0.0,1.0,1.0,false,90.0,(160,30,199,89))] {
        let t=&mut project.clips.get_mut("v").unwrap().transform;
        t.x=x;t.y=y;t.scale_x=sx;t.scale_y=sy;t.flip_x=flip;t.rotate=rotation;
        let scene=evaluate_scene(&project,0.0);
        let transform=&scene.clips.iter().find(|c|c.clip_id=="v").unwrap().transform;
        let provider=GStreamerVideoProvider::open_blocking_with_timeout(&source,Duration::from_secs(20)).unwrap();
        let providers:HashMap<String,Arc<dyn FrameProvider>>=HashMap::from([(
            source.to_string_lossy().to_string(),Arc::new(provider) as Arc<dyn FrameProvider>)]);
        let frame=render_monitor_with_providers(&project,0.0,320,180,&providers).unwrap();
        let (mut x0,mut y0,mut x1,mut y1,mut count)=(320,180,0,0,0);
        for (i,p) in frame.rgba.chunks_exact(4).enumerate() {
            if p[0]>150 && p[1]<90 && p[2]<90 {
                let xx=i%320;let yy=i/320;
                x0=x0.min(xx);y0=y0.min(yy);x1=x1.max(xx);y1=y1.max(yy);count+=1;
            }
        }
        println!("geometry {label} evaluated=({},{},{},{},flip={}) bbox=({x0},{y0})-({x1},{y1}) pixels={count}",
            transform.x,transform.y,transform.scale_x,transform.scale_y,transform.flip_x);
        println!("geometry_expected {label} {expected:?} matches={}",(x0,y0,x1,y1)==expected);
        assert!(count>0);
        if label=="base" {base=frame.rgba.clone();}
        if label=="flip" {
            for shift in [-1i32,0,1] {
                let (mut diff,mut n)=(0u64,0u64);
                for y in 0..180i32 {for x in 0..320i32 {
                    let source_x=319-x+shift;
                    if !(0..320).contains(&source_x) {continue;}
                    let a=((y*320+x)*4) as usize;
                    let b=((y*320+source_x)*4) as usize;
                    for c in 0..4 {diff+=(frame.rgba[a+c] as i32-base[b+c] as i32).unsigned_abs() as u64;n+=1;}
                }}
                println!("flip_reference shift={shift} mae={}",diff as f64/n as f64);
            }
        }
        if label=="rotate" {
            for shift_y in [-1i32,0,1] {
                for shift_x in [-1i32,0,1] {
                    let (mut diff,mut n)=(0u64,0u64);
                    for y in 0..180i32 {for x in 0..320i32 {
                        let sx=70+y+shift_x;
                        let sy=249-x+shift_y;
                        if !(0..320).contains(&sx) || !(0..180).contains(&sy) {continue;}
                        let a=((y*320+x)*4) as usize;
                        let b=((sy*320+sx)*4) as usize;
                        for c in 0..4 {diff+=(frame.rgba[a+c] as i32-base[b+c] as i32).unsigned_abs() as u64;n+=1;}
                    }}
                    println!("rotate_reference shift_x={shift_x} shift_y={shift_y} mae={}",diff as f64/n as f64);
                }
            }
        }
    }
}
