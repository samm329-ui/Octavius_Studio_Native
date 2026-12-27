//! Loaded only by the disposable shadow test crate.
use crate::*;
use octavius_core::model::*;
use serde_json::{json, Value};
use std::{collections::HashMap, sync::{Arc, Mutex}};
use tauri::{Listener, Manager};
use std::io::{self, BufRead, Write};

#[test]
#[ignore]
fn imported_footage_metadata() {
    let dir = std::path::PathBuf::from(std::env::var_os("OCTAVIUS_AUDIT_IMPORT_DIR").unwrap());
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let mut store = octavius_app::dispatch::Store::new("format audit");
        let imported = octavius_app::media_ops::import_media_file(&mut store, &path).unwrap();
        let asset = store.project.media_assets.iter().find(|a| a.id == imported.id).unwrap();
        let saved = serde_json::to_value(asset).unwrap();
        let reopened: MediaAsset = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(asset.probe, reopened.probe);
        println!("audit_import_format {} {}", path.file_name().unwrap().to_string_lossy(),
            serde_json::to_string(&saved["probe"]).unwrap());
    }
}

#[test]
#[ignore]
fn variable_frame_delivery() {
    use ner_decoder::{FrameProvider, StreamingVideoProvider, GStreamerVideoProvider, CanonicalFetch, PixelFormat};
    let path=std::path::PathBuf::from(std::env::var_os("OCTAVIUS_AUDIT_VFR_SOURCE").unwrap());
    let out=path.parent().unwrap().join("frames");
    std::fs::create_dir_all(&out).unwrap();
    let provider:Box<dyn FrameProvider>=if std::env::var_os("OCTAVIUS_AUDIT_VFR_GSTREAMER").is_some() {
        Box::new(GStreamerVideoProvider::open_blocking_with_timeout(&path,std::time::Duration::from_secs(15)).unwrap())
    } else { Box::new(StreamingVideoProvider::open_blocking(&path).unwrap()) };
    let times=if let Ok(value)=std::env::var("OCTAVIUS_AUDIT_VFR_TIMES") {
        value.split(',').map(|v|v.parse::<f64>().unwrap()).collect()
    }
        else { vec![0.0,15.0,25.0,40.0,55.0,65.0,80.0,100.0,120.0,160.0,200.0,40.0] };
    for (index,time) in times.into_iter().enumerate() {
        let result=if std::env::var_os("OCTAVIUS_AUDIT_VFR_LIVE").is_some() {
            provider.prime_for_consumer("audit",time);
            let start=std::time::Instant::now();
            let mut attempts=0;
            let frame=loop {
                attempts+=1;
                match provider.try_get_canonical_frame_for("audit",time) {
                    Ok(CanonicalFetch::Frame(frame)) => break Some(frame),
                    Ok(CanonicalFetch::NotReady) if start.elapsed()<std::time::Duration::from_millis(250) =>
                        std::thread::sleep(std::time::Duration::from_millis(5)),
                    _ => break None,
                }
            };
            println!("audit_vfr_peek {index} attempts={attempts} elapsed_us={}",start.elapsed().as_micros());
            match frame {
                Some(f) if f.descriptor.format==PixelFormat::Rgba8 => Ok(ner_decoder::VideoFrame {
                    width:f.descriptor.width,height:f.descriptor.height,data:f.data,
                    pts_ms:f.descriptor.timestamp.and_then(|t|t.to_ms()).unwrap_or(f64::NAN),synthetic:false }),
                _ => Err(anyhow::anyhow!("live canonical frame not ready or unsupported")),
            }
        } else { provider.get_frame(time) };
        let frame=match result {
            Ok(frame)=>frame,
            Err(error)=>{println!("audit_vfr_error {index} {time} {error:#}");
                println!("audit_vfr_diag {index} {:?}",provider.stream_diagnostics());continue;}
        };
        println!("audit_vfr_diag {index} {:?}",provider.stream_diagnostics());
        assert!(!frame.synthetic);
        assert_eq!(frame.data.len(),frame.width as usize*frame.height as usize*4);
        std::fs::write(out.join(format!("{index:02}.rgba")),frame.data).unwrap();
        println!("audit_vfr_frame {index} {time} {}",frame.pts_ms);
    }
}

fn invoke(view: &tauri::WebviewWindow<tauri::test::MockRuntime>, cmd: &str, args: Value)
    -> Result<Value, Value>
{
    let request = tauri::webview::InvokeRequest {
        cmd: cmd.into(), callback: tauri::ipc::CallbackFn(0),
        error: tauri::ipc::CallbackFn(1), url: "http://tauri.localhost".parse().unwrap(),
        body: tauri::ipc::InvokeBody::Json(args), headers: Default::default(),
        invoke_key: tauri::test::INVOKE_KEY.into(),
    };
    tauri::test::get_ipc_response(view, request)
        .map(|body| body.deserialize::<Value>().unwrap())
}

// Compare the exact time sent by ObjectSelectionOverlay with the source time
// used by the native scene. Both requests traverse the registered Tauri IPC.
#[test]
#[ignore]
fn mask_selection_source_time() {
    let (app, view) = harness();
    let path = std::env::var("OCTAVIUS_AUDIT_MASK_SOURCE").unwrap();
    let (display_ms, source_ms) = {
        let state = app.state::<AppState>();
        let mut store = state.store.lock();
        let clip = store.project.clips.get_mut("b").unwrap();
        clip.details["src"] = json!(path);
        // b begins at 2000 ms, with a 1500 ms source in-point.
        let display_ms = 2250.0;
        let source_ms = octavius_playback::scene::clip_time_context(clip, display_ms).source_ms;
        (display_ms, source_ms)
    };
    assert_eq!(source_ms, 1750.0);
    // Open the streaming cursor at its initial position before seeking.
    {
        let state = app.state::<AppState>();
        let store = state.store.lock();
        let providers = state.media.snapshot(&store.project);
        let src = store.project.clips["b"].details["src"].as_str().unwrap();
        providers[src].get_frame(0.0).unwrap();
    }
    let segment = |time: f64, x: f64| invoke(&view, "octavius_mask_segment_frame", json!({
        "clipId":"b", "maskId":null, "timeMs":time,
        "prompts":[{"type":"point","position":[x,0.5],"polarity":"positive"}]
    })).unwrap();
    let scene = segment(display_ms, 54.0 / 160.0);
    let ui = segment(3250.0, 106.0 / 160.0);
    assert_eq!(scene["sourceMs"], 1750.0);
    assert_eq!(ui["sourceMs"], 2750.0);
    if std::env::var_os("OCTAVIUS_AUDIT_REQUIRE_NEURAL").is_some() {
        for (result, left) in [(&scene, 34usize), (&ui, 86usize)] {
            assert_eq!(result["backendId"], "onnx:sam2.1-tiny-video");
            let pixels = result["matteR8"].as_array().unwrap();
            let (mut intersection, mut union) = (0usize, 0usize);
            for y in 0..96 {
                for x in 0..160 {
                    let expected = (left..left + 40).contains(&x) && (24..72).contains(&y);
                    let actual = pixels[y * 160 + x].as_u64().unwrap() > 127;
                    intersection += usize::from(expected && actual);
                    union += usize::from(expected || actual);
                }
            }
            let iou = intersection as f64 / union as f64;
            println!("native IPC neural mask at x={left} IoU={iou:.4}");
            assert!(iou >= 0.65, "native neural mask IoU {iou:.4}");
        }
    }
    assert_eq!(ui["width"], scene["width"]);
    assert_eq!(ui["height"], scene["height"]);
    let a = ui["matteR8"].as_array().unwrap();
    let b = scene["matteR8"].as_array().unwrap();
    let different = a.iter().zip(b).filter(|(x,y)| x != y).count();
    println!("audit_mask_source_time display={display_ms} source={source_ms} size={}x{} differing_pixels={different}",
        ui["width"], ui["height"]);
    let capture = std::fs::read_to_string(std::env::var_os("OCTAVIUS_AUDIT_MASK_CAPTURE").unwrap()).unwrap();
    let rows: Vec<Vec<&str>> = capture.lines().map(|line| line.split_whitespace().collect()).collect();
    assert_eq!(rows.len(), 2, "both frames must be decoded");
    assert_eq!(rows[0][0], "2250");
    assert_eq!(rows[1][0], "3250");
    assert_ne!(rows[0][4], rows[1][4], "decoded image identity must differ");
    println!("audit_mask_decoded {capture}");
}

fn harness() -> (tauri::App<tauri::test::MockRuntime>, tauri::WebviewWindow<tauri::test::MockRuntime>) {
    let state = AppState::new();
    {
        let mut store = state.store.lock();
        let track = store.project.tracks.values().find(|t| t.name == "V1").unwrap().id.clone();
        for (id, from, to, trim_from, trim_to) in [
            ("a", 0.0, 2000.0, 0.0, 4700.0), ("b", 2000.0, 4000.0, 1500.0, 4000.0)] {
            let clip: Clip = serde_json::from_value(json!({"id":id,"type":"video",
                "trackId":track,"name":id,"display":{"from":from,"to":to},
                "trim":{"from":trim_from,"to":trim_to}})).unwrap();
            store.project.clips.insert(id.into(), clip);
            store.project.tracks.get_mut(&track).unwrap().clip_ids.push(id.into());
        }
        store.project.transitions.insert("tr1".into(), Transition { id:"tr1".into(),
            kind:"cross-dissolve".into(), outgoing_clip_id:"a".into(), incoming_clip_id:Some("b".into()),
            placement:TransitionPlacement::Between, duration_ms:1000.0, alignment:TransitionAlignment::Center,
            easing:TransitionEasing::Linear, params:HashMap::new(), reverse:false,
            handles:TransitionHandles::default() });
        if std::env::var_os("OCTAVIUS_AUDIT_KEYFRAMES").is_some() || std::env::var_os("OCTAVIUS_AUDIT_TOOLBAR").is_some() || std::env::var_os("OCTAVIUS_AUDIT_EFFECTS").is_some() {
            store.project.ui.selection = vec!["a".into()];
            store.project.ui.playhead_time = 1000.0;
        }
        if std::env::var_os("OCTAVIUS_AUDIT_EFFECTS").is_some() {
            store.project.clips.get_mut("a").unwrap().details["src"]=json!("audit://synthetic-video");
        }
        if let Some(path)=std::env::var_os("OCTAVIUS_AUDIT_VOLUME_SOURCE") {
            store.project.clips.get_mut("a").unwrap().details["src"]=json!(path.to_string_lossy());
        }
        if std::env::var_os("OCTAVIUS_AUDIT_CURVE").is_some() {
            store.project.keyframes_by_clip.insert("a".into(), json!({
                "positionX":{"property":"positionX","defaultValue":0,
                    "keyframes":[{"id":"seed","time":0,"value":0,"interpolation":"linear"}]}
            }));
        }
        if let Some(dir) = std::env::var_os("OCTAVIUS_AUDIT_SOURCE_DIR") {
            let dir = std::path::PathBuf::from(dir);
            *state.assets_base.lock() = dir.clone();
            for id in ["asset-A", "asset-B"] {
                let probe = json!({"streams":[{"index":0,"kind":"audio","codec":"pcm_s16le",
                    "channels":1,"sampleRate":48000,"default":true}]});
                let asset: MediaAsset = serde_json::from_value(json!({
                    "id":id,"name":id,"kind":"audio","duration":1.0,"fps":25.0,
                    "nativePath":dir.join("source.wav"),"probe":probe
                })).unwrap();
                store.project.media_assets.push(asset);
                if std::env::var_os("OCTAVIUS_AUDIT_SOURCE_EDIT").is_some() {
                    let upload: UploadedFile = serde_json::from_value(json!({
                        "id":id,"fileName":id,"filePath":dir.join("source.wav"),
                        "fileSize":96044,"contentType":"audio/wav","type":"audio",
                        "objectUrl":"","status":"ready","createdAt":0,"duration":1.0,
                        "nativePath":dir.join("source.wav"),"probe":probe
                    })).unwrap();
                    store.project.uploads.push(upload);
                }
            }
        }
    }
    if let Some(path)=std::env::var_os("OCTAVIUS_AUDIT_VOLUME_SOURCE") {
        let path=std::path::PathBuf::from(path);
        let snapshot=serde_json::from_value(json!({"version":1,"evaluator_version":1,"scene_revision":1,
            "id":"volume-audit","fps":30.0,"width":640,"height":360,"duration_ms":4700.0,
            "start_frame":0,"end_frame":141,"total_frames":141,"tracks":[{"id":"a1","type":"audio"}],
            "clips":[{"id":"a","type":"audio","track_id":"a1","display":{"from":0.0,"to":4700.0},
                "trim":{"from":0.0,"to":4700.0},"details":{"src":path,"nativePath":path,"volume":100.0}}]})).unwrap();
        let session=octavius_playback::audio_session::AudioSession::create_from_snapshot(
            snapshot,path.parent().unwrap(),0.0).unwrap();
        *state.audio_session.lock()=Some(session);
    }
    let app = tauri::test::mock_builder()
        .invoke_handler(crate::app::octavius_registered_commands!())
        .manage(state).build(tauri::test::mock_context(tauri::test::noop_assets())).unwrap();
    let view = tauri::WebviewWindowBuilder::new(&app, "main", Default::default()).build().unwrap();
    (app, view)
}

#[test]
#[ignore]
fn imported_footage_metadata_ipc() {
    let dir=std::path::PathBuf::from(std::env::var_os("OCTAVIUS_AUDIT_IMPORT_DIR").unwrap());
    let (app,view)=harness();
    app.state::<AppState>().store.lock().replace_project(octavius_core::model::create_empty_project("Format audit"));
    *app.state::<AppState>().assets_base.lock()=dir.parent().unwrap().join("managed");
    for entry in std::fs::read_dir(dir).unwrap() {
        let path=entry.unwrap().path();
        let result=invoke(&view,"octavius_import_media",json!({"path":path})).unwrap();
        let id=result["id"].as_str().unwrap();
        let state=app.state::<AppState>();
        let store=state.store.lock();
        let asset=store.project.media_assets.iter().find(|a| a.id==id).unwrap();
        let project=serde_json::to_value(&store.project).unwrap();
        let reopened: octavius_core::model::Project=serde_json::from_value(project).unwrap();
        assert_eq!(asset.probe,reopened.media_assets.iter().find(|a| a.id==id).unwrap().probe);
        println!("audit_import_format {} {}",path.file_name().unwrap().to_string_lossy(),
            serde_json::to_string(&asset.probe).unwrap());
    }
    let path=std::path::PathBuf::from(std::env::var_os("OCTAVIUS_AUDIT_IMPORT_DIR").unwrap())
        .parent().unwrap().join("qualification.octavius");
    let state=app.state::<AppState>();
    let before=state.store.lock().project.media_assets.clone();
    *state.current_project_path.lock()=Some(path.clone());
    let receipt=invoke(&view,"octavius_project_save_current",json!({})).unwrap();
    assert!(receipt["bytes"].as_u64().unwrap()>0);
    let (reopened,_)=octavius_app::persistence_ops::load_project_from_file(&path).unwrap();
    for asset in before {
        assert_eq!(asset.probe,reopened.media_assets.iter().find(|a| a.id==asset.id).unwrap().probe);
    }
    let token=state.project_io_caps.lock().issue(path,ProjectIoOperation::Load).token;
    let loaded=invoke(&view,"octavius_project_load",json!({"token":token})).unwrap();
    let loaded_project: octavius_core::model::Project=serde_json::from_value(loaded["project"].clone()).unwrap();
    for asset in reopened.media_assets {
        assert_eq!(asset.probe,loaded_project.media_assets.iter().find(|a| a.id==asset.id).unwrap().probe);
    }
    println!("audit_project_file: saved and reopened all imported probes");
}

#[test]
fn fenced_transition_roundtrip() {
    let (app, view) = harness();
    let events = Arc::new(Mutex::new(Vec::<Value>::new()));
    let sink = events.clone();
    let listener = app.listen("octavius://project-changed", move |event| {
        sink.lock().unwrap().push(serde_json::from_str(event.payload()).unwrap());
    });
    let envelope = invoke(&view, "octavius_project_envelope", json!({})).unwrap();
    let args = json!({"transactionId":"00000000-0000-4000-8000-000000000001",
        "expectedFence":envelope["fence"], "command":{"type":"UPDATE_TRANSITION",
        "payload":{"transitionId":"tr1","changes":{"durationMs":500.0}}}});
    let result = invoke(&view, "octavius_dispatch_fenced", args.clone()).unwrap();
    assert_eq!(result["applied"], true);
    assert_eq!(result["receipt"]["outcome"], "committed");
    assert_eq!(result["fence"]["revision"], 1);
    let replay = invoke(&view, "octavius_dispatch_fenced", args.clone()).unwrap();
    assert_eq!(replay["receipt"], result["receipt"]);
    let mut stale = args.clone();
    stale["transactionId"] = json!("00000000-0000-4000-8000-000000000002");
    assert!(invoke(&view, "octavius_dispatch_fenced", stale).is_err());
    let status = invoke(&view, "octavius_transaction_status",
        json!({"transactionId":args["transactionId"]})).unwrap();
    let lookup: octavius_app::dispatch_fenced::ReceiptLookup =
        serde_json::from_value(status.clone()).unwrap();
    assert!(matches!(lookup, octavius_app::dispatch_fenced::ReceiptLookup::Found(_)));
    let after = invoke(&view, "octavius_project_envelope", json!({})).unwrap();
    let decoded: octavius_app::dispatch_fenced::ProjectEnvelope =
        serde_json::from_value(after).unwrap();
    assert_eq!(decoded.project.transitions["tr1"].duration_ms, 500.0);
    let frame = octavius_playback::scene::evaluate_scene(&decoded.project, 1875.0);
    let incoming = frame.clips.iter().find(|c| c.clip_id == "b").unwrap().transition_opacity;
    assert!((incoming - 0.25).abs() < 0.00001);
    let batch = json!({"transactionId":"00000000-0000-4000-8000-000000000003",
        "expectedFence":result["fence"], "commands":[
            {"type":"UPDATE_TRANSITION","payload":{"transitionId":"tr1","changes":{"reverse":true}}},
            {"type":"UPDATE_TRANSITION","payload":{"transitionId":"tr1","changes":{"easing":"ease-in"}}}
        ]});
    let committed = invoke(&view, "octavius_dispatch_batch_fenced", batch.clone()).unwrap();
    assert_eq!(committed["applied"], true);
    assert_eq!(committed["fence"]["revision"], 2);
    let batch_replay = invoke(&view, "octavius_dispatch_batch_fenced", batch).unwrap();
    assert_eq!(batch_replay["receipt"], committed["receipt"]);
    let latest: octavius_app::dispatch_fenced::ProjectEnvelope = serde_json::from_value(
        invoke(&view, "octavius_project_envelope", json!({})).unwrap()).unwrap();
    assert!(latest.project.transitions["tr1"].reverse);
    let path = std::env::temp_dir().join(format!("octavius-ipc-audit-{}.octavius", std::process::id()));
    assert!(!path.exists(), "refuse to overwrite an existing file");
    octavius_app::persistence_ops::save_project_to_file(&latest.project, &path).unwrap();
    let reopened = octavius_app::persistence_ops::load_project_only(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(reopened.transitions["tr1"].duration_ms, 500.0);
    assert!(reopened.transitions["tr1"].reverse);
    let seen = events.lock().unwrap();
    println!("fence={:?} receipt={:?} status={} incoming={} events={:?} reopened_ms={}",
        result["fence"], result["receipt"]["outcome"], status, incoming, *seen,
        reopened.transitions["tr1"].duration_ms);
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0]["revision"], 1);
    assert_eq!(seen[1]["revision"], 2);
    drop(seen);
    app.unlisten(listener);
}

// Verify the native correction contract through registered IPC, independently
// of the current toolbar's missing temporary-ID mapping.
#[test]
#[ignore]
fn split_identity_receipt() {
    let (_app, view) = harness();
    let envelope = invoke(&view, "octavius_project_envelope", json!({})).unwrap();
    let args = json!({"transactionId":"00000000-0000-4000-8000-000000000011",
        "expectedFence":envelope["fence"],"command":{"type":"SPLIT_CLIP",
        "payload":{"clipId":"a","splitTimeMs":1000.0,
        "temporaryIds":{"left":"temp-left","right":"temp-right"}}}});
    let split = invoke(&view, "octavius_dispatch_fenced", args.clone()).unwrap();
    println!("split={split}");
    assert_eq!(split["applied"], true);
    let mappings = split["receipt"]["idMappings"].as_array().unwrap();
    assert_eq!(mappings.len(), 2);
    let mapped = |id: &str| mappings.iter().find(|m| m["temporaryId"] == id)
        .unwrap()["authoritativeId"].as_str().unwrap().to_owned();
    let left = mapped("temp-left");
    let right = mapped("temp-right");
    let replay = invoke(&view, "octavius_dispatch_fenced", args).unwrap();
    assert_eq!(replay["receipt"], split["receipt"]);
    let after = invoke(&view, "octavius_project_envelope", json!({})).unwrap();
    assert!(after["project"]["clips"].get(&left).is_some());
    assert!(after["project"]["clips"].get(&right).is_some());
    let delete = invoke(&view, "octavius_dispatch_fenced", json!({
        "transactionId":"00000000-0000-4000-8000-000000000012",
        "expectedFence":split["fence"],"command":{"type":"DELETE_CLIP",
        "payload":{"clipIds":[right]}}})).unwrap();
    assert_eq!(delete["applied"], true);
    let after = invoke(&view, "octavius_project_envelope", json!({})).unwrap();
    let project: octavius_app::dispatch_fenced::ProjectEnvelope = serde_json::from_value(after).unwrap();
    assert!(project.project.clips.contains_key(&left));
    assert!(!project.project.clips.contains_key(&right));
    let path = std::env::temp_dir().join(format!("octavius-split-ipc-audit-{}.octavius", std::process::id()));
    assert!(!path.exists());
    octavius_app::persistence_ops::save_project_to_file(&project.project, &path).unwrap();
    let reopened = octavius_app::persistence_ops::load_project_only(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert!(reopened.clips.contains_key(&left));
    assert!(!reopened.clips.contains_key(&right));
    println!("mapped split replay, authoritative delete and reopen verified");
}

// Reproduces the stale-close ownership defect using registered open and
// close commands. No audio device is started.
#[test]
#[ignore]
fn source_close_stale_audio() {
    let (app, view) = harness();
    let state = app.state::<AppState>();
    let dir = std::env::temp_dir().join(format!("octavius-source-close-audit-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let wav = dir.join("source.wav");
    let samples = 48_000u32;
    let bytes = samples * 2;
    let mut data = Vec::new();
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&(36 + bytes).to_le_bytes());
    data.extend_from_slice(b"WAVEfmt ");
    data.extend_from_slice(&16u32.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&48_000u32.to_le_bytes());
    data.extend_from_slice(&96_000u32.to_le_bytes());
    data.extend_from_slice(&2u16.to_le_bytes());
    data.extend_from_slice(&16u16.to_le_bytes());
    data.extend_from_slice(b"data");
    data.extend_from_slice(&bytes.to_le_bytes());
    data.resize(data.len() + bytes as usize, 0);
    std::fs::write(&wav, data).unwrap();
    *state.assets_base.lock() = dir.clone();
    {
        let mut store = state.store.lock();
        for id in ["asset-A", "asset-B"] {
            let asset: MediaAsset = serde_json::from_value(json!({
                "id":id,"name":id,"kind":"audio","duration":1.0,"fps":25.0,
                "nativePath":wav
            })).unwrap();
            store.project.media_assets.push(asset);
        }
    }
    let open = |id| invoke(&view, "octavius_source_open", json!({"assetId":id})).unwrap();
    let a = open("asset-A");
    let b = open("asset-B");
    assert_eq!(a["audioAvailable"], true);
    assert_eq!(b["audioAvailable"], true);
    let stale = a["sessionId"].as_str().unwrap();
    let current = b["sessionId"].as_str().unwrap();
    assert_ne!(stale, current);
    assert!(state.source_audio_session.lock().is_some());
    let response = invoke(&view, "octavius_source_close", json!({"sessionId":stale})).unwrap();
    let audio_present = state.source_audio_session.lock().is_some();
    let owner = state.source_monitor.lock().audio_session_id.clone();
    println!("open A={a:?} B={b:?} stale close={response:?} current_owner={owner:?} audio_present={audio_present}");
    assert_eq!(owner.as_deref(), Some(current));
    assert!(!audio_present, "expected to reproduce disposal of current audio");
    let resolved = dir.canonicalize().unwrap();
    assert_eq!(resolved.parent().unwrap(), std::env::temp_dir().canonicalize().unwrap());
    assert_eq!(resolved.file_name().unwrap(), format!("octavius-source-close-audit-{}", std::process::id()).as_str());
    std::fs::remove_dir_all(resolved).unwrap();
}

// Opens the real default output with a generated all-zero WAV. No microphone
// is opened and no system volume settings are changed.
#[test]
#[ignore]
fn silent_device_clock() {
    use octavius_playback::audio_session::AudioSession;
    use std::time::{Duration, Instant};
    let dir = std::env::temp_dir().join(format!("octavius-silent-device-audit-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let wav = dir.join("silence.wav");
    let bytes = 48_000u32 * 4 * 12;
    let mut data = Vec::with_capacity(44 + bytes as usize);
    data.extend_from_slice(b"RIFF");
    data.extend_from_slice(&(36 + bytes).to_le_bytes());
    data.extend_from_slice(b"WAVEfmt ");
    data.extend_from_slice(&16u32.to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&2u16.to_le_bytes());
    data.extend_from_slice(&48_000u32.to_le_bytes());
    data.extend_from_slice(&192_000u32.to_le_bytes());
    data.extend_from_slice(&4u16.to_le_bytes());
    data.extend_from_slice(&16u16.to_le_bytes());
    data.extend_from_slice(b"data");
    data.extend_from_slice(&bytes.to_le_bytes());
    data.resize(44 + bytes as usize, 0);
    if std::env::var_os("OCTAVIUS_AUDIT_AUDIO_SIGNAL").is_some() {
        for frame in 0..48_000usize * 12 {
            let t = frame as f64 / 48_000.0;
            let sample = (0.04 * 32767.0 * (std::f64::consts::TAU * (400.0 * t + 20.0 * t * t)).sin()) as i16;
            let offset = 44 + frame * 4;
            data[offset..offset + 2].copy_from_slice(&sample.to_le_bytes());
            data[offset + 2..offset + 4].copy_from_slice(&sample.to_le_bytes());
        }
    }
    std::fs::write(&wav, data).unwrap();
    let snapshot: ner_protocol::snapshot::ExportSnapshot = serde_json::from_value(json!({
        "version":1,"evaluator_version":1,"scene_revision":1,"id":"silent-device-audit",
        "fps":30.0,"width":1920,"height":1080,"duration_ms":12000.0,
        "start_frame":0,"end_frame":360,"total_frames":360,
        "tracks":[{"id":"a1","type":"audio"}],
        "clips":[{"id":"silence","type":"audio","track_id":"a1",
          "display":{"from":0.0,"to":12000.0},"trim":{"from":0.0,"to":12000.0},
          "details":{"src":wav,"nativePath":wav,"volume":100.0}}]
    })).unwrap();
    let mut session = AudioSession::create_from_snapshot(snapshot, &dir, 0.0).unwrap();
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let wave = if std::env::var_os("OCTAVIUS_AUDIT_AUDIO_MIXED").is_some() {
        let stop = stop.clone();
        let wav = wav.clone();
        Some(std::thread::spawn(move || {
            let mut passes = 0;
            let cancelled = || stop.load(std::sync::atomic::Ordering::Acquire);
            while !cancelled() {
                match ner_audio::analysis::channel_waveform::decode_range_to_channel_waveform(
                    &wav, 0.0, 12.0, 1000, &cancelled) {
                    Ok(level) => { assert!(!level.buckets.is_empty()); passes += 1; },
                    Err(_) if cancelled() => break,
                    Err(e) => panic!("waveform analysis failed: {e}"),
                }
            }
            passes
        }))
    } else { None };
    if std::env::var_os("OCTAVIUS_AUDIT_AUDIO_SIGNAL").is_some() {
        use std::io::Write;
        println!("AUDIT_SIGNAL_START");
        std::io::stdout().flush().unwrap();
    }
    session.play();
    let start = Instant::now();
    for _ in 0..50 {
        std::thread::sleep(Duration::from_millis(200));
        let stats = session.stream_stats();
        println!("silent_play wall_ms={} playhead_ms={:.3} clock_ms={:?} device={} callbacks={} underruns={} buffering={}",
            start.elapsed().as_millis(), session.playhead_ms(), session.clock_playhead_ms(),
            stats.device_status, stats.callback_count, stats.underruns, stats.buffering);
    }
    let stats = session.stream_stats();
    session.pause();
    stop.store(true, std::sync::atomic::Ordering::Release);
    if let Some(wave) = wave { println!("concurrent_waveform_passes={}", wave.join().unwrap()); }
    let paused = session.playhead_ms();
    std::thread::sleep(Duration::from_millis(200));
    println!("paused before={paused:.3} after={:.3} device_clock={:?}", session.playhead_ms(), session.clock_playhead_ms());
    session.seek_ms(5000.0);
    println!("paused_seek requested=5000 playhead_ms={:.3} device_clock={:?}", session.playhead_ms(), session.clock_playhead_ms());
    session.play();
    std::thread::sleep(Duration::from_millis(800));
    let resumed = session.stream_stats();
    println!("resumed playhead_ms={:.3} clock_ms={:?} device={} callbacks={} underruns={}",
        session.playhead_ms(), session.clock_playhead_ms(), resumed.device_status, resumed.callback_count, resumed.underruns);
    session.pause();
    drop(session);
    let resolved = dir.canonicalize().unwrap();
    assert_eq!(resolved.parent().unwrap(), std::env::temp_dir().canonicalize().unwrap());
    assert_eq!(resolved.file_name().unwrap(), format!("octavius-silent-device-audit-{}", std::process::id()).as_str());
    std::fs::remove_dir_all(resolved).unwrap();
    assert_eq!(stats.device_status, 1, "default output failed to open");
    assert!(stats.callback_count > 0, "no device callbacks observed");
}

// Started explicitly by the mounted-panel runner. The pipe carries only
// framed audit messages; each invoke still goes through Tauri dispatch.
#[test]
#[ignore]
fn fenced_ui_server() {
    let (app, view) = harness();
    let path = std::path::PathBuf::from(std::env::var_os("OCTAVIUS_AUDIT_PROJECT_PATH").unwrap());
    assert!(!path.exists(), "refuse to overwrite an existing file");
    let respond = |rpc: Option<Value>| {
        let state = app.state::<AppState>();
        let store = state.store.lock();
        octavius_app::persistence_ops::save_project_to_file(&store.project, &path).unwrap();
        let reopened = octavius_app::persistence_ops::load_project_only(&path).unwrap();
        let t = &reopened.transitions["tr1"];
        let scene = |ms| {
            let frame = octavius_playback::scene::evaluate_scene(&store.project, ms);
            frame.clips.iter().map(|c| json!({"id":c.clip_id,"opacity":c.transition_opacity}))
                .collect::<Vec<_>>()
        };
        let keyframe_x = if std::env::var_os("OCTAVIUS_AUDIT_KEYFRAMES").is_some() || std::env::var_os("OCTAVIUS_AUDIT_EFFECTS").is_some() {
            let frame = octavius_playback::scene::evaluate_scene(&store.project, 1000.0);
            frame.clips.iter().find(|c| c.clip_id == "a").map(|c| c.transform.x)
        } else { None };
        let midpoint_x = if std::env::var_os("OCTAVIUS_AUDIT_CURVE").is_some() {
            let frame = octavius_playback::scene::evaluate_scene(&store.project, 500.0);
            frame.clips.iter().find(|c| c.clip_id == "a").map(|c| c.transform.x)
        } else { None };
        let evaluated_adjustments = if std::env::var_os("OCTAVIUS_AUDIT_EFFECTS").is_some() {
            let frame = octavius_playback::scene::evaluate_scene(&store.project, 1000.0);
            frame.clips.iter().find(|c| c.clip_id == "a").map(|c| {
                c.effects.iter().map(|e| json!({"kind":e.kind,"brightness":e.params.brightness,
                    "contrast":e.params.contrast,"saturation":e.params.saturation,"blur":e.params.blur_radius}))
                    .collect::<Vec<_>>()
            })
        } else { None };
        let evaluated_geometry = if std::env::var_os("OCTAVIUS_AUDIT_EFFECTS").is_some() {
            let frame = octavius_playback::scene::evaluate_scene(&store.project, 1000.0);
            let tail = octavius_playback::scene::evaluate_scene(&store.project, 2100.0);
            let tail_source = tail.clips.iter().find(|c|c.clip_id=="a")
                .and_then(|c|c.media.as_ref().map(|m|m.local_time_ms));
            frame.clips.iter().find(|c| c.clip_id == "a").map(|c| {
                json!({"opacity":c.compositing.opacity,"sourceMs":c.media.as_ref().map(|m|m.local_time_ms),
                    "sourceAt2100":tail_source,
                    "crop":c.crop.as_ref().map(|v|json!({"left":v.left,"right":v.right,"top":v.top,"bottom":v.bottom}))})
            })
        } else { None };
        let source_owner = if std::env::var_os("OCTAVIUS_AUDIT_SOURCE_DIR").is_some() {
            state.source_monitor.lock().audio_session_id.clone()
        } else { None };
        let reply = json!({"applied":rpc.as_ref().and_then(|r| r.get("applied")),
            "rpc":rpc,"project":store.project,"fence":store.fence(),
            "reopenedKeyframes":reopened.keyframes_by_clip,
            "reopenedClips": if std::env::var_os("OCTAVIUS_AUDIT_SOURCE_EDIT").is_some() || std::env::var_os("OCTAVIUS_AUDIT_TOOLBAR").is_some() || std::env::var_os("OCTAVIUS_AUDIT_EFFECTS").is_some() {
                serde_json::to_value(&reopened.clips).unwrap()
            } else { Value::Null },
            "reopenedTracks": if std::env::var_os("OCTAVIUS_AUDIT_EFFECTS").is_some() {
                serde_json::to_value(&reopened.tracks).unwrap()
            } else { Value::Null },
            "reopenedAssets": if std::env::var_os("OCTAVIUS_AUDIT_SOURCE_RANGE").is_some() {
                serde_json::to_value(&reopened.media_assets).unwrap()
            } else { Value::Null },
            "evaluatedXAt1000Ms":keyframe_x,
            "evaluatedAdjustments":evaluated_adjustments,
            "evaluatedGeometry":evaluated_geometry,
            "audioSessionProbe":std::env::var_os("OCTAVIUS_AUDIT_VOLUME_SOURCE").is_some(),
            "audioPanProbe":std::env::var_os("OCTAVIUS_AUDIT_PAN").is_some(),
            "evaluatedXAt500Ms":midpoint_x,
            "sourceOwner":source_owner,
            "sourceSwitch":std::env::var_os("OCTAVIUS_AUDIT_SOURCE_SWITCH").is_some(),
            "receipt":rpc.as_ref().and_then(|r| r.get("receipt")),
            "reopenedDurationMs":t.duration_ms,"reopenedAlignment":t.alignment,
            "reopenedEasing":t.easing,"reopenedReverse":t.reverse,
            "evaluatedClips":scene(1875.0),"evaluatedAt2250Ms":scene(2250.0)});
        println!("\nOCTAVIUS_AUDIT_JSON {}", reply);
        io::stdout().flush().unwrap();
    };
    respond(None);
    for line in io::stdin().lock().lines() {
        let message: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let cmd = message["invoke"].as_str().unwrap();
        let result = if cmd=="audit_audio_capture" {
            let state=app.state::<AppState>();
            let mut guard=state.audio_session.lock();
            let session=guard.as_mut().expect("audit audio session");
            session.arm_transport(true);
            if message["args"]["live"].as_bool()!=Some(true) {
                session.seek_ms(0.0);
            } else {
                // Let the live parameter slew settle before measuring the ring.
                let _=session.render_into(2,4800);
            }
            let samples=session.render_into(2,4800);
            let rms=(samples.iter().map(|v|(*v as f64).powi(2)).sum::<f64>()/samples.len() as f64).sqrt();
            let channel_rms=|channel:usize| (samples.chunks_exact(2).map(|v|(v[channel] as f64).powi(2)).sum::<f64>() / (samples.len()/2) as f64).sqrt();
            session.arm_transport(false);
            Ok(json!({"auditAudioRms":rms,"leftRms":channel_rms(0),"rightRms":channel_rms(1),"samples":samples.len()}))
        } else { invoke(&view, cmd, message["args"].clone()) };
        let result = match result {
            Ok(value) => value,
            Err(error) => json!({"auditIpcError":error}),
        };
        respond(Some(result));
    }
    std::fs::remove_file(path).unwrap();
}
