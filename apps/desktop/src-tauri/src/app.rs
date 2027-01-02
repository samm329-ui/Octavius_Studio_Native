//! Tauri application entrypoint and startup watchdog.

use super::*;
use crate::historical_preview::{
    octavius_vcs_preview_begin, octavius_vcs_preview_end, octavius_vcs_preview_frame,
};

/// Single source of truth for the registered command surface.
///
/// Both the production builder and the headless IPC tests expand this macro, so
/// there is no second independently maintained command list and registration
/// drift cannot hide from the IPC tests. The production command set is unchanged.
macro_rules! octavius_registered_commands {
    () => {
        tauri::generate_handler![

        octavius_vcs_current_state,
        #[cfg(not(test))]
        octavius_vcs_save_version,
        octavius_vcs_get_graph,
        octavius_vcs_list_versions,
        octavius_vcs_compare_versions,
        #[cfg(not(test))]
        octavius_vcs_switch_branch,
        #[cfg(not(test))]
        octavius_vcs_create_branch,
        #[cfg(not(test))]
        octavius_vcs_restore_version,
        octavius_vcs_preview_version,
        #[cfg(not(test))]
        #[cfg(not(test))]
        octavius_vcs_preview_begin,
        #[cfg(not(test))]
        octavius_vcs_preview_frame,
        #[cfg(not(test))]
        octavius_vcs_preview_end,
        #[cfg(not(test))]
        octavius_vcs_historical_export,
        #[cfg(not(test))]
        octavius_vcs_combine_branches,
        #[cfg(not(test))]
        octavius_vcs_revert_commit,
        #[cfg(not(test))]
        octavius_vcs_cherry_pick,
        octavius_vcs_list_milestones,
        octavius_vcs_render_dependency_manifest,
        octavius_vcs_verify_render_dependencies,
        #[cfg(not(test))]
        octavius_vcs_create_milestone,
        #[cfg(not(test))]
        octavius_vcs_delete_milestone,
        #[cfg(not(test))]
        octavius_vcs_rollback_branch,
        octavius_vcs_scan_recovery,
        #[cfg(not(test))]
        octavius_vcs_recover_candidate,
        octavius_vcs_discard_recovery_candidate,
        octavius_vcs_trigger_recovery_snapshot,
        octavius_vcs_history_page,
        #[cfg(not(test))]
        octavius_vcs_update_milestone,
        #[cfg(not(test))]
        octavius_vcs_unprotect_milestone,
        octavius_vcs_verify_integrity,
        octavius_vcs_garbage_collect,
        octavius_vcs_list_blocking_transactions,
        #[cfg(not(test))]
        octavius_vcs_abandon_conflict,
        #[cfg(not(test))]
        octavius_vcs_resolve_conflict,
        octavius_ping,
        octavius_clock_anchor,
        octavius_versions,
        #[cfg(not(test))]
        octavius_new_project,
        octavius_probe_media,
        octavius_pick_media,
        octavius_project_io_begin,
        octavius_project_save,
        octavius_project_save_copy,
        octavius_project_save_current,
        #[cfg(not(test))]
        octavius_project_load,
        #[cfg(not(test))]
        octavius_project_hydrate,
        #[cfg(not(test))]
        octavius_assets_init,
        #[cfg(not(test))]
        octavius_import_media,
        #[cfg(not(test))]
        octavius_prepare_relink_media,
        octavius_cancel_import,
        #[cfg(not(test))]
        octavius_extract_audio,
        octavius_ingest_blob_start,
        octavius_ingest_blob_chunk,
        octavius_ingest_blob_abort,
        #[cfg(not(test))]
        octavius_ingest_blob_finish,
        octavius_ingest_blob_status,
        #[cfg(not(test))]
        #[cfg(not(test))]
        octavius_dispatch,
        #[cfg(not(test))]
        octavius_dispatch_fenced,
        #[cfg(not(test))]
        octavius_dispatch_batch_fenced,
        #[cfg(not(test))]
        octavius_project_envelope,
        octavius_ripple_preview,
        #[cfg(not(test))]
        octavius_transaction_status,
        #[cfg(not(test))]
        octavius_drop_media,
        #[cfg(not(test))]
        octavius_undo,
        #[cfg(not(test))]
        octavius_redo,
        #[cfg(not(test))]
        octavius_history_fenced,
        octavius_caption_plan,
        octavius_caption_export,
        octavius_caption_file_parse,
        octavius_caption_file_plan,
        octavius_caption_measure_plan,
        octavius_edit_scope_begin,
        #[cfg(not(test))]
        octavius_edit_scope_finish,
        octavius_batch_begin,
        #[cfg(not(test))]
        octavius_batch_end,
        #[cfg(not(test))]
        octavius_batch_cancel,
        octavius_snap_begin,
        octavius_snap_evaluate,
        octavius_snap_end,
        octavius_track_forward_selection,
        octavius_undo_redo_state,
        octavius_get_project,
        octavius_store_revision,
        octavius_store_fence,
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
        #[cfg(not(test))]
        octavius_render_frame,
        #[cfg(not(test))]
        octavius_cancel_export_preview,
        #[cfg(not(test))]
        octavius_preview_attach_stream,
        #[cfg(not(test))]
        octavius_preview_detach_stream,
        #[cfg(not(test))]
        octavius_preview_stream_status,
        #[cfg(not(test))]
        octavius_preview_ack,
        #[cfg(not(test))]
        octavius_preview_fetched,
        #[cfg(not(test))]
        octavius_source_open,
        #[cfg(not(test))]
        octavius_source_close,
        #[cfg(not(test))]
        octavius_source_play,
        #[cfg(not(test))]
        octavius_source_pause,
        #[cfg(not(test))]
        octavius_source_seek,
        #[cfg(not(test))]
        octavius_source_step_frame,
        #[cfg(not(test))]
        octavius_source_status,
        #[cfg(not(test))]
        octavius_source_attach_stream,
        #[cfg(not(test))]
        octavius_source_detach_stream,
        #[cfg(not(test))]
        octavius_source_ack,
        #[cfg(not(test))]
        octavius_source_fetched,
        #[cfg(not(test))]
        octavius_preview_presentation_status,
        octavius_preview_render_set_enabled,
        octavius_preview_render_generate,
        octavius_preview_render_cancel,
        octavius_preview_render_status,
        octavius_preview_render_clear,
        octavius_preview_readback,
        octavius_compute_scopes,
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
        octavius_audio_session_prep_stats,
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
        octavius_audio_output_devices,
        octavius_audio_output_set,
        octavius_audio_waveform_peaks,
        octavius_audio_waveform_prepare,
        octavius_audio_analyze,
        #[cfg(not(test))]
        octavius_audio_lab_process,
        #[cfg(not(test))]
        octavius_timeline_spectrogram,
        #[cfg(not(test))]
        octavius_audio_lab_apply,
        #[cfg(not(test))]
        octavius_captions_probe,
        #[cfg(not(test))]
        octavius_captions_status,
        #[cfg(not(test))]
        octavius_captions_download,
        octavius_captions_cancel_download,
        #[cfg(not(test))]
        octavius_captions_import,
        #[cfg(not(test))]
        octavius_captions_generate,
        octavius_captions_cancel_generate,
        #[cfg(not(test))]
        octavius_clipping_start,
        octavius_clipping_cancel,
        octavius_clipping_status,
        #[cfg(not(test))]
        octavius_clipping_results,
        #[cfg(not(test))]
        octavius_clipping_delete,
        #[cfg(not(test))]
        octavius_clipping_import,
        octavius_preview_perf_snapshot,
        #[cfg(not(test))]
        octavius_preview_perf_export,
        octavius_preview_perf_reset,
        octavius_system_telemetry,
        octavius_resource_telemetry_start,
        octavius_resource_telemetry_stop,
        octavius_resource_telemetry_summary,
        #[cfg(not(test))]
        octavius_resource_telemetry_export,
        octavius_cache_stats,
        octavius_cache_clear,
        octavius_cache_set_capacity,
        octavius_cache_invalidate,
        octavius_cache_tier,
        octavius_perf_snapshot,
        octavius_clock_probe,
        octavius_media_slot_metrics,
        octavius_timeline_metrics,
        octavius_record_timeline_metric,
        octavius_media_slot_metrics_reset,
        octavius_preview_diag,
        #[cfg(not(test))]
        octavius_mds_start,
        #[cfg(not(test))]
        octavius_mds_stop,
        #[cfg(not(test))]
        octavius_mds_pause,
        #[cfg(not(test))]
        octavius_mds_resume,
        octavius_mds_flush,
        octavius_mds_mark,
        octavius_mds_annotate,
        octavius_mds_snapshot,
        octavius_mds_request_deep,
        octavius_mds_status,
        octavius_mds_alloc_ids,
        octavius_mds_alloc_span,
        octavius_mds_clock_sync,
        octavius_mds_record_events,
        octavius_mds_record_interaction,
        octavius_mds_note_runtime_activity,
        octavius_mds_record_visual_state,
        octavius_mds_analyze,
        octavius_mds_registry,
        octavius_mds_self_check,
        octavius_preview_decode_diagnosis,
        octavius_matte_stage_begin,
        octavius_matte_stage_append,
        octavius_matte_stage_finish,
        octavius_matte_stage_abort,
        octavius_matte_preview_sync,
        octavius_mask_segment_frame,
        #[cfg(not(test))]
        octavius_mask_store_selection_matte,
        octavius_mask_refine_matte,
        #[cfg(not(test))]
        octavius_mask_track_sequence,
        octavius_mask_invalidate_range,
        #[cfg(not(test))]
        octavius_export_start,
        octavius_export_capabilities,
        octavius_export_status,
        octavius_export_cancel,
        octavius_export_clear,
        octavius_export_save,
        octavius_clipboard_copy,
        #[cfg(not(test))]
        octavius_clipboard_paste,
        #[cfg(not(test))]
        octavius_clipboard_cut,
        octavius_effect_copy,
        octavius_effect_copy_all,
        #[cfg(not(test))]
        octavius_effect_paste,
        #[cfg(not(test))]
        octavius_keyframe_add,
        #[cfg(not(test))]
        octavius_keyframe_update,
        #[cfg(not(test))]
        octavius_keyframe_remove,
        #[cfg(not(test))]
        octavius_keyframe_move,
        #[cfg(not(test))]
        octavius_mask_add,
        #[cfg(not(test))]
        octavius_mask_update,
        #[cfg(not(test))]
        octavius_mask_remove,
        #[cfg(not(test))]
        octavius_shape_add,
        #[cfg(not(test))]
        octavius_browser_status,
        #[cfg(not(test))]
        octavius_browser_open,
        #[cfg(not(test))]
        octavius_browser_close,
        #[cfg(not(test))]
        octavius_browser_command,
        #[cfg(not(test))]
        octavius_browser_perceive,
        #[cfg(not(test))]
        octavius_browser_act,
        octavius_browser_diagnostics,
        #[cfg(not(test))]
        octavius_browser_diag_snapshot,
        octavius_browser_diag_events,
        octavius_browser_spawn_matrix,
        #[cfg(not(test))]
        octavius_track_mask,
        octavius_track_mask_cancel,
        octavius_browser_spawn_reproducer,
        #[cfg(not(test))]
        octavius_browser_stop,
        octavius_browser_authorize,
        #[cfg(not(test))]
        octavius_browser_list_sessions,
        #[cfg(not(test))]
        octavius_browser_research_start,
    #[cfg(not(test))]
    octavius_browser_research_discover,
        #[cfg(not(test))]
        octavius_browser_research_expand,
        octavius_browser_research_status,
            #[cfg(not(test))]
            octavius_browser_research_takeover,
            #[cfg(not(test))]
            octavius_browser_research_resume,
        #[cfg(not(test))]
        octavius_browser_research_acquire,
        octavius_browser_research_fulfill,
        #[cfg(not(test))]
        octavius_web_search,
        octavius_media_search,
        #[cfg(not(test))]
        octavius_media_fetch,
        octavius_browser_clear_session,
        #[cfg(not(test))]
        octavius_browser_import_download,
        #[cfg(not(test))]
        octavius_browser_add_to_timeline,
        #[cfg(not(test))]
        octavius_browser_window_minimize,
    #[cfg(not(test))]
    octavius_browser_window_front,
        #[cfg(not(test))]
        octavius_browser_host_ensure,
        #[cfg(not(test))]
        octavius_browser_host_set_bounds,
        #[cfg(not(test))]
        octavius_browser_host_set_surface,
        #[cfg(not(test))]
        octavius_browser_host_geometry_proof,
        #[cfg(not(test))]
        octavius_browser_host_set_visible,
        octavius_browser_host_window_state,
        #[cfg(not(test))]
        octavius_browser_host_session_info,
        octavius_browser_auth_prompt,
        octavius_browser_set_popup_policy,
        #[cfg(not(test))]
        octavius_browser_host_destroy,
        octavius_browser_host_runtime_version,
        #[cfg(not(test))]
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
        octavius_preview_surface_status,
        #[cfg(not(test))]
        octavius_preview_surface_attach,
        #[cfg(not(test))]
        octavius_preview_surface_set_bounds,
        #[cfg(not(test))]
        octavius_preview_surface_set_visible,
        #[cfg(not(test))]
        octavius_preview_surface_set_overlay,
        #[cfg(not(test))]
        octavius_preview_surface_mask_input,
        #[cfg(not(test))]
        octavius_preview_surface_detach,
        #[cfg(not(test))]
        octavius_preview_surface_geometry_proof,
        ]
    };
}
pub(crate) use octavius_registered_commands;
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
    // Phase 4.2: streaming FFmpeg children spawned inside the decoder crate
    // get the shell's Windows kill-on-job-close containment through a
    // registration hook — the decoder itself gains no Windows dependency.
    // Registered before `AppState::new()` so no provider can spawn first.
    // Off Windows there is nothing to register: graceful kill/reap applies.
    // Put the shell itself in the job first so every descendant — including
    // muxer/export helpers that sit below the decoder hook — inherits it.
    crate::process_lifecycle::install_process_containment();
    #[cfg(windows)]
    ner_decoder::streaming::process::register_child_containment_hook(Some(
        crate::process_lifecycle::assign_kill_on_close,
    ));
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
        // Restore the user's monitoring device before any audio session can
        // open. A stale/unplugged device falls back to the system default in
        // the stream builder rather than blocking startup.
        crate::commands::audio_output::load_preference(app.handle());

        // Dev launcher port override. Tauri embeds `build.devUrl` at compile
        // time, so when the configured frontend port is occupied the launcher
        // starts the static server elsewhere and points the main webview here.
        // Debug builds only; release behaviour is unchanged.
        #[cfg(debug_assertions)]
        if let Ok(dev_url) = std::env::var("OCTAVIUS_DEV_URL") {
            match dev_url.parse::<tauri::Url>() {
                Ok(url) => {
                    if let Some(window) = tauri::Manager::get_webview_window(app, "main") {
                        if let Err(error) = window.navigate(url) {
                            tracing::warn!(
                                target: "native_preview",
                                "[NATIVE-PREVIEW][DEV-URL] navigate failed: {error}"
                            );
                        }
                    }
                }
                Err(error) => tracing::warn!(
                    target: "native_preview",
                    "[NATIVE-PREVIEW][DEV-URL] invalid OCTAVIUS_DEV_URL '{dev_url}': {error}"
                ),
            }
        }

        // GStreamer is the ONLY video decoder for the program-monitor path.
        // Discovery, plugin verification and init are fail-closed: no FFmpeg
        // preview fallback exists. On Windows the runtime DLLs must be
        // resolvable at process start; discovery here configures plugins and
        // the scanner for the staged/packaged layout.
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.to_path_buf()))
            .unwrap_or_default();
        // A stable registry file keeps the expensive first plugin scan from
        // repeating on every launch. An explicit operator override still wins.
        let gst_registry_path = app
            .path()
            .app_data_dir()
            .ok()
            .map(|dir| dir.join("gstreamer").join("registry.bin"));
        crate::gstreamer_runtime::configure_and_init(
            &exe_dir,
            gst_registry_path.as_deref(),
        )?;
        probe_setup.stage(Stage::GstConfigured);
        tracing::info!(
            target: "octavius_shell",
            "GStreamer initialized as the exclusive preview video decoder"
        );

        // XP-2/B6 hardware-decoder safety. The Intel DXVA H.264 decoder can
        // crash the process during teardown; that crash cannot be caught
        // in-process, so the decision is made HERE, before any pipeline is
        // built: a marker left by an abnormally terminated hardware session
        // demotes the hardware decoders to rank NONE for this launch and the
        // software decoder serves preview instead. An eligible session arms
        // the marker; clean shutdown (RunEvent::Exit) clears it.
        if let Ok(app_data) = app.path().app_data_dir() {
            let (decision, marker) = ner_decoder::resolve_decoder_safety(&app_data);
            let policy_summary = match ner_decoder::apply_decoder_safety(&decision) {
                Ok(enforced) => {
                    tracing::info!(
                        target: "octavius_shell",
                        demoted = ?enforced.demoted_factories,
                        permitted = ?enforced.permitted_software_factories,
                        "decoder policy enforced"
                    );
                    decision.summary()
                }
                Err(error) => {
                    // The fallback could not be enforced (no software decoder).
                    // Everything recognisable was still demoted; surface the
                    // refusal instead of pretending hardware is safe.
                    tracing::error!(
                        target: "octavius_shell",
                        %error,
                        "software-decoder fallback could not be enforced"
                    );
                    format!("{}; UNSAFE: {error}", decision.summary())
                }
            };
            let armed = ner_decoder::arm_decoder_marker_if_eligible(&decision, &marker);
            tracing::info!(
                target: "octavius_shell",
                policy = %policy_summary,
                marker_present = marker.is_file(),
                armed,
                "hardware decoder safety resolved"
            );
            let state = app.state::<AppState>();
            *state.decoder_policy.lock() = policy_summary;
            *state.hw_decode_armed.lock() = armed;
            *state.decoder_marker_path.lock() = Some(marker);
        }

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
        // The pinned FFmpeg pair is fully validated once and its metadata
        // identity cached here. Without this, every debug startup re-hashes
        // two 101 MB binaries in software (measured 17.5 s).
        if let Some(cache) = app
            .path()
            .app_data_dir()
            .ok()
            .map(|dir| dir.join("ffmpeg-validation.cache"))
        {
            std::env::set_var("OCTAVIUS_FFMPEG_VALIDATION_CACHE", cache);
        }
        probe_setup.stage(Stage::AppDataReady);
        tracing::info!(
            target: "octavius_shell",
            "[PROCESS] Octavius Studio startup PID={} (watcher safe)",
            std::process::id()
        );

        // The resource governor is ALWAYS on, unlike the report sampler below.
        // It is what gives the pressure policy a view of the MACHINE rather
        // than only the editor's own accounting — without it, a host at 1.5 GB
        // free reports `Normal` and every subsystem behaves as if nothing is
        // wrong. One 500 ms thread, one syscall per tick.
        resource_governor::start();
        // The GPU budget monitor is also always on; preview and export cannot
        // coordinate VRAM admission without a real per-process budget.
        preview_perf::start_vram_monitor();
        probe_setup.stage(Stage::GovernorStarted);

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
        probe_setup.stage(Stage::PreviewServiceBound);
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
        // Auto-start MDS session for automatic diagnostic capture.
        // This integrates with the existing ShellProbe which reuses existing
        // telemetry (resource_telemetry, preview_perf) without duplicating
        // instrumentation. The session remains active for the application lifetime.
        let mut config = octavius_mds::session::SessionConfig::default();
        config.output_root = std::env::temp_dir().join("octavius-mds-sessions");
        config.profile = octavius_mds::activity::MeasurementProfile::Active;
        config.auto_idle_throttle = true;
        config.event_buffer_capacity = 1024;
        config.deep_window_ms = 30_000;
        config.scenario_id = Some("octavius-studio-auto".to_string());
        config.capture_visual_state = true;
        config.max_events_per_batch = 1024;
        if let Err(err) = mds::start_session(config, Some(app.handle().clone())) {
            eprintln!("[mds] failed to start automatic session: {err}");
        }
        Ok(())
    });
let builder = builder.invoke_handler(crate::app::octavius_registered_commands!());
    probe.stage(Stage::HandlerRegistered);
    let probe_window = probe.clone();
    let builder = builder.on_window_event(move |_window, event| {
        use tauri::WindowEvent;
        if let WindowEvent::CloseRequested { .. } = event {
            // SHUTDOWN-DIAG (phase 2 instrumentation, logs only): step
            // markers with pid/thread/duration so a hang names its phase.
            // eprintln (unbuffered stderr) by design: stdout block-buffers
            // when redirected to a file and a hang+kill would lose the
            // final phase lines (observed cycle 1, 2026-12-09).
            let __sd_t0 = std::time::Instant::now();
            eprintln!("[shutdown_diag] phase=close_request_received pid={} tid={:?}", std::process::id(), std::thread::current().id());
            // Drop the wgpu surface before its HWND and before the device.
            eprintln!("[shutdown_diag] phase=surface_detach_start pid={} tid={:?}", std::process::id(), std::thread::current().id());
            crate::preview_surface::detach_for_shutdown(&_window.app_handle());
            eprintln!("[shutdown_diag] phase=surface_detach_done elapsed_ms={} pid={} tid={:?}", __sd_t0.elapsed().as_millis(), std::process::id(), std::thread::current().id());
            ner_gpu::mark_shutdown();
            // End any historical session and detach the frame channel so a
            // shutdown cannot leave a background renderer publishing frames.
            if let Some(app) = _window.app_handle().try_state::<AppState>() {
                eprintln!("[shutdown_diag] phase=historical_end_start pid={} tid={:?}", std::process::id(), std::thread::current().id());
                let _ = crate::historical_preview::end(&app);
                eprintln!("[shutdown_diag] phase=historical_end_done elapsed_ms={} pid={} tid={:?}", __sd_t0.elapsed().as_millis(), std::process::id(), std::thread::current().id());
                eprintln!("[shutdown_diag] phase=frame_stream_detach_start pid={} tid={:?}", std::process::id(), std::thread::current().id());
                app.frame_stream.detach();
                eprintln!("[shutdown_diag] phase=frame_stream_detach_done elapsed_ms={} pid={} tid={:?}", __sd_t0.elapsed().as_millis(), std::process::id(), std::thread::current().id());
            }
            eprintln!("[shutdown_diag] phase=close_handler_return elapsed_ms={} pid={} tid={:?}", __sd_t0.elapsed().as_millis(), std::process::id(), std::thread::current().id());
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
    // XP-2/B6: RunEvent::Exit is the clean-shutdown signal that clears the
    // hardware-decode crash marker armed at startup. An abnormal termination
    // (e.g. the Intel DXVA teardown crash) never reaches this handler, so the
    // marker survives and the next launch demotes hardware decoding. A
    // demoted session keeps its marker (hw_decode_armed stays false), so the
    // unsafe path is not retried every launch.
    let app = builder
        .build(tauri::generate_context!())
        .expect("octavius tauri shell failed to run");
    let shutdown_initiated = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let shutdown_complete = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    app.run(move |app_handle, event| {
        match event {
            tauri::RunEvent::ExitRequested { api, .. } => {
                if !shutdown_complete.load(std::sync::atomic::Ordering::Acquire) {
                    api.prevent_exit();
                    if !shutdown_initiated.swap(true, std::sync::atomic::Ordering::AcqRel) {
                        let handle = app_handle.clone();
                        let complete_flag = shutdown_complete.clone();
                        tauri::async_runtime::spawn(async move {
                            eprintln!("[shutdown_diag] phase=exit_requested_begin pid={}", std::process::id());
                            if let Some(state) = handle.try_state::<AppState>() {
                                state.shutdown_coordinator.request_shutdown();
                                // Close worker admission and cancel the shared
                                // token BEFORE waking non-token waiters.
                                state.supervisor.begin_shutdown();
                                // `PreviewWaker` is a condition variable: the
                                // token alone cannot wake a parked clock or
                                // render worker.
                                state.preview_waker.notify();
                                // Abort an in-flight live render at its next
                                // supported stage boundary; a render that cannot
                                // observe this still finishes and the join's
                                // bounded timeout reports it.
                                state.live_cancel_flag().store(
                                    true,
                                    std::sync::atomic::Ordering::Release,
                                );
                                let queued_exports = {
                                    let mut export_guard = state.export.lock();
                                    for token in export_guard.cancel_tokens.values() {
                                        token.cancel();
                                    }
                                    std::mem::take(&mut export_guard.requests)
                                };
                                drop(queued_exports);
                                state.playback.lock().stop();
                                // Owned pools: signal, wake, join. Any survivor
                                // still holds preview/decoder/GPU state, so the
                                // same hard-exit rule as the supervisor timeout
                                // applies below.
                                let mut pool_survivors = Vec::new();
                                pool_survivors.extend(state.preview_render.shutdown());
                                pool_survivors.extend(
                                    state.still_executor.shutdown(std::time::Duration::from_secs(3)),
                                );
                                pool_survivors.extend(
                                    state.render_scheduler.shutdown(std::time::Duration::from_secs(3)),
                                );
                                if !pool_survivors.is_empty() {
                                    eprintln!(
                                        "[shutdown_diag] phase=owned_pool_timeout survivors={pool_survivors:?} pid={}",
                                        std::process::id()
                                    );
                                    std::process::exit(1);
                                }
                                if let Some(mut rec) = state.recovery_session.lock().take() {
                                    let _ = rec.shutdown();
                                }
                                if let Err(err) = state.supervisor.shutdown_async(std::time::Duration::from_secs(5)).await {
                                    eprintln!("[shutdown_diag] phase=supervisor_timeout err={err:?}");
                                    // Survivors may still hold AppState, preview,
                                    // decoder or GPU handles. Do NOT continue
                                    // normal teardown (GPU mark + graceful exit)
                                    // while they can still access those
                                    // resources: terminate without running
                                    // destructors they depend on.
                                    eprintln!(
                                        "[shutdown_diag] phase=supervisor_timeout_hard_exit pid={}",
                                        std::process::id()
                                    );
                                    std::process::exit(1);
                                }
                            }
                            ner_gpu::mark_shutdown();
                            complete_flag.store(true, std::sync::atomic::Ordering::Release);
                            handle.exit(0);
                        });
                    }
                }
            }
            tauri::RunEvent::Exit => {
                // SHUTDOWN-DIAG (phase 2 instrumentation, logs only).
                eprintln!("[shutdown_diag] phase=run_event_exit pid={} tid={:?}", std::process::id(), std::thread::current().id());
                // Finalize MDS session to preserve diagnostic artifacts.
                if let Err(err) = mds::stop_session() {
                    eprintln!("[mds] failed to finalize automatic session: {err}");
                }
                ner_gpu::mark_shutdown();
                if let Some(state) = app_handle.try_state::<AppState>() {
                    state.shutdown_coordinator.request_shutdown();
                    state.supervisor.begin_shutdown();
                    state.preview_waker.notify();
                    state.live_cancel_flag().store(
                        true,
                        std::sync::atomic::Ordering::Release,
                    );
                    let _ = state.preview_render.shutdown();
                    state.playback.lock().stop();
                    let armed = *state.hw_decode_armed.lock();
                    let marker = state.decoder_marker_path.lock().clone();
                    if armed {
                        if let Some(marker) = marker {
                            ner_decoder::clear_decoder_marker(&marker);
                            tracing::info!(
                                target: "octavius_shell",
                                marker = %marker.display(),
                                "hardware-decode crash marker cleared on clean shutdown"
                            );
                        }
                    }
                }
            }
            _ => {}
        }
    });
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
