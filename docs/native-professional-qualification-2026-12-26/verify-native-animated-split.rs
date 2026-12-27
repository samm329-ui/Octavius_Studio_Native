// Demonstrate interpolation continuity across a native clip split.
use ner_curves::{sample_track, CurveKeyframe};
use octavius_core::model::{create_empty_project, Clip};
use octavius_core::{commands::split_clip, reduce};

fn main() {
    let mut project = create_empty_project("audit");
    let track = project.tracks.values().find(|t| t.name == "V1").unwrap().id.clone();
    let mut original: Clip = serde_json::from_str(r#"{
        "id":"animated", "type":"video", "trackId":"placeholder",
        "display":{"from":0,"to":1000}, "trim":{"from":0,"to":1000}
    }"#).unwrap();
    original.track_id = track.clone();
    project.clips.insert(original.id.clone(), original);
    project.tracks.get_mut(&track).unwrap().clip_ids.push("animated".into());
    let bag: serde_json::Value = serde_json::from_str(r#"{"opacity":{"defaultValue":1,"keyframes":[
        {"id":"a","time":0,"value":0,"interpolation":"linear"},
        {"id":"b","time":1000,"value":1,"interpolation":"linear"}
    ]}}"#).unwrap();
    let original_keys: Vec<CurveKeyframe> = serde_json::from_value(bag["opacity"]["keyframes"].clone()).unwrap();
    project.keyframes_by_clip.insert("animated".into(), bag);
    assert!(reduce(&mut project, split_clip("animated", 500.0)));
    let mut pieces: Vec<_> = project.clips.values().collect();
    pieces.sort_by(|a,b| a.display.from.total_cmp(&b.display.from));
    let keys = |index: usize| -> Vec<CurveKeyframe> {
        serde_json::from_value(project.keyframes_by_clip[&pieces[index].id]["opacity"]["keyframes"].clone()).unwrap()
    };
    let original = [sample_track(&original_keys, 1.0, 250.0), sample_track(&original_keys, 1.0, 750.0)];
    let split = [sample_track(&keys(0), 1.0, 250.0), sample_track(&keys(1), 1.0, 250.0)];
    println!("Original samples at 250/750 ms: {original:?}; split samples: {split:?}");
    assert_eq!(original, [0.25, 0.75]);
    assert_eq!(split, [0.0, 1.0]);
}
