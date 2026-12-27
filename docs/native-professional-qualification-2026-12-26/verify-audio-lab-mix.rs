//! Compare source, stale-trim bake and reset-trim bake through the native mixer.
use ner_audio::AudioMixer;
use ner_protocol::snapshot::ExportSnapshot;
use serde_json::json;
use std::path::Path;

fn render(path:&Path,from:f64,to:f64,eq:bool)->Vec<f32> {
    let effects=if eq {json!([{"id":"eq","kind":"parametric-eq","enabled":true,
        "params":{"hpfEnable":true,"hpfFreq":1200}}])} else {json!([])};
    let snapshot:ExportSnapshot=serde_json::from_value(json!({"version":1,"evaluator_version":1,
        "scene_revision":1,"id":"lab-mix","fps":30.0,"width":1920,"height":1080,
        "duration_ms":2000.0,"start_frame":0,"end_frame":60,"total_frames":60,
        "tracks":[{"id":"a1","type":"audio"}],"clips":[{"id":"voice","type":"audio",
        "track_id":"a1","display":{"from":0.0,"to":2000.0},"trim":{"from":from,"to":to},
        "applied_effects":effects,
        "details":{"src":path.to_string_lossy(),"nativePath":path.to_string_lossy(),"volume":100.0}}]})).unwrap();
    let mut output=Vec::new();
    let stats=AudioMixer::new(48_000,2).render_audio_streaming(&snapshot,Path::new("."),None,1024,
        &||false,&mut |chunk|{output.extend_from_slice(chunk);Ok(())}).unwrap();
    println!("render trim={from}..{to} samples={} failures={:?}",output.len(),stats.failures);
    output
}
fn main() {
    let original=std::path::PathBuf::from(std::env::args_os().nth(1).unwrap());
    let baked=std::path::PathBuf::from(std::env::args_os().nth(2).unwrap());
    let reference=render(&original,1000.0,3000.0,false);
    let stale=render(&baked,1000.0,3000.0,false);
    let reset=render(&baked,0.0,2000.0,false);
    assert_eq!(reference.len(),192_000); assert_eq!(stale.len(),96_000); assert_eq!(reset.len(),reference.len());
    let error=|samples:&[f32]| (samples.iter().zip(&reference).map(|(a,b)|f64::from(a-b).powi(2)).sum::<f64>()/reference.len() as f64).sqrt();
    let stale_error=error(&stale); let reset_error=error(&reset);
    let shifted_error=(stale.iter().zip(&reference[96_000..]).map(|(a,b)|f64::from(a-b).powi(2)).sum::<f64>()/stale.len() as f64).sqrt();
    println!("stale_prefix_rms_error={stale_error:.9} shifted_reference_rms_error={shifted_error:.9} reset_rms_error={reset_error:.9} missing_samples={}",reference.len()-stale.len());
    assert!(shifted_error<0.0001);
    assert!(stale_error>0.01 && reset_error<0.0001);
    let authored=render(&original,1000.0,3000.0,true);
    let removed=render(&baked,0.0,2000.0,false);
    let retained=render(&baked,0.0,2000.0,true);
    let eq_error=|v:&[f32]| (v.iter().zip(&authored).map(|(a,b)|f64::from(a-b).powi(2)).sum::<f64>()/authored.len() as f64).sqrt();
    println!("removed_eq_rms_error={:.9} retained_eq_rms_error={:.9}",eq_error(&removed),eq_error(&retained));
    assert!(eq_error(&removed)>0.01 && eq_error(&retained)<0.0001);
}
