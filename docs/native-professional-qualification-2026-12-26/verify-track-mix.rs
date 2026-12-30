use octavius_playback::audio_chain::*;
use serde_json::json;
fn main() {
    let dir=temp_assets("track-flags");
    let samples=synthesize_sine(200.0,48000,440.0,880.0,0.1);
    write_wav(&dir.join("tone.wav"),&samples,48000,2).unwrap();
    let mut p=project_with_audio_clip(&dir,"tone.wav",200.0,json!({"src":"tone.wav","volume":100}));
    let single=render_project_audio(&p,&dir).unwrap();
    let mut t=p.tracks["a1"].clone();
    t.id="a2".into();t.name="A2".into();t.order=1;t.clip_ids=vec!["c2".into()];
    p.tracks.insert("a2".into(),t);
    let root=p.root_sequence_id.clone();
    p.sequences.get_mut(&root).unwrap().track_ids.push("a2".into());
    let mut c=p.clips["c1"].clone();c.id="c2".into();c.track_id="a2".into();
    p.clips.insert("c2".into(),c);
    let rms=|v:&[f32]|(v.iter().map(|x|f64::from(*x).powi(2)).sum::<f64>()/v.len() as f64).sqrt();
    let compare=|name:&str,p:&octavius_core::model::Project,expected:f64| {
        let out=render_project_audio(p,&dir).unwrap();
        let ratio=if out.is_empty(){0.0}else{rms(&out)/rms(&single)};
        println!("{name}: rms_ratio={ratio:.6} samples={}",out.len());
        assert!((ratio-expected).abs()<0.002,"{name} expected {expected}");
    };
    assert!(rms(&single)>0.01);
    compare("both",&p,2.0);
    p.tracks.get_mut("a1").unwrap().muted=true;
    compare("mute a1",&p,1.0);
    p.tracks.get_mut("a1").unwrap().muted=false;
    p.tracks.get_mut("a2").unwrap().solo=true;
    compare("solo a2",&p,1.0);
    p.tracks.get_mut("a2").unwrap().muted=true;
    compare("solo a2 muted",&p,0.0);
    let snapshot=project_to_audio_snapshot(&p);
    let mut streamed=Vec::new();
    let stats=ner_audio::AudioMixer::new(48000,2).render_audio_streaming(
        &snapshot,&dir,Some((0,6,30,1)),1024,&||false,
        &mut |chunk| {streamed.extend_from_slice(chunk);Ok(())}
    ).unwrap();
    println!("muted export range: frames={} samples={} failures={:?}",
        stats.frames_written,streamed.len(),stats.failures);
    assert_eq!(streamed.len(),19200);
    assert!(streamed.iter().all(|v|*v==0.0));
    assert!(stats.failures.is_empty());
    p.tracks.get_mut("a2").unwrap().muted=false;
    p.tracks.get_mut("a2").unwrap().solo=false;
    p.tracks.get_mut("a1").unwrap().hidden=true;
    let hidden=render_project_audio(&p,&dir).unwrap();
    println!("hidden a1: rms_ratio={} samples={}",if hidden.is_empty(){0.0}else{rms(&hidden)/rms(&single)},hidden.len());
    // The public session tap reads the prepared live-session mix at the cursor.
    // Session creation does not open an audio device.
    let tap=|label:&str,project:&octavius_core::model::Project| {
        let session=octavius_playback::audio_session::AudioSession::create(project,&dir).unwrap();
        let t=session.tap(4800,64,0);
        println!("session {label}: clips={} has_signal={} rms_db={}",session.clip_count(),t.has_signal,t.rms_db);
        (session.clip_count(),t.has_signal,t.rms_db)
    };
    let hidden_tap=tap("hidden a1",&p);
    assert_eq!(hidden_tap.0,2);
    assert!(hidden_tap.1);
    p.tracks.get_mut("a1").unwrap().hidden=false;
    let both_tap=tap("both",&p);
    assert!((hidden_tap.2-both_tap.2).abs()<0.01);
    p.tracks.get_mut("a1").unwrap().muted=true;
    let mute_tap=tap("mute a1",&p);
    assert_eq!(mute_tap.0,1);
    assert!((both_tap.2-mute_tap.2-6.0206).abs()<0.05);
    p.tracks.get_mut("a1").unwrap().muted=false;
    p.tracks.get_mut("a2").unwrap().solo=true;
    let solo_tap=tap("solo a2",&p);
    assert_eq!(solo_tap.0,1);
    assert!((solo_tap.2-mute_tap.2).abs()<0.05);
}
