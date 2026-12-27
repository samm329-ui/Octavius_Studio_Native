use octavius_core::model::Project;
use octavius_playback::scene::evaluate_scene;
use serde_json::{json, Value};
use std::io::{self, Read};

fn main() {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text).unwrap();
    let input: Value = serde_json::from_str(&text).unwrap();
    let project: Project = serde_json::from_value(input).unwrap();
    let mut result = Vec::new();
    for time in [1000.0, 2250.0, 4500.0, 5500.0, 5999.0, 6000.0, 6250.0] {
        let scene = evaluate_scene(&project, time);
        let mut clips: Vec<_> = scene.clips.iter().map(|clip| json!({
            "id": clip.clip_id,
            "sourceMs": clip.media.as_ref().map(|media| media.local_time_ms),
            "opacity": clip.transition_opacity
        })).collect();
        clips.sort_by_key(|clip| clip["id"].as_str().unwrap_or("").to_owned());
        result.push(json!({"timeMs":time,"clips":clips}));
    }
    println!("{}", serde_json::to_string(&result).unwrap());
}
