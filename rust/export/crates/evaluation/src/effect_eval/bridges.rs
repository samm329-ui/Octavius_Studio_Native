use std::collections::HashMap;

use ner_protocol::snapshot::Effect;
use ner_snapshot::KeyframeTrack;

use super::params::{flatten_lumetri_params, resolve_effect_param, set_effect_param};
use crate::keyframe_eval;

pub fn prepare_effect_params(
    effect: &Effect,
    keyframe_tracks: Option<&HashMap<String, KeyframeTrack>>,
    clip_time_ms: f64,
    clip_id: &str,
    frame_idx: u64,
    is_representative: bool,
) -> HashMap<String, f64> {
    let mut params: HashMap<String, f64> = effect
        .params
        .iter()
        .filter_map(|(k, v)| v.as_f64().map(|f| (k.clone(), f)))
        .collect();

    // Hex color params don't survive the f64 filter above. Decode them into
    // per-channel numeric keys so the canonical parser can consume them.
    let hex_targets: &[(&str, &str)] = match effect.kind.as_str() {
        // lighting-effects lightColor -> lightColorR/G/B (canonical light tint)
        "lighting-effects" => &[("lightColor", "lightColor")],
        // fi-stroke-fx outline color -> colorR/G/B
        "fi-stroke-fx" => &[("color", "color")],
        // tint duotone endpoints -> tintBlackR/G/B + tintWhiteR/G/B
        "tint" => &[("mapBlack", "tintBlack"), ("mapWhite", "tintWhite")],
        // ultra-key key color -> keyColorR/G/B
        "ultra-key" => &[("keyColor", "keyColor")],
        // color-key key color -> colorR/G/B
        "color-key" => &[("color", "color")],
        // color-pass key color -> colorR/G/B
        "color-pass" => &[("color", "color")],
        // color-replace target/replace -> targetR/G/B + replaceR/G/B
        "color-replace" => &[("target", "target"), ("replace", "replace")],
        // logo-cutout background color -> colorR/G/B
        "logo-cutout" => &[("color", "color")],
        // Wave 3: roughen-edges edge color -> edgeColorR/G/B,
        // strobe/stroke color -> colorR/G/B
        "roughen-edges" => &[("edgeColor", "edgeColor")],
        "strobe" => &[("color", "color")],
        "stroke" => &[("color", "color")],
        // Wave 3 Batch 2: glow colors -> colorR/G/B; leaks c1/c2.
        "echo-glow" => &[("color", "color")],
        "edge-glow" => &[("color", "color")],
        "glint" => &[("color", "color")],
        "light-leaks" => &[("c1", "c1"), ("c2", "c2")],
        "volumetric-rays" => &[("color", "color")],
        "wonder-glow" => &[("color", "color")],
        "lens-flare" => &[("color", "color")],
        // Wave 3 Batch 3: gradient endpoints, four-color corners,
        // long/drop shadow colors.
        "gradient" => &[("startColor", "startColor"), ("endColor", "endColor")],
        "four-color-gradient" => &[("c1", "c1"), ("c2", "c2"), ("c3", "c3"), ("c4", "c4")],
        "long-shadow" => &[("color", "color")],
        "drop-shadow" => &[("color", "color")],
        // Film Impact shadows/glows: the same donor kernels under FI names.
        "fi-long-shadow-fx" => &[("color", "color")],
        "fi-echo-glow-fx" => &[("glowColor", "glowColor")],
        // Batch-5 hex bridges (donor generate effects).
        "grid" => &[("color", "color")],
        "circle" => &[("color", "color")],
        "ramp" => &[("startColor", "startColor"), ("endColor", "endColor")],
        // Batch-6 hex bridges (donor gpufx color tools).
        "leave-color" => &[("color", "color")],
        "change-to-color" => &[("from", "from"), ("to", "to")],
        // Batch-7 hex bridges (donor stylize/generate).
        "ellipse" => &[("inside", "inside"), ("outside", "outside")],
        "checkerboard" => &[("color", "color")],
        "paint-bucket" => &[("color", "color")],
        "alpha-glow" => &[("startColor", "startColor"), ("endColor", "endColor")],
        // Batch-8 text color bridge.
        "simple-text" => &[("color", "color")],
        "metadata-burnin" => &[("color", "color")],
        "lightning" => &[("outside", "outside"), ("inside", "inside")],
        _ => &[],
    };
    for (src_key, dst_prefix) in hex_targets {
        if let Some(hex) = effect.params.get(*src_key).and_then(|v| v.as_str()) {
            let h = hex.trim_start_matches('#');
            if h.len() == 6 {
                let ch = |s: &str| u8::from_str_radix(s, 16).map(|b| b as f64).unwrap_or(255.0);
                params.insert(format!("{}R", dst_prefix), ch(&h[0..2]));
                params.insert(format!("{}G", dst_prefix), ch(&h[2..4]));
                params.insert(format!("{}B", dst_prefix), ch(&h[4..6]));
            }
        }
    }
    if effect.kind == "lighting-effects" {
        // Select controls store strings ("spot" | "directional" | "omni");
        // map to the canonical light-type indices (0/1/2).
        let light_type = match effect.params.get("lightType").and_then(|v| v.as_str()) {
            Some("directional") => 1.0,
            Some("omni") => 2.0,
            _ => 0.0,
        };
        params.insert("lightType".to_string(), light_type);
    }
    if effect.kind == "gaussian-blur" {
        // Select/toggle controls store non-numeric values; encode them into
        // numeric keys from_browser reads (0=both, 1=horizontal, 2=vertical).
        let dims = match effect.params.get("dimensions").and_then(|v| v.as_str()) {
            Some("horizontal") => 1.0,
            Some("vertical") => 2.0,
            _ => 0.0,
        };
        params.insert("__gb_dimensions".to_string(), dims);
        let repeat = match effect.params.get("repeatEdgePixels") {
            Some(serde_json::Value::Bool(false)) => 0.0,
            _ => 1.0,
        };
        params.insert("__gb_repeat_edge".to_string(), repeat);
    }
    if effect.kind == "lumetri-color" {
        // Nested values win over legacy flat keys (old flat saves keep
        // working).
        flatten_lumetri_params(&effect.params, &mut params);
    }

    // Sample keyframes for effect parameters
    // Keyframe property convention: effect.{effectId}.{paramName}
    if let Some(tracks) = keyframe_tracks {
        for (prop_name, _default_val) in params.clone().iter() {
            // Dotted paths are resolved against the nested params below.
            if prop_name.contains('.') {
                continue;
            }
            let kf_property = format!("effect.{}.{}", effect.id, prop_name);
            if let Some(track) = tracks.get(&kf_property) {
                // Preset-aware sampling. The legacy tuple shim
                // (`interpolate_keyframes`) flattens each keyframe to
                // (time, value, interpolation) and therefore cannot see
                // `preset_id`/`preset_params`; its `apply_easing_legacy` maps
                // "preset" => linear, so an effect parameter animated with a
                // preset silently rendered as a straight line while the SAME
                // preset on a transform property (clip_eval → ner_curves) rendered
                // correctly. Effect parameters, transform parameters and export
                // all resolve through one preset-aware sampler now.
                let resolved = keyframe_eval::sample_track(track, clip_time_ms);
                if is_representative {
                    tracing::info!(
                        "[EFFECT_KEYFRAME] frame={} clip={} effect={} param={} time_ms={:.2} resolved={}",
                        frame_idx, clip_id, effect.id, prop_name, clip_time_ms, resolved
                    );
                }
                params.insert(prop_name.clone(), resolved);
            }
        }
    }

    // ── Keyframe sampling for NESTED (dotted) parameter paths ─────────────
    //
    // The canonical property name is `effect.{effectId}.{paramPath}` where
    // `paramPath` may itself be dotted (nested params — Lumetri stores
    // `basicCorrection.whiteBalance.temperature`). Such a path is resolved
    // against the effect's NESTED params — NEVER against a flattened leaf
    // name: `temperature` alone cannot tell the white-balance temperature
    // apart from another module's temperature.
    //
    // The sampled value is written back into the nested params and the
    // canonical flattening is re-run for them, so the animated value lands on
    // exactly the key its static counterpart occupies (and a legacy flat
    // track with the same leaf name can never shadow it).
    let mut nested_override: Option<HashMap<String, serde_json::Value>> = None;
    if let Some(tracks) = keyframe_tracks {
        let prefix = format!("effect.{}.", effect.id);
        for (prop_name, track) in tracks.iter() {
            let Some(param_path) = prop_name.strip_prefix(prefix.as_str()) else {
                continue;
            };
            // Flat paths address the flat param map and were sampled above.
            if !param_path.contains('.') {
                continue;
            }
            // An empty track animates nothing (the browser preview skips it
            // too) — the static value must survive.
            if track.keyframes.is_empty() {
                continue;
            }
            // The path must address a REAL numeric parameter of this effect.
            let nested_now = nested_override.as_ref().unwrap_or(&effect.params);
            if resolve_effect_param(nested_now, param_path).is_none() {
                continue;
            }
            let resolved = keyframe_eval::sample_track(track, clip_time_ms);
            let nested = nested_override.get_or_insert_with(|| effect.params.clone());
            set_effect_param(nested, param_path, resolved);
            // The flat map keeps the value under its full dotted path too
            // (the generic location for a nested value of ANY kind).
            params.insert(param_path.to_string(), resolved);
            if is_representative {
                tracing::info!(
                    "[EFFECT_KEYFRAME_NESTED] frame={} clip={} effect={} param={} time_ms={:.2} resolved={}",
                    frame_idx, clip_id, effect.id, param_path, clip_time_ms, resolved
                );
            }
        }
    }
    if let Some(ref nested) = nested_override {
        // Re-flatten with the animated nested values: they are canonical and
        // therefore win over a legacy flat key of the same leaf name.
        if effect.kind == "lumetri-color" {
            flatten_lumetri_params(nested, &mut params);
        }
    }

    let kind = effect.kind.clone();
    // Encode string selects the numeric from_browser map cannot see
    // (established pattern: bools arrive as 0.0/1.0, e.g. hslInvert).
    if kind == "wave-warp" {
        let shape = match effect.params.get("waveType").and_then(|v| v.as_str()) {
            Some("square") => 1.0,
            Some("triangle") => 2.0,
            Some("noise") => 3.0,
            _ => 0.0,
        };
        params.insert("__wave_shape".to_string(), shape);
    }
    if kind == "spherize" {
        let axis = match effect.params.get("mode").and_then(|v| v.as_str()) {
            Some("horizontal") => 1.0,
            Some("vertical") => 2.0,
            _ => 0.0,
        };
        params.insert("__spherize_axis".to_string(), axis);
    }
    if kind == "ramp" {
        // Donor shape (effect.rs:751): Linear Ramp, Radial Ramp -> 0, 1.
        let radial = match effect.params.get("shape").and_then(|v| v.as_str()) {
            Some("radial") => 1.0,
            _ => 0.0,
        };
        params.insert("__ramp_radial".to_string(), radial);
    }
    if kind == "simple-text" {
        // Donor alignment (draw_text): Left, Center, Right -> 0, 1, 2.
        let align = match effect.params.get("alignment").and_then(|v| v.as_str()) {
            Some("left") => 0.0,
            Some("right") => 2.0,
            _ => 1.0,
        };
        params.insert("__simple_align".to_string(), align);
    }
    if kind == "lightning" {
        // Donor SIMPLE_BLEND mode, default Add (vfx.rs:835).
        let mode = match effect.params.get("mode").and_then(|v| v.as_str()) {
            Some("normal") => 0.0,
            Some("screen") => 2.0,
            Some("multiply") => 3.0,
            Some("overlay") => 4.0,
            _ => 1.0,
        };
        params.insert("__lightning_mode".to_string(), mode);
    }
    if kind == "echo" {
        // Temporal Echo operator select → donor ECHO_OPERATORS index
        // (project/src/effect/vfx.rs:26, kernel temporal.rs:49).
        let op = match effect.params.get("operator").and_then(|v| v.as_str()) {
            Some("maximum") => 1.0,
            Some("minimum") => 2.0,
            Some("screen") => 3.0,
            Some("composite-in-back") => 4.0,
            Some("composite-in-front") => 5.0,
            Some("blend") => 6.0,
            _ => 0.0,
        };
        params.insert("__echo_operator".to_string(), op);
    }
    if kind == "metadata-burnin" {
        // Exposed sources only (env-backed ones stay out): sequence
        // timecode, clip name, frame number -> 0, 1, 2.
        let source = match effect.params.get("source").and_then(|v| v.as_str()) {
            Some("clip-name") => 1.0,
            Some("frame-number") => 2.0,
            _ => 0.0,
        };
        params.insert("__burnin_source".to_string(), source);
        // Donor alignment presets 0..6 + custom position (7).
        let align = match effect.params.get("alignment").and_then(|v| v.as_str()) {
            Some("bottom-left") => 1.0,
            Some("bottom-right") => 2.0,
            Some("top-center") => 3.0,
            Some("top-left") => 4.0,
            Some("top-right") => 5.0,
            Some("custom") => 7.0,
            _ => 0.0,
        };
        params.insert("__burnin_align".to_string(), align);
    }
    if kind == "checkerboard" {
        // Donor mode (vfx.rs:866): None, Normal, Add, Multiply, Screen,
        // Overlay -> 0..5.
        let mode = match effect.params.get("mode").and_then(|v| v.as_str()) {
            Some("normal") => 1.0,
            Some("add") => 2.0,
            Some("multiply") => 3.0,
            Some("screen") => 4.0,
            Some("overlay") => 5.0,
            _ => 0.0,
        };
        params.insert("__checker_mode".to_string(), mode);
    }
    if kind == "cell-pattern" {
        // Donor pattern (vfx.rs:843): 8-way -> 0..7, default Bubbles (0).
        let pat = match effect.params.get("pattern").and_then(|v| v.as_str()) {
            Some("crystals") => 1.0,
            Some("plates") => 2.0,
            Some("static-plates") => 3.0,
            Some("crystallize") => 4.0,
            Some("pillow") => 5.0,
            Some("mixed-crystals") => 6.0,
            Some("tubular") => 7.0,
            _ => 0.0,
        };
        params.insert("__cell_pattern".to_string(), pat);
        // Donor overflow (vfx.rs:846): Clip, Soft Clamp, Wrap Back -> 0..2.
        let ov = match effect.params.get("overflow").and_then(|v| v.as_str()) {
            Some("soft-clamp") => 1.0,
            Some("wrap-back") => 2.0,
            _ => 0.0,
        };
        params.insert("__cell_overflow".to_string(), ov);
    }
    if kind == "paint-bucket" {
        // Donor selector (vfx.rs:890) and mode (vfx.rs:895).
        let sel = match effect.params.get("selector").and_then(|v| v.as_str()) {
            Some("straight-color") => 1.0,
            Some("transparency") => 2.0,
            Some("opacity") => 3.0,
            _ => 0.0,
        };
        params.insert("__paint_selector".to_string(), sel);
        let mode = match effect.params.get("mode").and_then(|v| v.as_str()) {
            Some("behind") => 1.0,
            Some("add") => 2.0,
            Some("multiply") => 3.0,
            Some("screen") => 4.0,
            _ => 0.0,
        };
        params.insert("__paint_mode".to_string(), mode);
    }
    if kind == "magnify" {
        // Donor shape (vfx.rs:327): Circle, Square -> 0, 1.
        let shape = match effect.params.get("shape").and_then(|v| v.as_str()) {
            Some("square") => 1.0,
            _ => 0.0,
        };
        params.insert("__mag_shape".to_string(), shape);
        // Donor SIMPLE_BLEND (Normal, Add, Screen, Multiply, Overlay).
        let mode = match effect.params.get("mode").and_then(|v| v.as_str()) {
            Some("add") => 1.0,
            Some("screen") => 2.0,
            Some("multiply") => 3.0,
            Some("overlay") => 4.0,
            _ => 0.0,
        };
        params.insert("__mag_mode".to_string(), mode);
    }
    if kind == "turbulent-displace" {
        // Donor displacement 9-way (vfx.rs:342-357), default Turbulent (0).
        let tk = match effect
            .params
            .get("displacementKind")
            .and_then(|v| v.as_str())
        {
            Some("bulge") => 1.0,
            Some("twist") => 2.0,
            Some("turbulent-smoother") => 3.0,
            Some("bulge-smoother") => 4.0,
            Some("twist-smoother") => 5.0,
            Some("vertical") => 6.0,
            Some("horizontal") => 7.0,
            Some("cross") => 8.0,
            _ => 0.0,
        };
        params.insert("__turb_kind".to_string(), tk);
        // Donor pinning (vfx.rs:366): None, Pin All, Pin Horizontal,
        // Pin Vertical -> 0..3; donor default Pin All (1).
        let pin = match effect.params.get("pinning").and_then(|v| v.as_str()) {
            Some("none") => 0.0,
            Some("horizontal") => 2.0,
            Some("vertical") => 3.0,
            _ => 1.0,
        };
        params.insert("__turb_pinning".to_string(), pin);
        let cycle = match effect.params.get("cycle") {
            Some(serde_json::Value::Bool(true)) => 1.0,
            _ => 0.0,
        };
        params.insert("__turb_cycle".to_string(), cycle);
    }
    // Batch B/C string-select + bool bridges (same pattern: from_browser only
    // sees f64, so strings/bools are encoded here into numeric __ keys).
    if kind == "bokeh-blur" {
        // Donor shape choices (vfx.rs:218): Circle, Triangle, Square,
        // Pentagon, Hexagon, Octagon -> 0..5; donor default Hexagon (4).
        let shape = match effect.params.get("shape").and_then(|v| v.as_str()) {
            Some("triangle") => 1.0,
            Some("square") => 2.0,
            Some("pentagon") => 3.0,
            Some("hexagon") => 4.0,
            Some("octagon") => 5.0,
            Some("circle") => 0.0,
            _ => 4.0,
        };
        params.insert("__bokeh_shape".to_string(), shape);
    }
    if kind == "channel-blur" {
        let dims = match effect.params.get("dimensions").and_then(|v| v.as_str()) {
            Some("horizontal") => 1.0,
            Some("vertical") => 2.0,
            _ => 0.0,
        };
        params.insert("__channel_dimensions".to_string(), dims);
        // Donor default repeat_edge = false (vfx.rs channel_blur).
        let repeat = match effect.params.get("repeatEdgePixels") {
            Some(serde_json::Value::Bool(true)) => 1.0,
            _ => 0.0,
        };
        params.insert("__channel_repeat".to_string(), repeat);
    }
    if kind == "compound-blur" {
        let invert = match effect.params.get("invert") {
            Some(serde_json::Value::Bool(true)) => 1.0,
            _ => 0.0,
        };
        params.insert("__compound_invert".to_string(), invert);
    }
    if kind == "focus-blur" {
        let shape = match effect.params.get("shape").and_then(|v| v.as_str()) {
            Some("linear") => 1.0,
            _ => 0.0,
        };
        params.insert("__focus_shape".to_string(), shape);
        let show = match effect.params.get("show") {
            Some(serde_json::Value::Bool(true)) => 1.0,
            _ => 0.0,
        };
        params.insert("__focus_show".to_string(), show);
    }
    if kind == "ultra-key" {
        // Donor output choices (effect.rs:694): Composite, Alpha Channel,
        // Color Channel -> 0, 1, 2 (impl treats != 1 as composite).
        let output = match effect.params.get("output").and_then(|v| v.as_str()) {
            Some("alpha") => 1.0,
            Some("color") => 2.0,
            _ => 0.0,
        };
        params.insert("__ultra_output".to_string(), output);
        // Donor setting choices: Default, Relaxed, Aggressive, Custom.
        let setting = match effect.params.get("setting").and_then(|v| v.as_str()) {
            Some("relaxed") => 1.0,
            Some("aggressive") => 2.0,
            Some("custom") => 3.0,
            _ => 0.0,
        };
        params.insert("__ultra_setting".to_string(), setting);
    }
    // Wave 1 bool bridges (toggles arrive as JSON bools, not f64).
    for (kind_name, key, target) in [
        ("crop", "zoom", "__crop_zoom"),
        ("transform", "uniformScale", "__transform_uniform"),
        ("ellipse", "composite", "__ellipse_composite"),
        ("checkerboard", "square", "__checker_square"),
        ("cell-pattern", "invert", "__cell_invert"),
        ("paint-bucket", "invert", "__paint_invert"),
        ("alpha-glow", "useEnd", "__aglow_use_end"),
        ("alpha-glow", "fadeOut", "__aglow_fade_out"),
        ("block-dissolve", "soft", "__block_soft"),
        ("color-pass", "reverse", "__pass_reverse"),
        ("channel-mix", "monochrome", "__mix_mono"),
        ("color-replace", "solid", "__replace_solid"),
        ("alpha-adjust", "ignore", "__alpha_ignore"),
        ("alpha-adjust", "invert", "__alpha_invert"),
        ("alpha-adjust", "mask_only", "__alpha_mask_only"),
        ("logo-cutout", "unmultiply", "__logo_unmult"),
        ("logo-cutout", "invert", "__logo_invert"),
        ("find-edges", "invert", "__edge_invert"),
        ("stroke", "only", "__stroke_only"),
        ("edge-glow", "only", "__edge_only"),
        ("volumetric-rays", "only", "__vol_only"),
        ("wonder-glow", "useColor", "__wonder_use_color"),
        ("long-shadow", "only", "__long_only"),
        ("drop-shadow", "only", "__drop_only"),
    ] {
        if kind == kind_name {
            let v = match effect.params.get(key) {
                Some(serde_json::Value::Bool(true)) => 1.0,
                // Logo unmultiply defaults true in the donor def.
                _ if key == "unmultiply" && effect.params.get(key).is_none() => 1.0,
                _ => 0.0,
            };
            params.insert(target.to_string(), v);
        }
    }
    if kind == "logo-cutout" {
        // Donor background choices: White, Black, Custom Color.
        let bg = match effect.params.get("background").and_then(|v| v.as_str()) {
            Some("black") => 1.0,
            Some("custom") => 2.0,
            _ => 0.0,
        };
        params.insert("__logo_bg".to_string(), bg);
    }
    // Wave 3 selects (donor choice indices). These must land in `params`
    // BEFORE from_browser consumes it (same pre-pass as Batch B/C).
    if kind == "brush-strokes" {
        // Donor surface choices (vfx.rs:594): Paint On Original Image,
        // Paint On Transparent, Paint On White, Paint On Black -> 0..3.
        let surface = match effect.params.get("surface").and_then(|v| v.as_str()) {
            Some("transparent") => 1.0,
            Some("white") => 2.0,
            Some("black") => 3.0,
            _ => 0.0,
        };
        params.insert("__brush_surface".to_string(), surface);
    }
    if kind == "roughen-edges" {
        // Donor edge_type choices (vfx.rs:614): Roughen, Roughen Color,
        // Cut, Spiky, Rusty, Rusty Color, Photocopy, Photocopy Color.
        let edge_type = match effect.params.get("edgeType").and_then(|v| v.as_str()) {
            Some("roughen-color") => 1.0,
            Some("cut") => 2.0,
            Some("spiky") => 3.0,
            Some("rusty") => 4.0,
            Some("rusty-color") => 5.0,
            Some("photocopy") => 6.0,
            Some("photocopy-color") => 7.0,
            _ => 0.0,
        };
        params.insert("__rough_edge_type".to_string(), edge_type);
    }
    if kind == "stroke" {
        // Donor position choices (vfx.rs:784): Outside, Center, Inside.
        let position = match effect.params.get("position").and_then(|v| v.as_str()) {
            Some("center") => 1.0,
            Some("inside") => 2.0,
            _ => 0.0,
        };
        params.insert("__stroke_position".to_string(), position);
    }
    // Wave 3 Batch 2 selects (donor choice indices, pre-pass).
    if kind == "glint" {
        // Donor rays choices (vfx.rs:507): 2, 4, 6, 8 -> 0..3.
        // Donor default is 4 rays (index 1).
        let rays = match effect.params.get("rays").and_then(|v| v.as_str()) {
            Some("2") => 0.0,
            Some("6") => 2.0,
            Some("8") => 3.0,
            _ => 1.0,
        };
        params.insert("__glint_rays".to_string(), rays);
    }
    if kind == "light-leaks" {
        // Donor mode choices (vfx.rs:527): Screen, Add, Overlay -> 0..2.
        let mode = match effect.params.get("mode").and_then(|v| v.as_str()) {
            Some("add") => 1.0,
            Some("overlay") => 2.0,
            _ => 0.0,
        };
        params.insert("__leaks_mode".to_string(), mode);
    }
    if kind == "rgb-split" {
        // Donor mode choices (vfx.rs:535): Linear, Radial.
        let radial = match effect.params.get("mode").and_then(|v| v.as_str()) {
            Some("radial") => 1.0,
            _ => 0.0,
        };
        params.insert("__rgb_radial".to_string(), radial);
    }
    if kind == "wonder-glow" {
        // Donor mode choices (vfx.rs:566): Add, Screen.
        let screen = match effect.params.get("mode").and_then(|v| v.as_str()) {
            Some("screen") => 1.0,
            _ => 0.0,
        };
        params.insert("__wonder_screen".to_string(), screen);
    }
    if kind == "lens-flare" {
        // Donor lens choices: 50-300mm Zoom, 35mm Prime, 105mm Prime,
        // Anamorphic -> 0..3.
        let lens = match effect.params.get("lensType").and_then(|v| v.as_str()) {
            Some("prime35") => 1.0,
            Some("prime105") => 2.0,
            Some("anamorphic") => 3.0,
            _ => 0.0,
        };
        params.insert("__flare_lens_type".to_string(), lens);
    }
    // Wave 3 Batch 3 selects + bool defaults (pre-pass).
    if kind == "gradient" {
        // Donor shape choices (vfx.rs:400): Linear, Radial, Reflected,
        // Diamond -> 0..3.
        let shape = match effect.params.get("shape").and_then(|v| v.as_str()) {
            Some("radial") => 1.0,
            Some("reflected") => 2.0,
            Some("diamond") => 3.0,
            _ => 0.0,
        };
        params.insert("__grad_shape".to_string(), shape);
    }
    if kind == "long-shadow" {
        // Donor Fade defaults true (vfx.rs:579): absent means faded.
        let fade = match effect.params.get("fade") {
            Some(serde_json::Value::Bool(false)) => 0.0,
            _ => 1.0,
        };
        params.insert("__long_fade".to_string(), fade);
    }
    // Transform preset selects + bool defaults (donor choice indices).
    if kind == "move" {
        let e = match effect.params.get("easing").and_then(|v| v.as_str()) {
            Some("ease-in") => 1.0,
            Some("ease-out") => 2.0,
            Some("ease-in-out") => 3.0,
            _ => 3.0,
        };
        params.insert("__move_easing".to_string(), e);
    }
    if kind == "rotate-3d" {
        let hide = match effect.params.get("hideBack") {
            Some(serde_json::Value::Bool(true)) => 1.0,
            _ => 0.0,
        };
        params.insert("__rot3d_hide_back".to_string(), hide);
    }
    if kind == "spacer" {
        let uniform = match effect.params.get("uniform") {
            Some(serde_json::Value::Bool(false)) => 0.0,
            _ => 1.0,
        };
        params.insert("__spacer_uniform".to_string(), uniform);
        let fill = match effect.params.get("fill") {
            Some(serde_json::Value::Bool(true)) => 1.0,
            _ => 0.0,
        };
        params.insert("__spacer_fill".to_string(), fill);
    }
    if kind == "wiggle" {
        let dims = match effect.params.get("dimensions").and_then(|v| v.as_str()) {
            Some("horizontal") => 1.0,
            Some("vertical") => 2.0,
            _ => 0.0,
        };
        params.insert("__wiggle_dims".to_string(), dims);
    }
    // Wave 3 Batch 4: string-select + bool bridges for the six new donor
    // effects (same pattern — from_browser only sees f64).
    if kind == "cineon-converter" {
        // Donor conversion choices (vfx.rs:757): Log to Linear,
        // Linear to Log, Log to Log -> 0, 1, 2; donor default 0.
        let mode = match effect.params.get("conversion").and_then(|v| v.as_str()) {
            Some("linearToLog") => 1.0,
            Some("logToLog") => 2.0,
            Some("logToLinear") => 0.0,
            _ => 0.0,
        };
        params.insert("__cineon_mode".to_string(), mode);
    }
    if kind == "noise" {
        let colored = match effect.params.get("color") {
            Some(serde_json::Value::Bool(true)) => 1.0,
            _ => 0.0,
        };
        params.insert("__noise_color".to_string(), colored);
        let clip = match effect.params.get("clip") {
            Some(serde_json::Value::Bool(true)) => 1.0,
            _ => 0.0,
        };
        params.insert("__noise_clip".to_string(), clip);
    }
    if kind == "clone" {
        let mirror = match effect.params.get("mirror") {
            Some(serde_json::Value::Bool(true)) => 1.0,
            _ => 0.0,
        };
        params.insert("__clone_mirror".to_string(), mirror);
    }
    if kind == "auto-align" {
        // Donor alignment choices (vfx.rs:746): None, Left, Center, Right
        // (and None, Top, Center, Bottom) -> 0..3; donor default 2.
        let horizontal = match effect.params.get("horizontal").and_then(|v| v.as_str()) {
            Some("left") => 1.0,
            Some("center") => 2.0,
            Some("right") => 3.0,
            Some("none") => 0.0,
            _ => 2.0,
        };
        params.insert("__aa_horizontal".to_string(), horizontal);
        let vertical = match effect.params.get("vertical").and_then(|v| v.as_str()) {
            Some("top") => 1.0,
            Some("center") => 2.0,
            Some("bottom") => 3.0,
            Some("none") => 0.0,
            _ => 2.0,
        };
        params.insert("__aa_vertical".to_string(), vertical);
    }

    params
}
