use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::preview_loop::*;
use crate::preview_pipeline::*;
use crate::*;
use octavius_playback::scene::*;

pub(crate) fn assert_send_sync<T: Send + Sync>() {}

/// `AppState` backed by a Store with real content (0..1000 ms), so
/// `content_upper_ms` is non-zero and the transport has somewhere to go.
pub(crate) fn seeded_app() -> AppState {
    let app = AppState::new();
    *app.store.lock() = seeded_store();
    app
}


/// The content duration the transport clamps and pauses against.
pub(crate) fn content_end(app: &AppState) -> f64 {
    content_upper_ms(app)
}


/// The preview-ENABLED play path, driven to completion: play arms a
/// deferred start (PR2, see [`AppState::transport_play`]) and this
/// promotes it exactly the way the playback clock does when the start
/// frame reaches the delivery ring.
///
/// Every test that pins the transport contract AFTER a play goes through
/// here: with the native preview enabled a play is a deferred start, not
/// an immediate anchor, so asserting `playing` directly after
/// `transport_play` would assert an intermediate state the product
/// deliberately never shows.
pub(crate) fn play_and_promote(app: &AppState) -> TransportState {
    let _armed = app.transport_play();
    // Bind the clone FIRST: an in-scrutinee `lock().clone()` temporary
    // would keep the guard alive across the whole `match` and promotion's
    // own `lock()` would park this thread forever (same non-reentrancy
    // rule as `publish_desired_preview_frame`).
    let pending = app.playback_preroll.lock().clone();
    if let Some(req) = pending {
        // Preview enabled: promotion IS the production promotion.
        app.promote_playback_preroll(&req, content_upper_ms(app));
    }
    // Preview disabled: `transport_play` already anchored the engine
    // (legacy synchronous path) and arms nothing to promote.
    app.playback.lock().transport
}


/// `seeded_app` plus an armed-able audio sink: a synthetic PCM buffer so
/// `play()` actually arms `playing` headless (no media decode, no
/// device — the audio thread is never started by this).
pub(crate) fn seeded_app_with_sound() -> AppState {
    let app = seeded_app();
    app.audio
        .lock()
        .install_test_buffer(vec![0.0f32; 48_000 * 2]);
    app
}


pub(crate) fn blob_sourced_video_clip(track_id: &str) -> octavius_core::model::Clip {
    let value = serde_json::json!({
        "id": "blob-clip",
        "type": "video",
        "trackId": track_id,
        "display": { "from": 0.0, "to": 1000.0 },
        "trim": { "from": 0.0, "to": 1000.0 },
        "details": { "src": "blob:http://localhost/abc" },
    });
    serde_json::from_value(value).expect("video clip fixture")
}


pub(crate) fn native_preview_acceptance_image() -> Result<PathBuf, String> {
    let dir = std::env::temp_dir().join(format!(
        "octavius-native-preview-acceptance-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).map_err(|e| format!("{e:#}"))?;
    let path = dir.join("frame.png");
    let file = std::fs::File::create(&path).map_err(|e| format!("{e:#}"))?;
    let mut encoder = png::Encoder::new(file, 2, 2);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| format!("{e:#}"))?;
    writer
        .write_image_data(&[
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ])
        .map_err(|e| format!("{e:#}"))?;
    writer.finish().map_err(|e| format!("{e:#}"))?;
    Ok(path)
}


pub(crate) fn native_preview_acceptance_project(png_src: &str) -> octavius_core::model::Project {
    use octavius_core::model::{create_empty_project, Clip};

    let mut project = create_empty_project("native-preview-acceptance");
    for seq in project.sequences.values_mut() {
        seq.canvas.width = 64;
        seq.canvas.height = 36;
    }
    let track_id = project
        .sequences
        .values()
        .next()
        .and_then(|seq| {
            seq.track_ids.iter().find(|id| {
                project.tracks.get(*id).is_some_and(|track| {
                    track.track_type == octavius_core::model::TrackType::Video
                })
            })
        })
        .cloned()
        .expect("cold-open V1 track");
    let clip: Clip = serde_json::from_value(serde_json::json!({
        "id": "c1",
        "type": "image",
        "trackId": track_id,
        "display": { "from": 0.0, "to": 1000.0 },
        "trim": { "from": 0.0, "to": 1000.0 },
        "details": { "src": png_src, "width": 2, "height": 2 },
    }))
    .expect("acceptance image clip");
    project
        .tracks
        .get_mut(&track_id)
        .expect("V1 track")
        .clip_ids
        .push("c1".to_string());
    project.clips.insert("c1".to_string(), clip);
    project
}


pub(crate) fn add_native_preview_acceptance_overlay(app: &AppState) -> bool {
    use octavius_core::commands::add_clip;

    let track_id = app
        .store
        .lock()
        .project
        .sequences
        .values()
        .next()
        .and_then(|seq| seq.track_ids.first().cloned())
        .expect("V1 track");
    let clip: octavius_core::model::Clip = serde_json::from_value(serde_json::json!({
        "id": "c2",
        "type": "colormatte",
        "trackId": track_id,
        "display": { "from": 0.0, "to": 1000.0 },
        "trim": { "from": 0.0, "to": 1000.0 },
        "details": { "color": "#00ff00" },
    }))
    .expect("acceptance overlay clip");
    let applied = app.store.lock().dispatch(add_clip(clip, Some(track_id)));
    if applied {
        app.invalidate_render_caches();
    }
    applied
}


pub(crate) fn seeded_store() -> octavius_app::dispatch::Store {
    use octavius_core::commands::{add_clip, set_playhead, EditorCommand};
    use octavius_core::model::{Clip, ClipType, TimeRange, Track, TrackGroup, TrackType};
    let mut s = octavius_app::dispatch::Store::new("t");
    s.project.tracks.clear();
    for seq in s.project.sequences.values_mut() {
        seq.track_ids.clear();
    }
    s.dispatch(EditorCommand::AddTrack {
        track: Track {
            id: "v1".into(),
            track_type: TrackType::Video,
            group: TrackGroup::Video,
            name: "V1".into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            paired_track_id: None,
            format: None,
            applied_effects: Vec::new(),
            solo: false,
        },
    });
    let clip = Clip {
        id: "a".into(),
        clip_type: ClipType::Video,
        track_id: "v1".into(),
        asset_id: None,
        name: "a".into(),
        display: TimeRange {
            from: 0.0,
            to: 1000.0,
        },
        trim: TimeRange {
            from: 0.0,
            to: 1000.0,
        },
        transform: Default::default(),
        details: serde_json::json!({"volume": 100}),
        applied_effects: vec![],
        effect_ids: vec![],
        keyframe_ids: vec![],
        metadata: None,
        link_group_id: None,
        is_rotoscope_subject: false,
        rotoscope_source_track_id: None,
        rotoscope_matte_set_id: None,
        rotoscope_matte_version: None,
        rotoscope_matte_quality: None,
        label: None,
        is_merged: false,
        merged_clip_data: None,
        source_fps: None,
        source_duration: None,
        insertion_in: None,
        insertion_out: None,
    };
    s.dispatch(add_clip(clip, Some("v1".to_string())));
    s.dispatch(set_playhead(4000.0));
    s.history = octavius_core::history::History::new();
    s
}


