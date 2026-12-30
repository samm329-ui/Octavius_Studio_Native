use octavius_app::dispatch::Store;
use octavius_core::{commands::*, model::{Clip,TimeRange}};
use serde_json::json;
fn main() {
    let mut s=Store::new("locked audit");
    let tid=s.project.tracks.values().find(|t|t.name=="V1").unwrap().id.clone();
    let c:Clip=serde_json::from_value(json!({"id":"audit","type":"video","trackId":tid,
        "name":"audit","display":{"from":0,"to":2000},"trim":{"from":0,"to":2000}})).unwrap();
    assert!(s.dispatch(add_clip(c,None)));
    assert!(s.dispatch(update_track(&tid,Some(true),None,None,None,None)));
    let before=serde_json::to_value(&s.project.clips["audit"]).unwrap();
    for (name,cmd) in [
        ("move",move_clip("audit",500.0,None)),
        ("trim",trim_clip("audit",TimeRange{from:0.0,to:1000.0},None)),
        ("split",split_clip("audit",1000.0)),
        ("delete",delete_clip("audit")),
        ("label",set_clip_label("audit",Some("changed".into()))),
    ] {
        let applied=s.dispatch(cmd);
        println!("locked {name}: applied={applied}");
        assert!(!applied);
        assert_eq!(before,serde_json::to_value(&s.project.clips["audit"]).unwrap());
    }
    assert!(s.dispatch(update_track(&tid,Some(false),None,None,None,None)));
    assert!(s.dispatch(move_clip("audit",500.0,None)));
    assert_eq!(s.project.clips["audit"].display.from,500.0);
    println!("unlocked move: applied=true start=500");
}
