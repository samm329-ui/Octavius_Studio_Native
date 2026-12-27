use octavius_app::dispatch::Store;
use octavius_core::{commands::EditorCommand, model::*};
use serde_json::{json, Value};
use std::{collections::HashMap, io::{self, BufRead, Write}, path::PathBuf};

fn main() {
    let path = PathBuf::from(std::env::args_os().nth(1).unwrap());
    let mut store = Store::new("panel audit");
    let track = store.project.tracks.values().find(|t| t.name == "V1").unwrap().id.clone();
    for (id, from, to, trim_from, trim_to) in [("a",0.0,2000.0,0.0,4700.0),("b",2000.0,4000.0,1500.0,4000.0)] {
        let clip: Clip = serde_json::from_value(json!({"id":id,"type":"video","trackId":track,"name":id,
            "display":{"from":from,"to":to},"trim":{"from":trim_from,"to":trim_to}})).unwrap();
        store.project.clips.insert(id.into(),clip);
        store.project.tracks.get_mut(&track).unwrap().clip_ids.push(id.into());
    }
    store.project.transitions.insert("tr1".into(), Transition { id:"tr1".into(), kind:"cross-dissolve".into(),
        outgoing_clip_id:"a".into(), incoming_clip_id:Some("b".into()), placement:TransitionPlacement::Between,
        duration_ms:1000.0, alignment:TransitionAlignment::Center, easing:TransitionEasing::Linear,
        params:HashMap::new(), reverse:false, handles:TransitionHandles::default() });
    let respond = |store: &Store, applied: Option<bool>, rpc: Option<Value>| {
        octavius_app::persistence_ops::save_project_to_file(&store.project,&path).unwrap();
        let reopened = octavius_app::persistence_ops::load_project_only(&path).unwrap();
        let frame = octavius_playback::scene::evaluate_scene(&store.project,1875.0);
        let clips: Vec<_> = frame.clips.iter().map(|c| json!({"id":c.clip_id,"opacity":c.transition_opacity})).collect();
        let active = octavius_playback::scene::evaluate_scene(&store.project,2250.0);
        let active_clips: Vec<_> = active.clips.iter().map(|c| json!({"id":c.clip_id,"opacity":c.transition_opacity})).collect();
        let answer = json!({"applied":applied,"rpc":rpc,"project":store.project,"reopenedDurationMs":reopened.transitions["tr1"].duration_ms,
            "reopenedAlignment":reopened.transitions["tr1"].alignment,
            "reopenedEasing":reopened.transitions["tr1"].easing,"reopenedReverse":reopened.transitions["tr1"].reverse,
            "evaluatedClips":clips,"evaluatedAt2250Ms":active_clips});
        println!("{}",serde_json::to_string(&answer).unwrap());
        io::stdout().flush().unwrap();
    };
    respond(&store,None,None);
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let parsed: Value = serde_json::from_str(&line).unwrap();
        if let Some(method) = parsed.get("invoke").and_then(Value::as_str) {
            use octavius_app::dispatch_fenced::ReceiptOutcome;
            let args = &parsed["args"];
            match method {
                "octavius_project_envelope" => {
                    respond(&store,None,Some(json!({"fence":store.fence(),"project":store.project})));
                },
                "octavius_dispatch_fenced" => {
                    let tx = serde_json::from_value(args["transactionId"].clone()).unwrap();
                    let fence = serde_json::from_value(args["expectedFence"].clone()).unwrap();
                    let cmd = serde_json::from_value(args["command"].clone()).unwrap();
                    let receipt = store.dispatch_fenced(tx,fence,cmd).unwrap();
                    let applied = receipt.outcome == ReceiptOutcome::Committed;
                    let rpc = json!({"applied":applied,"fence":store.fence(),"receipt":receipt,"changed":[]});
                    respond(&store,Some(applied),Some(rpc));
                },
                _ => panic!("unexpected audit invoke {method}"),
            }
            continue;
        }
        let command: EditorCommand = serde_json::from_value(parsed).unwrap();
        let applied = store.dispatch(command);
        respond(&store,Some(applied),None);
    }
}
