//! Audit-only native store transport for the mounted Audio Lab panel.
use octavius_app::{dispatch::Store, dispatch_fenced::ReceiptOutcome};
use octavius_core::{commands::EditorCommand, model::Clip};
use serde_json::{json,Value};
use std::io::{self,BufRead,Write};

fn main() {
    let path=std::path::PathBuf::from(std::env::var_os("OCTAVIUS_AUDIT_PROJECT_PATH").unwrap());
    assert!(!path.exists());
    let mut store=Store::new("Audio Lab mounted audit");
    let track=store.project.tracks.values().find(|t|t.name=="A1").unwrap().id.clone();
    let effects=if std::env::var_os("OCTAVIUS_LAB_EFFECTS").is_some() { json!([
        {"id":"eq","kind":"parametric-eq","enabled":true,"params":{"hpfEnable":true,"hpfFreq":1200}},
        {"id":"comp","kind":"compressor","enabled":true,"params":{}},
        {"id":"nr-off","kind":"noise-reduction","enabled":false,"params":{}},
        {"id":"reverb","kind":"reverb","enabled":true,"params":{}}
    ]) } else { json!([]) };
    let clip:Clip=serde_json::from_value(json!({"id":"voice","type":"audio","trackId":track,
        "assetId":"original","name":"voice","display":{"from":5000,"to":7000},
        "trim":{"from":1000,"to":3000},"appliedEffects":effects,
        "details":{"nativePath":"source.wav","src":"source.wav"}})).unwrap();
    store.project.clips.insert("voice".into(),clip);
    store.project.tracks.get_mut(&track).unwrap().clip_ids.push("voice".into());
    let respond=|store:&Store,rpc:Option<Value>| {
        octavius_app::persistence_ops::save_project_to_file(&store.project,&path).unwrap();
        let reopened=octavius_app::persistence_ops::load_project_only(&path).unwrap();
        let times=|p:&octavius_core::model::Project| [5000.0,5500.0,6500.0,6999.0].iter().map(|t|
            octavius_playback::scene::active_clips_at(p,*t).iter().find(|c|c.clip_id=="voice").unwrap().source_ms
        ).collect::<Vec<_>>();
        println!("{}",json!({"project":store.project,"fence":store.fence(),"rpc":rpc,
            "reopenedClip":reopened.clips["voice"],"liveSourceMs":times(&store.project),"reopenedSourceMs":times(&reopened)}));
        io::stdout().flush().unwrap();
    };
    respond(&store,None);
    for line in io::stdin().lock().lines() {
        let msg:Value=serde_json::from_str(&line.unwrap()).unwrap();
        let args=&msg["args"];
        let rpc=match msg["invoke"].as_str().unwrap() {
            "audit_switch_project" => {
                let mut incoming=store.project.clone();
                incoming.id="incoming-project".into(); incoming.name="Incoming project".into();
                let c=incoming.clips.get_mut("voice").unwrap();
                c.asset_id=Some("incoming-asset".into()); c.trim.from=0.0; c.trim.to=2000.0;
                c.details=json!({"nativePath":"incoming.wav","src":"incoming.wav"});
                store.replace_project(incoming);
                json!({"project":store.project,"fence":store.fence()})
            },
            "octavius_project_envelope" => json!({"fence":store.fence(),"project":store.project}),
            "octavius_dispatch_batch_fenced" => {
                let tx=serde_json::from_value(args["transactionId"].clone()).unwrap();
                let fence=serde_json::from_value(args["expectedFence"].clone()).unwrap();
                let commands:Vec<EditorCommand>=serde_json::from_value(args["commands"].clone()).unwrap();
                let receipt=store.dispatch_batch_fenced(tx,fence,commands).unwrap();
                json!({"applied":receipt.outcome==ReceiptOutcome::Committed,"fence":store.fence(),"receipt":receipt,"changed":[]})
            },
            method=>panic!("unexpected audit invoke {method}"),
        };
        respond(&store,Some(rpc));
    }
}
