//! Domain module: dispatch.rs

use crate::*;

/// Dispatch one editor command (wire-compatible `{type, payload}` object) into
/// True when the changed-slices list touches any render-relevant slice.
///
/// The preview pipeline rebuilds its [`RenderSnapshot`] only when the render
/// outcome can differ. `ui` / panel visibility / tool selection / selection /
/// playhead / playing / rate are mirror state ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â they cannot change a pixel,
/// so rebuilding the snapshot on every transport tick would be wasted work
/// (the report's diagnosis: a per-frame deep Project clone).
///
/// The render-relevant slices are the ones the `ner_evaluation` pipeline
/// reads from the project (the same set the renderer's `project_to_state`
/// pulls out). Anything not in this set is view-only.
pub(crate) fn is_render_relevant(changed: &[String]) -> bool {
    const RENDER_SLICES: &[&str] = &[
        "clips",
        "tracks",
        "sequences",
        "transitions",
        "effects",
        "keyframesByClip",
        "fonts",
        "mediaAssets",
        "background",
        "globalGrading",
        "project", // whole-project replacements (LoadProject / Undo / Redo / etc.)
    ];
    changed.iter().any(|s| RENDER_SLICES.contains(&s.as_str()))
}

/// Best-effort command type string for preview diagnostics (the serde tag).
/// Reads the raw wire value so it works before parsing; never fails dispatch.
fn wire_command_type(command: &serde_json::Value) -> String {
    command
        .get("type")
        .and_then(|t| t.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| "<unknown>".to_string())
}

/// Validate settings-bearing wire commands before they reach the store.
/// Invalid input is rejected with an actionable error; nothing is clamped.
fn validate_settings_wire(
    command: &serde_json::Value,
    wire_type: &str,
) -> Result<(), String> {
    use octavius_core::settings_validation::{
        validate_sequence_settings, MAX_CANVAS_SIDE, MAX_CANVAS_PIXELS, MAX_FPS,
    };

    let payload = command.get("payload");
    let u32_field = |name: &str| -> Result<u32, String> {
        let value = payload
            .and_then(|p| p.get(name))
            .and_then(|v| v.as_u64())
            .ok_or_else(|| format!("{wire_type}: `{name}` must be a positive whole number"))?;
        u32::try_from(value)
            .map_err(|_| format!("{wire_type}: `{name}` is too large for the engine"))
    };

    match wire_type {
        "SET_SEQUENCE_SETTINGS" => validate_sequence_settings(
            u32_field("width")?,
            u32_field("height")?,
            u32_field("fpsNum")?,
            u32_field("fpsDen")?,
            u32_field("parNum")?,
            u32_field("parDen")?,
        ),
        "SET_CANVAS" => {
            let (width, height) = (u32_field("width")?, u32_field("height")?);
            if width == 0 || height == 0 || width > MAX_CANVAS_SIDE || height > MAX_CANVAS_SIDE {
                return Err(format!(
                    "{wire_type}: canvas sides must be between 1 and {MAX_CANVAS_SIDE}"
                ));
            }
            if u64::from(width) * u64::from(height) > MAX_CANVAS_PIXELS {
                return Err(format!(
                    "{wire_type}: canvas area must not exceed {MAX_CANVAS_PIXELS} pixels"
                ));
            }
            Ok(())
        }
        "SET_FPS" => {
            let fps = payload
                .and_then(|p| p.get("fps"))
                .and_then(|v| v.as_f64())
                .ok_or_else(|| format!("{wire_type}: `fps` must be a number"))?;
            if !fps.is_finite() || fps <= 0.0 || fps > MAX_FPS {
                return Err(format!("{wire_type}: frame rate must be between 0 and {MAX_FPS}"));
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// Best-effort command type string for a parsed command. Borrows only.
pub(crate) fn command_type_name(cmd: &EditorCommand) -> String {
    serde_json::to_value(cmd)
        .ok()
        .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(str::to_string))
        .unwrap_or_else(|| "<unknown>".to_string())
}

/// Correlation tag echoing the UI scrubber's request ID (`[PV] req=`) in
/// every Rust-side line for the same frame. `req=?` = unidentified caller.
pub struct ReqLog {
    id: Option<u64>,
    reason: Option<String>,
}

impl ReqLog {
    pub(crate) fn new(req_id: Option<u64>, reason: Option<&str>) -> Self {
        Self {
            id: req_id,
            reason: reason.map(str::to_string),
        }
    }

    pub(crate) fn tag(&self) -> String {
        match (self.id, self.reason.as_deref()) {
            (Some(id), Some(reason)) => format!("req={id} reason={reason}"),
            (Some(id), None) => format!("req={id}"),
            (None, Some(reason)) => format!("req=? reason={reason}"),
            (None, None) => "req=?".to_string(),
        }
    }
}

/// One `[NATIVE-PREVIEW][DISPATCH]` line per native command: did Rust accept
/// the edit the UI just showed optimistically, and what revision resulted?
/// A `DECLINED` line at warn level is the "slider moved but preview didn't
/// follow" evidence — the local mirror diverged from authoritative state.
pub(crate) fn log_dispatch_outcome(
    via: &'static str,
    type_name: &str,
    applied: bool,
    before: u64,
    after: u64,
    changed: &[String],
) {
    if applied {
        tracing::info!(
            target: "native_preview",
            "[NATIVE-PREVIEW][DISPATCH] {type_name} via={via} applied rev={before}->{after} changed={changed:?}",
        );
    } else {
        tracing::warn!(
            target: "native_preview",
            "[NATIVE-PREVIEW][DISPATCH] {type_name} via={via} DECLINED rev={before} changed={changed:?}",
        );
    }
}

/// the managed store. This is the controlled native API over the existing
/// ~75-variant `EditorCommand` union + reducer (plan Step 4). React sends the
/// SAME action objects it would dispatch to its own store; the native store is
/// the authoritative editor state for the desktop path.
#[tauri::command]
pub(crate) fn octavius_dispatch(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    command: serde_json::Value,
    // Optional MDS trace correlation supplied by the frontend MDS client.
    // Missing values (legacy callers / UI) are valid: a new trace is allocated.
    mds_trace_id: Option<u64>,
    mds_parent_span_id: Option<u64>,
) -> Result<bool, String> {
    use octavius_mds::schema::{ErrorClass, EventKind, Outcome, Subsystem};
    let wire_type = wire_command_type(&command);
    // An active historical preview is strictly read-only. Fail closed at the
    // authoritative boundary even if a UI path bypasses the TypeScript gate.
    // View/transport mirrors remain available for inspecting the preview.
    const PREVIEW_ALLOWED: [&str; 5] = [
        "SET_SELECTION", "SET_ZOOM", "SET_SCROLL", "SET_PANEL", "SET_MARKERS",
    ];
    if state.historical_preview.lock().is_some()
        && !PREVIEW_ALLOWED.contains(&wire_type.as_str())
    {
        tracing::info!(target: "native_preview", "[HISTORICAL-PREVIEW] declined {wire_type}: read-only preview active");
        crate::mds::record_point(
            EventKind::Command,
            Subsystem::Ipc,
            format!("dispatch_declined:{wire_type}"),
            Some("historical preview active".to_string()),
        );
        return Ok(false);
    }
    if let Err(err) = validate_settings_wire(&command, &wire_type) {
        crate::mds::record_point(
            EventKind::Error,
            Subsystem::Ipc,
            format!("dispatch_invalid:{wire_type}"),
            Some(err.clone()),
        );
        return Err(err);
    }
    let cmd: EditorCommand = match serde_json::from_value(command) {
        Ok(cmd) => cmd,
        Err(e) => {
            let err = format!("invalid command: {e:#}");
            crate::mds::record_point(
                EventKind::Error,
                Subsystem::Ipc,
                format!("dispatch_decode_error:{wire_type}"),
                Some(err.clone()),
            );
            return Err(err);
        }
    };
    // Phase 11: transport mirrors don't change content, so they must NOT
    // invalidate the frame cache ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the playback clock dispatches SetPlayhead
    // every ~16 ms and would otherwise flush the cache continuously. They
    // also never publish `octavius://project-changed` for the same reason.
    // Lock 3: the same fact is owned by `changed_slices::is_transport_mirror`
    // so the classifier and this filter can never disagree.
    let is_transport_mirror = changed_slices::is_transport_mirror(&cmd);
    // MDS: transport mirrors run at clock cadence and are deliberately NOT
    // traced as user commands (they would flood the trace without adding
    // information); playback is observed through frame/audio stages instead.
    let mut mds_span = if is_transport_mirror {
        None
    } else {
        crate::mds::begin_span(
            EventKind::Command,
            Subsystem::ShRuntime,
            format!("dispatch:{wire_type}"),
            mds_trace_id,
            mds_parent_span_id,
        )
        .map(|s| s.with_ids(format!("cmd:{wire_type}"), String::new()))
    };
    let mirror_transport = matches!(
        cmd,
        EditorCommand::SetPlayhead { .. }
            | EditorCommand::SetPlaying { .. }
            | EditorCommand::SetPlaybackRate { .. }
    );
    let (applied, before, after, changed, audio_revision) = {
        let mut store = state.store.lock();
        let before = store.revision();
        let applied = store.dispatch(cmd);
        let (after, changed, audio_revision) = revision_and_changed(&store);
        (applied, before, after, changed, audio_revision)
    };
    if applied && mirror_transport {
        // The content store just moved transport truth outside the transport
        // commands (scrub, media-insert reveal, undo/redo). Mirror it into
        // the playback engine so the clock can never keep stale truth ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the
        // engine is a clock, the store stays the single project writer, and
        // exactly one of them advances the playhead.
        let (playhead_ms, playing, rate) = {
            let s = state.store.lock();
            (
                s.project.ui.playhead_time,
                s.project.ui.is_playing,
                s.project.ui.playback_rate,
            )
        };
        state.transport_mirror_engine(playhead_ms, playing, rate);
    }
    if applied && !is_transport_mirror {
        // A content edit may change rendered pixels, but the still path
        // (`render_frame_png`) does not consult this raster cache, so a
        // blanket clear only churns allocations. Invalidate the snapshot
        // revision (below) instead; the raster cache then invalidates
        // naturally from the new revision epoch without a hard wipe.
    }
    // Preview snapshot (Phase 2 of the preview pipeline refactor): rebuild
    // only when the render outcome can differ. View-only / transport-mirror
    // commands (playhead, selection, tool, zoom) leave the cached
    // `Arc<Project>` / provider map / font store alone so the render worker
    // keeps its `Arc::clone`-cheap snapshot across the whole playback session.
    //
    // A render-relevant edit is a soft preview boundary (NOT a generation
    // boundary): the snapshot is invalidated so the next render rebuilds, and
    // parked workers wake — but the in-flight still is left to complete
    // against its immutable snapshot instead of being cancelled at its next
    // stage boundary. Cancelling per-tick (effect sliders dispatch at up to
    // ~60/s while a frame needs ~220 ms) starved delivery; the UI epoch check
    // already discards results a newer request replaced. Hard cancellation
    // stays reserved for explicit transitions (transport bumps, seek cancels,
    // project replacement via `invalidate_render_caches`).
    if applied && is_render_relevant(&changed) {
        // Stage B: stamp the edit edge of the chain before invalidation moves
        // the revision/generation. Observation only — no scheduling change.
        let cold = state.preview_snapshot.current().is_none();
        let generation = state.preview_generation.load(std::sync::atomic::Ordering::Acquire);
        crate::preview_edit_trace::trace_edit_dispatch(
            crate::preview_diag::diag(),
            before,
            after,
            generation,
            cold,
        );
        state.note_preview_content_edit();
    }
    log_dispatch_outcome("dispatch", &wire_type, applied, before, after, &changed);
    if let Some(mut span) = mds_span.take() {
        span.set_output_id(format!("rev:{after}"));
        span.set_revision(after);
        let span = span.with_detail(format!(
            "applied={applied} before_rev={before} after_rev={after} changed={}",
            changed.len()
        ));
        if applied {
            span.finish(Outcome::Ok, ErrorClass::None);
        } else {
            span.finish(Outcome::Rejected, ErrorClass::UserInput);
        }
    }
    if after != before {
        emit_project_changed(&app, after, changed, audio_revision);
    }
    Ok(applied)
}

/// Native mask tracking (Phase 7): run the vendored donor tracker
/// (Shi-Tomasi features + pyramidal Lucas-Kanade + RANSAC fit) across the
/// clip's decoded frames and return per-frame mask keyframes. The caller
/// (Mask Path -> Play) writes the result into the existing keyframe system.
///
/// Runs on a worker thread: decoding + tracking a range is seconds of work.
#[tauri::command]
pub(crate) async fn octavius_track_mask(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    payload: serde_json::Value,
) -> Result<serde_json::Value, String> {
    // Lock 4: snapshot the project and release the store lock before any
    // ffmpeg spawn / heavy decode work.
    let (project_value, providers) = {
        let store = state.store.lock();
        let value = serde_json::to_value(&store.project)
            .map_err(|e| format!("serialize project: {e}"))?;
        let providers = state.media.snapshot(&store.project);
        (value, providers)
    };
    let request_id = payload
        .get("requestId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mds_span = crate::mds::begin_span(
        octavius_mds::schema::EventKind::Span,
        octavius_mds::schema::Subsystem::AiMask,
        "track_mask",
        None,
        None,
    )
    .map(|s| s.with_ids(format!("request:{}", if request_id.is_empty() { "?" } else { &request_id }), String::new()));
    if !request_id.is_empty() {
        // A same-id superseding run stops the older one rather than racing it.
        if let Some(previous) = state
            .mask_track_cancels
            .lock()
            .insert(request_id.clone(), cancel.clone())
        {
            previous.store(true, std::sync::atomic::Ordering::Release);
        }
    }
    let run_cancel = cancel.clone();
    let emit_request_id = request_id.clone();
    let inner = serde_json::json!({
        "project": project_value,
        "clipId": payload.get("clipId"),
        "maskId": payload.get("maskId"),
        "timesMs": payload.get("timesMs"),
        "method": payload.get("method"),
        "sourceStartMs": payload.get("sourceStartMs"),
        "sourceRate": payload.get("sourceRate"),
    });
    let result = tauri::async_runtime::spawn_blocking(move || {
        use tauri::Emitter as _;
        let _mds_lease = if crate::mds::fast_active() {
            Some(crate::mds::begin_work(
                octavius_mds::activity::RuntimeWorkKind::MaskInference,
            ))
        } else {
            None
        };
        let mut on_progress = |done: usize, total: usize| {
            let _ = app.emit(
                "octavius://mask-track-progress",
                serde_json::json!({ "requestId": emit_request_id, "done": done, "total": total }),
            );
        };
        let is_cancelled = || run_cancel.load(std::sync::atomic::Ordering::Relaxed);
        match crate::mask_tracking::track_mask_with_providers_cancellable(
            &inner,
            &providers,
            &mut on_progress,
            &is_cancelled,
        ) {
            Ok(result) => serde_json::to_value(result).map_err(|e| format!("serialize: {e}")),
            Err(e) => Err(e),
        }
    })
    .await
    .map_err(|e| format!("join: {e}"))?;
    if !request_id.is_empty() {
        let mut cancels = state.mask_track_cancels.lock();
        if cancels
            .get(&request_id)
            .is_some_and(|flag| std::sync::Arc::ptr_eq(flag, &cancel))
        {
            cancels.remove(&request_id);
        }
    }
    if let Some(span) = mds_span {
        match &result {
            Ok(_) => span.finish_ok(),
            Err(err) => span.finish_error(octavius_mds::schema::ErrorClass::Inference, err),
        }
    }
    result
}

/// Stop an in-flight mask-tracking run. The original `octavius_track_mask`
/// call still resolves, returning the keyframes tracked so far with
/// `cancelled: true` — propagation never silently drops usable frames.
#[tauri::command]
pub(crate) fn octavius_track_mask_cancel(
    state: tauri::State<'_, AppState>,
    request_id: String,
) -> bool {
    let mut cancels = state.mask_track_cancels.lock();
    if request_id.is_empty() {
        let any = !cancels.is_empty();
        for flag in cancels.values() {
            flag.store(true, std::sync::atomic::Ordering::Release);
        }
        return any;
    }
    match cancels.remove(&request_id) {
        Some(flag) => {
            flag.store(true, std::sync::atomic::Ordering::Release);
            true
        }
        None => false,
    }
}

/// Undo the last undoable gesture on the managed store.
#[tauri::command]
pub(crate) fn octavius_undo(app: tauri::AppHandle, state: State<'_, AppState>) -> bool {
    let (ok, revision, changed, audio_revision) = {
        let mut store = state.store.lock();
        let ok = store.undo();
        let (revision, changed, audio_revision) = revision_and_changed(&store);
        (ok, revision, changed, audio_revision)
    };
    if ok {
        // Phase 11: restored content invalidates every cached frame. Undo is a
        // CONTENT boundary, not a transport boundary — retarget an armed
        // preroll at the restored identity instead of dropping the play intent.
        state.supersede_preview_for_history_restore();
        emit_project_changed(&app, revision, changed, audio_revision);
    }
    ok
}

/// Redo the last undone gesture on the managed store.
#[tauri::command]
pub(crate) fn octavius_redo(app: tauri::AppHandle, state: State<'_, AppState>) -> bool {
    let (ok, revision, changed, audio_revision) = {
        let mut store = state.store.lock();
        let ok = store.redo();
        let (revision, changed, audio_revision) = revision_and_changed(&store);
        (ok, revision, changed, audio_revision)
    };
    if ok {
        // Phase 11: restored content invalidates every cached frame. Redo is a
        // CONTENT boundary, not a transport boundary — retarget an armed
        // preroll at the restored identity instead of dropping the play intent.
        state.supersede_preview_for_history_restore();
        emit_project_changed(&app, revision, changed, audio_revision);
    }
    ok
}

/// Restore history only if the caller still owns the current native revision.
#[tauri::command]
pub(crate) fn octavius_history_fenced(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    expected_fence: octavius_app::dispatch_fenced::RevisionFence,
    redo: bool,
) -> Result<Option<octavius_app::dispatch_fenced::RevisionFence>, String> {
    if state.historical_preview.lock().is_some() {
        return Err("History is disabled during historical preview".into());
    }
    let (fence, revision, changed, audio_revision) = {
        let mut store = state.store.lock();
        if store.in_batch() {
            return Err("An edit batch is still open".into());
        }
        let before = store.revision();
        let fence = if redo { store.redo_fenced(expected_fence) } else { store.undo_fenced(expected_fence) }
            .map_err(|e| format!("{e:?}"))?;
        let (revision, changed, audio_revision) = revision_and_changed(&store);
        ((revision != before).then_some(fence), revision, changed, audio_revision)
    };
    if fence.is_some() {
        state.supersede_preview_for_history_restore();
        emit_project_changed(&app, revision, changed, audio_revision);
    }
    Ok(fence)
}

/// Open a native undo batch: every `octavius_dispatch` until the matching
/// `octavius_batch_end` collapses into ONE history entry (mirrors TS
/// `beginBatch`; Store::begin_batch nests, so re-entrant callers are safe).
/// Infallible by construction ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â batching only arms depth bookkeeping.
#[tauri::command]
pub(crate) fn octavius_batch_begin(state: State<'_, AppState>) {
    state.store.lock().begin_batch();
}

/// Close a native undo batch opened by `octavius_batch_begin`. A no-op without
/// a matching begin (Store::end_batch guards depth 0), so a caller that is
/// unsure whether its begin landed can always end safely. Publishes
/// `octavius://project-changed` only when the close actually recorded a
/// gesture (an empty batch changes nothing).
#[tauri::command]
pub(crate) fn octavius_batch_end(app: tauri::AppHandle, state: State<'_, AppState>) -> Option<octavius_app::dispatch_fenced::RevisionFence> {
    let (before, after, changed, audio_revision, fence) = {
        let mut store = state.store.lock();
        let before = store.revision();
        let outer = store.batch_depth() == 1;
        store.end_batch();
        let (after, changed, audio_revision) = revision_and_changed(&store);
        (before, after, changed, audio_revision, (outer && after != before).then(|| store.fence()))
    };
    if after != before {
        if is_render_relevant(&changed) {
            // Batch close is a CONTENT boundary: keep and retarget an armed
            // preroll rather than superseding the play intent.
            state.supersede_preview_for_history_restore();
        }
        emit_project_changed(&app, after, changed, audio_revision);
    }
    fence
}

/// Open a revision-guarded task checkpoint without holding a global batch.
#[tauri::command]
pub(crate) fn octavius_edit_scope_begin(state: State<'_, AppState>) -> Result<String, crate::error_envelope::CommandErrorEnvelope> {
    state.store.lock().begin_edit_scope().map(|id| id.to_string()).map_err(Into::into)
}

/// Finish or cancel only this scope. Foreign revisions leave the project intact.
#[tauri::command]
pub(crate) fn octavius_edit_scope_finish(app: tauri::AppHandle, state: State<'_, AppState>,
    scope_id: String, commit: bool) -> Result<Option<octavius_app::dispatch_fenced::RevisionFence>, crate::error_envelope::CommandErrorEnvelope> {
    let id = uuid::Uuid::parse_str(&scope_id).map_err(|e| crate::error_envelope::CommandErrorEnvelope::new(
        crate::error_envelope::CommandErrorCode::InvalidInput, format!("invalid scopeId: {e}"), false))?;
    let (result, revision, changed, audio_revision) = {
        let mut store = state.store.lock();
        let result = store.finish_edit_scope(id, commit).map_err(crate::error_envelope::CommandErrorEnvelope::from)?;
        let (revision, changed, audio_revision) = revision_and_changed(&store);
        (result, revision, changed, audio_revision)
    };
    if result.is_some() {
        if is_render_relevant(&changed) { state.supersede_preview_for_history_restore(); }
        emit_project_changed(&app, revision, changed, audio_revision);
    }
    Ok(result)
}

/// Abort a native undo batch. `restore` rolls the project back to the
/// pre-batch snapshot (TS `cancelBatch(restore)`); `false` drops the
/// bookkeeping and keeps whatever the batch already applied.
#[tauri::command]
pub(crate) fn octavius_batch_cancel(app: tauri::AppHandle, state: State<'_, AppState>, restore: bool) {
    let (before, after, changed, audio_revision) = {
        let mut store = state.store.lock();
        let before = store.revision();
        store.cancel_batch(restore);
        let (after, changed, audio_revision) = revision_and_changed(&store);
        (before, after, changed, audio_revision)
    };
    if after != before {
        if is_render_relevant(&changed) {
            // Batch rollback is a CONTENT boundary: keep and retarget an armed
            // preroll rather than superseding the play intent.
            state.supersede_preview_for_history_restore();
        }
        emit_project_changed(&app, after, changed, audio_revision);
    }
}

// ---------------------------------------------------------------------------
// ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§10.1 native command endpoints (2026-09-18)
//
// Clipboard / keyframe / mask / effect-clipboard surfaces. These are THIN
// wrappers over the SAME `Store::dispatch` path the wire commands use, so
// there is exactly one command architecture (ledger I.1) and no duplicated
// reducer logic. Content edits drop the frame cache exactly like
// `octavius_dispatch` does.
// ---------------------------------------------------------------------------

/// Content edit through the store: dispatch, then drop every cached frame
/// (identical invalidation rule to `octavius_dispatch`) and publish
/// `octavius://project-changed` when the store actually advanced.
pub(crate) fn dispatch_content(app: &tauri::AppHandle, state: &State<'_, AppState>, cmd: EditorCommand) -> bool {
    let type_name = command_type_name(&cmd);
    let (applied, before, after, changed, audio_revision) = {
        let mut store = state.store.lock();
        let before = store.revision();
        let applied = store.dispatch(cmd);
        let (after, changed, audio_revision) = revision_and_changed(&store);
        (applied, before, after, changed, audio_revision)
    };
    if applied {
        // A content edit can change any frame, so drop all coverage.
        state.frame_cache.lock().clear();
    }
    // Same generation boundary as `octavius_dispatch` (see above).
    if applied && is_render_relevant(&changed) {
        state.supersede_preview_for_edit();
    }
    log_dispatch_outcome("content", &type_name, applied, before, after, &changed);
    if after != before {
        emit_project_changed(app, after, changed, audio_revision);
    }
    applied
}

/// `COPY_SELECTION` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â buffer deep copies of `clip_ids` (empty ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â¡ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ current
/// selection). Store-local: never touches history or the project.
#[tauri::command]
pub(crate) fn octavius_clipboard_copy(state: State<'_, AppState>, clip_ids: Vec<String>) -> bool {
    state.store.lock().copy_to_clipboard(&clip_ids)
}

/// `PASTE_AT_PLAYHEAD` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â paste the clipboard; ONE undo entry. `playhead_ms`
/// overrides the store playhead when present.
#[tauri::command]
pub(crate) fn octavius_clipboard_paste(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    playhead_ms: Option<f64>,
) -> bool {
    dispatch_content(
        &app,
        &state,
        EditorCommand::PasteAtPlayhead {
            playheadMs: playhead_ms,
        },
    )
}

/// `CUT_SELECTION` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â copy, then transition-aware delete.
#[tauri::command]
pub(crate) fn octavius_clipboard_cut(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_ids: Vec<String>,
) -> bool {
    dispatch_content(
        &app,
        &state,
        EditorCommand::CutSelection { clipIds: clip_ids },
    )
}

/// `EFFECT_COPY` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â buffer the named effects of one clip.
#[tauri::command]
pub(crate) fn octavius_effect_copy(state: State<'_, AppState>, clip_id: String, effect_ids: Vec<String>) -> bool {
    state
        .store
        .lock()
        .copy_effects_to_clipboard(&clip_id, Some(&effect_ids))
}

/// `EFFECT_COPY_ALL` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â buffer every effect of one clip.
#[tauri::command]
pub(crate) fn octavius_effect_copy_all(state: State<'_, AppState>, clip_id: String) -> bool {
    state.store.lock().copy_effects_to_clipboard(&clip_id, None)
}

/// `EFFECT_PASTE` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â append the buffered effects with fresh ids (force-enabled).
#[tauri::command]
pub(crate) fn octavius_effect_paste(app: tauri::AppHandle, state: State<'_, AppState>, clip_id: String) -> bool {
    dispatch_content(&app, &state, EditorCommand::EffectPaste { clipId: clip_id })
}

/// `KEYFRAME_ADD` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â add/replace one clip-local keyframe.
#[tauri::command]
pub(crate) fn octavius_keyframe_add(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    property: String,
    time_ms: f64,
    value: serde_json::Value,
    interpolation: Option<String>,
    keyframe_id: Option<String>,
) -> bool {
    dispatch_content(
        &app,
        &state,
        EditorCommand::KeyframeAdd {
            clipId: clip_id,
            property,
            timeMs: time_ms,
            value,
            interpolation,
            keyframeId: keyframe_id,
        },
    )
}

/// `KEYFRAME_UPDATE` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â retarget one keyframe's value and/or interpolation.
#[tauri::command]
pub(crate) fn octavius_keyframe_update(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    property: String,
    keyframe_id: String,
    value: Option<serde_json::Value>,
    interpolation: Option<String>,
) -> bool {
    dispatch_content(
        &app,
        &state,
        EditorCommand::KeyframeUpdate {
            clipId: clip_id,
            property,
            keyframeId: keyframe_id,
            value,
            interpolation,
        },
    )
}

/// `KEYFRAME_REMOVE` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â drop one keyframe.
#[tauri::command]
pub(crate) fn octavius_keyframe_remove(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    property: String,
    keyframe_id: String,
) -> bool {
    dispatch_content(
        &app,
        &state,
        EditorCommand::KeyframeRemove {
            clipId: clip_id,
            property,
            keyframeId: keyframe_id,
        },
    )
}

/// `KEYFRAME_MOVE` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â retime one keyframe.
#[tauri::command]
pub(crate) fn octavius_keyframe_move(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    property: String,
    keyframe_id: String,
    time_ms: f64,
) -> bool {
    dispatch_content(
        &app,
        &state,
        EditorCommand::KeyframeMove {
            clipId: clip_id,
            property,
            keyframeId: keyframe_id,
            timeMs: time_ms,
        },
    )
}

/// `MASK_ADD` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â append a canonicalized mask to the clip (or effect) bag.
#[tauri::command]
pub(crate) fn octavius_mask_add(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    mask: serde_json::Value,
    effect_id: Option<String>,
) -> bool {
    dispatch_content(
        &app,
        &state,
        EditorCommand::MaskAdd {
            clipId: clip_id,
            mask,
            effectId: effect_id,
        },
    )
}

/// `MASK_UPDATE` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â replace the mask carrying `mask_id`.
#[tauri::command]
pub(crate) fn octavius_mask_update(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    mask_id: String,
    mask: serde_json::Value,
    effect_id: Option<String>,
) -> bool {
    dispatch_content(
        &app,
        &state,
        EditorCommand::MaskUpdate {
            clipId: clip_id,
            maskId: mask_id,
            mask,
            effectId: effect_id,
        },
    )
}

/// `MASK_REMOVE` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â drop the mask carrying `mask_id`.
#[tauri::command]
pub(crate) fn octavius_mask_remove(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip_id: String,
    mask_id: String,
    effect_id: Option<String>,
) -> bool {
    dispatch_content(
        &app,
        &state,
        EditorCommand::MaskRemove {
            clipId: clip_id,
            maskId: mask_id,
            effectId: effect_id,
        },
    )
}

/// `SHAPE_ADD` ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â emit a real `ClipType::Shape` clip (ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§2 rectangle tool).
/// Rejects a non-Shape payload loudly instead of silently mis-typing a clip.
#[tauri::command]
pub(crate) fn octavius_shape_add(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    clip: serde_json::Value,
    track_id: Option<String>,
) -> Result<bool, String> {
    let clip: octavius_core::model::Clip =
        serde_json::from_value(clip).map_err(|e| format!("invalid shape clip: {e:#}"))?;
    Ok(dispatch_content(
        &app,
        &state,
        EditorCommand::ShapeAdd {
            clip,
            trackId: track_id,
        },
    ))
}

/// Current undo/redo availability (drives the UI's disabled-state, like TS/// `canUndo`/`canRedo`).
#[tauri::command]
pub(crate) fn octavius_undo_redo_state(state: State<'_, AppState>) -> UndoRedoState {
    let store = state.store.lock();
    UndoRedoState {
        can_undo: store.can_undo(),
        can_redo: store.can_redo(),
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct FencedDispatchResponse {
    pub applied: bool,
    pub fence: octavius_app::dispatch_fenced::RevisionFence,
    pub receipt: octavius_app::dispatch_fenced::TransactionReceipt,
    pub changed: Vec<String>,
}

/// One native lock and one history boundary for a completed editing gesture.
/// No IPC-level begin/cancel can accidentally roll back another control.
#[tauri::command]
pub(crate) fn octavius_dispatch_batch_fenced(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    transaction_id: String,
    expected_fence: octavius_app::dispatch_fenced::RevisionFence,
    commands: Vec<serde_json::Value>,
    scope_id: Option<String>,
) -> Result<FencedDispatchResponse, crate::error_envelope::CommandErrorEnvelope> {
    use crate::error_envelope::{CommandErrorCode, CommandErrorEnvelope};
    use octavius_app::dispatch_fenced::ReceiptOutcome;

    let invalid = |message: String| CommandErrorEnvelope::new(CommandErrorCode::InvalidInput, message, false);
    if state.historical_preview.lock().is_some() {
        return Err(invalid("editing is disabled during historical preview".into()));
    }
    let tx_id = uuid::Uuid::parse_str(transaction_id.trim())
        .map_err(|e| invalid(format!("invalid transactionId: {e}")))?;
    let mut parsed = Vec::with_capacity(commands.len());
    for command in commands {
        validate_settings_wire(&command, &wire_command_type(&command)).map_err(&invalid)?;
        parsed.push(serde_json::from_value::<EditorCommand>(command)
            .map_err(|e| invalid(format!("invalid batch command: {e:#}")))?);
    }
    let wait_start = std::time::Instant::now();
    let (receipt, before, fence, changed, audio_revision, wait_us, hold_us) = {
        let mut store = state.store.lock();
        let held_at = std::time::Instant::now();
        let wait_us = held_at.duration_since(wait_start).as_micros() as u64;
        let before = store.revision();
        let receipt = if let Some(id) = scope_id {
            let id = uuid::Uuid::parse_str(&id).map_err(|e| invalid(format!("invalid scopeId: {e}")))?;
            store.dispatch_scoped_batch(id, tx_id, expected_fence, parsed)
        } else {
            store.dispatch_batch_fenced(tx_id, expected_fence, parsed)
        }.map_err(CommandErrorEnvelope::from)?;
        let fence = store.fence();
        let (_, changed, audio_revision) = revision_and_changed(&store);
        let hold_us = held_at.elapsed().as_micros() as u64;
        (receipt, before, fence, changed, audio_revision, wait_us, hold_us)
    };
    state.perf.record("edit.batch-store-wait", wait_us);
    state.perf.record("edit.batch-store-hold", hold_us);
    let applied = receipt.outcome == ReceiptOutcome::Committed;
    if fence.revision != before {
        if is_render_relevant(&changed) { state.note_preview_content_edit(); }
        emit_project_changed(&app, fence.revision, changed.clone(), audio_revision);
    }
    Ok(FencedDispatchResponse { applied, fence, receipt, changed })
}

/// Authoritative project + revision fence snapshot read under one store lock.
#[tauri::command]
pub(crate) fn octavius_project_envelope(
    state: State<'_, AppState>,
) -> Result<octavius_app::dispatch_fenced::ProjectEnvelope, crate::error_envelope::CommandErrorEnvelope> {
    let store = state.store.lock();
    Ok(store.envelope())
}

/// Read-only preview of the same plan used by RIPPLE_DELETE.
#[tauri::command]
pub(crate) async fn octavius_ripple_preview(
    state: State<'_, AppState>,
    regions: Vec<octavius_core::model::TimeRange>,
    scope: octavius_core::commands::RippleScope,
    preserve_linked_sync: bool,
) -> Result<serde_json::Value, crate::error_envelope::CommandErrorEnvelope> {
    use octavius_core::ripple_delete::{plan_ripple_delete, RippleOperation};
    let store = state.store.lock();
    let plan = plan_ripple_delete(&store.project, &RippleOperation {
        regions, scope, preserve_linked_sync,
    });
    Ok(serde_json::json!({
        "fence": store.fence(),
        "regions": plan.regions,
        "scope": plan.scope,
        "deletes": plan.deletes,
        "updates": plan.updates,
        "creates": plan.creates,
        "splitNewIdsByOriginal": plan.split_new_ids_by_original,
        "moves": plan.moves,
        "blocked": plan.blocked,
        "warnings": plan.warnings,
        "summary": plan.summary,
        "valid": plan.valid,
        "validationErrors": plan.validation_errors
    }))
}

/// Look up a transaction receipt by ID in the current epoch's bounded log.
#[tauri::command]
pub(crate) fn octavius_transaction_status(
    state: State<'_, AppState>,
    transaction_id: String,
    expected_fence: Option<octavius_app::dispatch_fenced::RevisionFence>,
    commands: Option<Vec<serde_json::Value>>,
) -> Result<octavius_app::dispatch_fenced::ReceiptLookup, crate::error_envelope::CommandErrorEnvelope> {
    let tx_id = uuid::Uuid::parse_str(transaction_id.trim()).map_err(|e| {
        crate::error_envelope::CommandErrorEnvelope::new(
            crate::error_envelope::CommandErrorCode::InvalidInput,
            format!("invalid transactionId: {e}"),
            false,
        )
    })?;
    let invalid = |message: String| crate::error_envelope::CommandErrorEnvelope::new(
        crate::error_envelope::CommandErrorCode::InvalidInput, message, false,
    );
    match (expected_fence, commands) {
        (None, None) => Ok(state.store.lock().transaction_status(tx_id)),
        (Some(base), Some(commands)) => {
            let mut parsed = Vec::with_capacity(commands.len());
            for command in commands {
                validate_settings_wire(&command, &wire_command_type(&command)).map_err(&invalid)?;
                parsed.push(serde_json::from_value::<EditorCommand>(command)
                    .map_err(|e| invalid(format!("invalid batch command: {e:#}")))?);
            }
            state.store.lock().batch_transaction_status(tx_id, base, &parsed)
                .map_err(crate::error_envelope::CommandErrorEnvelope::from)
        }
        _ => Err(invalid("expectedFence and commands must be supplied together".into())),
    }
}

/// Fenced, idempotent command dispatch enforcing `ProjectEpoch`, `RevisionFence`,
/// `OperationClass`, and `TransactionReceipt` semantics at the authoritative boundary.
#[tauri::command]
pub(crate) fn octavius_dispatch_fenced(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    transaction_id: String,
    expected_fence: octavius_app::dispatch_fenced::RevisionFence,
    command: serde_json::Value,
    mds_trace_id: Option<u64>,
    mds_parent_span_id: Option<u64>,
) -> Result<FencedDispatchResponse, crate::error_envelope::CommandErrorEnvelope> {
    use crate::error_envelope::{CommandErrorCode, CommandErrorEnvelope};
    use octavius_app::dispatch_fenced::ReceiptOutcome;
    use octavius_mds::schema::{ErrorClass, EventKind, Outcome, Subsystem};

    let wire_type = wire_command_type(&command);
    const PREVIEW_ALLOWED: [&str; 5] = [
        "SET_SELECTION", "SET_ZOOM", "SET_SCROLL", "SET_PANEL", "SET_MARKERS",
    ];
    if state.historical_preview.lock().is_some()
        && !PREVIEW_ALLOWED.contains(&wire_type.as_str())
    {
        return Err(CommandErrorEnvelope::new(
            CommandErrorCode::InvalidInput,
            format!("editing is disabled during historical preview: {wire_type}"),
            false,
        ));
    }
    validate_settings_wire(&command, &wire_type).map_err(|msg| {
        CommandErrorEnvelope::new(CommandErrorCode::InvalidInput, msg, false)
    })?;
    let tx_id = uuid::Uuid::parse_str(transaction_id.trim()).map_err(|e| {
        CommandErrorEnvelope::new(
            CommandErrorCode::InvalidInput,
            format!("invalid transactionId: {e}"),
            false,
        )
    })?;
    let cmd: EditorCommand = serde_json::from_value(command).map_err(|e| {
        CommandErrorEnvelope::new(
            CommandErrorCode::InvalidInput,
            format!("invalid command: {e:#}"),
            false,
        )
    })?;

    let mirror_transport = matches!(
        cmd,
        EditorCommand::SetPlayhead { .. }
            | EditorCommand::SetPlaying { .. }
            | EditorCommand::SetPlaybackRate { .. }
    );
    let mds_span = if changed_slices::is_transport_mirror(&cmd) {
        None
    } else {
        crate::mds::begin_span(
            EventKind::Command,
            Subsystem::ShRuntime,
            format!("dispatch_fenced:{wire_type}"),
            mds_trace_id,
            mds_parent_span_id,
        )
        .map(|s| s.with_ids(format!("cmd:{wire_type}"), format!("tx:{transaction_id}")))
    };

    let wait_start = std::time::Instant::now();
    let (receipt, before, after, fence, changed, audio_revision, wait_us, hold_us) = {
        let mut store = state.store.lock();
        let held_at = std::time::Instant::now();
        let wait_us = held_at.duration_since(wait_start).as_micros() as u64;
        let before = store.revision();
        let receipt = store
            .dispatch_fenced(tx_id, expected_fence, cmd)
            .map_err(CommandErrorEnvelope::from)?;
        let fence = store.fence();
        let (after, changed, audio_revision) = revision_and_changed(&store);
        let hold_us = held_at.elapsed().as_micros() as u64;
        (receipt, before, after, fence, changed, audio_revision, wait_us, hold_us)
    };
    state.perf.record("edit.store-wait", wait_us);
    state.perf.record("edit.store-hold", hold_us);

    let applied = receipt.outcome == ReceiptOutcome::Committed;
    if applied && mirror_transport {
        let (playhead_ms, playing, rate) = {
            let s = state.store.lock();
            (
                s.project.ui.playhead_time,
                s.project.ui.is_playing,
                s.project.ui.playback_rate,
            )
        };
        state.transport_mirror_engine(playhead_ms, playing, rate);
    }
    if applied && is_render_relevant(&changed) {
        state.note_preview_content_edit();
    }
    log_dispatch_outcome("dispatch_fenced", &wire_type, applied, before, after, &changed);
    if let Some(mut span) = mds_span {
        span.set_output_id(format!("rev:{after}"));
        span.set_revision(after);
        let span = span.with_detail(format!(
            "applied={applied} outcome={:?} before_rev={before} after_rev={after} changed={}",
            receipt.outcome,
            changed.len()
        ));
        if applied {
            span.finish(Outcome::Ok, ErrorClass::None);
        } else {
            span.finish(Outcome::Rejected, ErrorClass::UserInput);
        }
    }
    if after != before {
        emit_project_changed(&app, after, changed.clone(), audio_revision);
    }
    Ok(FencedDispatchResponse {
        applied,
        fence,
        receipt,
        changed,
    })
}


#[tauri::command]
pub(crate) fn octavius_caption_plan(
    request: octavius_core::caption_plan::CaptionPlanRequest,
) -> Result<Vec<octavius_core::caption_plan::Caption>, String> {
    octavius_core::caption_plan::plan(request)
}

/// Save a plain-text sidecar from the authoritative timeline. The destination
/// is chosen in the native dialog and never supplied by the webview.
#[tauri::command]
pub(crate) async fn octavius_caption_export(
    state: State<'_, AppState>,
    format: octavius_core::caption_file_export::CaptionExportFormat,
    clip_ids: Option<Vec<String>>,
) -> Result<Option<String>, String> {
    let content = {
        let store = state.store.lock();
        octavius_core::caption_file_export::serialize(&store.project, format, clip_ids.as_deref())?
    };
    tauri::async_runtime::spawn_blocking(move || {
        let ext = format.extension();
        let Some(path) = rfd::FileDialog::new()
            .set_title("Export captions")
            .set_file_name(format!("captions.{ext}"))
            .add_filter("Caption file", &[ext])
            .save_file()
        else { return Ok(None); };
        octavius_format::atomic_write(&path, content.as_bytes()).map_err(|e| e.to_string())?;
        Ok(Some(path.display().to_string()))
    }).await.map_err(|e| format!("Caption export failed: {e}"))?
}

/// Parse external caption input away from the UI thread.
#[tauri::command]
pub(crate) async fn octavius_caption_file_parse(
    content: String,
) -> Result<octavius_core::caption_file_parse::ParsedFile, String> {
    tauri::async_runtime::spawn_blocking(move || octavius_core::caption_file_parse::parse(&content))
        .await.map_err(|e| format!("Caption parsing failed: {e}"))?
}

/// Plan file import against one authoritative project revision. The caller
/// submits the returned commands with this fence as a single transaction.
#[tauri::command]
pub(crate) fn octavius_caption_file_plan(
    state: State<'_, AppState>,
    request: octavius_core::caption_file_plan::FileImportRequest,
) -> Result<serde_json::Value, String> {
    let store = state.store.lock();
    let plan = octavius_core::caption_file_plan::plan(&store.project, request)?;
    Ok(serde_json::json!({"fence": store.fence(), "plan": plan}))
}

/// Measure the words for the existing native regroup reducer using the same
/// resolved font store as preview. The returned fence protects the plan from
/// edits made while the measurements are in flight.
#[tauri::command]
pub(crate) fn octavius_caption_measure_plan(
    state: State<'_, AppState>,
    clip_ids: Vec<String>,
    lines_per_caption: usize,
) -> Result<serde_json::Value, String> {
    use ner_evaluation::TextMeasurer;
    use octavius_core::model::ClipType;

    if clip_ids.is_empty() || clip_ids.len() > 10_000 || !(1..=100).contains(&lines_per_caption) {
        return Err("Invalid caption grouping request.".into());
    }
    let snapshot = state.preview_snapshot.current()
        .ok_or("Native typography is not ready. Try again after preview loads.")?;
    let (fence, clips) = {
        let store = state.store.lock();
        let fence = store.fence();
        if snapshot.project_epoch != fence.epoch || snapshot.revision != state.preview_snapshot.revision()
            || snapshot.project.fonts != store.project.fonts {
            return Err("Native typography is updating. Try again shortly.".into());
        }
        let mut clips = Vec::with_capacity(clip_ids.len());
        let mut seen = std::collections::HashSet::new();
        for id in &clip_ids {
            let clip = store.project.clips.get(id).ok_or("Caption no longer exists.")?;
            if !seen.insert(id) || clip.clip_type != ClipType::Caption
                || snapshot.project.clips.get(id) != Some(clip) {
                return Err("Captions changed. Try grouping again.".into());
            }
            clips.push(clip.clone());
        }
        (fence, clips)
    };
    let mut widths = Vec::new();
    for clip in &clips {
        let d = &clip.details;
        let size = d["fontSize"].as_f64().unwrap_or(16.0).clamp(1.0, 4096.0);
        let family = d["fontFamily"].as_str().unwrap_or("Arial");
        let weight = d["fontWeight"].as_u64()
            .or_else(|| d["fontWeight"].as_str().and_then(|s| s.parse().ok()))
            .unwrap_or(400).clamp(1, 1000) as u16;
        let style = d["fontStyle"].as_str().unwrap_or("normal");
        let spacing = d["letterSpacing"].as_f64().unwrap_or(0.0);
        let words = d["words"].as_array().ok_or("Caption has no word timing.")?;
        if widths.len().saturating_add(words.len()) > 100_000 {
            return Err("Caption grouping exceeds the word limit.".into());
        }
        for word in words {
            let text = word["word"].as_str().ok_or("Invalid caption word.")?;
            widths.push((snapshot.font_store.measure_styled(text, size, weight, style, family)
                + spacing * text.chars().count() as f64).max(0.0));
        }
    }
    let base = &clips[0].details;
    let size = base["fontSize"].as_f64().unwrap_or(16.0).clamp(1.0, 4096.0);
    let family = base["fontFamily"].as_str().unwrap_or("Arial");
    let style = base["fontStyle"].as_str().unwrap_or("normal");
    let space = snapshot.font_store.measure_styled(" ", size, 400, style, family);
    let width = base["width"].as_f64().or_else(|| base["width"].as_str()
        .and_then(|s| s.trim_end_matches("px").parse().ok())).unwrap_or(0.0);
    let max_width = if width.is_finite() && width > 80.0 { width - 80.0 } else { 720.0 };
    Ok(serde_json::json!({"fence": fence, "command": {"type": "REGROUP_CAPTIONS", "payload": {
        "clipIds": clip_ids, "mode": "linesPerCaption", "linesPerCaption": lines_per_caption,
        "wordWidths": widths, "spaceWidth": space, "maxWidth": max_width
    }}}))
}
