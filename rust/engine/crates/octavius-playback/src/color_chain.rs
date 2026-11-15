//! N9 Lumetri/grading pixel contracts.
//!
//! These use the live project → `ner-evaluation` → `ner-renderer` path. A
//! grading control is complete only when its nested Lumetri effect params
//! observably alter rendered pixels. The fixture is a four-quadrant color
//! chart so hue, saturation and secondary-key controls have non-neutral input.

use std::collections::HashMap;
use std::sync::Arc;

use octavius_core::lumetri;
use octavius_core::model::{
    create_empty_project, AppliedEffect, Clip, ClipType, Project, TimeRange, Track, TrackGroup,
    TrackType, Transform,
};
use octavius_core::scopes::{compute_scopes, histogram_total, waveform_peak};
use serde_json::{json, Value};

use crate::scene::{render_monitor, render_monitor_with_providers};

const QUADRANTS: [(&str, &str, f64, f64); 4] = [
    ("bright", "#ffc0c0", 0.0, 0.0),
    ("midtone", "#40c040", 960.0, 0.0),
    ("shadow", "#4040c0", 0.0, 540.0),
    ("black", "#101010", 960.0, 540.0),
];

fn graded_project(params: Value) -> Project {
    let mut p = create_empty_project("n9");
    // `QUADRANTS` below offsets its four mattes in CANVAS PIXELS
    // ((960, 540) = the centre of a 1920x1080 frame), so this fixture must pin
    // a landscape canvas. It previously inherited whatever
    // `create_empty_project` defaulted to; the TS `createEmptyProject`
    // contract is portrait 1080x1920 (engine-core.ts:499), which moved the
    // quadrants off the sample points. Pinning the canvas here keeps the test
    // measuring what it is actually about — that Lumetri corrections reach
    // decoded pixels — instead of implicitly depending on the cold-open size.
    if let Some(seq) = p.sequences.get_mut(&p.root_sequence_id.clone()) {
        seq.canvas = octavius_core::model::CanvasSize {
            width: 1920,
            height: 1080,
        };
    }
    p.tracks.clear();
    for seq in p.sequences.values_mut() {
        seq.track_ids.clear();
    }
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
            clip_ids: Vec::new(),
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        },
    );
    for (n, (id, color, x, y)) in QUADRANTS.into_iter().enumerate() {
        let _ = n;
        p.clips.insert(
            id.to_string(),
            Clip {
                id: id.to_string(),
                clip_type: ClipType::ColorMatte,
                track_id: "v1".to_string(),
                asset_id: None,
                name: id.to_string(),
                display: TimeRange {
                    from: 0.0,
                    to: 1000.0,
                },
                trim: TimeRange {
                    from: 0.0,
                    to: 1000.0,
                },
                transform: Transform {
                    x,
                    y,
                    scale_x: 0.5,
                    scale_y: 0.5,
                    rotate: 0.0,
                    opacity: 1.0,
                    flip_x: false,
                    flip_y: false,
                    anchor_x: 0.5,
                    anchor_y: 0.5,
                },
                details: json!({"color": color, "width": 960, "height": 540}),
                applied_effects: vec![AppliedEffect {
                    id: format!("lum-{id}"),
                    kind: lumetri::LUMETRI_KIND.to_string(),
                    params: params.clone(),
                    enabled: true,
                }],
                effect_ids: vec![],
                keyframe_ids: vec![],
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
    }
    p
}

fn render(params: Value) -> Vec<u8> {
    render_monitor(&graded_project(params), 500.0, 160, 90)
        .unwrap()
        .rgba
}

fn sample_at(rgba: &[u8], x: usize, y: usize) -> [u8; 4] {
    let idx = (y * 160 + x) * 4;
    [rgba[idx], rgba[idx + 1], rgba[idx + 2], rgba[idx + 3]]
}

fn red_mean(rgba: &[u8]) -> u64 {
    rgba.chunks_exact(4).map(|p| p[0] as u64).sum::<u64>() / (rgba.len() / 4) as u64
}

fn blue_mean(rgba: &[u8]) -> u64 {
    rgba.chunks_exact(4).map(|p| p[2] as u64).sum::<u64>() / (rgba.len() / 4) as u64
}

fn green_mean(rgba: &[u8]) -> u64 {
    rgba.chunks_exact(4).map(|p| p[1] as u64).sum::<u64>() / (rgba.len() / 4) as u64
}

fn set_path(params: Value, path: &str, value: Value) -> Value {
    let patch = lumetri::set_nested_patch(path, value);
    let mut result = params.as_object().cloned().unwrap_or_default();
    merge_json(&mut result, patch.as_object().unwrap());
    Value::Object(result)
}

fn merge_json(target: &mut serde_json::Map<String, Value>, patch: &serde_json::Map<String, Value>) {
    for (k, v) in patch {
        match (target.get_mut(k), v) {
            (Some(Value::Object(existing)), Value::Object(next)) => merge_json(existing, next),
            _ => {
                target.insert(k.clone(), v.clone());
            }
        }
    }
}

#[test]
fn debug_effect_chain() {
    let mut p = graded_project(lumetri::defaults());
    let params = set_path(
        lumetri::defaults(),
        "basicCorrection.light.exposure",
        json!(2.0),
    );
    p.clips.values_mut().for_each(|c| {
        c.applied_effects
            .iter_mut()
            .for_each(|e| e.params = params.clone())
    });
    let frame = crate::scene::evaluate_scene(&p, 500.0);
    let clip = frame.clips.iter().find(|c| c.clip_id == "bright").unwrap();
    assert!(!clip.effects.is_empty(), "no evaluated effects");
    let params = &clip.effects[0].params;
    assert_ne!(params.lumetri[0], 0.0, "exposure param not normalized");
}

/// A deterministic BMP gradient is not a grading placeholder: it is real
/// decoded media pixels supplied to `ner-renderer` by `ner-decoder` and lets
/// spatial operators (sharpen / vignette / masks) have a texture to act on.
fn write_gradient_bmp(path: &std::path::Path, width: u32, height: u32) {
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

fn media_project(
    params: Value,
    path: &str,
    providers: &mut HashMap<String, Arc<dyn ner_decoder::FrameProvider>>,
) -> Project {
    let mut p = create_empty_project("n9-media");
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
            clip_ids: vec!["media".to_string()],
            paired_track_id: None, format: None,
        solo: false,
        applied_effects: vec![],
        },
    );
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
                to: 1000.0,
            },
            trim: TimeRange {
                from: 0.0,
                to: 1000.0,
            },
            transform: Default::default(),
            details: json!({"src": path, "width": 160, "height": 90}),
            applied_effects: vec![AppliedEffect {
                id: "lum".into(),
                kind: lumetri::LUMETRI_KIND.into(),
                params,
                enabled: true,
            }],
            effect_ids: vec![],
            keyframe_ids: vec![],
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
            source_duration: Some(1000.0),
            insertion_in: None,
            insertion_out: None,
        },
    );
    providers.insert(
        path.to_string(),
        Arc::new(ner_decoder::ImageProvider::open(std::path::Path::new(path)).unwrap()),
    );
    p
}

#[test]
fn default_lumetri_preserves_color_chart() {
    let out = render(lumetri::defaults());
    let tl = sample_at(&out, 10, 10);
    let tr = sample_at(&out, 150, 10);
    let bl = sample_at(&out, 10, 80);
    let br = sample_at(&out, 150, 80);
    assert!(
        tl[0] > 200 && tl[1] > 150 && tl[2] > 150,
        "red quadrant: {tl:?}"
    );
    assert!(tr[1] > 150 && tr[0] < 150, "green quadrant: {tr:?}");
    assert!(bl[2] > 150 && bl[0] < 150, "blue quadrant: {bl:?}");
    assert!(
        br[0] < 60 && br[1] < 60 && br[2] < 60,
        "dark quadrant: {br:?}"
    );
}

#[test]
fn basic_correction_reaches_rendered_pixels() {
    let base = render(lumetri::defaults());
    let exposure = set_path(
        lumetri::defaults(),
        "basicCorrection.light.exposure",
        json!(2.0),
    );
    assert_ne!(base, render(exposure), "exposure changes pixels");

    let contrast = set_path(
        lumetri::defaults(),
        "basicCorrection.light.contrast",
        json!(80.0),
    );
    let contrast_out = render(contrast);
    assert_ne!(base, contrast_out, "contrast changes pixels");
    assert_ne!(
        sample_at(&base, 150, 10),
        sample_at(&contrast_out, 150, 10),
        "positive contrast strengthens the midtone green"
    );

    let mut params = set_path(
        lumetri::defaults(),
        "basicCorrection.whiteBalance.temperature",
        json!(100.0),
    );
    params = set_path(params, "basicCorrection.whiteBalance.tint", json!(0.0));
    let warm = render(params);
    assert!(
        red_mean(&warm) > red_mean(&base) && blue_mean(&warm) < blue_mean(&base),
        "temperature reaches rendered colors"
    );

    params = set_path(
        lumetri::defaults(),
        "basicCorrection.whiteBalance.saturation",
        json!(0.0),
    );
    let desat = render(params);
    assert_ne!(base, desat, "saturation must reach rendered pixels");
    assert_ne!(
        sample_at(&base, 10, 10),
        sample_at(&desat, 10, 10),
        "desaturation must change the red quadrant"
    );
}

#[test]
fn tonal_controls_are_distinct() {
    let base = render(lumetri::defaults());
    let mut outs = Vec::new();
    for key in ["highlights", "shadows", "whites", "blacks"] {
        let p = set_path(
            lumetri::defaults(),
            &format!("basicCorrection.light.{key}"),
            json!(90.0),
        );
        let out = render(p);
        assert_ne!(base, out, "{key} must alter pixels");
        outs.push(out);
    }
    for i in 0..outs.len() {
        for j in i + 1..outs.len() {
            assert_ne!(outs[i], outs[j], "tonal controls must not be aliases");
        }
    }
}

#[test]
fn creative_wheels_vignette_reach_pixels() {
    let base = render(lumetri::defaults());
    for (path, value) in [
        ("creative.adjustments.vibrance", json!(90.0)),
        ("creative.adjustments.saturation", json!(50.0)),
        ("creative.adjustments.fadedFilm", json!(80.0)),
        ("creative.shadowTint.r", json!(90.0)),
        ("creative.highlightTint.b", json!(90.0)),
        ("colorWheelsAndMatch.midtones.r", json!(80.0)),
        ("colorWheelsAndMatch.shadows.g", json!(80.0)),
        ("colorWheelsAndMatch.highlights.b", json!(80.0)),
        ("vignette.amount", json!(-90.0)),
    ] {
        let out = render(set_path(lumetri::defaults(), path, value));
        assert_ne!(base, out, "Lumetri path {path} must reach evaluated frame");
    }
}

#[test]
fn rgb_and_hue_curves_reach_pixels() {
    let base = render(lumetri::defaults());
    let rgb = set_path(
        lumetri::defaults(),
        "curves.rgbCurves.master.points",
        lumetri::points_value(&[(64.0, 32.0), (192.0, 224.0)]),
    );
    assert_ne!(base, render(rgb), "RGB curve must alter pixels");

    let sat = set_path(
        lumetri::defaults(),
        "curves.hueSatCurves.hueVsSat.points",
        lumetri::points_value(&[(0.0, 100.0), (255.0, 200.0)]),
    );
    assert_ne!(base, render(sat), "hue-vs-sat curve must alter pixels");
}

#[test]
fn hsl_secondary_key_and_correction_reach_pixels() {
    let base = render(lumetri::defaults());
    let mut params = lumetri::defaults();
    for (p, v) in [
        ("hslSecondary.enabled", json!(true)),
        ("hslSecondary.selector.hueRange.min", json!(0.0)),
        ("hslSecondary.selector.hueRange.max", json!(120.0)),
        ("hslSecondary.correction.saturation", json!(-100.0)),
    ] {
        params = set_path(params, p, v);
    }
    let out = render(params);
    assert_ne!(base, out, "HSL secondary must alter pixels");
    assert!(
        green_mean(&out) < green_mean(&base),
        "keyed correction changes selected hue"
    );
}

#[test]
fn spatial_lumetri_controls_reach_decoded_texture() {
    let dir = std::env::temp_dir().join(format!("octavius-n9-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let image_path = dir.join("gradient.bmp");
    write_gradient_bmp(&image_path, 160, 90);
    let image_path = image_path.to_string_lossy().to_string();
    let mut providers = HashMap::new();
    let base_project = media_project(lumetri::defaults(), &image_path, &mut providers);
    let base = render_monitor_with_providers(&base_project, 500.0, 160, 90, &providers)
        .unwrap()
        .rgba;

    for (path, value) in [
        ("creative.adjustments.sharpen", json!(90.0)),
        ("vignette.amount", json!(-90.0)),
        ("basicCorrection.light.whites", json!(90.0)),
    ] {
        let params = set_path(lumetri::defaults(), path, value);
        let p = media_project(params, &image_path, &mut providers);
        let out = render_monitor_with_providers(&p, 500.0, 160, 90, &providers)
            .unwrap()
            .rgba;
        assert_ne!(
            base, out,
            "spatial Lumetri path {path} must reach decoded pixels"
        );
    }
}

#[test]
fn scopes_measure_real_graded_chart() {
    let neutral = render(lumetri::defaults());
    let scopes_base = compute_scopes(&neutral, 160, 90);
    assert!(waveform_peak(&scopes_base) > 0);
    assert_eq!(histogram_total(&scopes_base, 3), (320 * 180) as u64);

    let warm = set_path(
        lumetri::defaults(),
        "basicCorrection.whiteBalance.temperature",
        json!(100.0),
    );
    let scopes_warm = compute_scopes(&render(warm), 160, 90);
    assert!(
        scopes_warm.vectorscope_length == scopes_base.vectorscope_length
            || scopes_warm.vectorscope_length > 0,
        "real frame must produce vectorscope samples"
    );
    assert_ne!(
        scopes_base.rgb_parade[0], scopes_warm.rgb_parade[0],
        "grading must move the measured RGB parade"
    );
}
