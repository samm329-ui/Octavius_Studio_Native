use octavius_core::model::{create_empty_project,Clip};
use octavius_playback::scene::{evaluate_scene,render_monitor_with_providers};
use ner_decoder::{FrameProvider,ImageProvider};
use serde_json::json;
use std::{collections::HashMap,path::PathBuf,sync::Arc};

fn encode(x:f64)->u8 {
    let v=if x<=0.0031308 {12.92*x} else {1.055*x.powf(1.0/2.4)-0.055};
    (255.0*v).round() as u8
}
fn main() {
    let dir=PathBuf::from(std::env::args_os().nth(1).unwrap());
    let mut p=create_empty_project("alpha composition qualification");
    let mut overlay=p.tracks.values().find(|t|t.name=="V1").unwrap().clone();
    overlay.id="overlay-track".into();overlay.name="V2".into();overlay.order=1;overlay.paired_track_id=None;
    for t in p.tracks.values_mut().filter(|t|t.name=="A1") {t.order=2;}
    p.tracks.insert(overlay.id.clone(),overlay);
    for seq in p.sequences.values_mut() {
        seq.canvas.width=100;seq.canvas.height=50;seq.track_ids.insert(1,"overlay-track".into());
    }
    let mut providers:HashMap<String,Arc<dyn FrameProvider>>=HashMap::new();
    for (id,track_name,file) in [("bottom","V1","blue.png"),("top","V2","red-alpha.png")] {
        let track=p.tracks.values().find(|t|t.name==track_name).unwrap().id.clone();
        let path=dir.join(file);
        let clip:Clip=serde_json::from_value(json!({"id":id,"type":"video","trackId":track,
            "display":{"from":0,"to":1000},"trim":{"from":0,"to":1000},
            "details":{"src":path,"width":100,"height":50}})).unwrap();
        p.clips.insert(id.into(),clip);
        p.tracks.get_mut(&track).unwrap().clip_ids.push(id.into());
        providers.insert(path.to_string_lossy().into_owned(),Arc::new(ImageProvider::open(&path).unwrap()));
    }
    let scene=evaluate_scene(&p,0.0);
    println!("evaluated clip order={:?}",scene.clips.iter().map(|c|&c.clip_id).collect::<Vec<_>>());
    let frame=render_monitor_with_providers(&p,0.0,100,50,&providers).unwrap();
    for (i,a) in [0u8,64,128,192,255].into_iter().enumerate() {
        let offset=(25*100+i*20+10)*4;
        let actual=&frame.rgba[offset..offset+4];
        let expected=[encode(a as f64/255.0),0,encode(1.0-a as f64/255.0),255];
        println!("alpha={a} expected={expected:?} actual={actual:?}");
        for c in 0..4 {assert!((actual[c] as i16-expected[c] as i16).abs()<=2);}
    }
}
