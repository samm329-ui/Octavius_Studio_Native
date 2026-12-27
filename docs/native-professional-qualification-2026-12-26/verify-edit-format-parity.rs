use ner_protocol::{rendering_profile::RenderingProfile, snapshot::{ExportSnapshot, SNAPSHOT_VERSION}};
use ner_snapshot::ProjectState;
use ner_decoder::AssetStore;
use ner_evaluation::{CancellationToken, EvaluationEngine, FrameContext};
use ner_renderer::RenderPipeline;
use serde_json::json;
use std::path::PathBuf;

#[tokio::main(worker_threads = 2)]
async fn main() {
    let dir = PathBuf::from(std::env::args_os().nth(1).unwrap());
    for profile in [RenderingProfile::Rgba8Fast, RenderingProfile::Rgba16FloatQuality] {
        for depth in [8, 10, 12, 16] {
            let mut assets = AssetStore::new(dir.clone());
            let mut pipeline = RenderPipeline::with_backend_profile(320, 180, None, profile).await.unwrap();
            if profile.is_quality() { pipeline.set_readback_enabled(false); }
            for scenario in ["base", "transform", "brightness", "keyframe", "retime", "mask", "transition", "mixed-transition"] {
                let mut payload = json!({
                    "version":SNAPSHOT_VERSION,"evaluator_version":2,"scene_revision":1,
                    "id":"format-parity","fps":30,"width":320,"height":180,"duration_ms":1000,
                    "start_frame":0,"end_frame":30,"total_frames":30,
                    "tracks":[{"id":"v1","type":"video","clip_ids":["v"]}],
                    "clips":[{"id":"v","name":"v","type":"video","track_id":"v1",
                        "display":{"from":0,"to":1000},"trim":{"from":0,"to":1000},
                        "transform":{"x":0,"y":0,"scale_x":1,"scale_y":1,"rotate":0,"opacity":1,
                            "flip_x":false,"flip_y":false,"anchor_x":0.5,"anchor_y":0.5},
                        "details":{"src":dir.join(format!("source{depth}.mkv")).to_string_lossy()}}]
                });
                match scenario {
                    "transform" => {
                        payload["clips"][0]["transform"]["x"] = json!(20);
                        payload["clips"][0]["transform"]["scale_x"] = json!(0.75);
                        payload["clips"][0]["transform"]["scale_y"] = json!(0.75);
                    }
                    "brightness" => payload["clips"][0]["applied_effects"] = json!([
                        {"id":"fx","kind":"brightness","params":{"brightness":55},"enabled":true}]),
                    "keyframe" => payload["keyframes_by_clip"] = json!({"v":{"opacity":{
                        "property":"opacity","defaultValue":1,"keyframes":[
                            {"id":"a","time":0,"value":0.4,"interpolation":"linear"},
                            {"id":"b","time":1000,"value":0.8,"interpolation":"linear"}]}}}),
                    "retime" => payload["clips"][0]["details"]["playbackRate"] = json!(0.5),
                    "mask" => payload["clips"][0]["details"]["masks"] = json!({"masks":[{
                        "id":"mask","type":"rectangle","x":0.5,"y":0.5,"width":0.5,"height":0.6,
                        "enabled":true,"feather":0.0,"opacity":1.0}]}),
                    "transition" | "mixed-transition" => {
                        let mut incoming = payload["clips"][0].clone();
                        incoming["id"] = json!("b");
                        incoming["display"] = json!({"from":500,"to":1000});
                        incoming["trim"] = json!({"from":0,"to":500});
                        let incoming_depth = if scenario == "mixed-transition" {
                            if depth == 8 { 10 } else { 8 }
                        } else {depth};
                        incoming["details"]["src"] = json!(dir.join(format!("source{incoming_depth}-b.mkv")).to_string_lossy());
                        payload["clips"][0]["display"] = json!({"from":0,"to":500});
                        payload["clips"].as_array_mut().unwrap().push(incoming);
                        payload["tracks"][0]["clip_ids"] = json!(["v","b"]);
                        payload["transitions"] = json!([{"id":"tr","kind":"ocx-cross-dissolve",
                            "family":"dissolve","shader":"ocx-cross-dissolve","outgoing_clip_id":"v",
                            "incoming_clip_id":"b","duration_ms":500,"alignment":"center",
                            "easing":"linear","reverse":false,"placement":"BETWEEN"}]);
                    }
                    _ => {}
                }
                let snapshot: ExportSnapshot = serde_json::from_value(payload).unwrap();
                let state = ProjectState::from_snapshot(snapshot).unwrap();
                let providers = ner_runtime::provider_map::build_provider_map(&mut assets, &state).await;
                assert!(providers.failed.is_empty(), "{:?}", providers.failed);
                let ctx = FrameContext {frame_index:15,time_ms:500.0,fps:30.0,width:320,height:180,
                    cancellation:CancellationToken::new(),measurer:None};
                let evaluated = EvaluationEngine::new().evaluate(&state, &ctx);
                let clip = &evaluated.clips[0];
                let source_ms = clip.media.as_ref().unwrap().local_time_ms;
                if scenario == "mask" { assert_eq!(clip.masks.len(), 1); }
                if scenario.ends_with("transition") {
                    let layers:Vec<_> = evaluated.clips.iter().map(|c|
                        (c.clip_id.as_str(), c.transition_opacity, c.transition_progress)).collect();
                    println!("transition_layers profile={profile:?} depth={depth} layers={layers:?}");
                    assert_eq!(layers.len(), 2, "transition must evaluate both clips");
                }
                let (rendered, _, backend) = pipeline.render_frame_timed(&evaluated, &providers.providers).unwrap();
                let rendered = if profile.is_quality() {pipeline.export_boundary_rgba8(&rendered).unwrap()} else {rendered};
                let name = format!("{profile:?}-{depth}-{scenario}.rgba");
                std::fs::write(dir.join(name), &rendered.rgba).unwrap();
                println!("format_edit profile={profile:?} depth={depth} case={scenario} source_ms={source_ms} effects={} backend={}",
                    clip.effects.len(),backend.as_str());
            }
        }
    }
}
