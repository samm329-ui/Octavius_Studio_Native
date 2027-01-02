use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::preview_loop::*;
use crate::preview_pipeline::*;
use crate::*;
use octavius_playback::scene::*;

use super::helpers::*;

#[test]
fn project_hydrate_swaps_an_empty_store_to_the_pushed_project() {
    // Boot contract for `octavius_project_hydrate` (tested at the engine
    // level per ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§10.1: tauri::State cannot be constructed in a unit test).
    // The editor boots by restoring localStorage into the TS store only;
    // without this swap the shell keeps the seeded/empty project while the
    // UI shows clips, and the native preview renders black with zero skips
    // (nothing to skip) ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the reload divergence.
    let app = AppState::new();
    assert!(
        app.store.lock().project.clips.is_empty(),
        "precondition: fresh shell, empty project"
    );

    // A project shaped exactly like a TS boot payload (serialize a real
    // store project, as JSON.stringify would), carrying one clip.
    let pushed = {
        let s = seeded_store();
        assert!(
            !s.project.clips.is_empty(),
            "precondition: pushed project has clips"
        );
        serde_json::to_value(&s.project).expect("project must serialize")
    };
    let before = app.store.lock().revision();

    // The command body, minus Tauri wrappers: parse loudly, swap, clear
    // the frame cache (a different project invalidates every cached frame).
    let (project, _meta) = octavius_app::persistence_ops::load_project_from_value(&pushed)
        .expect("a TS-shaped project must hydrate");
    app.frame_cache.lock().insert(
        FrameKey::new(0, 64, 64),
        RgbaFrame::new(64, 64, vec![1u8; 64 * 64 * 4]),
        30.0,
    );
    {
        let mut s = app.store.lock();
        s.replace_project(project);
    }
    app.frame_cache.lock().clear();

    let after = app.store.lock();
    assert!(
        !after.project.clips.is_empty(),
        "the pushed clips must land"
    );
    assert!(
        after.revision() > before,
        "mirrors must re-read unconditionally after a swap"
    );
    assert!(
        app.frame_cache.lock().is_empty(),
        "stale frames from the previous project must not survive"
    );
}


#[test]
fn project_hydrate_rejects_garbage_without_touching_the_store() {
    // Lock 7: a shape mismatch fails LOUDLY and leaves the store alone ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â
    // silently keeping the old project while the UI shows another is the
    // defect this endpoint exists to remove.
    let app = seeded_app();
    let clip_count = app.store.lock().project.clips.len();
    for bad in [serde_json::json!({}), serde_json::json!("not a project")] {
        let res = octavius_app::persistence_ops::load_project_from_value(&bad);
        assert!(res.is_err(), "must reject {bad}");
    }
    assert_eq!(
        app.store.lock().project.clips.len(),
        clip_count,
        "rejected hydrates must not touch the store"
    );
}


#[test]
fn project_asset_sync_repoints_the_provider_base() {
    // Phase 0: the provider cache must resolve against the active
    // project's asset directory, never the process working directory.
    let app = AppState::new();
    let base = std::env::temp_dir().join(format!("octavius-asset-sync-{}", std::process::id()));
    *app.assets_base.lock() = base.clone();
    let dir = app.sync_project_assets().expect("sync must succeed");
    let id = app.store.lock().project.id.clone();
    assert!(
        dir.starts_with(&base),
        "asset dir {dir:?} must live under the configured base"
    );
    assert!(
        dir.to_string_lossy().contains(&id[..8.min(id.len())]) || dir.ends_with("assets"),
        "asset dir {dir:?} must be project-scoped"
    );
    assert!(dir.is_dir(), "sync must create the directory");
    assert_eq!(
        app.media.assets_dir(),
        dir,
        "the provider cache must follow the sync"
    );
}


#[test]
fn import_copies_into_project_storage_and_stays_resolvable() {
    // Phase 0 gate, engine level (ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§10.1: Tauri `State` is untestable, so
    // the command's bodies are driven directly): a picked file lands as a
    // project-owned copy whose path the native resolver opens.
    let app = AppState::new();
    let base =
        std::env::temp_dir().join(format!("octavius-import-store-{}", std::process::id()));
    *app.assets_base.lock() = base.clone();
    app.sync_project_assets().expect("sync must succeed");

    // Source lives OUTSIDE project storage, like a file-picker result.
    let outside = base.join("picked");
    std::fs::create_dir_all(&outside).unwrap();
    let source = outside.join("clip.png");
    {
        let file = std::fs::File::create(&source).unwrap();
        let mut encoder = png::Encoder::new(file, 2, 2);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&[
                255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
            ])
            .unwrap();
        writer.finish().unwrap();
    }

    let stored = project_ingest_source(&app, &source).expect("ingest must copy");
    assert_ne!(
        stored.path, source,
        "the stored copy must not be the picked file"
    );
    assert!(
        stored.path.starts_with(app.media.assets_dir()),
        "the stored copy must live under the project assets dir"
    );
    let result = import_stored_media(&app, &stored).expect("import must register");
    assert_eq!(result.path, stored.path.to_string_lossy());
    assert!(result.size_bytes > 0, "a real file is never 0 bytes");

    let resolved = octavius_media::resolve_media_source(&result.path, &app.media.assets_dir());
    assert_eq!(
        resolved.map(|p| p.to_string_lossy().into_owned()),
        Some(result.path.clone()),
        "the imported path must resolve through the same base the providers use"
    );
    let rows = octavius_app::media_ops::media_rows(&app.store.lock());
    assert!(
        rows.iter().any(|row| row.path == result.path),
        "the library must list the stored copy"
    );
}


#[test]
fn blob_upload_session_stages_chunks_and_finishes_into_storage() {
    // Phase 0C migration path, engine level: start ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ chunk ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ finish moves
    // staged bytes into project storage and registers them; abort deletes
    // the staging file instead.
    let app = AppState::new();
    let base = std::env::temp_dir().join(format!("octavius-blob-store-{}", std::process::id()));
    *app.assets_base.lock() = base;
    app.sync_project_assets().expect("sync must succeed");

    let png_bytes = {
        let mut buf = Vec::new();
        let mut encoder = png::Encoder::new(&mut buf, 2, 2);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer
            .write_image_data(&[
                0, 0, 255, 255, 255, 255, 0, 255, 0, 255, 0, 255, 0, 0, 0, 255,
            ])
            .unwrap();
        writer.finish().unwrap();
        buf
    };
    let id = blob_upload_start(&app, "migrated.png".to_string()).expect("start");
    let total = blob_upload_chunk(&app, &id, &png_bytes).expect("chunk");
    assert_eq!(total, png_bytes.len() as u64);
    let (stored, original_name) = blob_upload_finish(&app, &id).expect("finish");
    assert!(
        stored.path.starts_with(app.media.assets_dir()),
        "finished bytes must land in project storage"
    );
    assert_eq!(
        original_name, "migrated.png",
        "the user's filename must survive the content-addressed copy"
    );
    assert!(
        !app.blob_uploads.lock().contains_key(&id),
        "finish must drain the session"
    );
    let result =
        import_stored_media_as(&app, &stored, Some(&original_name)).expect("register");
    assert_eq!(result.path, stored.path.to_string_lossy());
    assert_eq!(
        result.name, "migrated.png",
        "the media library must display the original name, not the hash name"
    );
    assert!(
        result.source_name == "migrated.png",
        "the original filename must always survive an import"
    );

    let doomed = blob_upload_start(&app, "doomed.png".to_string()).expect("start");
    let staged = app.blob_uploads.lock()[&doomed].tmp_path.clone();
    assert!(
        blob_upload_abort(&app, &doomed),
        "abort must report the drop"
    );
    assert!(!staged.exists(), "abort must delete staged bytes");
    assert!(!blob_upload_abort(&app, &doomed), "second abort is a no-op");

    assert!(
        blob_upload_finish(&app, "no-such-upload").is_err(),
        "finishing an unknown id must fail loudly"
    );
}


#[test]
fn blob_finish_never_exposes_the_part_staging_path() {
    // Regression: staged bytes live at `<upload_id>.part`, and the
    // finished path briefly inherited that staging name (`<hash>.part`),
    // which the timeline clip then carried as its `src` — a temporary
    // file the asset protocol refuses to serve. Finish must return the
    // FINALIZED project-owned path with the ORIGINAL extension, and the
    // staging file must be gone.
    let app = AppState::new();
    let base = std::env::temp_dir().join(format!("octavius-blob-final-{}", std::process::id()));
    *app.assets_base.lock() = base;
    app.sync_project_assets().expect("sync must succeed");

    let id = blob_upload_start(&app, "Holiday Clip.mp4".to_string()).expect("start");
    let staged = app.blob_uploads.lock()[&id].tmp_path.clone();
    assert_eq!(
        staged.extension().and_then(|s| s.to_str()),
        Some("part"),
        "staging keeps the .part convention during upload"
    );
    blob_upload_chunk(&app, &id, b"video-bytes").expect("chunk");
    let (stored, original_name) = blob_upload_finish(&app, &id).expect("finish");
    assert_eq!(
        stored.path.extension().and_then(|s| s.to_str()),
        Some("mp4"),
        "the finalized path keeps the ORIGINAL extension, never .part"
    );
    assert!(
        !stored
            .path
            .to_string_lossy()
            .ends_with(".part"),
        "no consumer may ever see a staging path: {}",
        stored.path.display()
    );
    assert_eq!(original_name, "Holiday Clip.mp4");
    assert!(!staged.exists(), "finish must delete the staging file");
    assert!(
        stored.path.is_file(),
        "the finalized path must be a real file the asset protocol can serve"
    );
}


#[test]
fn preview_readback_serves_the_tapped_frame_or_fails_loudly() {
    // Phase 1: the readback is a tap on deliveries, never a render.
    use crate::preview_pipeline::{PreviewFrameKey, RenderedFrame};

    let app = AppState::new();
    let empty = preview_readback_view(&app).unwrap_err();
    assert!(
        empty.starts_with("NO_DELIVERED_FRAME"),
        "an undelivered preview must fail loudly, got: {empty}"
    );

    // Deliver one frame through the real ring ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ tap path, exactly like
    // the delivery worker does (take, tap, release).
    let control = FrameControl::new(5, 500_000, 2, 3);
    let frame = RenderedFrame {
        key: PreviewFrameKey {
            frame_index: 1,
            width: 2,
            height: 2,
        },
        time_ms: 33.3,
        width: 2,
        height: 2,
        rgba: vec![9u8; 2 * 2 * 4],
        texture: None,
        before_texture: None,
        device_generation: None,
        encoded_png: None,
        skipped_sources: vec![],
    };
    app.preview_delivery
        .publish(frame, control)
        .expect("publishes");
    let (taken, descriptor, _) = app.preview_delivery.take_latest().expect("frame");
    app.preview_tap.tap_with_context(&taken, &descriptor, app.native_program_context_id, crate::preview_identity::PreviewContextKind::Live.as_u32());
    assert!(app.preview_delivery.release(descriptor.slot()));

    let view = preview_readback_view(&app).expect("tap must serve the delivery");
    assert_eq!(view.sequence, 5);
    assert_eq!(view.timestamp_us, 500_000);
    assert_eq!(view.generation, 2);
    assert_eq!(view.revision, 3);
    assert_eq!((view.width, view.height, view.stride), (2, 2, 8));
    assert_eq!(view.pixel_format, "rgba8");
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(&view.rgba_base64)
        .expect("rgba_base64 must decode");
    assert_eq!(decoded, vec![9u8; 2 * 2 * 4]);
}


#[test]
fn render_frame_png_returns_a_paintable_body() {
    // The scrub path's payload, produced through the REAL command body
    // (`AppState::render_frame_png`), not by restating it.
    let app = AppState::new();
    let view = app
        .render_frame_png(0.0, 32, 32, None, None)
        .expect("the empty project must render");
    assert_eq!((32, 32), (view.width, view.height));
    assert!(
        !view.png_base64.starts_with("data:"),
        "png_base64 must be the bare body; the UI adds the data-url prefix"
    );
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(&view.png_base64)
        .expect("png_base64 must be valid standard base64");
    assert!(
        decoded.len() > 8 && &decoded[1..4] == b"PNG",
        "the scrub payload must decode to a PNG"
    );
}

#[test]
fn interactive_overlay_still_is_private_and_paintable() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let app = AppState::new();
    // Establish the same snapshot used by the program renderer.
    app.render_frame_png(0.0, 32, 32, None, Some("snapshot")).expect("initial snapshot");
    let generation = app.preview_generation.load(Ordering::Acquire);
    let revision = app.preview_snapshot.revision();
    let epoch = crate::state::StillEpoch {
        private_project_epoch: Some(app.store.lock().epoch()),
        generation,
        revision,
        cancel: Arc::new(AtomicBool::new(false)),
    };
    let view = app.render_frame_with_cancel(
        None, 0.0, 32, 32, None, Some("editor-overlay-preview"), None, None, Some(epoch),
    ).expect("interactive overlay frame");
    assert!(!view.native_presented);
    assert_eq!((view.width, view.height), (32, 32));
    assert!(view.png_base64.starts_with("iVBOR"));
    assert_eq!(app.preview_generation.load(Ordering::Acquire), generation);
    assert_eq!(app.preview_snapshot.revision(), revision);
}


/// The `[NATIVE-PREVIEW]` lines are real emissions, not dead macros.
///
/// Installs a scoped capture subscriber (no global state, so parallel
/// tests are unaffected), drives the REAL `render_frame_png` body with a
/// correlation ID, and asserts the request + summary lines landed in the
/// captured bytes. If this test passes, the lines the manual session
/// greps for (`req=`, `[NATIVE-PREVIEW][RENDER]`) provably exist at
/// runtime — run the app with default `RUST_LOG` to see them live.
#[test]
fn preview_diag_lines_are_emitted_not_dummy() {
    use std::io::Write as _;

    struct CaptureWriter;
    impl std::io::Write for CaptureWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            CAPTURED_DIAG.lock().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    static CAPTURED_DIAG: parking_lot::Mutex<Vec<u8>> = parking_lot::Mutex::new(Vec::new());

    let make_subscriber = || {
        tracing_subscriber::fmt()
            .with_ansi(false)
            .with_max_level(tracing::Level::INFO)
            .with_writer(|| CaptureWriter)
            .finish()
    };
    // Warmup (race-proofing, not behavior): tracing-core caches
    // per-callsite interest GLOBALLY, rebuilt from the rebuilding
    // thread's current dispatcher. A concurrent test's FIRST emission at
    // a fresh callsite rebuilds with NO dispatcher installed (interest
    // NEVER) and can silently swallow OUR lines mid-render — observed in
    // parallel runs as `done` lost while `request` survived, with the
    // render provably reaching the emission. Rendering once inside a
    // scoped INFO dispatcher first registers every callsite this path
    // touches, so the capturing render below cannot be poisoned by a
    // peer's first-registration.
    {
        let warmup = AppState::new();
        let subscriber = make_subscriber();
        tracing::dispatcher::with_default(&tracing::Dispatch::new(subscriber), || {
            let _ = warmup.render_frame_png(0.0, 32, 32, Some(4243), Some("diag-warmup"));
        });
    }

    CAPTURED_DIAG.lock().clear();
    let subscriber = make_subscriber();
    let app = AppState::new();
    tracing::dispatcher::with_default(&tracing::Dispatch::new(subscriber), || {
        app.render_frame_png(0.0, 32, 32, Some(4242), Some("diag-probe"))
            .expect("the empty project must render");
    });
    let out = String::from_utf8_lossy(&CAPTURED_DIAG.lock()).into_owned();
    for marker in [
        "req=4242",
        "reason=diag-probe",
        "[NATIVE-PREVIEW][RENDER]",
        "request t=",
        "done frame=",
        // The still path builds its context with the Disabled GPU policy,
        // so this line must be an honest `path=cpu` — the backend that
        // rendered, not a hard-coded label.
        "path=cpu",
    ] {
        assert!(
            out.contains(marker),
            "expected live log line containing `{marker}`, captured:\n{out}"
        );
    }
}


/// Still-path fetch verdict: provider-present failures fail loudly with
/// clip + source + timestamp; missing providers stay tolerant (the skip
/// list's case); a clean frame passes.
#[test]
fn still_fetch_verdict_fails_loudly_only_on_unreadable_media() {
    use octavius_playback::scene::FrameFetchFailure;

    let decode = FrameFetchFailure {
        clip_id: "clip-a".to_string(),
        node_id: "media-node-7".to_string(),
        src: "file:///a.mp4".to_string(),
        local_time_ms: 2500.0,
        reason: FrameFetchFailureReason::DecodeError,
    };
    let detail = AppState::hard_fetch_failure_detail(std::slice::from_ref(&decode))
        .expect("a failed decode must fail the still");
    for marker in ["clip-a", "media-node-7", "file:///a.mp4", "2500.00ms"] {
        assert!(
            detail.contains(marker),
            "verdict must carry clip + node + source + timestamp, got: {detail}"
        );
    }

    let mismatch = FrameFetchFailure {
        reason: FrameFetchFailureReason::SizeMismatch,
        ..decode.clone()
    };
    assert!(
        AppState::hard_fetch_failure_detail(std::slice::from_ref(&mismatch)).is_some(),
        "a size mismatch is unreadable media too"
    );

    let offline = FrameFetchFailure {
        reason: FrameFetchFailureReason::NoProvider,
        ..decode.clone()
    };
    assert!(
        AppState::hard_fetch_failure_detail(std::slice::from_ref(&offline)).is_none(),
        "missing providers stay tolerant — the skip list reports them"
    );

    let cancelled = FrameFetchFailure {
        reason: FrameFetchFailureReason::Cancelled,
        ..decode.clone()
    };
    assert!(
        AppState::hard_fetch_failure_detail(std::slice::from_ref(&cancelled)).is_none(),
        "superseded preview work is control flow, not unreadable media"
    );
    assert!(
        AppState::hard_fetch_failure_detail(&[]).is_none(),
        "a clean frame passes"
    );
}


/// Stall attribution is a pure diff: only providers touched by the
/// request appear, with per-cause counters that separate respawns
/// (coverage), timeouts (starvation), fallbacks (one-shot) and hits.
#[test]
fn still_stall_attribution_reports_only_touched_providers() {
    use ner_decoder::DecodeStallSummary;

    let idle = DecodeStallSummary::default();
    let before = vec![
        ("file:///a.mp4".to_string(), idle),
        ("file:///b.mp4".to_string(), idle),
    ];
    // No activity: silent.
    assert!(
        AppState::stall_delta_detail(&before, &before).is_none(),
        "an untouched request must not print fetchstat"
    );
    // Request touched only b: 1 call, 1 respawn, 38 ms spawn, 5.2 s max.
    let after = vec![
        ("file:///a.mp4".to_string(), idle),
        (
            "file:///b.mp4".to_string(),
            DecodeStallSummary {
                calls: 1,
                cache_hits: 0,
                covered: 0,
                respawns: 1,
                timeouts: 0,
                fallbacks: 0,
                kill_us: 3_000,
                spawn_us: 38_000,
                wait_us: 0,
                max_total_us: 5_210_000,
                // No arrival-cutoff event in this scenario: the counter
                // exists on the struct (decoder-side stall attribution)
                // and must be initialized or the test target does not
                // compile.
                stall_cutoffs: 0,
                // No known-dead-tail skip either (same exhaustiveness
                // rule as above).
                tail_skips: 0,
            },
        ),
    ];
    let detail = AppState::stall_delta_detail(&before, &after)
        .expect("a touched provider must be attributed");
    assert!(
        detail.contains("file:///b.mp4") && !detail.contains("file:///a.mp4"),
        "only the touched provider appears, got: {detail}"
    );
    for marker in ["calls=1", "respawns=1", "spawn=38ms", "max=5210ms"] {
        assert!(
            detail.contains(marker),
            "attribution must carry `{marker}`, got: {detail}"
        );
    }
}


#[test]
fn render_frame_png_follows_the_active_preview_size_when_given_zero() {        // `0` means "use the active preview configuration" for both the
    // streamed loop and the on-demand frame. A full-canvas on-demand PNG
    // is exactly the activation overload this guards.
    let app = seeded_app();
    let configured = app.preview_configure(true, 0, 0);
    let view = app.render_frame_png(0.0, 0, 0, None, None).expect("renders");
    assert_eq!(
        (configured.width, configured.height),
        (view.width, view.height),
        "0x0 must resolve to the active preview size, not the sequence canvas"
    );
    assert!(
        view.width.max(view.height) <= app.adaptive_preview_longest_edge(),
        "an on-demand preview frame must stay within the streaming budget"
    );
}


#[test]
fn native_preview_toggle_play_pause_seek_edit_undo_cycle() {
    let image = native_preview_acceptance_image().expect("acceptance image");
    let src = image.to_string_lossy().into_owned();
    let app = AppState::new();
    app.store
        .lock()
        .replace_project(native_preview_acceptance_project(&src));

    let configured = app.preview_configure(true, 0, 0);
    assert!(configured.enabled);
    let first_view = app.render_frame_png(0.0, 0, 0, None, None).expect("first frame");
    assert_eq!(
        (configured.width, configured.height),
        (first_view.width, first_view.height)
    );
    assert!(!first_view.png_base64.is_empty());
    assert!(first_view.skipped_sources.is_empty());

    app.transport_seek(0.0);
    let play = play_and_promote(&app);
    assert!(play.playing);
    let playing_sequence = play.sequence;
    let snapshot = ensure_snapshot(&app).expect("streaming snapshot");
    assert!(snapshot.complete);
    assert!(snapshot.providers.contains_key(&src));
    let fps = select_fps(&app.store.lock().project).clamp(1.0, 120.0);
    let first_stream = preview_pipeline::render_frame(
        &snapshot,
        0.0,
        configured.width,
        configured.height,
        fps,
    )
    .expect("first streamed frame");
    app.preview_delivery
        .publish(
            first_stream,
            FrameControl::new(
                play.sequence,
                0,
                app.preview_generation.load(Ordering::Acquire),
                snapshot.revision,
            ),
        )
        .expect("first stream publishes");
    let delivered = app.preview_delivery.take_frame().expect("first delivery");
    assert_eq!(delivered.key.frame_index, 0);

    let (_, advanced) = app.transport_tick(500.0);
    assert!(advanced.playing);
    assert!(advanced.sequence >= playing_sequence);
    let snapshot = ensure_snapshot(&app).expect("advancing snapshot");
    let second_stream = preview_pipeline::render_frame(
        &snapshot,
        advanced.playhead_ms,
        configured.width,
        configured.height,
        fps,
    )
    .expect("second streamed frame");
    assert!(second_stream.key.frame_index > delivered.key.frame_index);
    app.preview_delivery
        .publish(
            second_stream,
            FrameControl::new(
                advanced.sequence,
                (advanced.playhead_ms.max(0.0) * 1000.0).round() as i64,
                app.preview_generation.load(Ordering::Acquire),
                snapshot.revision,
            ),
        )
        .expect("second stream publishes");

    let paused = app.transport_pause();
    assert!(!paused.playing);
    assert!(paused.sequence > advanced.sequence);
    assert_eq!(
        app.store.lock().project.ui.playhead_time,
        paused.playhead_ms
    );
    let seeked = app.transport_seek(250.0);
    let seek_view = app
        .render_frame_png(seeked.playhead_ms, 0, 0, None, None)
        .expect("seek frame");
    assert_eq!(
        (configured.width, configured.height),
        (seek_view.width, seek_view.height)
    );

    assert!(add_native_preview_acceptance_overlay(&app));
    let edited = ensure_snapshot(&app).expect("edited snapshot");
    assert!(app.preview_snapshot.is_fresh());
    assert!(edited.complete);

    {
        let applied = {
            let mut store = app.store.lock();
            store.undo()
        };
        assert!(applied);
        app.invalidate_render_caches();
        let undone = ensure_snapshot(&app).expect("undone snapshot");
        assert!(app.preview_snapshot.is_fresh());
        assert!(undone.complete);
    }
    {
        let applied = {
            let mut store = app.store.lock();
            store.redo()
        };
        assert!(applied);
        app.invalidate_render_caches();
        let redone = ensure_snapshot(&app).expect("redone snapshot");
        assert!(app.preview_snapshot.is_fresh());
        assert!(redone.complete);
    }
}


#[test]
fn preview_config_writes_the_state_the_render_loop_reads() {
    // GATE 1.4: the loop gates on `state.preview`, so the command must write
    // the SAME managed cell the loop reads. A config returned-but-not-stored
    // would look correct to the caller and leave the loop disabled forever.
    let app = seeded_app();
    let (cw, ch) = {
        let s = app.store.lock();
        select_canvas(&s.project)
    };
    let geometry = SequenceGeometry::new(
        "test_seq".into(),
        cw,
        ch,
        select_fps(&app.store.lock().project),
    );
    let settings = PreviewSettings::new(PreviewQuality::Full, app.adaptive_preview_longest_edge());
    let want = preview_size(&geometry, &settings);

    let returned = app.preview_configure(true, 0, 0);
    assert!(returned.enabled, "the toggle must be honoured");

    let stored = *app.preview.lock();
    assert!(
        stored.enabled,
        "the loop reads this cell ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â it must be enabled"
    );
    assert_eq!(
        (returned.width, returned.height),
        (stored.width, stored.height),
        "the returned config and the stored config must be the same fact"
    );
    assert_eq!(
        want,
        (stored.width, stored.height),
        "0x0 must follow the canvas at the streaming budget"
    );

    // And it can be turned back off.
    app.preview_configure(false, 0, 0);
    assert!(!app.preview.lock().enabled);
}


#[test]
fn preview_config_clamps_a_hostile_size_at_the_boundary() {
    // A non-zero size is taken literally but bounded ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the loop allocates
    // w*h*4 bytes per frame plus a PNG.
    let app = AppState::new();
    let cfg = app.preview_configure(true, 100_000, 100_000);
    assert_eq!(
        (PreviewConfig::MAX_DIMENSION, PreviewConfig::MAX_DIMENSION),
        (cfg.width, cfg.height)
    );
    assert!(
        cfg.frame_bytes() < 64 * 1024 * 1024,
        "worst-case frame must stay survivable"
    );
    // A sane request passes through untouched.
    let ok = app.preview_configure(true, 1280, 720);
    assert_eq!((1280, 720), (ok.width, ok.height));
}


