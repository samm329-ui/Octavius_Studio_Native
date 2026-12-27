// Exercise native split with an authored linear speed ramp.
use octavius_core::model::{create_empty_project, Clip};
use octavius_core::{commands::split_clip, reduce};

fn main() {
    let mut project = create_empty_project("audit");
    let track = project.tracks.values().find(|t| t.name == "V1").unwrap().id.clone();
    let mut original: Clip = serde_json::from_str(r#"{
        "id":"ramp", "type":"video", "trackId":"placeholder",
        "display":{"from":0,"to":1000}, "trim":{"from":0,"to":500},
        "details":{"timeRemap":100,"playbackRate":1}
    }"#).unwrap();
    original.track_id = track.clone();
    project.clips.insert(original.id.clone(), original);
    project.tracks.get_mut(&track).unwrap().clip_ids.push("ramp".into());
    let bag = serde_json::from_str(r#"{"timeRemap":{"defaultValue":100,"keyframes":[
        {"id":"a","time":0,"value":0,"interpolation":"linear"},
        {"id":"b","time":1000,"value":100,"interpolation":"linear"}
    ]}}"#).unwrap();
    project.keyframes_by_clip.insert("ramp".into(), bag);
    assert!(reduce(&mut project, split_clip("ramp", 500.0)));
    let mut pieces: Vec<_> = project.clips.values().collect();
    pieces.sort_by(|a,b| a.display.from.total_cmp(&b.display.from));
    assert_eq!(pieces.len(), 2);
    println!("Head trim: {:?}; tail trim: {:?}", pieces[0].trim, pieces[1].trim);
    println!("Head keys: {}", project.keyframes_by_clip.get(&pieces[0].id).unwrap());
    println!("Tail keys: {}", project.keyframes_by_clip.get(&pieces[1].id).unwrap());
    println!("Reference source boundary at 500 ms: 125 ms");
    assert_eq!(pieces[1].trim.from, 500.0);
    assert_eq!(project.keyframes_by_clip[&pieces[1].id]["timeRemap"]["keyframes"][0]["time"], 500.0);
}
