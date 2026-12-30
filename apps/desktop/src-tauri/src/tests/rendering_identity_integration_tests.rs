//! R0-B2 runtime integration: snapshot publication -> production render ->
//! frame-cache insertion/lookup -> ORPV delivery -> native acknowledgement.
//!
//! The render worker THREAD is not started; every function below is the exact
//! production function that worker calls (`render_frame_cancellable`,
//! `live_cache_insert`, `cached_frame_rgba`, `send_frame_with_composition`,
//! `note_composition_accepted`, `acknowledge_on_state`). The snapshot is
//! published through `SnapshotCache::publish`, the same entry the rebuilder uses.

use crate::preview_loop::*;
use crate::preview_pipeline::*;
use crate::*;
use ner_protocol::rendering_profile::RenderingProfile;
use octavius_playback::scene::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::monitor_presentation::CompositionIdentity;

fn project_with_matte(fps: f64) -> octavius_core::model::Project {
    use octavius_core::model::{create_empty_project, Clip, TrackType};

    let mut project = create_empty_project("r0b2-identity");
    for seq in project.sequences.values_mut() {
        seq.canvas.width = 64;
        seq.canvas.height = 36;
        seq.fps = fps;
        // `select_frame_rate` prefers a persisted timebase over fps; clear it
        // so the fixture's rate is the one the production selector returns.
        seq.timebase = None;
    }
    let track_id = project
        .sequences
        .values()
        .next()
        .and_then(|seq| {
            seq.track_ids.iter().find(|id| {
                project
                    .tracks
                    .get(*id)
                    .is_some_and(|track| track.track_type == TrackType::Video)
            })
        })
        .cloned()
        .expect("default project has a video track");
    let clip: Clip = serde_json::from_value(serde_json::json!({
        "id": "matte-1",
        "type": "colormatte",
        "trackId": track_id,
        "display": { "from": 0.0, "to": 1000.0 },
        "trim": { "from": 0.0, "to": 1000.0 },
        "details": { "color": "#00ff00" },
    }))
    .expect("colormatte clip fixture");
    project
        .tracks
        .get_mut(&track_id)
        .expect("video track")
        .clip_ids
        .push("matte-1".to_string());
    project.clips.insert("matte-1".to_string(), clip);
    project
}

/// Publish through the real snapshot cache (the rebuilder's entry point).
fn publish(app: &AppState, project: octavius_core::model::Project) -> Arc<RenderSnapshot> {
    let project = Arc::new(project);
    let state = Arc::new(project_to_state(&project));
    app.preview_snapshot.publish(RenderSnapshot {
        project_epoch: app.store.lock().epoch(),
        revision: 0, // stamped with the cache's current revision
        complete: true,
        project,
        state,
        required_sources: vec![],
        providers: Arc::new(std::collections::HashMap::new()),
        font_store: Arc::new(ner_renderer::FontStore::new()),
        font_key: vec![],
    });
    app.preview_snapshot.current().expect("published snapshot")
}

fn capturing_channel() -> (
    tauri::ipc::Channel<tauri::ipc::InvokeResponseBody>,
    Arc<Mutex<Vec<Vec<u8>>>>,
) {
    let captured = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
    let sink = captured.clone();
    let channel = tauri::ipc::Channel::new(move |body| {
        match body {
            tauri::ipc::InvokeResponseBody::Raw(bytes) => {
                sink.lock().expect("captured sink poisoned").push(bytes);
            }
            tauri::ipc::InvokeResponseBody::Json(_) => {
                panic!("frame stream must send raw bytes, not JSON")
            }
        }
        Ok(())
    });
    (channel, captured)
}

/// Render one frame through the production path and return it.
fn render_one(snapshot: &RenderSnapshot) -> RenderedFrame {
    let rate = octavius_core::selectors::select_frame_rate(&snapshot.project);
    let mut ctx = PreviewRenderContext::new();
    let cancel = Arc::new(AtomicBool::new(false));
    render_frame_cancellable(
        &mut ctx,
        snapshot,
        0.0,
        64,
        36,
        rate.as_f64(),
        rate,
        &cancel,
        1.0,
    )
    .expect("production render must not fail")
    .expect("the matte frame must render")
    .0
}

#[test]
fn live_render_to_delivery_preserves_identity_and_payload_format() {
    let app = AppState::new();
    let snapshot = publish(&app, project_with_matte(30.0));
    // The rebuilder's publication is followed by the edit/import boundary,
    // which installs the cache identity and advances the revision.
    app.invalidate_render_caches();

    let rate = octavius_core::selectors::select_frame_rate(&snapshot.project);
    let fps = rate.as_f64();
    let generation = app.preview_generation.load(Ordering::Acquire);
    let revision = app.preview_snapshot.revision();

    // 1. Render through the exact production function.
    let rendered = render_one(&snapshot);

    // 2. Delivered payload format matches its declared RGBA8 transport.
    assert_eq!(
        rendered.rgba.len(),
        (rendered.width as usize) * (rendered.height as usize) * 4,
        "delivered payload must be exactly width*height*4 RGBA8 bytes"
    );

    // 3. Insert through the guarded production path.
    let key = PreviewFrameKey {
        frame_index: rendered.key.frame_index,
        width: 64,
        height: 36,
    }
    .to_cache_key_for_profile(fps, 64, 36, RenderingProfile::Rgba8Fast);
    let inserted = app.live_cache_insert(
        key,
        RgbaFrame::new(rendered.width, rendered.height, rendered.rgba.clone()),
        fps,
        generation,
        revision,
    );
    assert!(matches!(inserted, LiveCacheInsert::Inserted));

    // 4. Lookup through the guarded production reader.
    assert!(
        cached_frame_rgba(&app.frame_cache, key).is_some(),
        "the inserted frame must be served in the same era"
    );

    // 5. Deliver over the real ORPV wire.
    let (channel, captured) = capturing_channel();
    let context_id = {
        // Production attach/detach fences the domain under the publish gate;
        // attach_channel alone (the raw stream call) does not.
        let _gate = app.publish_gate.lock();
        let id = app.frame_stream.attach_channel(channel);
        app.fence_presentation_domain_locked();
        id
    };
    let identity = crate::preview_identity::FramePublishIdentity {
        kind: crate::preview_identity::PreviewContextKind::Live,
        context_id,
        generation,
        revision,
        frame_index: rendered.key.frame_index as u64,
        timestamp_us: 0,
    };
    let composition = CompositionIdentity {
        kind: 1,
        context_id,
        generation,
        revision,
        frame_index: rendered.key.frame_index,
        timestamp_us: 0,
        sequence: 0,
        structure: vec![],
        frame_position: Default::default(),
    };
    let (outcome, sequence) = app.frame_stream.send_frame_with_composition(
        &rendered,
        &identity,
        &app.presentation_sidecar,
        composition.clone(),
    );
    assert_eq!(outcome, crate::frame_stream::StreamSend::Sent);

    // 6. The wire payload is RGBA8 with the exact declared geometry.
    {
        let messages = captured.lock().expect("captured frames");
        let msg = messages.last().expect("one delivered message");
        let w = u32::from_le_bytes(msg[8..12].try_into().unwrap());
        let h = u32::from_le_bytes(msg[12..16].try_into().unwrap());
        let seq = u64::from_le_bytes(msg[48..56].try_into().unwrap());
        assert_eq!((w, h), (rendered.width, rendered.height));
        assert_eq!(seq, sequence);
        assert_eq!(
            msg.len(),
            crate::preview_identity::HEADER_LEN + (w * h * 4) as usize,
            "wire payload must be exactly the declared RGBA8 bytes"
        );
    }
    // The sidecar's registered identity is the wire identity, not a placeholder.
    let registered = app
        .presentation_sidecar
        .lookup(context_id, sequence)
        .expect("the sent frame must be registered under its wire sequence");
    assert_eq!(
        registered.sequence, sequence,
        "sidecar registration and ORPV header must carry the same sequence"
    );

    // 7. Record the accepted presentation and acknowledge it, as delivery does.
    app.note_composition_accepted(composition.clone(), true);
    let (ack, valid_asset, valid_request, _) = crate::commands::preview_stream::acknowledge_on_state(
        &app, context_id, sequence,
    );
    assert_eq!(ack, crate::monitor_presentation::AckOutcome::Removed);
    assert!(
        valid_asset && valid_request,
        "a current-domain ack must confirm the exact transmitted frame"
    );

    // 8. Duplicate acknowledgement cannot confirm twice.
    let (ack_dup, valid_asset_dup, valid_request_dup, _) =
        crate::commands::preview_stream::acknowledge_on_state(&app, context_id, sequence);
    assert_eq!(ack_dup, crate::monitor_presentation::AckOutcome::Duplicate);
    assert!(!valid_asset_dup && !valid_request_dup);

    // 9. The explicit post-send identity path agrees.
    let composition2 = CompositionIdentity { sequence: 0, ..composition };
    let (outcome2, sequence2) = app.frame_stream.send_frame_with_composition(
        &rendered,
        &identity,
        &app.presentation_sidecar,
        composition2.clone(),
    );
    assert_eq!(outcome2, crate::frame_stream::StreamSend::Sent);
    let presented2 = CompositionIdentity { sequence: sequence2, ..composition2 };
    app.note_composition_accepted(presented2, true);
    let (ack2, valid_asset2, valid_request2, _) =
        crate::commands::preview_stream::acknowledge_on_state(&app, context_id, sequence2);
    assert_eq!(ack2, crate::monitor_presentation::AckOutcome::Removed);
    assert!(valid_asset2 && valid_request2);
}

#[test]
fn revision_timebase_and_profile_changes_invalidate_incompatible_frames() {
    let app = AppState::new();
    let snapshot = publish(&app, project_with_matte(30.0));
    app.invalidate_render_caches();
    let fps = octavius_core::selectors::select_frame_rate(&snapshot.project).as_f64();
    let generation = app.preview_generation.load(Ordering::Acquire);
    let revision = app.preview_snapshot.revision();
    let rendered = render_one(&snapshot);
    let key = PreviewFrameKey {
        frame_index: rendered.key.frame_index,
        width: 64,
        height: 36,
    }
    .to_cache_key_for_profile(fps, 64, 36, RenderingProfile::Rgba8Fast);
    assert!(matches!(
        app.live_cache_insert(
            key,
            RgbaFrame::new(rendered.width, rendered.height, rendered.rgba.clone()),
            fps,
            generation,
            revision
        ),
        LiveCacheInsert::Inserted
    ));

    // Revision change: the era moves, the entry is gone.
    app.note_preview_content_edit();
    assert!(cached_frame_rgba(&app.frame_cache, key).is_none());
    let next_revision = app.preview_snapshot.revision();
    assert!(matches!(
        app.live_cache_insert(
            key,
            RgbaFrame::new(rendered.width, rendered.height, rendered.rgba.clone()),
            fps,
            generation,
            next_revision
        ),
        LiveCacheInsert::Inserted
    ));

    // Profile change: working frames are invalidated.
    app.preview_configure_with_profile(true, 64, 36, RenderingProfile::Rgba16FloatQuality);
    assert!(cached_frame_rgba(&app.frame_cache, key).is_none());
    assert_eq!(
        app.frame_cache.lock().profile(),
        RenderingProfile::Rgba16FloatQuality
    );

    // Timebase change: publish a 25 fps snapshot and fence again.
    let snapshot_25 = publish(&app, project_with_matte(25.0));
    app.invalidate_render_caches();
    let identity = app.frame_cache.lock().identity().clone();
    assert_eq!(identity.timebase_num, 25);
    assert_eq!(identity.timebase_den, 1);
    assert_eq!(identity.sequence_id, snapshot_25.project.root_sequence_id);
    assert_eq!(identity.revision, snapshot_25.revision);
}
