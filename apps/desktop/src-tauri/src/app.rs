//! Tauri application entrypoint and startup watchdog.

use super::*;
use crate::historical_preview::{
    octavius_vcs_preview_begin, octavius_vcs_preview_end, octavius_vcs_preview_frame,
};

/// Tauri entry point shared with `main.rs`.
pub fn run() {
    use startup_probe::Stage;

    // obs-library-facade / obs-levels-filter: this binary owns the subscriber;
    // library crates only emit events. `try_from_default_env` honors
    // `RUST_LOG` (e.g. `RUST_LOG=native_preview=debug`) with a fallback that
    // keeps the `[NATIVE-PREVIEW]` proof chain visible by default.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,native_preview=info".into()),
        )
        .try_init();
    // Build identity banner: every performance claim must be attributable to
    // the binary that produced it (debug timings are not release timings).
    // The UI build rev arrives separately on every `transport intent=` line.
    tracing::info!(
        target: "native_preview",
        "[NATIVE-PREVIEW][BUILD] shell v{} profile={}",
        env!("CARGO_PKG_VERSION"),
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        },
    );
    // Stage B edit-chain tracing: disableable via OCTAVIUS_EDIT_TRACE=0.
    crate::preview_edit_trace::init_from_env();
    let probe = startup_probe::StartupProbe::install();
    startup_probe::set_global(probe.clone());
    probe.stage(Stage::RunEnter);
    probe.stage(Stage::Builder);
    let builder = tauri::Builder::default();
    probe.stage(Stage::PluginDialog);
    let builder = builder.plugin(tauri_plugin_dialog::init());
    probe.stage(Stage::PluginFs);
    let builder = builder.plugin(tauri_plugin_fs::init());
    probe.stage(Stage::StateNewEnter);
    let state = AppState::new();
    probe.stage(Stage::StateNewExit);
    // PHASE 1: start the ~2.09 s cold wGPU init here so it overlaps the ~2.9 s
    // Tauri/webview startup instead of beginning at project hydrate (~3 s in).
    // Fire-and-forget, single-flight and failure-safe; later kicks are no-ops.
    state.kick_gpu_warm();
    let builder = builder.manage(state);
    let probe_setup = probe.clone();
    let builder = builder.setup(move |app| {
        probe_setup.stage(Stage::SetupEnter);

        // Initialize AppState assets_base to the canonical external AppData directory.
        // Runtime project and VCS data must NEVER be written to the current working
        // directory or watched source tree (e.g. `src-tauri/projects`), which triggers
        // Tauri development watcher rebuild loops.
        if let Ok(app_data) = app.path().app_data_dir() {
            let base = app_data.join("projects");
            if let Err(e) = std::fs::create_dir_all(&base) {
                tracing::warn!(target: "octavius_shell", "Failed to create AppData projects base {}: {}", base.display(), e);
            } else {
                *app.state::<AppState>().assets_base.lock() = base.clone();
                tracing::info!(target: "octavius_shell", "[STORAGE] Canonical assets_base initialized to AppData: {}", base.display());
            }
        }
        tracing::info!(
            target: "octavius_shell",
            "[PROCESS] Octavius Studio startup PID={} (watcher safe)",
            std::process::id()
        );

        // Phase 0 resource telemetry is opt-in and instrumentation-only.
        if std::env::var_os(resource_telemetry::RESOURCE_ENV).is_some() {
            resource_telemetry::start_sampler();
            tracing::info!(target: "octavius_shell", "[TELEMETRY] resource sampler started ({} ms cadence)", resource_telemetry::SAMPLE_INTERVAL_MS);
        }

        // The preview-render pipeline binds here: it needs the AppHandle.
        // Failure is LOUD (tracing) and the commands then report
        // `preview_render_not_ready` — never a silent no-cache mode.
        if let Some(cache_root) = preview_render::default_cache_root() {
            match preview_render::service::PreviewRenderService::new(
                app.handle().clone(),
                cache_root,
                Some(preview_render::commands::windows_free_space_probe()),
            ) {
                Ok(service) => {
                    app.state::<AppState>()
                        .preview_render
                        .bind(service);
                }
                Err(error) => {
                    tracing::warn!(
                        target: "preview_render",
                        %error,
                        "Preview Render unavailable: the service did not bind"
                    );
                }
            }
        } else {
            tracing::warn!(
                target: "preview_render",
                "LOCALAPPDATA unresolved: Preview Render unavailable"
            );
        }
        spawn_playback_clock(app.handle().clone());
        spawn_render_loop(app.handle().clone());
        // The Chromium browser is owned by BrowserHost::ensure; nothing here
        // launches a second one.
        if std::env::var("OCTAVIUS_CHROMIUM_E2E").is_ok() {
            spawn_chromium_e2e(app.handle().clone());
        }
        if std::env::var("OCTAVIUS_PREVIEW_VERIFY").is_ok() {
            spawn_preview_verify(app.handle().clone());
        }
        probe_setup.stage(Stage::WorkersSpawned);
        // Watchdog thread: logging always happens on timeout; the native
        // dialog inside is attempted only when a window was already shown
        // (see `startup_probe` docs). Timeout is generous on purpose: a
        // first dev boot compiles the frontend for ~40s before first paint.
        let watchdog_probe = probe_setup.clone();
        let handle = app.handle().clone();
        std::thread::spawn(move || {
            startup_probe::spawn_watchdog(watchdog_probe.clone(), startup_timeout(), move || {
                show_startup_timeout_dialog(&handle, &watchdog_probe)
            });
        });
        probe_setup.stage(Stage::SetupExit);
        Ok(())
    });
    let builder = builder.invoke_handler(tauri::generate_handler![
        octavius_vcs_current_state,
        octavius_vcs_save_version,
        octavius_vcs_get_graph,
        octavius_vcs_list_versions,
        octavius_vcs_compare_versions,
        octavius_vcs_switch_branch,
        octavius_vcs_create_branch,
        octavius_vcs_restore_version,
        octavius_vcs_preview_version,
        octavius_vcs_preview_begin,
        octavius_vcs_preview_frame,
        octavius_vcs_preview_end,
        octavius_vcs_historical_export,
        octavius_vcs_combine_branches,
        octavius_vcs_revert_commit,
        octavius_vcs_cherry_pick,
        octavius_vcs_list_milestones,
        octavius_vcs_render_dependency_manifest,
        octavius_vcs_verify_render_dependencies,
        octavius_vcs_create_milestone,
        octavius_vcs_delete_milestone,
        octavius_vcs_rollback_branch,
        octavius_vcs_scan_recovery,
        octavius_vcs_recover_candidate,
        octavius_vcs_discard_recovery_candidate,
        octavius_vcs_trigger_recovery_snapshot,
        octavius_vcs_history_page,
        octavius_vcs_update_milestone,
        octavius_vcs_unprotect_milestone,
        octavius_vcs_verify_integrity,
        octavius_vcs_garbage_collect,
        octavius_vcs_list_blocking_transactions,
        octavius_vcs_abandon_conflict,
        octavius_vcs_resolve_conflict,
        octavius_ping,
        octavius_versions,
        octavius_new_project,
        octavius_probe_media,
        octavius_pick_media,
        octavius_project_save,
        octavius_project_load,
        octavius_project_hydrate,
        octavius_assets_init,
        octavius_import_media,
        octavius_cancel_import,
        octavius_extract_audio,
        octavius_ingest_blob_start,
        octavius_ingest_blob_chunk,
        octavius_ingest_blob_abort,
        octavius_ingest_blob_finish,
        octavius_extract_thumbnail,
        octavius_pick_project_file,
        octavius_dispatch,
        octavius_drop_media,
        octavius_undo,
        octavius_redo,
        octavius_batch_begin,
        octavius_batch_end,
        octavius_batch_cancel,
        octavius_snap_begin,
        octavius_snap_evaluate,
        octavius_snap_end,
        octavius_track_forward_selection,
        octavius_undo_redo_state,
        octavius_get_project,
        octavius_store_revision,
        octavius_get_media,
        octavius_runtime_status,
        octavius_playback_play,
        octavius_playback_pause,
        octavius_playback_stop,
        octavius_playback_seek,
        octavius_playback_step_frame,
        octavius_playback_set_rate,
        octavius_playback_set_loop,
        octavius_playback_get_transport,
        octavius_preview_diagnostics,
        octavius_playback_tick,
        octavius_playback_sync_from_store,
        octavius_evaluate_scene,
        octavius_evaluate_scene_at_playhead,
        octavius_render_frame,
        octavius_preview_attach_stream,
        octavius_preview_detach_stream,
        octavius_preview_stream_status,
        octavius_preview_render_set_enabled,
        octavius_preview_render_generate,
        octavius_preview_render_cancel,
        octavius_preview_render_status,
        octavius_preview_render_clear,
        octavius_preview_readback,
        octavius_preview_config,
        octavius_preview_get_config,
        octavius_audio_load,
        octavius_audio_play,
        octavius_audio_pause,
        octavius_audio_seek,
        octavius_audio_set_volume,
        octavius_audio_set_fade,
        octavius_audio_playhead,
        octavius_audio_is_active,
        octavius_audio_session_create,
        octavius_audio_session_play,
        octavius_audio_session_pause,
        octavius_audio_session_seek,
        octavius_audio_session_playhead,
        octavius_audio_session_is_active,
        octavius_audio_session_is_playing,
        octavius_audio_session_stats,
        octavius_audio_session_is_rerendering,
        octavius_audio_session_set_effect_param,
        octavius_audio_session_set_clip_volume,
        octavius_audio_session_set_volume,
        octavius_audio_session_set_clip_keyframes,
        octavius_audio_session_set_clip_range_effects,
        octavius_audio_session_set_clip_pan,
        octavius_audio_session_set_track_effect_param,
        octavius_audio_session_track_tap,
        octavius_audio_session_tap,
        octavius_audio_effect_curve,
        octavius_audio_session_clip_preview,
        octavius_audio_session_dispose,
        octavius_audio_diagnose,
        octavius_audio_waveform_bytes,
        octavius_audio_analyze,
    octavius_transit_bounce_check,
        octavius_transit_live_devices,
        octavius_transit_live_session_info,
        octavius_preview_perf_snapshot,
        octavius_preview_perf_export,
        octavius_preview_perf_reset,
        octavius_system_telemetry,
        octavius_resource_telemetry_start,
        octavius_resource_telemetry_stop,
        octavius_resource_telemetry_summary,
        octavius_resource_telemetry_export,
        octavius_cache_stats,
        octavius_cache_clear,
        octavius_cache_set_capacity,
        octavius_cache_invalidate,
        octavius_cache_tier,
        octavius_perf_snapshot,
            octavius_preview_diag,
        octavius_preview_decode_diagnosis,
        octavius_matte_stage_begin,
        octavius_matte_stage_append,
        octavius_matte_stage_finish,
        octavius_matte_stage_abort,
        octavius_matte_preview_sync,
        octavius_mask_segment_frame,
        octavius_mask_refine_matte,
        octavius_mask_track_sequence,
        octavius_mask_invalidate_range,
        octavius_export_start,
        octavius_export_status,
        octavius_export_cancel,
        octavius_export_clear,
        octavius_export_save,
        octavius_clipboard_copy,
        octavius_clipboard_paste,
        octavius_clipboard_cut,
        octavius_effect_copy,
        octavius_effect_copy_all,
        octavius_effect_paste,
        octavius_keyframe_add,
        octavius_keyframe_update,
        octavius_keyframe_remove,
        octavius_keyframe_move,
        octavius_mask_add,
        octavius_mask_update,
        octavius_mask_remove,
        octavius_shape_add,
        octavius_browser_status,
        octavius_browser_open,
        octavius_browser_close,
        octavius_browser_command,
        octavius_browser_perceive,
        octavius_browser_act,
        octavius_browser_diagnostics,
        octavius_browser_diag_snapshot,
        octavius_browser_diag_events,
        octavius_browser_spawn_matrix,
        octavius_track_mask,
        octavius_track_mask_cancel,
        octavius_browser_spawn_reproducer,
        octavius_browser_stop,
        octavius_browser_authorize,
        octavius_browser_list_sessions,
        octavius_browser_research_start,
    octavius_browser_research_discover,
        octavius_browser_research_expand,
        octavius_browser_research_status,
            octavius_browser_research_takeover,
            octavius_browser_research_resume,
        octavius_browser_research_acquire,
        octavius_browser_research_fulfill,
        octavius_web_search,
        octavius_media_search,
        octavius_media_fetch,
        octavius_browser_clear_session,
        octavius_browser_import_download,
        octavius_browser_add_to_timeline,
octavius_browser_window_minimize,
    octavius_browser_window_front,
        octavius_browser_host_ensure,
        octavius_browser_host_set_bounds,
        octavius_browser_host_set_surface,
        octavius_browser_host_geometry_proof,
        octavius_browser_host_set_visible,
        octavius_browser_host_window_state,
        octavius_browser_host_session_info,
        octavius_browser_auth_prompt,
        octavius_browser_set_popup_policy,
        octavius_browser_host_destroy,
        octavius_browser_host_runtime_version,
        octavius_research_extract,
        octavius_ai_status,
        octavius_ai_configure,
        octavius_ai_clear,
        octavius_ai_generate,
        octavius_ai_stream,
        octavius_ai_cancel,
        octavius_ai_discover,
        octavius_ai_test,
        octavius_ai_stream_probe,
            octavius_ai_trace,
            octavius_ai_trace_path,
        octavius_ai_activate_provider,
        octavius_recording_capabilities,
        octavius_recording_sources,
        octavius_recording_audio_devices,
        octavius_recording_start,
        octavius_recording_pause,
        octavius_recording_resume,
        octavius_recording_stop,
        octavius_recording_cancel,
        octavius_recording_status,
        octavius_recording_discard,
        octavius_recording_diagnostics,
        octavius_recording_save_diagnostics,
    ]);
    probe.stage(Stage::HandlerRegistered);
    let probe_window = probe.clone();
    let builder = builder.on_window_event(move |_window, event| {
        use tauri::WindowEvent;
        if let WindowEvent::CloseRequested { .. } = event {
            ner_gpu::mark_shutdown();
            // End any historical session and detach the frame channel so a
            // shutdown cannot leave a background renderer publishing frames.
            if let Some(app) = _window.app_handle().try_state::<AppState>() {
                let _ = crate::historical_preview::end(&app);
                app.frame_stream.detach();
            }
        }
        let shown = matches!(
            event,
            WindowEvent::Resized(_) | WindowEvent::Moved(_) | WindowEvent::Focused(true)
        );
        if shown && !probe_window.has(Stage::WindowShown) {
            probe_window.stage(Stage::WindowShown);
        }
    });
    // Last observable line before the event loop takes over: everything after
    // this runs inside Tauri/winit/WebView2, outside application code.
    probe.stage(Stage::EventLoopEnter);
    builder
        .run(tauri::generate_context!())
        .expect("octavius tauri shell failed to run");
}

/// Startup watchdog timeout. Overridable via `OCTAVIUS_STARTUP_TIMEOUT_SECS`
/// for slow machines; generous default because a first dev boot compiles the
/// frontend for tens of seconds before first paint.
fn startup_timeout() -> std::time::Duration {
    std::env::var("OCTAVIUS_STARTUP_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .map(std::time::Duration::from_secs)
        .unwrap_or(std::time::Duration::from_secs(120))
}

/// Last-resort user notification, attempted only when the watchdog proved a
/// window was already shown. The log file stays the authoritative artifact.
fn show_startup_timeout_dialog(app: &tauri::AppHandle, probe: &startup_probe::StartupProbe) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    app.dialog()
        .message(format!(
            "Octavius Studio is taking too long to start.\n\nStartup log: {}\n\nThe log names the last stage reached; attach it to a bug report.",
            probe.log_path().display()
        ))
        .kind(MessageDialogKind::Error)
        .title("Octavius Studio startup delayed")
        .blocking_show();
}

