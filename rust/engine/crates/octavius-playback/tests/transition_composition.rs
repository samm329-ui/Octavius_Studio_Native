use octavius_core::model::*;
use serde_json::json;
use std::{collections::HashMap, sync::Arc};

struct Solid([u8; 4]);
impl ner_decoder::FrameProvider for Solid {
    fn dimensions(&self) -> (u32, u32) {
        (64, 36)
    }
    fn get_frame(&self, time_ms: f64) -> anyhow::Result<ner_decoder::VideoFrame> {
        Ok(ner_decoder::VideoFrame {
            width: 64,
            height: 36,
            data: self.0.repeat(64 * 36),
            pts_ms: time_ms,
            synthetic: false,
        })
    }
}

fn project() -> Project {
    let mut p = create_empty_project("paired dissolve");
    for sequence in p.sequences.values_mut() {
        sequence.canvas.width = 64;
        sequence.canvas.height = 36;
    }
    let track = p
        .tracks
        .values()
        .find(|t| t.name == "V1")
        .unwrap()
        .id
        .clone();
    for (id, from, to, trim_from, trim_to) in [
        ("a", 0.0, 2000.0, 0.0, 4700.0),
        ("b", 2000.0, 4000.0, 1500.0, 4000.0),
    ] {
        let clip: Clip = serde_json::from_value(json!({
            "id": id, "type": "video", "trackId": track, "name": id,
            "display": {"from": from, "to": to}, "trim": {"from": trim_from, "to": trim_to},
            "details": {"src": format!("{id}.mp4"), "width": 64, "height": 36}
        }))
        .unwrap();
        p.clips.insert(id.into(), clip);
        p.tracks.get_mut(&track).unwrap().clip_ids.push(id.into());
    }
    p.transitions.insert(
        "tr".into(),
        Transition {
            id: "tr".into(),
            kind: "cross-dissolve".into(),
            outgoing_clip_id: "a".into(),
            incoming_clip_id: Some("b".into()),
            placement: TransitionPlacement::Between,
            duration_ms: 1000.0,
            alignment: TransitionAlignment::Center,
            easing: TransitionEasing::Linear,
            params: HashMap::new(),
            reverse: false,
            handles: TransitionHandles::default(),
        },
    );
    p
}

fn srgb(linear: f64) -> u8 {
    let v = if linear <= 0.0031308 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (255.0 * v).round() as u8
}

#[test]
fn monitor_cross_dissolve_matches_linear_reference() {
    let p = project();
    for (a, b, expected) in [
        (
            [255, 0, 0, 255],
            [0, 0, 255, 255],
            [srgb(0.625), 0, srgb(0.375), 255],
        ),
        (
            [255, 255, 255, 255],
            [255, 255, 255, 255],
            [255, 255, 255, 255],
        ),
        ([255, 0, 0, 0], [0, 0, 255, 255], [0, 0, 255, 96]),
    ] {
        let providers: HashMap<String, Arc<dyn ner_decoder::FrameProvider>> = HashMap::from([
            (
                "a.mp4".into(),
                Arc::new(Solid(a)) as Arc<dyn ner_decoder::FrameProvider>,
            ),
            (
                "b.mp4".into(),
                Arc::new(Solid(b)) as Arc<dyn ner_decoder::FrameProvider>,
            ),
        ]);
        let frame =
            octavius_playback::scene::render_monitor_with_providers(&p, 1875.0, 64, 36, &providers)
                .unwrap();
        let center = (18 * 64 + 32) * 4;
        let actual = &frame.rgba[center..center + 4];
        println!("monitor a={a:?} b={b:?} expected={expected:?} actual={actual:?}");
        for c in 0..4 {
            assert!((actual[c] as i16 - expected[c] as i16).abs() <= 2);
        }
    }
}

#[test]
fn gpu_cross_dissolve_weights_straight_alpha() {
    if std::env::var_os("OCTAVIUS_TEST_GPU").is_none() {
        return;
    }
    for (a, b, expected) in [
        (
            [255, 0, 0, 255],
            [0, 0, 255, 255],
            [srgb(0.625), 0, srgb(0.375), 255],
        ),
        ([255, 0, 0, 0], [0, 0, 255, 255], [0, 0, 255, 96]),
        ([255, 0, 0, 0], [0, 255, 0, 0], [0, 0, 0, 0]),
    ] {
        let pixels = ner_gpu::render_transition_probe_with_frames(
            "ocx-cross-dissolve",
            0.375,
            &HashMap::new(),
            &a.repeat(64 * 36),
            &b.repeat(64 * 36),
            64,
            36,
        )
        .unwrap();
        println!(
            "gpu a={a:?} b={b:?} expected={expected:?} actual={:?}",
            &pixels[..4]
        );
        for c in 0..4 {
            assert!((pixels[c] as i16 - expected[c] as i16).abs() <= 2);
        }
    }
}
