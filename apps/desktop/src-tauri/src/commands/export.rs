//! Domain module: export.rs

use crate::*;

/// Resolves the ONLY location an export worker may write to.
///
/// The caller's path is deliberately ignored: the final destination is chosen
/// by the user in `octavius_export_save`'s native dialog and copied afterwards.
/// Keeping this as a pure function makes the "renderer cannot choose a write
/// location" invariant testable without starting a render.
pub(crate) fn export_work_output(caller_output_path: &str, job_id: &str) -> std::path::PathBuf {
    let ext = std::path::Path::new(caller_output_path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4");
    let container = ner_runtime::native_config::ContainerKind::from_str_lossy(ext);
    ner_runtime::NativeDirs::standard().output_for_container(job_id, container)
}

/// Derive the worker's path from the validated container and its own job id.
fn export_work_output_for_container(
    container: ner_protocol::messages::Container,
    job_id: &str,
) -> std::path::PathBuf {
    let root = ner_runtime::NativeDirs::standard().work_root;
    let extension = ner_muxer::profiles::container_traits(container).extension;
    if container.is_sequence() {
        root.join(format!("{job_id}-sequence")).join(format!("frame-%06d.{extension}"))
    } else {
        root.join(format!("{job_id}.{extension}"))
    }
}

/// Resolve a finished export artifact from a job id. The renderer supplies an
/// identifier, never a path; Rust derives the artifact location from its own
/// work root. `ExportJob.output` is deliberately not trusted here.
pub(crate) fn export_artifact_for_job(
    state: &AppState,
    job_id: &str,
) -> Result<std::path::PathBuf, String> {
    let queue = state.export.lock();
    let job = queue.manager
        .get(job_id)
        .cloned()
        .ok_or_else(|| format!("unknown export job: {job_id}"))?;
    if job.status != octavius_app::export_manager::ExportStatus::Done {
        return Err(format!(
            "export job {job_id} is not complete (status: {:?})",
            job.status
        ));
    }
    queue.artifacts.get(job_id).cloned()
        .ok_or_else(|| format!("completed export has no owned artifact: {job_id}"))
}

/// Promote a staged artifact to a user-chosen destination.
///
/// Staging lives in `%TEMP%` and the destination can be on any filesystem, so
/// a direct copy is not atomic. Copy into a sibling temp in the destination's
/// own directory, then rename within that directory — atomic on the same
/// filesystem. Any failure removes the sibling temp and leaves the previous
/// destination file intact.
pub(crate) fn promote_export_file(
    source: &std::path::Path,
    destination: &std::path::Path,
) -> Result<(), String> {
    if !source.is_file() {
        return Err(format!("export artifact not found: {}", source.display()));
    }
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| "destination has no parent directory".to_string())?;
    if !parent.is_dir() {
        return Err(format!("destination parent is not a directory: {}", parent.display()));
    }
    let temp = octavius_format::temp_path(destination);
    std::fs::copy(source, &temp).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        format!("could not stage export to {}: {e}", temp.display())
    })?;
    std::fs::rename(&temp, destination).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        format!("could not promote export to {}: {e}", destination.display())
    })?;
    Ok(())
}

/// Copy a completed sequence into a sibling staging directory, then publish
/// the directory without replacing any existing destination.
fn promote_export_sequence(pattern: &std::path::Path, destination: &std::path::Path) -> Result<(), String> {
    let extension = pattern.extension().and_then(|e| e.to_str())
        .ok_or_else(|| "sequence has no extension".to_string())?;
    let files = ner_muxer::sequence_files(pattern, extension);
    if files.is_empty() {
        return Err(format!("export sequence not found: {}", pattern.display()));
    }
    let parent = destination.parent().filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| "destination has no parent directory".to_string())?;
    let stage = tempfile::Builder::new().prefix(".octavius-sequence-").tempdir_in(parent)
        .map_err(|e| format!("could not stage sequence: {e}"))?;
    for file in files {
        let name = file.file_name().ok_or_else(|| "sequence frame has no filename".to_string())?;
        let size = std::fs::metadata(&file).map_err(|e| e.to_string())?.len();
        if size == 0 {
            return Err(format!("empty sequence frame: {}", file.display()));
        }
        let copied = std::fs::copy(&file, stage.path().join(name))
            .map_err(|e| format!("could not copy {}: {e}", file.display()))?;
        if copied != size {
            return Err(format!("incomplete copy of {}", file.display()));
        }
    }
    ner_muxer::publish_sequence_directory(stage, destination)
        .map_err(|e| format!("could not publish sequence to {}: {e}", destination.display()))
}

#[cfg(test)]
mod path_tests {
    use super::*;

    #[test]
    fn renderer_paths_cannot_choose_the_export_write_location() {
        let expected = ner_runtime::NativeDirs::standard().output_for("job-1");
        for hostile in [
            "C:\\Windows\\System32\\evil.mp4",
            "\\\\server\\share\\evil.mp4",
            "..\\..\\evil.mp4",
            "",
        ] {
            let actual = export_work_output(hostile, "job-1");
            assert_eq!(actual, expected, "hostile path {hostile} changed the output");
            assert!(!actual.to_string_lossy().contains("evil"));
        }
    }

    #[test]
    fn job_id_is_the_only_input_that_selects_the_output_file() {
        let a = export_work_output("ignored", "job-a");
        let b = export_work_output("ignored", "job-b");
        assert_ne!(a, b);
        assert_eq!(a.file_name(), Some(std::ffi::OsStr::new("job-a.mp4")));
    }

    #[test]
    fn artifact_resolution_requires_a_completed_job_and_ignores_recorded_path() {
        let state = AppState::new();
        assert!(export_artifact_for_job(&state, "does-not-exist").is_err());
        let id = state.export.lock().manager.submit("test-job");
        let err = export_artifact_for_job(&state, &id).unwrap_err();
        assert!(err.contains("not complete"), "{err}");

        // Even after finish records a renderer-supplied path, resolution must
        // use the Rust-owned work root.
        state
            .export
            .lock()
            .manager
            .finish(&id, "C:\\evil\\renderer-chosen.mp4");
        assert!(export_artifact_for_job(&state, &id).is_err());
        state.export.lock().artifacts.insert(id.clone(), export_work_output("", &id));
        let artifact = export_artifact_for_job(&state, &id).expect("owned completed job");
        assert_eq!(artifact, export_work_output("", &id));
        assert!(!artifact.to_string_lossy().contains("evil"));
    }

    #[test]
    fn promotion_replaces_existing_destination_and_removes_sibling_temp() {
        let root = std::env::temp_dir().join(format!("octavius-export-promote-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("temp root");
        let source = root.join("staged.mp4");
        std::fs::write(&source, b"new-video").expect("staged artifact");
        let destination = root.join("final.mp4");
        std::fs::write(&destination, b"old-video").expect("existing destination");

        promote_export_file(&source, &destination).expect("promotion");
        assert_eq!(std::fs::read(&destination).expect("final file"), b"new-video");
        let leftovers: Vec<_> = std::fs::read_dir(&root)
            .expect("read dir")
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "no sibling temp may remain");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sequence_save_publishes_complete_folder_and_preserves_existing_destination() {
        let root = tempfile::tempdir().unwrap();
        let source = root.path().join("source");
        std::fs::create_dir(&source).unwrap();
        let pattern = source.join("frame-%06d.png");
        std::fs::write(source.join("frame-000000.png"), b"first").unwrap();
        std::fs::write(source.join("frame-000001.png"), b"second").unwrap();
        let destination = root.path().join("saved");
        promote_export_sequence(&pattern, &destination).unwrap();
        assert_eq!(std::fs::read(destination.join("frame-000001.png")).unwrap(), b"second");
        assert!(promote_export_sequence(&pattern, &destination).is_err());
        assert_eq!(std::fs::read(destination.join("frame-000000.png")).unwrap(), b"first");
    }

    #[test]
    fn failed_promotion_leaves_no_partial_destination_or_temp() {
        let root = std::env::temp_dir().join(format!("octavius-export-fail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("temp root");
        let source = root.join("staged.mp4");
        std::fs::write(&source, b"video").expect("staged artifact");
        let missing_parent = root.join("no-such-dir").join("final.mp4");
        assert!(promote_export_file(&source, &missing_parent).is_err());
        assert!(!missing_parent.exists(), "no partial destination");
        let leftovers: Vec<_> = std::fs::read_dir(&root)
            .expect("read dir")
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "failed promotion must clean up temp");
        let _ = std::fs::remove_dir_all(&root);
    }

    // ── EA-01: queued exports render the submitted snapshot ────────────────

    fn ea01_project() -> octavius_core::model::Project {
        use octavius_core::model::{create_empty_project, Clip, ClipType, TimeRange};
        let mut project = create_empty_project("ea01");
        project.ui.mark_in = Some(1000.0);
        project.ui.mark_out = Some(3000.0);
        let clip = Clip {
            id: "clip-a".into(),
            clip_type: ClipType::Video,
            track_id: "v1".into(),
            asset_id: None,
            name: "submitted".into(),
            display: TimeRange {
                from: 0.0,
                to: 10_000.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 10_000.0,
            },
            transform: Default::default(),
            details: serde_json::json!({}),
            applied_effects: vec![],
            effect_ids: vec![],
            keyframe_ids: vec![],
            metadata: None,
            link_group_id: None,
            is_rotoscope_subject: false,
            rotoscope_source_track_id: None,
            rotoscope_matte_set_id: Some("set-1".into()),
            rotoscope_matte_version: Some(2),
            rotoscope_matte_quality: None,
            label: None,
            is_merged: false,
            merged_clip_data: None,
            source_fps: None,
            source_duration: None,
            insertion_in: None,
            insertion_out: None,
        };
        project.clips.insert("clip-a".into(), clip);
        project
    }

    fn ea01_request(
        submitted_project: octavius_core::model::Project,
        range_in_ms: Option<f64>,
        range_out_ms: Option<f64>,
    ) -> ExportRequest {
        ExportRequest {
            output_path: "/tmp/out.mp4".to_string(),
            asset_dir: PathBuf::from("/tmp"),
            range_in_ms,
            range_out_ms,
            fps_num: 30,
            fps_den: 1,
            width: 0,
            height: 0,
            codec: VideoCodec::H264,
            container: Container::Mp4,
            audio_codec: AudioCodec::Aac,
            quality: Quality::High,
            rendering_profile: ner_protocol::rendering_profile::RenderingProfile::Rgba8Fast,
            _payload: crate::export_payload::ExportPayloadLease::new(&submitted_project),
            submitted_project,
            config: None,
        }
    }

    #[test]
    fn queued_export_uses_submitted_snapshot_after_live_edit_ea01() {
        let state = AppState::new();
        state.store.lock().project = ea01_project();
        let frozen = freeze_submission_project(&state, None);
        let job_id = {
            let mut q = state.export.lock();
            let id = q.manager.submit_range("out.mp4", None, None);
            q.requests.insert(id.clone(), ea01_request(frozen, None, None));
            id
        };
        // Edit the live project while the job waits in the queue: marks,
        // clip identity and matte revision all move.
        {
            let mut live = state.store.lock();
            live.project.ui.mark_in = Some(5000.0);
            live.project.ui.mark_out = Some(9000.0);
            let clip = live.project.clips.get_mut("clip-a").expect("seeded clip");
            clip.name = "edited-live".into();
            clip.rotoscope_matte_version = Some(9);
        }
        assert_eq!(
            state.store.lock().project.ui.mark_in,
            Some(5000.0),
            "sanity: the live edit really happened"
        );
        let submitted_id_ptr = state.export.lock().requests[&job_id].submitted_project.id.as_ptr();
        let (job, req) = {
            let mut q = state.export.lock();
            claim_next_export(&mut q).expect("queued job is claimed")
        };
        let claimed = &req.submitted_project;
        assert_eq!(claimed.id.as_ptr(), submitted_id_ptr, "claim moves the frozen project");
        assert!(!state.export.lock().requests.contains_key(&job_id));
        assert_eq!(job.id, job_id);
        // Contents, marks and matte revision are the submitted revision.
        assert_eq!(claimed.ui.mark_in, Some(1000.0));
        assert_eq!(claimed.ui.mark_out, Some(3000.0));
        let clip = claimed.clips.get("clip-a").expect("submitted clip");
        assert_eq!(clip.name, "submitted");
        assert_eq!(clip.rotoscope_matte_version, Some(2));
        let versions = crate::commands::mattes::collect_matte_versions(&claimed)
            .expect("submitted matte references");
        assert_eq!(versions.get("set-1"), Some(&2));
        // Range resolves from the submitted marks (1000–3000ms @30fps),
        // not the live-edited marks (5000–9000ms would give 150..270).
        let window =
            resolve_export_window(&claimed, job.range_in_ms, job.range_out_ms, 30, 1, 0.0);
        assert_eq!(window, (30, 90, 60));
    }

    #[test]
    fn queued_export_without_edits_renders_submission_revision_ea01() {
        let state = AppState::new();
        state.store.lock().project = ea01_project();
        let frozen = freeze_submission_project(&state, None);
        {
            let mut q = state.export.lock();
            let id = q.manager.submit_range("out.mp4", Some(0.0), Some(1000.0));
            q.requests
                .insert(id.clone(), ea01_request(frozen, Some(0.0), Some(1000.0)));
        }
        let (job, req) = {
            let mut q = state.export.lock();
            claim_next_export(&mut q).expect("queued job is claimed")
        };
        let claimed = &req.submitted_project;
        assert_eq!(claimed.clips.get("clip-a").expect("clip").name, "submitted");
        assert_eq!(claimed.ui.mark_in, Some(1000.0));
        // Explicit submitted range wins over marks: 0–1000ms @30fps.
        let window =
            resolve_export_window(&claimed, job.range_in_ms, job.range_out_ms, 30, 1, 0.0);
        assert_eq!(window, (0, 30, 30));
    }

    #[test]
    fn queued_export_keeps_its_project_after_switch() {
        let state = AppState::new();
        state.store.lock().project = ea01_project();
        let frozen = freeze_submission_project(&state, None);
        let submitted_id = frozen.id.clone();
        {
            let mut q = state.export.lock();
            let id = q.manager.submit("switch.mp4");
            q.requests.insert(id, ea01_request(frozen, None, None));
        }
        state.store.lock().project = octavius_core::model::create_empty_project("other");
        let (_, req) = claim_next_export(&mut state.export.lock()).expect("queued job");
        assert_eq!(req.submitted_project.id, submitted_id);
        assert!(req.submitted_project.clips.contains_key("clip-a"));
        assert!(!state.store.lock().project.clips.contains_key("clip-a"));
    }

    #[test]
    fn cancelling_queued_and_running_exports_retires_the_right_owner() {
        let mut queue = ExportQueue::default();
        let queued = queue.manager.submit("queued");
        queue.requests.insert(queued.clone(), ea01_request(ea01_project(), None, None));
        let (accepted, token, retired) = retire_cancelled_export(&mut queue, &queued);
        assert!(accepted && token.is_none() && retired.is_some());
        assert!(!queue.requests.contains_key(&queued));
        drop(retired);

        let running = queue.manager.submit("running");
        queue.requests.insert(running.clone(), ea01_request(ea01_project(), None, None));
        let (_, worker_request) = claim_next_export(&mut queue).expect("running request");
        let token = tokio_util::sync::CancellationToken::new();
        queue.cancel_tokens.insert(running.clone(), token.clone());
        let (accepted, signal, retired) = retire_cancelled_export(&mut queue, &running);
        assert!(accepted && retired.is_none());
        signal.expect("worker cancellation").cancel();
        assert!(token.is_cancelled());
        assert_eq!(worker_request.submitted_project.name, "ea01");
        drop(worker_request);
    }

    #[test]
    fn historical_override_is_frozen_as_the_submitted_snapshot_ea01() {
        let state = AppState::new();
        state.store.lock().project = ea01_project();
        let mut historical = ea01_project();
        historical
            .clips
            .get_mut("clip-a")
            .expect("clip")
            .rotoscope_matte_version = Some(7);
        let frozen = freeze_submission_project(&state, Some(historical));
        assert_eq!(
            frozen.clips.get("clip-a").expect("clip").rotoscope_matte_version,
            Some(7),
            "the override wins over the live project at submission"
        );
    }

    // ── EA-02: fractional rates resolve exact frame windows ────────────────

    #[test]
    fn export_window_preserves_fractional_rates_ea02() {
        let project = ea01_project();
        // 1001ms is exactly one second at */1001 rates: at 24000/1001 that
        // is frame 24 (integer 24fps would floor to 23 — the EA-02 defect).
        assert_eq!(
            resolve_export_window(&project, Some(1001.0), Some(2002.0), 24000, 1001, 0.0),
            (24, 48, 24)
        );
        assert_eq!(
            resolve_export_window(&project, Some(1001.0), Some(2002.0), 30000, 1001, 0.0),
            (30, 60, 30)
        );
        assert_eq!(
            resolve_export_window(&project, Some(1001.0), Some(2002.0), 60000, 1001, 0.0),
            (60, 120, 60)
        );
        // Integer rates unchanged: 1000ms @24/1 = frame 24 exactly.
        assert_eq!(
            resolve_export_window(&project, Some(1000.0), Some(2000.0), 24, 1, 0.0),
            (24, 48, 24)
        );
    }

    // ── Phase 4 D5: export window respects effective duration ──────────────
    //
    // Desktop checkpoint (2026-12-13): stored 10000ms, content ending at
    // 5000ms, workspace Duration 00:00:10.00 — yet the worker rendered
    // 150 frames (5s) because `resolve_export_window` clamped to the
    // scan-all natural end. The window bound is now the D5 effective
    // duration `max(stored, contentEnd)` (root-track scoped, ceiled),
    // with the pre-existing fallback only when both are absent/zero.

    fn d5w_track(id: &str) -> octavius_core::model::Track {
        octavius_core::model::Track {
            id: id.into(),
            track_type: octavius_core::model::TrackType::Video,
            group: octavius_core::model::TrackGroup::Video,
            name: id.into(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec![],
            paired_track_id: None,
            format: None,
            solo: false,
            applied_effects: vec![],
        }
    }

    fn d5w_clip(id: &str, track_id: &str, to: f64) -> octavius_core::model::Clip {
        octavius_core::model::Clip {
            id: id.into(),
            clip_type: octavius_core::model::ClipType::Video,
            track_id: track_id.into(),
            asset_id: None,
            name: id.into(),
            display: octavius_core::model::TimeRange { from: 0.0, to },
            trim: octavius_core::model::TimeRange { from: 0.0, to },
            transform: Default::default(),
            details: serde_json::json!({}),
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
        }
    }

    /// Project with root track `v1` (registered), stored duration as given,
    /// no marks unless the caller sets them.
    fn d5w_project(stored_ms: f64) -> octavius_core::model::Project {
        let mut project =
            octavius_core::model::create_empty_project("d5-window");
        project.tracks.clear();
        project.tracks.insert("v1".into(), d5w_track("v1"));
        let root_id = project.root_sequence_id.clone();
        let seq = project.sequences.get_mut(&root_id).expect("root sequence");
        seq.duration = stored_ms;
        seq.track_ids = vec!["v1".into()];
        project
    }

    #[test]
    fn export_window_empty_sequence_uses_stored_duration_d5() {
        // (1) Empty sequence, stored 10000ms: both the implicit window and
        // an explicit full range resolve to the stored length.
        let project = d5w_project(10_000.0);
        assert_eq!(
            resolve_export_window(&project, None, None, 30, 1, 0.0),
            (0, 300, 300)
        );
        assert_eq!(
            resolve_export_window(&project, Some(0.0), Some(10_000.0), 30, 1, 0.0),
            (0, 300, 300)
        );
    }

    #[test]
    fn export_window_clips_before_stored_extend_to_effective_d5() {
        // (2) Content ends at 5000ms, stored 10000ms (the desktop
        // checkpoint shape): the window covers the full effective length.
        let mut project = d5w_project(10_000.0);
        project.clips.insert("c1".into(), d5w_clip("c1", "v1", 5_000.0));
        assert_eq!(
            resolve_export_window(&project, None, None, 30, 1, 0.0),
            (0, 300, 300)
        );
    }

    #[test]
    fn export_window_content_beyond_stored_wins_d5() {
        // (3) Content extends beyond stored: effective = content end.
        let mut project = d5w_project(10_000.0);
        project.clips.insert("c1".into(), d5w_clip("c1", "v1", 12_000.0));
        assert_eq!(
            resolve_export_window(&project, None, None, 30, 1, 0.0),
            (0, 360, 360)
        );
    }

    #[test]
    fn export_window_explicit_range_clamps_to_effective_d5() {
        // (4) Explicit ranges keep priority inside the window and clamp
        // to the effective end beyond it.
        let mut project = d5w_project(10_000.0);
        project.clips.insert("c1".into(), d5w_clip("c1", "v1", 5_000.0));
        assert_eq!(
            resolve_export_window(&project, Some(0.0), Some(20_000.0), 30, 1, 0.0),
            (0, 300, 300)
        );
        assert_eq!(
            resolve_export_window(&project, Some(1_000.0), Some(3_000.0), 30, 1, 0.0),
            (30, 90, 60)
        );
    }

    #[test]
    fn export_window_marks_work_area_within_effective_d5() {
        // (5) Work-area marks win over the full effective window when no
        // explicit range is given, and clamp to it when they exceed it.
        let mut project = d5w_project(10_000.0);
        project.clips.insert("c1".into(), d5w_clip("c1", "v1", 5_000.0));
        project.ui.mark_in = Some(2_000.0);
        project.ui.mark_out = Some(4_000.0);
        assert_eq!(
            resolve_export_window(&project, None, None, 30, 1, 0.0),
            (60, 120, 60)
        );
        project.ui.mark_out = Some(99_999.0);
        assert_eq!(
            resolve_export_window(&project, None, None, 30, 1, 0.0),
            (60, 300, 240)
        );
    }

    #[test]
    fn export_window_normal_case_unchanged_d5() {
        // (6) Stored == content end: the pre-D5 result is preserved.
        let mut project = d5w_project(5_000.0);
        project.clips.insert("c1".into(), d5w_clip("c1", "v1", 5_000.0));
        assert_eq!(
            resolve_export_window(&project, None, None, 30, 1, 0.0),
            (0, 150, 150)
        );
    }

    #[test]
    fn export_window_ceils_content_end_and_scopes_to_root_tracks_d5() {
        // Content end is ceiled (5000.5 -> 5001ms -> frame 151 @30fps) and
        // clips on non-root-sequence tracks do not extend the window.
        let mut project = d5w_project(2_000.0);
        project.clips.insert("c1".into(), d5w_clip("c1", "v1", 5_000.5));
        assert_eq!(
            resolve_export_window(&project, None, None, 30, 1, 0.0),
            (0, 151, 151)
        );
        let mut stray_project = d5w_project(2_000.0);
        stray_project
            .tracks
            .insert("vx".into(), d5w_track("vx"));
        stray_project
            .clips
            .insert("c1".into(), d5w_clip("c1", "v1", 3_000.0));
        stray_project
            .clips
            .insert("x1".into(), d5w_clip("x1", "vx", 9_000.0));
        assert_eq!(
            resolve_export_window(&stray_project, None, None, 30, 1, 0.0),
            (0, 90, 90)
        );
    }
}

// ---------------------------------------------------------------------------
// Direct native export ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â Phase 12, with the Phase 13 JobManager queue.
//
// Renders the project straight from the engine (`Project ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ render_monitor ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢
// ner-encoder ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ ner-muxer`) into an MP4, bypassing the web export path
// entirely. Export is long-running, so it runs on a background worker and
// reports `octavius://export-progress` / `octavius://export-done`; the UI never
// blocks.
//
// The queue itself is NOT new: `octavius_app::export_manager` already owns the
// `ExportJob`/`ExportStatus` wire shape the render-queue panel renders
// (cycle-21 N13). Phase 13 only adds the queue *behaviour* there
// (submit/start/progress/cancel/finish), so the shell holds the engine's
// `ExportManager` rather than inventing a second job type.
// ---------------------------------------------------------------------------

/// Shell-side execution parameters for one queued job. `ExportJob` stays the
/// UI's row shape (name/status/progress/range); how and where to render is not
/// the panel's business, so it lives here, keyed by job id.
#[derive(Debug)]
pub struct ExportRequest {
    pub output_path: String,
    pub asset_dir: PathBuf,
    /// Explicit work-area range; `None` means use the project's in/out marks.
    pub range_in_ms: Option<f64>,
    pub range_out_ms: Option<f64>,
    /// Exact rational frame rate (EA-02), canonicalized at submission.
    pub fps_num: u32,
    pub fps_den: u32,
    pub width: u32,
    pub height: u32,
    /// The output format the user asked for. Resolved at the command boundary
    /// and validated there, so by the time a request is queued the pairing is
    /// known legal and the worker cannot fail on it.
    pub codec: ner_protocol::messages::VideoCodec,
    pub container: ner_protocol::messages::Container,
    pub audio_codec: ner_protocol::messages::AudioCodec,
    pub quality: ner_protocol::messages::Quality,
    /// Authoritative working precision for this queued export. The canonical
    /// config supplies it when present; legacy callers keep RGBA8 fast.
    pub rendering_profile: ner_protocol::rendering_profile::RenderingProfile,
    /// Immutable project snapshot captured at submission (EA-01). The worker
    /// renders exactly this revision — project contents, export range, marks
    /// and matte references all derive from it — and must never substitute
    /// the live project when the queued job is claimed later.
    pub submitted_project: octavius_core::model::Project,
    pub(crate) _payload: crate::export_payload::ExportPayloadLease,
    /// The canonical config from the export workspace. When present it is
    /// authoritative; the flat fields above remain for legacy callers.
    pub config: Option<ner_protocol::export_config::ExportConfiguration>,
}

/// The export queue: engine-owned job state + shell-owned render params, under
/// one lock so they can never drift apart.
#[derive(Debug, Default)]
pub struct ExportQueue {
    pub manager: ExportManager,
    pub requests: HashMap<String, ExportRequest>,
    /// Paths derived by the worker from validated settings, never from the renderer.
    pub artifacts: HashMap<String, PathBuf>,
    /// Live pipeline cancellation tokens, so cancel works even when the job is
    /// stuck between progress callbacks (e.g. in the audio mix).
    pub cancel_tokens: HashMap<String, tokio_util::sync::CancellationToken>,
}

/// Freeze the project revision a queued export will render (EA-01).
///
/// An explicit override (historical-version export) is used as-is; otherwise
/// the live store project is cloned HERE, at submission. The worker must
/// never re-read the live project at claim time: edits made while a job
/// waits in the queue would otherwise silently change the rendered content
/// away from the range/mattes calculated at submission.
pub(crate) fn freeze_submission_project(
    state: &AppState,
    project_override: Option<octavius_core::model::Project>,
) -> octavius_core::model::Project {
    match project_override {
        Some(project) => project,
        None => state.store.lock().project.clone(),
    }
}

/// Resolve the export frame window from ONE project revision (EA-01).
///
/// Explicit caller range wins over the project's marks; both are clamped to
/// the project's effective duration (Phase 4 D5: `max(stored, contentEnd)`,
/// root-track scoped and ceiled — the stored tail after the last clip is
/// part of the exported timeline, and content beyond the stored value
/// extends it). The caller-supplied fallback applies only when neither a
/// stored duration nor any root-track content exists. Callers pass the
/// submitted snapshot, so range, contents and matte timing all describe
/// the same revision.
pub(crate) fn resolve_export_window(
    project: &octavius_core::model::Project,
    range_in_ms: Option<f64>,
    range_out_ms: Option<f64>,
    fps_num: u32,
    fps_den: u32,
    fallback_duration_ms: f64,
) -> (u32, u32, u32) {
    // EA-02: exact rational rate. Frame indices come from integer
    // microsecond math — (us * num) / (1_000_000 * den) — never a rounded fps.
    // (PRG-02: the divisor was 1000× too small — µs→frames needs 1e6 —
    // returning millisecond-scale values as frame indices; first execution
    // of the EA-01/EA-02 window tests caught it.)
    let (fps_num, fps_den) =
        ner_protocol::messages::canonical_frame_rate(fps_num.max(1), fps_den.max(1));
    let num = i128::from(fps_num);
    let den = i128::from(fps_den);
    let content_end_ms = octavius_core::selectors::content_end_ms(project);
    let stored_ms = project
        .sequences
        .get(&project.root_sequence_id)
        .map(|s| s.duration)
        .filter(|d| d.is_finite() && *d > 0.0)
        .unwrap_or(0.0);
    let effective_ms = stored_ms.max(content_end_ms);
    let window_end_ms = if effective_ms > 0.0 {
        effective_ms
    } else {
        fallback_duration_ms
    };
    let start_ms = range_in_ms.or(project.ui.mark_in).unwrap_or(0.0);
    let end_ms = range_out_ms.or(project.ui.mark_out).unwrap_or(window_end_ms);
    let start_ms = start_ms.max(0.0).min(window_end_ms);
    let end_ms = end_ms.max(start_ms).min(window_end_ms);
    let start_us = (start_ms.max(0.0) * 1000.0).round() as i128;
    let end_us = (end_ms.max(0.0) * 1000.0).round() as i128;
    let frame_floor = |us: i128| -> i128 { (us * num) / (1_000_000 * den) };
    let frame_ceil = |us: i128| -> i128 {
        let d = 1_000_000 * den;
        let n = us * num;
        if n <= 0 { 0 } else { (n + d - 1) / d }
    };
    let start_frame = frame_floor(start_us).clamp(0, i128::from(u32::MAX)) as u32;
    let end_frame = (frame_ceil(end_us).clamp(0, i128::from(u32::MAX)) as u32).max(start_frame);
    let total = end_frame.saturating_sub(start_frame).max(1);
    (start_frame, end_frame, total)
}

/// Claim the next queued job together with its submitted snapshot (EA-01).
///
/// The returned project is the frozen submission revision — there is
/// deliberately no live-store fallback here.
pub(crate) fn claim_next_export(
    q: &mut ExportQueue,
) -> Option<(
    octavius_app::export_manager::ExportJob,
    ExportRequest,
)> {
    let id = q.manager.start_next()?;
    let job = q.manager.get(&id).cloned()?;
    // Transfer the frozen project to the worker. Cloning the request and then
    // the project retained three independent copies throughout execution.
    let mut req = q.requests.remove(&id)?;
    req._payload.claim();
    Some((job, req))
}

/// Emitted on `octavius://export-progress` as frames are encoded.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportProgress {
    pub job_id: String,
    pub name: String,
    pub progress_0_1: f64,
    /// Pipeline stage (`preflighting`, `preparing`, `decoding`, `rendering`,
    /// `readback`, `encoding`, `muxing`, `finalizing`). Added for the Tauri
    /// IPC adapter so the UI can map stages without a WS `JobState` enum.
    #[serde(default)]
    pub stage: String,
    /// Frames completed (manager units). Lets the IPC adapter report the
    /// same frame counts the WS `ExportProgress` carried.
    #[serde(default)]
    pub done_frames: u32,
    /// Total frames for this job.
    #[serde(default)]
    pub total_frames: u32,
    /// Stage detail from the pipeline, or a watchdog heartbeat while a long
    /// non-frame stage (probe / audio mix / validation) is running.
    #[serde(default)]
    pub message: String,
}

/// Emitted on `octavius://export-done` when a job finishes, fails, or is
/// cancelled.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportDone {
    pub job_id: String,
    pub name: String,
    pub ok: bool,
    pub cancelled: bool,
    pub output: String,
    pub error: Option<String>,
}

/// Snake-case stage names for `ExportProgress.stage`, matching the WS
/// `JobState` vocabulary the UI mapper already understands.
fn stage_name(stage: ner_runtime::Stage) -> &'static str {
    match stage {
        ner_runtime::Stage::Queued => "queued",
        ner_runtime::Stage::Preflighting => "preflighting",
        ner_runtime::Stage::Preparing => "preparing",
        ner_runtime::Stage::Decoding => "decoding",
        ner_runtime::Stage::Rendering => "rendering",
        ner_runtime::Stage::Readback => "readback",
        ner_runtime::Stage::Encoding => "encoding",
        ner_runtime::Stage::Muxing => "muxing",
        ner_runtime::Stage::Finalizing => "finalizing",
    }
}

/// Bridge between `ner_runtime`'s transport-independent event sink and the
/// shell's queue + IPC events.
///
/// Terminal settlement stays in the worker below (single owner of
/// exactly-once `export-done`); `on_outcome` is intentionally a no-op so the
/// done event can never double-emit.
struct WorkerSink {
    app: tauri::AppHandle,
    job_id: String,
    job_name: String,
    cancel: tokio_util::sync::CancellationToken,
    watchdog: super::export_watchdog::ExportWatchdog,
}

impl ner_runtime::EventSink for WorkerSink {
    fn on_progress(&self, p: ner_runtime::Progress) {
        // A progress event is the liveness signal for the watchdog. Stages
        // without frame progress (provider probing, audio mix, validation)
        // get heartbeats from the watchdog, so silence means a real stall.
        self.watchdog
            .note_progress(p.frame_index, p.total_frames);
        // Relay shell cancel ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ pipeline token (checked at frame boundaries).
        // `false` from the old bool-callback is now this token.
        let cancelled = {
            let st = self.app.state::<AppState>();
            let q = st.export.lock();
            let c = q.manager.is_cancel_requested(&self.job_id);
            drop(q);
            c
        };
        if cancelled {
            self.cancel.cancel();
        }
        let progress = {
            let st = self.app.state::<AppState>();
            let mut q = st.export.lock();
            q.manager.set_progress(
                &self.job_id,
                p.frame_index.min(u32::MAX as u64) as u32,
                p.total_frames.max(1).min(u32::MAX as u64) as u32,
            );
            q.manager
                .get(&self.job_id)
                .map(|j| j.progress_0_1)
                .unwrap_or(0.0)
        };
        let _ = self.app.emit(
            "octavius://export-progress",
            ExportProgress {
                job_id: self.job_id.clone(),
                name: self.job_name.clone(),
                progress_0_1: progress,
                stage: stage_name(p.stage).to_string(),
                done_frames: p.frame_index.min(u32::MAX as u64) as u32,
                total_frames: p.total_frames.min(u32::MAX as u64) as u32,
                message: p.message,
            },
        );
    }

    fn on_log(&self, record: ner_runtime::LogRecord) {
        // Engine diagnostics stay in the Rust log stream; surface warnings+.
        if matches!(
            record.level,
            ner_runtime::Level::Warning | ner_runtime::Level::Error
        ) {
            eprintln!(
                "[export:{}:{}] {}",
                self.job_id, record.stage, record.message
            );
        }
    }

    fn on_outcome(&self, _outcome: ner_runtime::Outcome) {}
}

/// Queue a native export. Returns the job id immediately; progress arrives on
/// `octavius://export-progress` and the outcome on `octavius://export-done`.
/// Unlike Phase 12 this never rejects a second export ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â it queues it behind the
/// running one. `width`/`height` of 0 use the project canvas; `asset_dir` is
/// where the audio mixer resolves clip `src` (empty = cwd).
#[tauri::command]
pub(crate) fn octavius_export_start(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    output_path: String,
    asset_dir: String,
    fps: u32,
    // Exact rational rate (EA-02). Absent on legacy clients → derived from
    // `fps`/`config`/the frozen project sequence timebase.
    fps_num: Option<u32>,
    fps_den: Option<u32>,
    width: u32,
    height: u32,
    container: Option<String>,
    codec: Option<String>,
    audio_codec: Option<String>,
    quality: Option<String>,
    range_in_ms: Option<f64>,
    range_out_ms: Option<f64>,
    config: Option<ner_protocol::export_config::ExportConfiguration>,
    mds_trace_id: Option<u64>,
    mds_parent_span_id: Option<u64>,
) -> Result<String, String> {
    if state.shutdown_coordinator.is_shutting_down() {
        return Err("Application is shutting down".into());
    }
    let mut mds_span = crate::mds::begin_span(
        octavius_mds::schema::EventKind::Command,
        octavius_mds::schema::Subsystem::ExRuntime,
        "export_start",
        mds_trace_id,
        mds_parent_span_id,
    );
    let result = queue_native_export(
        app,
        state,
        output_path,
        asset_dir,
        fps,
        fps_num,
        fps_den,
        width,
        height,
        container,
        codec,
        audio_codec,
        quality,
        None,
        range_in_ms,
        range_out_ms,
        config,
    );
    if let Some(span) = mds_span.take() {
        match &result {
            Ok(job_id) => span
                .with_ids("export_start", format!("job:{job_id}"))
                .finish_ok(),
            Err(err) => span.finish_error(octavius_mds::schema::ErrorClass::Export, err),
        }
    }
    result
}

pub(crate) fn queue_native_export(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    output_path: String,
    asset_dir: String,
    fps: u32,
    fps_num: Option<u32>,
    fps_den: Option<u32>,
    width: u32,
    height: u32,
    container: Option<String>,
    codec: Option<String>,
    audio_codec: Option<String>,
    quality: Option<String>,
    project_override: Option<octavius_core::model::Project>,
    range_in_ms: Option<f64>,
    range_out_ms: Option<f64>,
    config: Option<ner_protocol::export_config::ExportConfiguration>,
) -> Result<String, String> {
    // The export target. Empty, absent or unrecognised means "what we have
    // always done": H.264 in MP4 with AAC. That keeps every existing client,
    // script and test on its current behaviour, and means a newer UI talking to
    // an older shell cannot accidentally change the output format.
    //
    // The names are the serde forms of the wire enums (`snake_case` for
    // `VideoCodec`/`AudioCodec`, `lowercase` for `Container`), so the UI and the
    // Rust rulebook cannot drift apart by spelling.
    let parse_container = |raw: &Option<String>| match raw.as_deref() {
        None | Some("") => Ok(Container::Mp4),
        Some("mp4") => Ok(Container::Mp4),
        Some("mov") => Ok(Container::Mov),
        Some("mxf") => Ok(Container::Mxf),
        Some("mkv") => Ok(Container::Mkv),
        Some("avi") => Ok(Container::Avi),
        Some("webm") => Ok(Container::Webm),
        Some("flv") => Ok(Container::Flv),
        Some("mpegts") => Ok(Container::MpegTs),
        Some("ogg") => Ok(Container::Ogg),
        Some("mpeg2") => Ok(Container::Mpeg2),
        Some("pngsequence") => Ok(Container::PngSequence),
        Some("exrsequence") => Ok(Container::ExrSequence),
        Some("dpxsequence") => Ok(Container::DpxSequence),
        Some("jpegsequence") => Ok(Container::JpegSequence),
        Some("targasequence") => Ok(Container::TargaSequence),
        // An unrecognised name is a client bug, not a format request. Refusing
        // is better than silently exporting MP4 while the user asked for
        // something else and did not notice.
        Some(other) => return Err(format!("unknown export container '{other}'")),
    };
    let parse_codec = |raw: &Option<String>| match raw.as_deref() {
        None | Some("") => Ok(VideoCodec::H264),
        Some("h264") => Ok(VideoCodec::H264),
        Some("h265") => Ok(VideoCodec::H265),
        Some("av1") => Ok(VideoCodec::Av1),
        Some("vp9") => Ok(VideoCodec::Vp9),
        Some("vp8") => Ok(VideoCodec::Vp8),
        Some("prores422") => Ok(VideoCodec::Prores422),
        Some("prores422_lt") => Ok(VideoCodec::Prores422Lt),
        Some("prores422_hq") => Ok(VideoCodec::Prores422Hq),
        Some("prores4444") => Ok(VideoCodec::Prores4444),
        Some("prores4444_xq") => Ok(VideoCodec::Prores4444Xq),
        Some("prores_raw") => Ok(VideoCodec::ProresRaw),
        Some("dnxhd") => Ok(VideoCodec::DnxHd),
        Some("dnxhr") => Ok(VideoCodec::DnxHr),
        Some("dnxhr_lb") => Ok(VideoCodec::DnxHrLb),
        Some("mpeg2") => Ok(VideoCodec::Mpeg2),
        Some("mpeg4") => Ok(VideoCodec::Mpeg4),
        Some("jpeg2000") => Ok(VideoCodec::Jpeg2000),
        Some("cineform") => Ok(VideoCodec::Cineform),
        Some("huffyuv") => Ok(VideoCodec::Huffyuv),
        Some("utvideo") => Ok(VideoCodec::Utvideo),
        Some("uncompressed") => Ok(VideoCodec::Uncompressed),
        Some("png") => Ok(VideoCodec::Png),
        Some("exr") => Ok(VideoCodec::Exr),
        Some("dpx") => Ok(VideoCodec::Dpx),
        Some("jpeg") => Ok(VideoCodec::Jpeg),
        Some("targa") => Ok(VideoCodec::Targa),
        Some(other) => return Err(format!("unknown export codec '{other}'")),
    };
    let parse_audio = |raw: &Option<String>| match raw.as_deref() {
        // `None` means "whatever the container wants", which is resolved in the
        // profile. Distinct from an explicit "no audio".
        None | Some("") => Ok(AudioCodec::Unknown),
        Some("none") => Ok(AudioCodec::None),
        Some("aac") => Ok(AudioCodec::Aac),
        Some("mp3") => Ok(AudioCodec::Mp3),
        Some("pcm") => Ok(AudioCodec::Pcm),
        Some("flac") => Ok(AudioCodec::Flac),
        Some("opus") => Ok(AudioCodec::Opus),
        Some("vorbis") => Ok(AudioCodec::Vorbis),
        Some("ac3") => Ok(AudioCodec::Ac3),
        Some("eac3") => Ok(AudioCodec::Eac3),
        Some("alac") => Ok(AudioCodec::Alac),
        Some(other) => return Err(format!("unknown export audio codec '{other}'")),
    };
    let parse_quality = |raw: &Option<String>| match raw.as_deref() {
        None | Some("") | Some("high") => Ok(Quality::High),
        Some("low") => Ok(Quality::Low),
        Some("medium") => Ok(Quality::Medium),
        Some("ultra") => Ok(Quality::Ultra),
        Some(other) => return Err(format!("unknown export quality '{other}'")),
    };

    let mut chosen_container = parse_container(&container)?;
    let mut chosen_codec = parse_codec(&codec)?;
    let mut chosen_audio = parse_audio(&audio_codec)?;
    let mut chosen_quality = parse_quality(&quality)?;
    // Legacy callers with no canonical config keep the default fast profile.
    let mut chosen_rendering_profile =
        ner_protocol::rendering_profile::RenderingProfile::Rgba8Fast;
    // EA-02: exact rational rate resolution. Precedence: explicit
    // fps_num/fps_den > canonical config > legacy integer fps (the frozen
    // project's own sequence timebase is applied for historical overrides
    // after freezing, below). Never a rounded float.
    let explicit_rate = match (fps_num, fps_den) {
        (Some(n), Some(d)) if n > 0 && d > 0 => {
            Some(ner_protocol::messages::canonical_frame_rate(n, d))
        }
        _ => None,
    };
    let mut effective_rate = explicit_rate.unwrap_or((fps.max(1), 1));
    let mut effective_width = width;
    let mut effective_height = height;

    // The canonical config, when supplied, is authoritative. Its flat mirror
    // above is rewritten so every downstream consumer agrees with the workspace.
    if let Some(c) = &config {
        c.validate().map_err(|e| e.to_string())?;
        chosen_container = c.container;
        chosen_codec = c.video.codec;
        chosen_audio = if c.audio.enabled {
            c.audio.codec
        } else {
            ner_protocol::messages::AudioCodec::None
        };
        chosen_quality = c.to_settings().quality;
        chosen_rendering_profile = c.rendering_profile;
        if explicit_rate.is_none() {
            effective_rate = ner_protocol::messages::rational_from_f64(c.video.frame_rate);
        }
        effective_width = c.video.width;
        effective_height = c.video.height;
    }

    // Honour the configured output destination; an empty one keeps Rust's
    // owned working directory and the UI's save-dialog flow.
    let output_path = if output_path.is_empty() {
        if let Some(c) = &config {
            if c.output.directory.is_empty() {
                output_path
            } else {
                let ext = ner_muxer::MuxProfile::new(
                    chosen_container,
                    chosen_codec,
                    chosen_audio,
                    chosen_quality,
                    ner_protocol::messages::ColorRange::Full,
                )
                .map(|p| p.extension().to_string())
                .unwrap_or_else(|_| "mp4".to_string());
                let stem = if c.output.filename.is_empty() {
                    "export".to_string()
                } else {
                    c.output.filename.clone()
                };
                let file = if stem.contains('.') {
                    stem
                } else {
                    format!("{stem}.{ext}")
                };
                Path::new(&c.output.directory)
                    .join(file)
                    .to_string_lossy()
                    .into_owned()
            }
        } else {
            output_path
        }
    } else {
        output_path
    };

    // Validate the pairing HERE, at the command boundary, so an impossible
    // request is refused before a single frame renders rather than after a
    // ten-minute export fails in ffmpeg.
    ner_muxer::MuxProfile::new(
        chosen_container,
        chosen_codec,
        chosen_audio,
        chosen_quality,
        ner_protocol::messages::ColorRange::Full,
    )
    .map_err(|e| e.to_string())?;

    let name = Path::new(&output_path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "export.mp4".to_string());

    // EA-01: freeze the project revision NOW, at submission. Everything the
    // queued job renders (contents, marks/range derivation, matte references)
    // comes from this snapshot, never from the live store at claim time.
    let had_override = project_override.is_some();
    let submitted_project = freeze_submission_project(&state, project_override);

    // EA-02: a historical export carries no explicit rate and no config; its
    // exact rate is the frozen snapshot's own sequence timebase.
    if had_override && explicit_rate.is_none() && config.is_none() {
        if let Some(seq) = submitted_project
            .sequences
            .get(&submitted_project.root_sequence_id)
        {
            if let Ok(rate) = seq.timebase() {
                if rate.num > 0 && rate.den > 0 {
                    effective_rate = ner_protocol::messages::canonical_frame_rate(
                        rate.num as u32,
                        rate.den as u32,
                    );
                }
            }
        }
    }
    let (effective_fps_num, effective_fps_den) = effective_rate;

    let request = ExportRequest {
        output_path: output_path.clone(),
        asset_dir: if asset_dir.is_empty() {
            std::env::current_dir().unwrap_or_default()
        } else {
            PathBuf::from(&asset_dir)
        },
        range_in_ms,
        range_out_ms,
        fps_num: effective_fps_num,
        fps_den: effective_fps_den,
        width: effective_width,
        height: effective_height,
        codec: chosen_codec,
        container: chosen_container,
        audio_codec: chosen_audio,
        quality: chosen_quality,
        rendering_profile: chosen_rendering_profile,
        _payload: crate::export_payload::ExportPayloadLease::new(&submitted_project),
        submitted_project,
        config,
    };

    // Submit under one lock, and learn whether a worker is already draining.
    let job_id = {
        let mut q = state.export.lock();
        if state.shutdown_coordinator.is_shutting_down() {
            return Err("Application is shutting down".into());
        }
        let id = q.manager.submit_range(&name, range_in_ms, range_out_ms);
        q.manager.set_output(&id, &output_path);
        q.requests.insert(id.clone(), request);
        id
    };
    let needs_worker = !state.export.lock().manager.has_running();

    // One worker at a time drains the FIFO (ExportManager::start_next is
    // single-flight, so even a stray second worker can't run two renders).
    if needs_worker {
        spawn_export_worker(app);
    }
    Ok(job_id)
}

/// Drain the export queue. Claims jobs one at a time; exits when the queue is
/// empty, so a worker thread is only alive while there is work to do.
fn spawn_export_worker(app: tauri::AppHandle) {
    std::thread::spawn(move || loop {
        // Claim the next job and take its render params under one lock.
        // EA-01: the claimed project is the immutable submission snapshot;
        // the live store is never consulted here, so edits made while the
        // job waited cannot change what it renders.
        let cancel = tokio_util::sync::CancellationToken::new();
        let next = {
            let st = app.state::<AppState>();
            let mut q = st.export.lock();
            let next = if st.shutdown_coordinator.is_shutting_down() {
                None
            } else {
                claim_next_export(&mut q)
            };
            if let Some((job, _)) = &next {
                if q.manager.is_cancel_requested(&job.id) { cancel.cancel(); }
                q.cancel_tokens.insert(job.id.clone(), cancel.clone());
            }
            next
        };
        let Some((job, req)) = next else {
            break;
        };
        let project = &req.submitted_project;

        let job_id = job.id.clone();
        let job_name = job.name.clone();
        // MDS: span + runtime-work lease covering the whole export job (keeps
        // the runtime marked Busy while encoding/muxing runs).
        let mds_export_span = crate::mds::begin_span(
            octavius_mds::schema::EventKind::Span,
            octavius_mds::schema::Subsystem::ExRuntime,
            "export_job",
            None,
            None,
        )
        .map(|s| s.with_ids(format!("job:{job_id}"), String::new()));
        let mds_export_lease = if crate::mds::fast_active() {
            Some(crate::mds::begin_work(
                octavius_mds::activity::RuntimeWorkKind::Export,
            ))
        } else {
            None
        };
        // The renderer never chooses where bytes are written. Every job renders
        // to the Rust-owned work root (`%TEMP%/native-export/{job_id}.mp4`);
        // `octavius_export_save` then copies it to a user-chosen destination
        // through the native save dialog. A renderer-supplied path can only
        // influence the suggested file name, never the write location.
        let output = export_work_output_for_container(req.container, &job_id)
            .to_string_lossy()
            .into_owned();

        let watchdog = super::export_watchdog::ExportWatchdog::new();
        let summary = (|| -> std::result::Result<_, ner_runtime::ExportError> {
            let estimate = (16_u64 * 1024 * 1024)
                .saturating_add((project.clips.len() as u64).saturating_mul(8192))
                .min(96 * 1024 * 1024);
            let admission_start = std::time::Instant::now();
            // Own the estimated admission through rendering, encoding and
            // promotion. The worker's scope releases it on every exit.
            let _reservation = loop {
                if cancel.is_cancelled() {
                    return Err(ner_runtime::ExportError::Cancelled);
                }
                if let Some(reservation) = ner_protocol::resource_pressure::reserve_background_for(ner_protocol::resource_pressure::WorkKind::Export, estimate) {
                    break reservation;
                }
                if admission_start.elapsed() >= std::time::Duration::from_secs(30) {
                    return Err(ner_runtime::ExportError::PreflightBlocked(
                        "Background capacity is unavailable. Retry when memory is available.".into(),
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(250));
            };

            // Canonical pipeline inputs. `state` is the render source of truth
            // (full transitions via the scene bridge ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â the audio-snapshot writer
            // drops them); the audio snapshot feeds the mixer + preflight audit.
            // fps/dims are unified here so `snapshot.total_frames` matches the
            // rendered frame count.
            // EA-02: exact rational rate frozen at submission.
            let (fps_num, fps_den) = ner_protocol::messages::canonical_frame_rate(
                req.fps_num.max(1),
                req.fps_den.max(1),
            );
            let fps_f64 = f64::from(fps_num) / f64::from(fps_den);
            let mut state = octavius_playback::scene::project_to_state(project);
            let mut snapshot = octavius_playback::audio_export::project_to_audio_snapshot(project);
            let width = if req.width > 0 {
                req.width
            } else {
                state.width
            };
            let height = if req.height > 0 {
                req.height
            } else {
                state.height
            };
            // G-A: honor mark-in/mark-out exactly like the WS snapshot builder
            // (editor-ui snapshot.ts:64-68): the window defaults to
            // [0, effective duration] (Phase 4 D5) and the frame range is
            // derived from the unified fps. The runtime loop offsets evaluation
            // time by `start_frame` and the audio mix is sliced to the same
            // window, so the exported duration is the marked range, not the
            // full project.
            // EA-01: the window resolves from the submitted snapshot above
            // (explicit range, else that snapshot's marks, clamped to its
            // effective duration) — never from live project state.
            let (start_frame, end_frame, total) = resolve_export_window(
                project,
                job.range_in_ms,
                job.range_out_ms,
                fps_num,
                fps_den,
                state.duration_ms,
            );
            // Derived exact-ratio float for the snapshot/evaluator surfaces; the
            // authoritative rate remains (fps_num, fps_den) in settings (EA-02).
            snapshot.fps = fps_f64;
            snapshot.start_frame = start_frame;
            snapshot.end_frame = end_frame;
            snapshot.total_frames = total;
            snapshot.width = width;
            snapshot.height = height;
            state.fps = fps_f64;
            let settings = ner_protocol::messages::ExportSettings {
                width,
                height,
                // Legacy rounded integer for older consumers; pair is authoritative.
                fps: fps_f64.round().max(1.0) as u32,
                fps_num,
                fps_den,
                // The format the user chose at the command boundary, not a
                // hardcoded H.264/MP4. This is the line that makes the choice real.
                codec: req.codec,
                container: req.container,
                audio: req.audio_codec,
                quality: req.quality,
                color_range: ner_protocol::messages::ColorRange::Full,
                // Wave 2C-3/4: the canonical config's profile (or the legacy
                // default) reaches the production renderer for this job.
                rendering_profile: req.rendering_profile,
            };
            // Browser rotoscope mattes are staged as files before submission.
            // Build the provider from the SAME project snapshot this job claimed;
            // the pipeline validates every referenced set before rendering and
            // fails the job when staging is missing or incomplete.
            let matte_provider = {
                let st = app.state::<AppState>();
                let base = st.assets_base.lock().clone();
                crate::commands::mattes::provider_for_project(&base, project)
            };
            watchdog.spawn(
                app.clone(),
                job_id.clone(),
                job_name.clone(),
                output.clone(),
                cancel.clone(),
            );
            let sink = WorkerSink {
                app: app.clone(),
                job_id: job_id.clone(),
                job_name: job_name.clone(),
                cancel: cancel.clone(),
                watchdog: watchdog.clone(),
            };
            // The worker thread owns the queue; the pipeline owns execution.
            // `block_on` enters Tauri's runtime without blocking IPC handling.
            match matte_provider {
                Ok(matte_provider) => {
                    let input = ner_runtime::PipelineInput {
                        job_id: job_id.clone(),
                        snapshot,
                        state,
                        settings,
                        config: req.config.clone(),
                        assets_dir: req.asset_dir.clone(),
                        output_path: PathBuf::from(&output),
                        diagnostic: false,
                        matte_provider,
                    };
                    tauri::async_runtime::block_on(ner_runtime::run_export_job(
                        input, &sink, &cancel,
                    ))
                }
                Err(message) => Err(ner_runtime::ExportError::MissingMatteStaging(message)),
            }
        })();

        // Settle the job and emit exactly one terminal event.
        let st = app.state::<AppState>();
        let mut q = st.export.lock();
        let cancelled = q.manager.is_cancel_requested(&job_id);
        q.cancel_tokens.remove(&job_id);
        // A watchdog may already have published a terminal failure. A late
        // worker must not register an artifact or rewrite that outcome.
        if q.manager.get(&job_id).is_some_and(|job| job.status.is_terminal()) {
            drop(q);
            drop(mds_export_lease);
            continue;
        }
        let done = match summary {
            Ok(s) => {
                let path = s.output_path.to_string_lossy().to_string();
                q.artifacts.insert(job_id.clone(), s.output_path.clone());
                q.manager.finish(&job_id, &path);
                ExportDone {
                    output: path,
                    ok: true,
                    cancelled: false,
                    error: None,
                    job_id: job_id.clone(),
                    name: job_name.clone(),
                }
            }
            Err(err) => {
                let msg = format!("{err:#}");
                // Never remove the final path here. The pipeline renders and
                // validates into a job-unique temp and only promotes it after
                // it passes (with a backup-swap that restores the previous
                // file on failure). Deleting `output` on an error/cancel
                // destroys the last good export the user still had.
                if cancelled {
                    q.manager.cancel(&job_id);
                } else {
                    q.manager.fail(&job_id, &msg);
                }
                ExportDone {
                    output: output.clone(),
                    ok: false,
                    cancelled,
                    error: Some(msg),
                    job_id: job_id.clone(),
                    name: job_name.clone(),
                }
            }
        };
        drop(q);
        if let Some(span) = mds_export_span {
            let span = span.with_detail(format!(
                "ok={} cancelled={} error={}",
                done.ok,
                done.cancelled,
                done.error.as_deref().unwrap_or("none")
            ));
            if done.ok {
                span.finish_ok();
            } else if done.cancelled {
                span.finish(
                    octavius_mds::schema::Outcome::Cancelled,
                    octavius_mds::schema::ErrorClass::Cancelled,
                );
            } else {
                span.finish_error(
                    octavius_mds::schema::ErrorClass::Export,
                    done.error.as_deref().unwrap_or("export failed"),
                );
            }
        }
        drop(mds_export_lease);
        // The watchdog may already have declared this job stalled and emitted
        // the terminal event. Claim the same flag here so a late worker result
        // can never produce a second `export-done`.
        if !watchdog
            .done_emitted
            .swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            let _ = app.emit("octavius://export-done", done);
        }
    });
}

/// Capabilities of the actual pinned FFmpeg build. The workspace uses this to
/// filter containers, codecs, audio, quality scales and hardware encoders —
/// nothing here is a hardcoded menu.
#[tauri::command]
pub(crate) fn octavius_export_capabilities(
) -> Result<ner_muxer::capabilities::CapabilitiesSnapshot, String> {
    ner_muxer::capabilities::snapshot().map_err(|e| e.to_string())
}

/// Remove a cancelled queued request for destruction after releasing the
/// queue lock, or return the running worker's cancellation token.
fn retire_cancelled_export(
    q: &mut ExportQueue,
    job_id: &str,
) -> (bool, Option<tokio_util::sync::CancellationToken>, Option<ExportRequest>) {
    let accepted = q.manager.request_cancel(job_id);
    let retired = if accepted && q.manager.get(job_id).is_some_and(|job| job.status.is_terminal()) {
        q.requests.remove(job_id)
    } else { None };
    let token = if accepted { q.cancel_tokens.get(job_id).cloned() } else { None };
    (accepted, token, retired)
}

/// Ask a queued or running export to stop. A queued job never starts; a running
/// one stops at the next frame boundary.
#[tauri::command]
pub(crate) fn octavius_export_cancel(state: State<'_, AppState>, job_id: String) -> bool {
    let (accepted, token, retired) = {
        let mut q = state.export.lock();
        retire_cancelled_export(&mut q, &job_id)
    };
    drop(retired);
    // Cancel the pipeline directly: a job stuck in the audio mix or mux wait
    // produces no progress callback, so flag-only cancellation never reached it.
    if let Some(token) = token {
        token.cancel();
    }
    crate::mds::record_point(
        octavius_mds::schema::EventKind::Command,
        octavius_mds::schema::Subsystem::ExRuntime,
        "export_cancel",
        Some(format!("job_id={job_id} accepted={accepted}")),
    );
    accepted
}

/// All export jobs, oldest first (render-queue panel rows).
#[tauri::command]
pub(crate) fn octavius_export_status(state: State<'_, AppState>) -> Vec<ExportJob> {
    state.export.lock().manager.jobs().to_vec()
}

/// Drop finished/failed/cancelled rows from the queue panel.
#[tauri::command]
pub(crate) fn octavius_export_clear(state: State<'_, AppState>) {
    let mut queue = state.export.lock();
    queue.manager.clear_finished();
    let active: std::collections::HashSet<_> = queue.manager.jobs().iter().map(|job| job.id.clone()).collect();
    queue.artifacts.retain(|id, _| active.contains(id));
}

/// Copy a finished export to a location the user picks.
///
/// The pipeline writes to Rust-owned storage (`%TEMP%/native-export/…`), which
/// the webview cannot fetch: the asset protocol answers 403 for any path
/// outside its configured scope, and widening that scope to the whole temp
/// directory would expose every transient file. A native save dialog is the
/// honest boundary — the user chooses the destination, Rust does the copy, and
/// the UI never has to load the temp file at all.
///
/// `Ok(None)` means the dialog was cancelled; nothing is written.
#[tauri::command]
pub(crate) fn octavius_export_save(
    state: State<'_, AppState>,
    job_id: String,
    suggested_name: String,
) -> Result<Option<String>, String> {
    // The renderer supplies only a job id. Rust resolves the artifact inside
    // its own work root; a renderer-chosen path cannot redirect the source.
    let source = export_artifact_for_job(&state, &job_id)?;
    let is_sequence = source.file_name().is_some_and(|name| name.to_string_lossy().contains('%'));
    if is_sequence {
        let Some(destination) = rfd::FileDialog::new()
            .set_title("Save image sequence as a new folder")
            .set_file_name("exported-sequence")
            .save_file()
        else { return Ok(None) };
        promote_export_sequence(&source, &destination)?;
        return Ok(Some(destination.display().to_string()));
    }
    if !source.is_file() {
        return Err(format!("export artifact not found: {}", source.display()));
    }
    let extension = source
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("mp4")
        .to_ascii_lowercase();
    let file_name = if suggested_name.trim().is_empty() {
        format!("export.{extension}")
    } else {
        suggested_name
    };
    let Some(destination) = rfd::FileDialog::new()
        .set_title("Save exported video")
        .set_file_name(&file_name)
        .add_filter("Video", &[extension.as_str()])
        .save_file()
    else {
        return Ok(None);
    };
    promote_export_file(&source, &destination)?;
    Ok(Some(destination.display().to_string()))
}

