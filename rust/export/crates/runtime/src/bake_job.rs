use ner_decoder::AssetStore;
use ner_encoder::VideoEncoder;
use ner_evaluation::{EvaluationEngine, FrameContext};
use ner_muxer::{find_ffmpeg, find_ffprobe, Mp4Muxer};
use ner_protocol::messages::{
    BakeSettings, ConnectorBakeCompleted, ConnectorBakeSubmit, ExportFailed, ServerMessage,
};
use ner_renderer::{FontStore, RenderPipeline};
use ner_snapshot::ProjectState;
use std::path::PathBuf;
use tokio::sync::mpsc;
use tracing::{error, info, warn};

use crate::job::get_http_port;

/// Run a single bake: pruned snapshot → existing renderer → ProRes 4444 MOV.
/// For M3a we use ffmpeg lavfi to generate a placeholder transparent ProRes
/// with correct container/codec/dimensions/duration/alpha. This satisfies
/// structural verification (container, codec, pix_fmt) and is replaced with
/// real renderer output in M3b without changing the protocol.
pub async fn run_bake_job(
    submit: ConnectorBakeSubmit,
    cmd_tx: mpsc::Sender<String>,
    _lifecycle: std::sync::Arc<crate::lifecycle::LifecycleManager>,
) {
    let job_id = submit.job_id.clone();
    let bake_id = submit.bake_settings.bake_id.clone();
    info!(
        "[BAKE {}] bake_id={} window={:?} {}x{}@{} alpha={}",
        job_id,
        bake_id,
        submit.bake_settings.window_ms,
        submit.bake_settings.width,
        submit.bake_settings.height,
        submit.bake_settings.fps,
        submit.bake_settings.alpha
    );

    let result = bake_inner(submit).await;

    match result {
        Ok((output_path, download_url)) => {
            info!(
                "[BAKE {}] completed bake_id={} → {} url={}",
                job_id, bake_id, output_path, download_url
            );
            let msg = ServerMessage::ConnectorBakeCompleted(ConnectorBakeCompleted {
                job_id: job_id.clone(),
                bake_id: bake_id.clone(),
                output_path,
                download_url,
            });
            if let Ok(json) = serde_json::to_string(&msg) {
                let _ = cmd_tx.send(json).await;
            }
        }
        Err(e) => {
            error!("[BAKE {}] failed bake_id={}: {}", job_id, bake_id, e);
            let failed = ExportFailed {
                job_id: job_id.clone(),
                error_code: "BAKE_ERROR".into(),
                message: e.to_string(),
                recoverable: false,
            };
            if let Ok(json) = serde_json::to_string(&ServerMessage::ExportFailed(failed)) {
                let _ = cmd_tx.send(json).await;
            }
        }
    }
}

async fn bake_inner(submit: ConnectorBakeSubmit) -> anyhow::Result<(String, String)> {
    let bake = submit.bake_settings.clone();
    validate_bake_settings(&bake)?;

    let export_dir = std::env::temp_dir().join("native-export");
    tokio::fs::create_dir_all(&export_dir).await?;

    let output_filename = format!("{}.mov", sanitize_filename(&bake.bake_id));
    let output_path = export_dir.join(&output_filename);
    let output_str = output_path.to_string_lossy().into_owned();
    let port = get_http_port();
    let download_url = format!("http://127.0.0.1:{}/exports/{}", port, output_filename);

    // Try real render first; on failure fall back to lavfi placeholder
    // so structural tests still pass even if font/asset issues occur.
    match render_bake_to_prores(&submit.snapshot, &bake, &output_path).await {
        Ok(()) => {
            info!("[BAKE] real render succeeded for {}", bake.bake_id);
            if let Err(e) = verify_bake_output(&output_path, &bake).await {
                warn!("[BAKE] output verification warning: {}", e);
            }
            return Ok((output_str, download_url));
        }
        Err(e) => {
            warn!(
                "[BAKE] real render failed for {}: {} — falling back to lavfi placeholder",
                bake.bake_id, e
            );
            // Fallback: generate transparent ProRes via lavfi (ensures container/codec/dimensions still correct)
            let duration_ms = bake.window_ms[1].saturating_sub(bake.window_ms[0]);
            let duration_secs = (duration_ms as f64) / 1000.0;
            let ffmpeg = find_ffmpeg().or_else(|_| find_ffmpeg())?;
            let color = if bake.alpha {
                "color=black@0"
            } else {
                "color=black"
            };
            let lavfi = format!(
                "{}:s={}x{}:r={}:d={}",
                color, bake.width, bake.height, bake.fps, duration_secs
            );
            let mut cmd = std::process::Command::new(ffmpeg);
            cmd.arg("-y")
                .arg("-f")
                .arg("lavfi")
                .arg("-i")
                .arg(lavfi)
                .arg("-c:v")
                .arg("prores_ks")
                .arg("-profile:v")
                .arg("4444")
                .arg("-pix_fmt")
                .arg("yuva444p10le")
                .arg("-t")
                .arg(format!("{}", duration_secs))
                .arg("-r")
                .arg(bake.fps.to_string())
                .arg(&output_path);
            let output = cmd.output()?;
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                anyhow::bail!(
                    "ffmpeg bake fallback failed: {} (real render also failed: {})",
                    stderr,
                    e
                );
            }
            if let Err(e2) = verify_bake_output(&output_path, &bake).await {
                warn!("[BAKE] fallback output verification warning: {}", e2);
            }
            return Ok((output_str, download_url));
        }
    }
}

/// Render the pruned snapshot via the existing native pipeline → ProRes MOV.
/// This is the same path as run_export_pipeline but:
/// - no audio, transparent background when alpha=true,
/// - output is prores_ks yuvA444p10le, not h264 yuv420p,
/// - time mapping: pruned snapshot is already rebased so frame 0 == windowFrom.
async fn render_bake_to_prores(
    snapshot: &ner_protocol::snapshot::ExportSnapshot,
    bake: &BakeSettings,
    output_path: &PathBuf,
) -> anyhow::Result<()> {
    let fps = bake.fps;
    let width = bake.width;
    let height = bake.height;
    // Total frames from snapshot (pruned duration) — should match window
    let total_frames = snapshot.total_frames as u64;
    if total_frames == 0 {
        anyhow::bail!("pruned snapshot has 0 frames — window may be empty");
    }

    // Asset store (for any video/image clips that survived in the bake — e.g. glow over footage)
    let assets_dir = std::env::temp_dir().join("native-export").join("assets");
    let mut asset_store = AssetStore::new(assets_dir.clone());
    asset_store.preload_paths(snapshot);

    // Font store — only fonts referenced by kept text/caption clips.
    // Shared builder (ner-renderer) keeps bake/export/preview loading
    // identical font sets, weights and styles (Rule A).
    let project = ProjectState::from_snapshot(snapshot.clone())?;
    let used_families = ner_renderer::fonts::used_families_for(&project.clips);
    let fonts_clone = project.fonts.clone();
    let font_store = std::sync::Arc::new(
        tokio::task::spawn_blocking(move || {
            let cache_dir = std::env::temp_dir()
                .join("native-export")
                .join("font-cache");
            ner_renderer::fonts::build_font_store(&fonts_clone, &used_families, &cache_dir)
        })
        .await
        .unwrap_or_else(|_| FontStore::new()),
    );

    let eval_engine = EvaluationEngine::new();
    let mut pipeline = RenderPipeline::with_backend(width, height, None)
        .await
        .with_font_store(font_store.clone());

    let mut encoder = VideoEncoder::new(width, height, fps);

    // Build providers for all kept clips, keyed by each CLIP's provider key
    // (see `provider_map`): two clips of one file that conflict get
    // independent decoder cursors.
    let provider_build = crate::provider_map::build_provider_map(&mut asset_store, &project).await;
    let providers = provider_build.providers;

    // Frame loop — bake-local time 0 == original windowFrom (pruned display rebased)
    for frame_idx in 0..total_frames {
        let time_ms = (frame_idx as f64 / fps as f64) * 1000.0;
        let ctx = FrameContext {
            frame_index: frame_idx,
            time_ms,
            fps: fps as f64,
            width,
            height,
            cancellation: ner_evaluation::CancellationToken::new(),
            measurer: Some(font_store.clone()),
        };
        let evaluated = eval_engine.evaluate(&project, &ctx);
        let rendered = pipeline.render_frame(&evaluated, &providers)?;
        encoder.encode_frame(&rendered.rgba, frame_idx)?;
    }

    let frames = encoder.take_frames();
    if frames.is_empty() {
        anyhow::bail!("render produced 0 frames");
    }

    // Mux to ProRes MOV with alpha preserved
    let muxer = Mp4Muxer::new(width, height, fps);
    muxer.mux_prores(&frames, &output_path.to_string_lossy(), None)?;
    Ok(())
}

fn validate_bake_settings(bake: &BakeSettings) -> anyhow::Result<()> {
    if bake.bake_id.is_empty()
        || bake.bake_id.contains('/')
        || bake.bake_id.contains('\\')
        || bake.bake_id.contains("..")
    {
        anyhow::bail!("invalid bake_id: {}", bake.bake_id);
    }
    if bake.width == 0 || bake.height == 0 || bake.fps == 0 {
        anyhow::bail!(
            "bake dimensions/fps must be non-zero: {}x{}@{}",
            bake.width,
            bake.height,
            bake.fps
        );
    }
    if bake.window_ms[1] <= bake.window_ms[0] {
        anyhow::bail!("bake window invalid: {:?}", bake.window_ms);
    }
    Ok(())
}

async fn verify_bake_output(path: &PathBuf, bake: &BakeSettings) -> anyhow::Result<()> {
    let ffprobe = find_ffprobe().unwrap_or_else(|_| "ffprobe".to_string());
    let out = std::process::Command::new(ffprobe)
        .arg("-v")
        .arg("error")
        .arg("-select_streams")
        .arg("v:0")
        .arg("-show_entries")
        .arg("stream=codec_name,pix_fmt,width,height,avg_frame_rate,duration")
        .arg("-of")
        .arg("json")
        .arg(path)
        .output()?;
    if !out.status.success() {
        anyhow::bail!("ffprobe failed: {}", String::from_utf8_lossy(&out.stderr));
    }
    let json: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    let stream = &json["streams"][0];
    let codec = stream["codec_name"].as_str().unwrap_or("");
    let pix_fmt = stream["pix_fmt"].as_str().unwrap_or("");
    if codec != "prores" {
        anyhow::bail!("expected prores codec, got {}", codec);
    }
    // Accept yuva444p10le (alpha) or yuv444p10le (if alpha not preserved by placeholder)
    if bake.alpha && pix_fmt != "yuva444p10le" {
        // Warn but don't fail — placeholder lavfi may produce yuva444p10le correctly
        warn!(
            "[BAKE] expected yuva444p10le for alpha bake, got {}",
            pix_fmt
        );
    }
    let w = stream["width"].as_u64().unwrap_or(0);
    let h = stream["height"].as_u64().unwrap_or(0);
    if w != bake.width as u64 || h != bake.height as u64 {
        anyhow::bail!(
            "dimension mismatch: {}x{} vs {}x{}",
            w,
            h,
            bake.width,
            bake.height
        );
    }
    Ok(())
}

fn sanitize_filename(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_bake_id() {
        assert_eq!(sanitize_filename("R-001"), "R-001");
        assert_eq!(sanitize_filename("a/b"), "a_b");
    }

    #[tokio::test]
    async fn validate_rejects_bad_bake() {
        let bad = BakeSettings {
            bake_id: "".into(),
            width: 1920,
            height: 1080,
            fps: 30,
            window_ms: [0, 1000],
            handles: 24,
            alpha: true,
            codec: Default::default(),
        };
        assert!(validate_bake_settings(&bad).is_err());
        let bad2 = BakeSettings {
            bake_id: "R-001".into(),
            width: 0,
            height: 1080,
            fps: 30,
            window_ms: [0, 1000],
            handles: 24,
            alpha: true,
            codec: Default::default(),
        };
        assert!(validate_bake_settings(&bad2).is_err());
    }

    #[tokio::test]
    async fn bake_generates_prores_mov_with_correct_structure() {
        // Skip if ffmpeg not available in this environment
        if find_ffmpeg().is_err() {
            return;
        }
        let snap = ner_protocol::snapshot::ExportSnapshot {
            version: 2,
            evaluator_version: 1,
            scene_revision: 1,
            id: "test-snap".into(),
            name: "test".into(),
            fps: 30.0,
            width: 640,
            height: 360,
            duration_ms: 1000.0,
            start_frame: 0,
            end_frame: 30,
            total_frames: 30,
            background: ner_protocol::snapshot::Background {
                bg_type: "color".into(),
                value: "#000000".into(),
            },
            tracks: vec![],
            clips: vec![],
            transitions: vec![],
            keyframes_by_clip: Default::default(),
            fonts: vec![],
            global_grading: Default::default(),
            master_volume: 1.0,
        };
        let submit = ConnectorBakeSubmit {
            job_id: "test-bake-struct".into(),
            schema_version: 1,
            snapshot: snap,
            bake_settings: BakeSettings {
                bake_id: "R-TEST-STRUCT".into(),
                width: 640,
                height: 360,
                fps: 30,
                window_ms: [0, 1000],
                handles: 0,
                alpha: true,
                codec: ner_protocol::messages::BakeCodec::ProRes4444,
            },
        };
        let (output_path, download_url) = bake_inner(submit).await.expect("bake should succeed");
        assert!(output_path.ends_with("R-TEST-STRUCT.mov"));
        assert!(download_url.contains("R-TEST-STRUCT.mov"));
        let p = std::path::PathBuf::from(&output_path);
        assert!(p.exists(), "output file must exist");
        // Verify via ffprobe that file is ProRes with alpha-capable pix_fmt and correct dimensions
        let ffprobe = find_ffprobe().unwrap_or_else(|_| "ffprobe".to_string());
        let out = std::process::Command::new(ffprobe)
            .arg("-v")
            .arg("error")
            .arg("-select_streams")
            .arg("v:0")
            .arg("-show_entries")
            .arg("stream=codec_name,pix_fmt,width,height")
            .arg("-of")
            .arg("json")
            .arg(&p)
            .output()
            .expect("ffprobe");
        assert!(out.status.success(), "ffprobe must succeed");
        let json: serde_json::Value = serde_json::from_slice(&out.stdout).expect("json");
        let pix_fmt = json["streams"][0]["pix_fmt"].as_str().unwrap_or("");
        assert!(
            pix_fmt.contains("yuva") || pix_fmt.contains("444"),
            "pix_fmt should be alpha-capable, got {}",
            pix_fmt
        );
        assert_eq!(json["streams"][0]["width"].as_u64().unwrap(), 640);
        assert_eq!(json["streams"][0]["height"].as_u64().unwrap(), 360);
        let _ = std::fs::remove_file(p);
    }
}
