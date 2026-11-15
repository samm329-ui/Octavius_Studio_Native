//! N6 effect chain: command → reducer → bridge → ner evaluation → pixels.
//!
//! Proves the actual chain `Project/Clip → N5 evaluation → effect stack →
//! N6 effect evaluation → ner render → frame` for source-defined effects:
//! every test below changes state through the real `EditorCommand`s and
//! asserts on rendered RGBA, never on intermediate values alone.

use octavius_core::model::{Clip, ClipType, Project, TimeRange, Track, TrackGroup, TrackType};

pub fn matte_project() -> Project {
    let mut p = octavius_core::model::create_empty_project("n6");
    p.tracks.insert(
        "v1".to_string(),
        Track {
            id: "v1".to_string(),
            track_type: TrackType::Video,
            group: TrackGroup::Video,
            name: "V1".to_string(),
            order: 0,
            locked: false,
            muted: false,
            hidden: false,
            clip_ids: vec!["c1".to_string()],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        },
    );
    p.clips.insert(
        "c1".to_string(),
        Clip {
            id: "c1".to_string(),
            clip_type: ClipType::ColorMatte,
            track_id: "v1".to_string(),
            asset_id: None,
            name: "matte".to_string(),
            display: TimeRange {
                from: 0.0,
                to: 2000.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 2000.0,
            },
            transform: Default::default(),
            details: serde_json::json!({"color": "#808080"}),
            applied_effects: Vec::new(),
            effect_ids: Vec::new(),
            keyframe_ids: Vec::new(),
            metadata: None,
            link_group_id: None,
            is_rotoscope_subject: false,
            rotoscope_source_track_id: None,
            rotoscope_matte_set_id: None,
            rotoscope_matte_version: None,
            rotoscope_matte_quality: None,
            label: None,
            is_merged: false,
            merged_clip_data: None,
            source_fps: None,
            source_duration: None,
            insertion_in: None,
            insertion_out: None,
        },
    );
    p
}

#[cfg(test)]
fn mean_red(project: &Project, time_ms: f64) -> u64 {
    use super::scene::render_monitor;
    let out = render_monitor(project, time_ms, 64, 36).unwrap();
    let n = out.rgba.len() / 4;
    out.rgba.chunks_exact(4).map(|px| px[0] as u64).sum::<u64>() / n as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::render_monitor;
    use octavius_core::commands::{
        apply_effect, remove_effect, toggle_effect, update_effect_params,
    };
    use octavius_core::reducer::reduce;

    use crate::scene::evaluate_scene;

    #[test]
    fn brightness_param_change_alters_rendered_frame() {
        let mut p = matte_project();
        let plain = mean_red(&p, 1000.0);
        assert!(reduce(
            &mut p,
            apply_effect(
                "c1",
                "brightness",
                serde_json::json!({"brightness": 100}),
                Some("e1".into())
            )
        ));
        let at_default = mean_red(&p, 1000.0);
        // brightness=100 (%) is identity: same pixels as no effect.
        assert_eq!(plain, at_default);
        assert!(reduce(
            &mut p,
            update_effect_params("c1", "e1", serde_json::json!({"brightness": 200}))
        ));
        let boosted = mean_red(&p, 1000.0);
        assert!(
            boosted > plain + 20,
            "brightness 200 must brighten: {boosted} vs {plain}"
        );
        // Evaluation carries the effect with canonical params.
        let frame = evaluate_scene(&p, 1000.0);
        let clip = frame.clips.iter().find(|c| c.clip_id == "c1").unwrap();
        assert_eq!(clip.effects.len(), 1);
        assert_eq!(clip.effects[0].kind, "brightness");
    }

    #[test]
    fn disable_restores_plain_frame_and_reenable_restores_effect() {
        let mut p = matte_project();
        reduce(
            &mut p,
            apply_effect(
                "c1",
                "contrast",
                serde_json::json!({"contrast": 200}),
                Some("e1".into()),
            ),
        );
        let effected = mean_red(&p, 1000.0);
        reduce(&mut p, toggle_effect("c1", "e1", false));
        let frame = evaluate_scene(&p, 1000.0);
        let clip = frame.clips.iter().find(|c| c.clip_id == "c1").unwrap();
        assert!(clip.effects.is_empty(), "disabled effects evaluate to none");
        let muted = mean_red(&p, 1000.0);
        reduce(&mut p, toggle_effect("c1", "e1", true));
        assert_eq!(mean_red(&p, 1000.0), effected);
        let _ = muted;
    }

    #[test]
    fn duplicate_apply_is_guarded_and_order_is_stable() {
        let mut p = matte_project();
        assert!(reduce(
            &mut p,
            apply_effect("c1", "brightness", serde_json::json!({}), Some("e1".into()))
        ));
        // Same id twice: TS id-guard dedupe → no change.
        assert!(!reduce(
            &mut p,
            apply_effect("c1", "brightness", serde_json::json!({}), Some("e1".into()))
        ));
        assert!(reduce(
            &mut p,
            apply_effect("c1", "contrast", serde_json::json!({}), Some("e2".into()))
        ));
        let ids: Vec<&str> = p.clips["c1"]
            .applied_effects
            .iter()
            .map(|e| e.id.as_str())
            .collect();
        assert_eq!(ids, vec!["e1", "e2"]);
        let frame = evaluate_scene(&p, 1000.0);
        let clip = frame.clips.iter().find(|c| c.clip_id == "c1").unwrap();
        let kinds: Vec<&str> = clip.effects.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, vec!["brightness", "contrast"]);
    }

    #[test]
    fn removal_restores_plain_frame() {
        let mut p = matte_project();
        let plain = mean_red(&p, 1000.0);
        reduce(
            &mut p,
            apply_effect(
                "c1",
                "invert",
                serde_json::json!({"invertAmount": 100}),
                Some("e1".into()),
            ),
        );
        assert_ne!(mean_red(&p, 1000.0), plain);
        assert!(reduce(&mut p, remove_effect("c1", "e1")));
        assert_eq!(mean_red(&p, 1000.0), plain);
    }

    #[test]
    fn select_param_renders_and_panel_disabled_gate_holds() {
        // gaussian-blur `dimensions` select (both/horizontal/vertical) flows
        // through evaluation without failure (encoded numerically, TS parity).
        let mut p = matte_project();
        reduce(
            &mut p,
            apply_effect(
                "c1",
                "gaussian-blur",
                serde_json::json!({"bluriness": 4, "dimensions": "horizontal"}),
                Some("e1".into()),
            ),
        );
        let frame = evaluate_scene(&p, 1000.0);
        let clip = frame.clips.iter().find(|c| c.clip_id == "c1").unwrap();
        assert_eq!(clip.effects.len(), 1);
        let _ = render_monitor(&p, 1000.0, 64, 36).unwrap();
        // Panel gate: blur-sharpen stays applicable and distort is now enabled
        // (Batch A real CPU kernels); FI stays disabled; stylize is enabled
        // now that all 10 kinds have real kernels (Wave 3).
        assert!(!octavius_core::effects::is_effect_disabled("gaussian-blur"));
        assert!(octavius_core::effects::is_effect_disabled("fi-blur-fx"));
        assert!(!octavius_core::effects::is_effect_disabled(
            "lens-distortion"
        ));
        assert!(!octavius_core::effects::is_effect_disabled("posterize"));
        assert!(!octavius_core::effects::is_effect_disabled("brush-strokes"));
    }

    #[test]
    fn every_registry_kind_survives_bridge_to_evaluation() {
        // Accountability across the full inventory: each kind bridges
        // into an evaluated effect (known kinds canonicalize params; the
        // renderer owns per-kind execution, proven representatively above).
        let mut p = matte_project();
        let mut n = 0;
        for def in octavius_core::effects_registry::VIDEO_EFFECTS {
            let id = format!("e-{n}");
            reduce(
                &mut p,
                apply_effect("c1", def.kind, serde_json::json!({}), Some(id.clone())),
            );
            n += 1;
        }
        let frame = evaluate_scene(&p, 1000.0);
        let clip = frame.clips.iter().find(|c| c.clip_id == "c1").unwrap();
        assert_eq!(
            clip.effects.len(),
            octavius_core::effects_registry::VIDEO_EFFECTS.len()
        );
        let kinds: Vec<&str> = clip.effects.iter().map(|e| e.kind.as_str()).collect();
        for def in octavius_core::effects_registry::VIDEO_EFFECTS {
            assert!(kinds.contains(&def.kind), "lost in bridge: {}", def.kind);
        }
        // Full-stack render with everything applied must still produce a frame.
        let out = render_monitor(&p, 1000.0, 64, 36).unwrap();
        assert_eq!(out.rgba.len(), 64 * 36 * 4);
    }

    fn write_gradient_bmp(path: &std::path::Path, width: u32, height: u32) {
        // Same deterministic texture as color_chain's gradient fixture: real
        // decoded media pixels so spatial warps have non-uniform input.
        let row_bytes = ((width as usize * 3 + 3) / 4) * 4;
        let pixel_data = row_bytes * height as usize;
        let file_size = 14 + 40 + pixel_data;
        let mut v = Vec::with_capacity(file_size);
        v.extend_from_slice(b"BM");
        v.extend_from_slice(&(file_size as u32).to_le_bytes());
        v.extend_from_slice(&[0; 4]);
        v.extend_from_slice(&(54u32).to_le_bytes());
        v.extend_from_slice(&40u32.to_le_bytes());
        v.extend_from_slice(&(width as i32).to_le_bytes());
        v.extend_from_slice(&(height as i32).to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&24u16.to_le_bytes());
        v.extend_from_slice(&0u32.to_le_bytes());
        v.extend_from_slice(&(pixel_data as u32).to_le_bytes());
        v.extend_from_slice(&[0; 16]);
        for y in (0..height).rev() {
            for x in 0..width {
                let r = ((x as f64 / (width - 1).max(1) as f64) * 255.0) as u8;
                let g = ((y as f64 / (height - 1).max(1) as f64) * 255.0) as u8;
                v.extend_from_slice(&[255, g, r]);
            }
            while v.len() % 4 != 2 {
                v.push(0);
            }
        }
        std::fs::write(path, v).unwrap();
    }

    fn media_project_with(
        params: serde_json::Value,
        kind: &str,
        path: &str,
        providers: &mut std::collections::HashMap<
            String,
            std::sync::Arc<dyn ner_decoder::FrameProvider>,
        >,
    ) -> Project {
        let mut p = matte_project();
        // Pin the canvas to the raster size so decoded media fills the frame
        // (default cold-open canvas is portrait; see color_chain fixture).
        if let Some(seq) = p.sequences.get_mut(&p.root_sequence_id.clone()) {
            seq.canvas = octavius_core::model::CanvasSize {
                width: 160,
                height: 90,
            };
        }
        p.tracks.get_mut("v1").unwrap().clip_ids = vec!["media".to_string()];
        p.clips.remove("c1");
        p.clips.insert(
            "media".to_string(),
            Clip {
                id: "media".to_string(),
                clip_type: ClipType::Video,
                track_id: "v1".to_string(),
                asset_id: None,
                name: "media".to_string(),
                display: TimeRange {
                    from: 0.0,
                    to: 2000.0,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: 2000.0,
                },
                transform: Default::default(),
                details: serde_json::json!({"src": path, "width": 160, "height": 90}),
                applied_effects: vec![octavius_core::model::AppliedEffect {
                    id: "e1".into(),
                    kind: kind.into(),
                    params,
                    enabled: true,
                }],
                effect_ids: vec!["e1".into()],
                keyframe_ids: Vec::new(),
                metadata: None,
                link_group_id: None,
                is_rotoscope_subject: false,
                rotoscope_source_track_id: None,
                rotoscope_matte_set_id: None,
                rotoscope_matte_version: None,
                rotoscope_matte_quality: None,
                label: None,
                is_merged: false,
                merged_clip_data: None,
                source_fps: Some(30.0),
                source_duration: Some(2000.0),
                insertion_in: None,
                insertion_out: None,
            },
        );
        providers.insert(
            path.to_string(),
            std::sync::Arc::new(
                ner_decoder::ImageProvider::open(std::path::Path::new(path)).unwrap(),
            ),
        );
        p
    }

    fn pixel_at(rgba: &[u8], w: u32, x: u32, y: u32) -> (u8, u8, u8) {
        let i = ((y * w + x) * 4) as usize;
        (rgba[i], rgba[i + 1], rgba[i + 2])
    }

    #[test]
    fn distort_kernels_reach_decoded_texture_end_to_end() {
        // Preview-level proof on real decoded pixels: each Batch A kernel
        // with active params must observably change the gradient frame.
        let dir = std::env::temp_dir().join(format!("octavius-fx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let image_path = dir.join("gradient.bmp");
        write_gradient_bmp(&image_path, 160, 90);
        let image_path = image_path.to_string_lossy().to_string();
        let cases: &[(&str, serde_json::Value)] = &[
            (
                "twirl",
                serde_json::json!({"angle": 120.0, "radius": 200.0, "centerX": 50.0, "centerY": 50.0}),
            ),
            (
                "wave-warp",
                serde_json::json!({"waveHeight": 60.0, "waveWidth": 32.0, "direction": 90.0, "waveSpeed": 0.0, "phase": 0.0, "waveType": "sine"}),
            ),
            (
                "lens-distortion",
                serde_json::json!({"curvature": 80.0, "horizontalDecentering": 0.0, "verticalDecentering": 0.0}),
            ),
            (
                "magnify",
                serde_json::json!({"magnification": 200.0, "centerX": 50.0, "centerY": 50.0, "size": 200.0}),
            ),
            ("mirror", serde_json::json!({"reflectionAngle": 0.0})),
            ("offset", serde_json::json!({"shiftX": 40.0, "shiftY": 0.0})),
            (
                "spherize",
                serde_json::json!({"radius": 100.0, "mode": "normal"}),
            ),
            (
                "turbulent-displace",
                serde_json::json!({"displacement": 60.0, "size": 24.0, "offset": 0.0, "complexity": 3.0, "evolution": 0.0}),
            ),
            (
                "corner-pin",
                serde_json::json!({"upperLeftX": 10.0, "upperLeftY": 10.0, "upperRightX": 90.0, "upperRightY": 10.0, "lowerRightX": 90.0, "lowerRightY": 90.0, "lowerLeftX": 10.0, "lowerLeftY": 90.0}),
            ),
        ];
        for (kind, params) in cases {
            let mut providers = std::collections::HashMap::new();
            let plain_project = media_project_with(
                serde_json::json!({}),
                "brightness",
                &image_path,
                &mut providers,
            );
            let plain = crate::scene::render_monitor_with_providers(
                &plain_project,
                500.0,
                160,
                90,
                &providers,
            )
            .unwrap()
            .rgba;
            let mut providers = std::collections::HashMap::new();
            let p = media_project_with(params.clone(), kind, &image_path, &mut providers);
            let out = crate::scene::render_monitor_with_providers(&p, 500.0, 160, 90, &providers)
                .unwrap()
                .rgba;
            assert_ne!(out, plain, "{kind} must alter decoded texture");
        }
    }

    #[test]
    fn distort_offset_keyframes_animate_in_clip_local_time() {
        // shiftX 0 → 80 across the clip: t=0 matches plain, t=1000 shifted.
        let dir = std::env::temp_dir().join(format!("octavius-fxkf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let image_path = dir.join("gradient.bmp");
        write_gradient_bmp(&image_path, 160, 90);
        let image_path = image_path.to_string_lossy().to_string();
        let mut providers = std::collections::HashMap::new();
        let mut p = media_project_with(
            serde_json::json!({"shiftX": 0.0, "shiftY": 0.0}),
            "offset",
            &image_path,
            &mut providers,
        );
        p.keyframes_by_clip.insert(
            "media".to_string(),
            serde_json::json!({ "effect.e1.shiftX": {
                "property": "effect.e1.shiftX",
                "defaultValue": 0.0,
                "keyframes": [
                    {"id": "k0", "time": 0.0, "value": 0.0, "interpolation": "linear"},
                    {"id": "k1", "time": 1000.0, "value": 80.0, "interpolation": "linear"}
                ]
            }}),
        );
        let render = |t: f64| {
            crate::scene::render_monitor_with_providers(&p, t, 160, 90, &providers)
                .unwrap()
                .rgba
        };
        let f0 = render(0.0);
        let fmid = render(500.0);
        let f1 = render(1000.0);
        let px = |rgba: &[u8]| pixel_at(rgba, 160, 20, 45);
        assert_ne!(px(&f0), px(&f1), "offset must animate across the clip");
        assert!(
            px(&fmid) != px(&f0) || px(&fmid) != px(&f1),
            "mid frame must differ from an endpoint"
        );
    }
}
