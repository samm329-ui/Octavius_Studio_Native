//! Export lifecycle regressions: backend validation, cancellation, repeat exports and audible audio.
//! Split from `baseline_recovery_tests.rs` to keep that module within the line limit.

use std::process::Command;
use std::time::Duration;

use ner_protocol::export_config::ExportConfiguration;
use ner_protocol::export_config::ConfigError;
use ner_protocol::messages::{AudioCodec, ExportSettings};
use ner_snapshot::ProjectState;
use tokio_util::sync::CancellationToken;

use crate::{run_export_job, EventSink, ExportError, PipelineInput, RecordingSink};
use crate::baseline_recovery_tests::{
    export_snapshot, export_with_config, ffmpeg, fixtures, probe, snapshot, src_clip, H, W,
};

/// Exercise the same reservation scope used by the desktop export worker around
/// the real pipeline. This fixture does not invoke the Tauri command.
#[tokio::test]
async fn export_reservation_survives_render_and_releases_on_cancel_and_failure() {
    use crate::events::{LogRecord, Outcome, Progress, Stage};
    use ner_protocol::resource_pressure::{background_reserved_bytes, try_reserve_background};
    use std::sync::atomic::{AtomicBool, Ordering};

    const MIB: u64 = 1024 * 1024;
    struct CancelDuringRender {
        cancel: CancellationToken,
        observed_reservation: AtomicBool,
    }
    impl EventSink for CancelDuringRender {
        fn on_progress(&self, progress: Progress) {
            if progress.stage == Stage::Rendering && progress.frame_index >= 10 {
                self.observed_reservation
                    .store(background_reserved_bytes() >= 32 * MIB, Ordering::Release);
                self.cancel.cancel();
            }
        }
        fn on_log(&self, _: LogRecord) {}
        fn on_outcome(&self, _: Outcome) {}
    }

    let dir = tempfile::tempdir().expect("isolated export fixture");
    let (video, _) = fixtures(dir.path());
    let make_input = |source: &std::path::Path, name: &str| {
        let snap = snapshot(vec![src_clip("video", "video", "v1", source)]);
        PipelineInput {
            job_id: name.into(),
            state: ProjectState::from_snapshot(snap.clone()).expect("valid snapshot"),
            snapshot: snap,
            settings: ExportSettings {
                width: W,
                height: H,
                fps: 30,
                fps_num: 30,
                fps_den: 1,
                ..ExportSettings::default()
            },
            config: None,
            assets_dir: dir.path().to_path_buf(),
            output_path: dir.path().join(format!("{name}.mp4")),
            diagnostic: false,
            matte_provider: None,
        }
    };
    let before = background_reserved_bytes();
    let cancel = CancellationToken::new();
    let sink = CancelDuringRender {
        cancel: cancel.clone(),
        observed_reservation: AtomicBool::new(false),
    };
    let cancelled = {
        let _reservation = try_reserve_background(32 * MIB).expect("fixture admission");
        assert!(
            try_reserve_background(100 * MIB).is_none(),
            "aggregate cap must reject overlap"
        );
        run_export_job(make_input(&video, "cancel"), &sink, &cancel).await
    };
    assert!(
        matches!(cancelled, Err(ExportError::Cancelled)),
        "{cancelled:?}"
    );
    assert!(
        sink.observed_reservation.load(Ordering::Acquire),
        "cancel must occur during reserved rendering"
    );
    assert_eq!(background_reserved_bytes(), before);
    assert!(!dir.path().join("cancel.mp4").exists());

    let failed = {
        let _reservation = try_reserve_background(32 * MIB).expect("fixture readmission");
        run_export_job(
            make_input(&dir.path().join("missing.mp4"), "failure"),
            &crate::events::NullSink,
            &CancellationToken::new(),
        )
        .await
    };
    assert!(failed.is_err(), "missing source must fail");
    assert_eq!(background_reserved_bytes(), before);
    assert!(!dir.path().join("failure.mp4").exists());
}

/// The clean-room native H.264 backend was removed (dead-code Phase 2): its
/// name is now refused by config validation as an unknown backend, never
/// silently downgraded to FFmpeg. The ffmpeg/libx264 path is the only encoder.
#[test]
fn removed_native_h264_backend_name_is_refused_by_validation() {
    let mut cfg = ExportConfiguration::from_settings(&ExportSettings::default(), W, H);
    cfg.video.backend = Some("native-h264".into());
    assert_eq!(
        cfg.validate(),
        Err(ConfigError::UnknownBackend("native-h264".into()))
    );
}

/// Cancelling a streaming export must kill the FFmpeg child, remove the temp
/// output and the temporary WAV, and must NEVER promote a partial file.
#[tokio::test]
async fn cancellation_during_streaming_leaves_no_output_or_temp_files() {
    use std::time::Duration;

    let dir = std::env::temp_dir().join("octavius-cancel-streaming");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create cancel work dir");
    let (video, audio) = fixtures(&dir);
    let clips = vec![
        src_clip("video", "video", "v1", &video),
        src_clip("audio", "audio", "v1", &audio),
    ];
    let snap = snapshot(clips);
    let state = ProjectState::from_snapshot(snap.clone()).expect("snapshot converts");
    let out = dir.join("cancelled.mp4");
    let input = PipelineInput {
        job_id: "cancel-stream".into(),
        snapshot: snap,
        state,
        settings: ExportSettings::default(),
        config: None,
        assets_dir: dir.clone(),
        output_path: out.clone(),
        diagnostic: false,
        matte_provider: None,
    };

    let cancel = CancellationToken::new();
    let worker_cancel = cancel.clone();
    let worker = tokio::spawn(async move {
        let sink = RecordingSink::default();
        run_export_job(input, &sink, &worker_cancel).await
    });
    tokio::time::sleep(Duration::from_millis(60)).await;
    cancel.cancel();
    let result = worker.await.expect("worker must not panic");
    assert!(
        matches!(result, Err(ExportError::Cancelled)),
        "cancelled streaming export must report cancellation: {result:?}"
    );
    assert!(!out.exists(), "a cancelled export must never be promoted");
    let leftovers = std::fs::read_dir(&dir)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    name.contains("part-") || name.contains("stream.tmp") || name.contains("audio_stream_")
                })
                .map(|e| e.path().display().to_string())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    assert!(leftovers.is_empty(), "cancellation leaked temp files: {leftovers:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two sequential exports in one process must both be valid. This is the small
/// fixture analogue of the repeated-release-export memory check.
#[tokio::test]
async fn repeated_exports_in_one_process_both_produce_valid_files() {
    let dir = std::env::temp_dir().join("octavius-repeat-export");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create repeat work dir");
    let (video, audio) = fixtures(&dir);
    let clips = vec![
        src_clip("video", "video", "v1", &video),
        src_clip("audio", "audio", "v1", &audio),
    ];
    for n in 0..2 {
        let out = export_snapshot(&dir, snapshot(clips.clone()), &format!("repeat-{n}.mp4")).await;
        let p = probe(&out);
        assert!(p.contains("\"codec_name\": \"h264\"") || p.contains("\"codec_name\":\"h264\""));
        assert!(p.contains("\"codec_name\": \"aac\"") || p.contains("\"codec_name\":\"aac\""));
        assert!(std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0) > 1000);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A stream in the container is not proof of audible audio. Decode the
/// exported AAC and require a real signal level (the fixture is a 440 Hz sine).
#[tokio::test]
async fn exported_audio_is_audible_and_not_silent() {
    let dir = std::env::temp_dir().join("octavius-audible-audio");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create audio work dir");
    let (video, audio) = fixtures(&dir);
    let clips = vec![
        src_clip("video", "video", "v1", &video),
        src_clip("audio", "audio", "v1", &audio),
    ];
    let out = export_snapshot(&dir, snapshot(clips), "audible.mp4").await;

    let analysis = Command::new(ffmpeg())
        .args([
            "-hide_banner",
            "-nostats",
            "-i",
            &out.to_string_lossy(),
            "-vn",
            "-af",
            "volumedetect",
            "-f",
            "null",
            "-",
        ])
        .output()
        .expect("run volumedetect");
    let text = String::from_utf8_lossy(&analysis.stderr);
    let mean_db = text
        .lines()
        .find_map(|line| {
            let i = line.find("mean_volume:")?;
            let value = &line[i + "mean_volume:".len()..];
            value.trim().strip_suffix("dB")?.trim().parse::<f64>().ok()
        })
        .expect("volumedetect must report mean_volume");
    assert!(
        mean_db > -50.0,
        "exported audio must contain the audible test tone, got {mean_db} dB"
    );
    let probe = probe(&out);
    assert!(probe.contains("\"codec_name\": \"aac\"") || probe.contains("\"codec_name\":\"aac\""));
    println!("[AUDIO] mean_volume={mean_db} dB, file={}", out.display());
    let _ = std::fs::remove_dir_all(&dir);
}
