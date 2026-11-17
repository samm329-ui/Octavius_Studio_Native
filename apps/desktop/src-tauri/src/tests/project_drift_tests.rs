//! Asset-identity drift detection.
//!
//! Runtime evidence (2026-11): the active project was `project-ce4971b203de4f…`
//! while media URLs named `project-ce4971b203de4f99ae85c` — the percent-encoded
//! asset-protocol form of the very same id. The marker extractor must compare
//! the decoded directory component, not the raw encoded bytes, or ordinary
//! URLs report phantom drift.

use octavius_core::model::{create_empty_project, Clip, MediaAsset};

fn clip_with_details(id: &str, details: serde_json::Value) -> Clip {
    let value = serde_json::json!({
        "id": id,
        "type": "video",
        "trackId": "v1",
        "display": { "from": 0.0, "to": 1000.0 },
        "trim": { "from": 0.0, "to": 1000.0 },
        "details": details,
    });
    serde_json::from_value(value).expect("clip fixture")
}

fn project_with_clips_and_assets(clips: Vec<Clip>, assets: Vec<MediaAsset>) -> octavius_core::model::Project {
    let mut project = create_empty_project("drift-test");
    for clip in clips {
        project.clips.insert(clip.id.clone(), clip);
    }
    project.media_assets = assets;
    project
}

#[test]
fn identical_identity_is_not_drift() {
    let dir = r"C:\Users\jishu\AppData\Roaming\studio.octavius.editor\projects\project-aaa111bbb";
    let project = project_with_clips_and_assets(
        vec![clip_with_details(
            "c1",
            serde_json::json!({ "src": format!("{dir}\\assets\\hash.mp4"), "nativePath": format!("{dir}\\assets\\hash.mp4") }),
        )],
        vec![],
    );
    // The project id is uuid-shaped; override it to match the path for the test.
    let project = octavius_core::model::Project {
        id: "aaa111bbb".to_string(),
        ..project
    };
    let foreign = crate::commands::project::collect_project_asset_drift(&project);
    assert!(foreign.is_empty(), "identical identity must not report drift, got {foreign:?}");
}

#[test]
fn percent_encoded_same_identity_is_not_drift() {
    // The exact runtime shape from the boot log: the asset URL percent-encodes
    // the separators (`%5C` for `\`). The raw text contains NO path separator
    // characters at all before decoding.
    let mut project = project_with_clips_and_assets(
        vec![clip_with_details(
            "c1",
            serde_json::json!({
                "src": "http://asset.localhost/C%3A%5CUsers%5Cme%5CAppData%5CRoaming%5Cstudio.octavius.editor%5Cprojects%5Cproject-ce4971b203de4f99ae85c%5Cassets%5Cb98578cf3f00a2b2.mp4"
            }),
        )],
        vec![],
    );
    project.id = "ce4971b203de4f99ae85c".to_string();
    let foreign = crate::commands::project::collect_project_asset_drift(&project);
    assert!(foreign.is_empty(), "percent-encoded identical identity must not report drift, got {foreign:?}");
}

#[test]
fn genuinely_foreign_identity_is_reported() {
    let mut project = project_with_clips_and_assets(
        vec![
            clip_with_details(
                "c1",
                serde_json::json!({
                    "src": "http://asset.localhost/C%3A%5Cprojects%5Cproject-ce4971b203de4f99ae85c%5Cassets%5Ca.mp4"
                }),
            ),
            clip_with_details(
                "c2",
                serde_json::json!({ "nativePath": r"C:\projects\project-fff222ddd\assets\b.wav" }),
            ),
        ],
        vec![MediaAsset {
            id: "a1".to_string(),
            name: "b.wav".to_string(),
            kind: "audio".to_string(),
            duration: None,
            width: None,
            height: None,
            fps: None,
            probe: None,
            persist_status: None,
            asset_ref: None,
            decode_strategy: None,
            native_path: Some(r"C:\projects\project-aaa111bbb\assets\c.mp4".to_string()),
            source_url: None,
            provenance: None,
        }],
    );
    project.id = "active-id".to_string();
    let mut foreign = crate::commands::project::collect_project_asset_drift(&project);
    foreign.sort();
    assert_eq!(foreign, vec![
        "aaa111bbb".to_string(),
        "ce4971b203de4f99ae85c".to_string(),
        "fff222ddd".to_string(),
    ]);
}

#[test]
fn media_assets_foreign_identity_is_reported() {
    let project = project_with_clips_and_assets(
        vec![],
        vec![MediaAsset {
            id: "a1".to_string(),
            name: "c.mp4".to_string(),
            kind: "video".to_string(),
            duration: None,
            width: None,
            height: None,
            fps: None,
            probe: None,
            persist_status: None,
            asset_ref: None,
            decode_strategy: None,
            native_path: Some(r"C:\projects\project-ce4971b203de4f99ae85c\assets\c.mp4".to_string()),
            source_url: None,
            provenance: None,
        }],
    );
    let mut project = project;
    project.id = "active-id".to_string();
    let foreign = crate::commands::project::collect_project_asset_drift(&project);
    assert_eq!(foreign, vec!["ce4971b203de4f99ae85c".to_string()]);
}
