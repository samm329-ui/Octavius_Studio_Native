use octavius_core::{model::*, commands::EditorCommand, reduce};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

struct SolidFrame([u8; 4]);
impl ner_decoder::FrameProvider for SolidFrame {
    fn dimensions(&self) -> (u32, u32) { (64, 36) }
    fn get_frame(&self, time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
        Ok(ner_decoder::VideoFrame {
            width: 64, height: 36, data: self.0.repeat(64 * 36),
            pts_ms: time_ms, synthetic: false,
        })
    }
}

fn linear_to_srgb_byte(x: f64) -> u8 {
    let v = if x <= 0.0031308 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
    (255.0 * v).round() as u8
}

fn main() {
    let mut p = create_empty_project("transition qualification");
    for sequence in p.sequences.values_mut() {
        sequence.canvas.width = 64;
        sequence.canvas.height = 36;
    }
    let track = p.tracks.values().find(|t| t.name == "V1").unwrap().id.clone();
    for (id, from, to, trim_from, trim_to) in [
        ("a", 0.0, 2000.0, 0.0, 4700.0),
        ("b", 2000.0, 4000.0, 1500.0, 4000.0),
    ] {
        let clip: Clip = serde_json::from_value(json!({
            "id":id, "type":"video", "trackId":track, "name":id,
            "display":{"from":from,"to":to}, "trim":{"from":trim_from,"to":trim_to},
            "details":{"src":format!("{id}.mp4"),"width":64,"height":36}
        })).unwrap();
        p.clips.insert(id.into(), clip);
        p.tracks.get_mut(&track).unwrap().clip_ids.push(id.into());
    }
    p.transitions.insert("tr1".into(), Transition {
        id:"tr1".into(), kind:"cross-dissolve".into(), outgoing_clip_id:"a".into(),
        incoming_clip_id:Some("b".into()), placement:TransitionPlacement::Between,
        duration_ms:1000.0, alignment:TransitionAlignment::Center,
        easing:TransitionEasing::Linear, params:HashMap::new(), reverse:false,
        handles:TransitionHandles::default(),
    });
    let sample = |p: &Project| {
        let frame = octavius_playback::scene::evaluate_scene(p, 1875.0);
        let mut values: Vec<_> = frame.clips.iter().map(|c|
            (c.clip_id.clone(), c.transition_opacity)).collect();
        values.sort_by(|a,b| a.0.cmp(&b.0));
        values
    };
    let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::from([
        ("a.mp4".into(), Arc::new(SolidFrame([255, 0, 0, 255])) as Arc<dyn ner_decoder::FrameProvider>),
        ("b.mp4".into(), Arc::new(SolidFrame([0, 0, 255, 255])) as Arc<dyn ner_decoder::FrameProvider>),
    ]);
    let render = |p: &Project| {
        let frame = octavius_playback::scene::render_monitor_with_providers(p, 1875.0, 64, 36, &providers).unwrap();
        assert_eq!((frame.width, frame.height), (64, 36));
        frame.rgba
    };
    let before = sample(&p);
    let pixels_before = render(&p);
    let cmd: EditorCommand = serde_json::from_value::<EditorCommand>(json!({
        "type":"UPDATE_TRANSITION", "payload":{"transitionId":"tr1", "changes":{"durationMs":500.0}}
    }) as Value).unwrap();
    assert!(reduce(&mut p, cmd));
    assert_eq!(p.transitions["tr1"].duration_ms, 500.0);
    let after = sample(&p);
    let pixels_after = render(&p);
    let center = (18 * 64 + 32) * 4;
    println!("center_rgba_before={:?} after={:?}", &pixels_before[center..center+4], &pixels_after[center..center+4]);
    assert_ne!(pixels_before, pixels_after, "duration must affect rendered pixels");
    for (label, pixels, progress) in [("before", &pixels_before, 0.375), ("after", &pixels_after, 0.25)] {
        let expected = [linear_to_srgb_byte(1.0 - progress), 0, linear_to_srgb_byte(progress), 255];
        let actual = &pixels[center..center+4];
        println!("{label} linear_dissolve_reference={expected:?} actual={actual:?}");
        assert!(expected[0] as i16 - actual[0] as i16 > 10, "expected the demonstrated red attenuation");
        assert!((expected[2] as i16 - actual[2] as i16).abs() <= 2);
        if std::env::var_os("OCTAVIUS_PROBE_GPU").is_some() {
            let a = [255, 0, 0, 255].repeat(64 * 36);
            let b = [0, 0, 255, 255].repeat(64 * 36);
            let gpu = ner_gpu::render_transition_probe_with_frames(
                "ocx-cross-dissolve", progress, &HashMap::new(), &a, &b, 64, 36
            ).expect("GPU transition probe");
            let center_gpu = &gpu[center..center+4];
            println!("{label} isolated_gpu={center_gpu:?}");
            for channel in 0..4 {
                assert!((center_gpu[channel] as i16 - expected[channel] as i16).abs() <= 2);
            }
        }
    }
    println!("time_ms=1875 before={before:?} after={after:?} duration_ms={}", p.transitions["tr1"].duration_ms);
    assert_ne!(before, after, "duration must affect evaluated transition");
    let path = std::path::PathBuf::from(std::env::args().nth(1).unwrap());
    octavius_app::persistence_ops::save_project_to_file(&p, &path).unwrap();
    let reopened = octavius_app::persistence_ops::load_project_only(&path).unwrap();
    assert_eq!(reopened.transitions["tr1"].duration_ms, 500.0);
    let restored = sample(&reopened);
    println!("reopened={restored:?} duration_ms={}", reopened.transitions["tr1"].duration_ms);
    assert_eq!(after, restored);
    assert_eq!(pixels_after, render(&reopened), "reopened pixels must match");
    let white: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::from([
        ("a.mp4".into(), Arc::new(SolidFrame([255; 4])) as Arc<dyn ner_decoder::FrameProvider>),
        ("b.mp4".into(), Arc::new(SolidFrame([255; 4])) as Arc<dyn ner_decoder::FrameProvider>),
    ]);
    let same = octavius_playback::scene::render_monitor_with_providers(&p, 1875.0, 64, 36, &white).unwrap();
    println!("identical_white_inputs_center={:?} expected=[255,255,255,255]", &same.rgba[center..center+4]);
    assert!(same.rgba[center] < 245, "identical inputs expose the attenuation");
}
