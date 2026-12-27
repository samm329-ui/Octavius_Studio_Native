//! Audit-only native reducer and persistence probe for the Audio Lab Apply payload.
use octavius_app::dispatch::Store;
use octavius_core::{commands::EditorCommand, model::Clip};
use serde_json::json;
use std::path::PathBuf;

fn main() {
    let project_path = PathBuf::from(std::env::args_os().nth(1).unwrap());
    if let Some(source) = std::env::args_os().nth(2) {
        let mixer=ner_audio::AudioMixer::new(48_000,2);
        let (decoded,start)=mixer.decode_audio_range(std::path::Path::new(&source),1000.0,Some(3000.0)).unwrap();
        assert_eq!((decoded.sample_rate,decoded.channels),(48_000,2));
        assert_eq!(decoded.samples.len(),48_000*2*2);
        let channels=(0..2).map(|c|decoded.samples.chunks_exact(2).map(|s|s[c]).collect()).collect();
        let buffer=octavius_audio_lab_core::AudioBuffer { sample_rate:48_000, channels };
        let processed=octavius_audio_lab_core::process::process_buffer(buffer,&serde_lab::json!({"master":false})).unwrap();
        assert_eq!(processed.cleaned.channels.len(),2);
        assert!(processed.cleaned.channels.iter().all(|c|c.len()==96_000));
        let bytes:Vec<u8>=(0..96_000).flat_map(|i| (0..2).flat_map({
            let cleaned=&processed.cleaned; move |c| cleaned.channels[c][i].to_le_bytes()
        })).collect();
        std::fs::write(project_path.with_extension("f32"),bytes).unwrap();
        println!("native_decode start_ms={} duration_secs={} frames={} processed_duration_secs={}",
            start,decoded.duration_secs,decoded.samples.len()/2,processed.duration_sec);
    }
    for (label, from, to, reset) in [("trimmed", 1000.0, 3000.0, false),
        ("zero-start", 0.0, 2000.0, false), ("candidate", 1000.0, 3000.0, true)] {
        let mut store = Store::new("Audio Lab audit");
        let track = store.project.tracks.values().find(|t| t.name == "A1").unwrap().id.clone();
        let clip: Clip = serde_json::from_value(json!({"id":"voice", "type":"audio",
            "trackId":track, "assetId":"original", "name":"voice",
            "display":{"from":5000,"to":7000}, "trim":{"from":from,"to":to}})).unwrap();
        store.project.clips.insert("voice".into(), clip);
        store.project.tracks.get_mut(&track).unwrap().clip_ids.push("voice".into());
        // Mirrors the UPDATE_CLIP emitted by AudioLabPanel.confirmApply.
        let mut payload=json!({"clipId":"voice", "assetId":"baked", "appliedEffects":[],
            "details":{"src":"baked.wav", "nativePath":"baked.wav", "audioLab":{
                "state":{}, "sourceAssetId":"original", "bakedAssetId":"baked"}}});
        if reset { payload["trim"]=json!({"from":0,"to":to-from}); }
        let command: EditorCommand=serde_json::from_value(json!({"type":"UPDATE_CLIP","payload":payload})).unwrap();
        assert!(store.dispatch(command));
        octavius_app::persistence_ops::save_project_to_file(&store.project,&project_path).unwrap();
        let reopened=octavius_app::persistence_ops::load_project_only(&project_path).unwrap();
        for t in [5000.0,5500.0,6500.0,6999.0] {
            let live=octavius_playback::scene::active_clips_at(&store.project,t);
            let saved=octavius_playback::scene::active_clips_at(&reopened,t);
            let a=live.iter().find(|c|c.clip_id=="voice").unwrap().source_ms;
            let b=saved.iter().find(|c|c.clip_id=="voice").unwrap().source_ms;
            let expected=t-5000.0;
            assert_eq!(a,b);
            assert_eq!(a,expected+if reset {0.0} else {from});
            println!("{} timeline_ms={} baked_source_ms={} expected_baked_ms={} in_baked_range={}",
                label,t,a,expected,a<to-from);
        }
    }
}
