// Exploratory export using the canonical native pipeline and an exact rational rate.
use ner_protocol::{export_config::ExportConfiguration, messages::ExportSettings,
    snapshot::{ExportSnapshot, SNAPSHOT_VERSION}};
use ner_runtime::{run_export_job, NullSink, PipelineInput};
use ner_snapshot::ProjectState;
use serde_json::json;
use std::{path::PathBuf, process::Command};
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() {
    let dir = PathBuf::from(std::env::args_os().nth(1).expect("new output directory"));
    let window = std::env::args().nth(2).as_deref() == Some("window");
    let (start_frame, end_frame, total_frames) = if window { (12, 36, 24) } else { (0, 48, 48) };
    std::fs::create_dir(&dir).unwrap();
    let video = dir.join("source.mp4");
    let audio = dir.join("tone.wav");
    let ffmpeg = ner_decoder::find_ffmpeg().unwrap();
    let make = |args: &[&str]| {
        assert!(Command::new(&ffmpeg).args(args).status().unwrap().success());
    };
    make(&["-v", "error", "-n", "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=24000/1001",
        "-frames:v", "48", "-c:v", "libx264", "-preset", "ultrafast", "-pix_fmt", "yuv420p",
        video.to_str().unwrap()]);
    make(&["-v", "error", "-n", "-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000",
        "-t", "2.002", "-c:a", "pcm_s16le", audio.to_str().unwrap()]);
    let settings = ExportSettings { width: 640, height: 360, fps: 24, fps_num: 24000, fps_den: 1001,
        audio: ner_protocol::messages::AudioCodec::Aac, ..ExportSettings::default() };
    let config = ExportConfiguration::from_settings(&settings, 640, 360);
    assert_eq!(config.to_settings().frame_rate_rational(), (24000, 1001));
    let clip = |id: &str, kind: &str, track: &str, path: &std::path::Path| json!({
        "id": id, "name": id, "type": kind, "track_id": track,
        "display": {"from":0, "to":2002}, "trim":{"from":0, "to":2002},
        "transform":{"x":0,"y":0,"scale_x":1,"scale_y":1,"rotate":0,"opacity":1,
            "flip_x":false,"flip_y":false,"anchor_x":0.5,"anchor_y":0.5},
        "details":{"src":path.to_string_lossy()}
    });
    let snapshot: ExportSnapshot = serde_json::from_value(json!({
        "version": SNAPSHOT_VERSION, "evaluator_version":2, "scene_revision":1,
        "id":"fractional-audit", "name":"fractional-audit", "fps":24000.0/1001.0,
        "width":640,"height":360,"duration_ms":2002,"start_frame":start_frame,
        "end_frame":end_frame,"total_frames":total_frames,
        "tracks":[{"id":"v1","type":"video","clip_ids":["v"]},
                  {"id":"a1","type":"audio","clip_ids":["a"]}],
        "clips":[clip("v","video","v1",&video),clip("a","audio","a1",&audio)]
    })).unwrap();
    let state = ProjectState::from_snapshot(snapshot.clone()).unwrap();
    let input = PipelineInput { job_id:"fractional-audit".into(), snapshot, state,
        settings:config.to_settings(), config:Some(config), assets_dir:dir.clone(),
        output_path:dir.join("output.mp4"), diagnostic:false, matte_provider:None };
    let result = run_export_job(input, &NullSink, &CancellationToken::new()).await.unwrap();
    println!("{result:?}");
}
