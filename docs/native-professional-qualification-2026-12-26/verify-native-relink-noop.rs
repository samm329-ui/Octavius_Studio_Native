use octavius_core::{model::{create_empty_project, Clip, MediaAsset}, reduce, commands::EditorCommand};
use serde_json::json;

fn main() {
    let mut project = create_empty_project("relink audit");
    let parse = |v: serde_json::Value| -> EditorCommand { serde_json::from_value(v).unwrap() };
    let upload = json!({"type":"ADD_UPLOAD", "payload":{"upload":{
        "id":"row", "fileName":"old.mp4", "filePath":"old.mp4", "fileSize":111,
        "contentType":"video/mp4", "type":"video", "objectUrl":"old.mp4",
        "status":"completed", "progress":100, "createdAt":0, "nativePath":"old.mp4"
    }}});
    assert!(reduce(&mut project, parse(upload)));
    let update = json!({"type":"UPDATE_UPLOAD", "payload":{"id":"row", "patch":{
        "nativePath":"new.mp4", "objectUrl":"new.mp4", "fileName":"new.mp4",
        "fileSize":9999, "persistStatus":"persisted"
    }}});
    let first = reduce(&mut project, parse(update.clone()));
    let retry = reduce(&mut project, parse(update));
    println!("first_update_applied={first} identical_retry_applied={retry}");
    assert!(first);
    assert!(!retry);
    if let Some(path) = std::env::args().nth(1) {
        let track = project.tracks.values().find(|t| t.name == "V1").unwrap().id.clone();
        let clip: Clip = serde_json::from_value(json!({"id":"clip", "type":"video",
            "trackId":track, "assetId":"row", "display":{"from":0,"to":1000},
            "trim":{"from":0,"to":1000}, "details":{"src":"old.mp4","nativePath":"old.mp4"}
        })).unwrap();
        let asset: MediaAsset = serde_json::from_value(json!({"id":"row", "name":"new.mp4",
            "kind":"video", "nativePath":"new.mp4"})).unwrap();
        project.media_assets.push(asset);
        project.clips.insert(clip.id.clone(), clip);
        project.tracks.get_mut(&track).unwrap().clip_ids.push("clip".into());
        let path = std::path::Path::new(&path);
        octavius_app::persistence_ops::save_project_to_file(&project, path).unwrap();
        let reopened = octavius_app::persistence_ops::load_project_only(path).unwrap();
        let asset = reopened.media_assets.iter().find(|a| a.id == "row").unwrap();
        let clip = &reopened.clips["clip"];
        println!("reopened_asset={:?} reopened_clip_path={}", asset.native_path, clip.details["nativePath"]);
        assert_eq!(asset.native_path.as_deref(), Some("new.mp4"));
        assert_eq!(clip.details["nativePath"], "old.mp4");
    }
}
