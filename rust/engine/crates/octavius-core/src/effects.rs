//! N6 effects registry API.
//!
//! TS sources (frozen, behavioral spec):
//! - `data/video-effects.ts` — `VIDEO_EFFECTS` (63 entries, order kept),
//!   `EffectControl` shapes, `DISABLED_EFFECT_CATEGORIES`,
//!   `isEffectDisabled(kind)`.
//! - `engine/engine-core.ts` — `APPLY_EFFECT` (append, id-guard dedupe),
//!   `REMOVE_EFFECT`, `UPDATE_EFFECT` (deep merge), `TOGGLE_EFFECT`
//!   (reducer side already closed in N3.6; not re-implemented here).
//! - `engine/commands.ts` — `applyEffect(clipId, kind, params = {},
//!   effectId ?? nanoid())` with `enabled: true`.
//! - `panels/effects-tab.tsx:254` — disabled kinds return early on apply
//!   (panel-level gate; the reducer never rejects).
//! - `player/video-effects-utils.ts` + `buildFilter` closures — empty params
//!   resolve to control defaults via `p(params, key, fallback)`; the native
//!   equivalent is `ner_evaluation::EffectParams::from_browser` canonical
//!   defaults, so the engine stores overrides only (TS-exact).
//!
//! The generated data lives in [`crate::effects_registry`] (exact
//! transcription via `tools/migration/extract-effect-inventory.cjs`); this
//! module owns lookup, the disabled gate, panel defaults, and UI slider
//! clamping (TS slider min/max — engine values are never clamped, matching
//! the TS deep-merge which stores raw values).

use std::collections::HashMap;

/// Mirror of TS `EffectControlType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectControlType {
    Range,
    Color,
    Select,
    Toggle,
    /// Authored-string control (simple-text content). Evaluates with hold
    /// semantics; never interpolated.
    Text,
}

/// Mirror of a TS control `default` (number | string | boolean).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EffectDefault {
    Num(f64),
    Str(&'static str),
    Bool(bool),
    None,
}

/// Mirror of TS `EffectControl` (presentation keys only; `buildFilter` and
/// `executionProfile` are web-runtime concerns — native evaluation is
/// `ner-evaluation` → `ner-renderer`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectControl {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: EffectControlType,
    pub default: EffectDefault,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub unit: Option<&'static str>,
    pub options: &'static [(&'static str, &'static str)],
    pub animatable: bool,
}

/// Mirror of TS `VideoEffectDef` (data side only).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoEffectDef {
    pub id: &'static str,
    pub kind: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub description: &'static str,
    pub disabled_category: bool,
    pub controls: &'static [EffectControl],
}

/// Lookup by effect `kind` (the engine/evaluation identity).
pub fn effect_by_kind(kind: &str) -> Option<&'static VideoEffectDef> {
    crate::effects_registry::VIDEO_EFFECTS
        .iter()
        .find(|d| d.kind == kind)
        .copied()
}

/// Recognized legacy quick-adjustment names remain valid in saved projects.
pub fn is_known_chain_effect(kind: &str) -> bool {
    if crate::audio::is_audio_effect_kind(kind) {
        return crate::audio::is_audio_effect_chainable(kind);
    }
    effect_by_kind(kind).is_some()
        || matches!(kind,
            "blur" | "saturate" | "contrast" | "grayscale" | "hue-rotate"
            | "reduce-interlace-flicker" | "video-limiter" | "posterize-time" | "echo")
}

/// Disable unsupported persisted effects while retaining their parameters for
/// recovery. Run only when replacing a project, never on a projected UI read.
pub fn quarantine_unsupported_effects(project: &mut crate::model::Project) -> usize {
    let mut count = 0;
    for clip in project.clips.values_mut() {
        for effect in &mut clip.applied_effects {
            if is_known_chain_effect(&effect.kind) {
                continue;
            }
            let was_enabled = effect.enabled;
            effect.enabled = false;
            if !effect.params.is_object() {
                let original = std::mem::take(&mut effect.params);
                effect.params = serde_json::json!({ "__quarantineOriginalParams": original });
            }
            if let Some(params) = effect.params.as_object_mut() {
                params.entry("__quarantine").or_insert_with(|| serde_json::json!("unsupported-kind"));
                params.entry("__quarantineWasEnabled").or_insert_with(|| serde_json::json!(was_enabled));
            }
            count += 1;
        }
    }
    count
}

/// Lookup by registry `id`.
pub fn effect_by_id(id: &str) -> Option<&'static VideoEffectDef> {
    crate::effects_registry::VIDEO_EFFECTS
        .iter()
        .find(|d| d.id == id)
        .copied()
}

/// Mirror of TS `isEffectDisabled(kind)`: true when the kind's category is
/// product-disabled. Unknown kinds are NOT disabled (TS `Set.has` parity).
/// The gate belongs to the Effects panel; the reducer still applies.
pub fn is_effect_disabled(kind: &str) -> bool {
    effect_by_kind(kind)
        .map(|d| d.disabled_category)
        .unwrap_or(false)
}

/// Control defaults for a kind, in registry order — what the panel shows
/// when the applied effect carries no override (TS `p(params, key, fb)`).
pub fn default_params(kind: &str) -> Option<Vec<(&'static str, ParamDefault)>> {
    effect_by_kind(kind).map(|d| {
        d.controls
            .iter()
            .map(|c| {
                let v = match c.default {
                    EffectDefault::Num(n) => ParamDefault::Num(n),
                    EffectDefault::Str(s) => ParamDefault::Str(s),
                    EffectDefault::Bool(b) => ParamDefault::Bool(b),
                    EffectDefault::None => ParamDefault::None,
                };
                (c.key, v)
            })
            .collect()
    })
}

/// Panel-side default value union (JSON-compatible for UPDATE_EFFECT).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ParamDefault {
    Num(f64),
    Str(&'static str),
    Bool(bool),
    None,
}

impl ParamDefault {
    pub fn as_json(&self) -> serde_json::Value {
        match self {
            ParamDefault::Num(n) => serde_json::json!(n),
            ParamDefault::Str(s) => serde_json::Value::String(s.to_string()),
            ParamDefault::Bool(b) => serde_json::Value::Bool(*b),
            ParamDefault::None => serde_json::Value::Null,
        }
    }
}

/// Resolve the panel value for one control: applied override wins, else the
/// TS control default (mirrors `p(params, key, fallback)`).
pub fn resolve_param(
    kind: &str,
    key: &str,
    params: &serde_json::Value,
) -> Option<serde_json::Value> {
    if let Some(v) = params.get(key) {
        if !v.is_null() {
            return Some(v.clone());
        }
    }
    effect_by_kind(kind).and_then(|d| {
        d.controls
            .iter()
            .find(|c| c.key == key)
            .map(|c| match c.default {
                EffectDefault::Num(n) => serde_json::json!(n),
                EffectDefault::Str(s) => serde_json::Value::String(s.to_string()),
                EffectDefault::Bool(b) => serde_json::Value::Bool(b),
                EffectDefault::None => serde_json::Value::Null,
            })
    })
}

/// Clamp a slider value into the control's `[min, max]` (TS slider behavior
/// — panel-level only; the engine stores raw merged values).
pub fn clamp_param_to_range(kind: &str, key: &str, value: f64) -> f64 {
    match effect_by_kind(kind).and_then(|d| d.controls.iter().find(|c| c.key == key)) {
        Some(c) => {
            let mut v = value;
            if let Some(min) = c.min {
                v = v.max(min);
            }
            if let Some(max) = c.max {
                v = v.min(max);
            }
            v
        }
        None => value,
    }
}

/// Validate newly authored control values without rewriting legacy or unknown
/// parameters. Effect-specific nested data and engine metadata remain intact.
pub fn validate_param_patch(kind: &str, patch: &serde_json::Value) -> Result<(), String> {
    let object = patch.as_object().ok_or("effect parameters must be an object")?;
    let validate = |key: &str, control_kind: EffectControlType, min: Option<f64>, max: Option<f64>, options: &[(&str, &str)]| {
        let Some(value) = object.get(key) else { return Ok(()); };
        let valid = match control_kind {
            EffectControlType::Range => value.as_f64().is_some_and(|n| {
                n.is_finite()
                    && min.is_none_or(|min| n >= min)
                    && max.is_none_or(|max| n <= max)
            }),
            EffectControlType::Toggle => value.is_boolean(),
            EffectControlType::Color | EffectControlType::Text => value.is_string(),
            EffectControlType::Select => value.as_str().is_some_and(|s| {
                options.is_empty() || options.iter().any(|(_, value)| *value == s)
            }),
        };
        if !valid {
            return Err(format!("invalid {} parameter {}", kind, key));
        }
        Ok(())
    };
    if let Some(definition) = effect_by_kind(kind) {
        for control in definition.controls {
            validate(control.key, control.kind, control.min, control.max, control.options)?;
        }
    } else if let Some(definition) = crate::audio::audio_effect_by_kind(kind) {
        for control in definition.controls {
            validate(control.key, control.kind, control.min, control.max, control.options)?;
        }
    }
    Ok(())
}

/// Applied-effect params as the string→JSON map the bridge forwards.
/// Unknown kinds pass through untouched (evaluation owns support).
pub fn applied_params_map(params: &serde_json::Value) -> HashMap<String, serde_json::Value> {
    params
        .as_object()
        .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_validation_uses_wire_values() {
        assert!(validate_param_patch("gaussian-blur", &serde_json::json!({"dimensions": "both"})).is_ok());
        assert!(validate_param_patch("gaussian-blur", &serde_json::json!({"dimensions": "Both"})).is_err());
        assert!(validate_param_patch("gaussian-blur", &serde_json::json!({"dimensions": "invalid"})).is_err());
    }

    #[test]
    fn audio_control_validation_uses_native_ranges() {
        assert!(validate_param_patch("compressor", &serde_json::json!({"thresholdDb": -18, "ratio": 4})).is_ok());
        assert!(validate_param_patch("compressor", &serde_json::json!({"ratio": 0})).is_err());
        assert!(validate_param_patch("compressor", &serde_json::json!({"thresholdDb": "loud"})).is_err());
    }

    #[test]
    fn registry_count_matches_ts_video_effects() {
        assert_eq!(
            crate::effects_registry::VIDEO_EFFECTS.len(),
            120,
            "native == ts VIDEO_EFFECTS entries"
        );
    }

    #[test]
    fn registry_ids_and_kinds_unique_and_ordered_like_ts() {
        let defs = crate::effects_registry::VIDEO_EFFECTS;
        let mut ids = std::collections::HashSet::new();
        let mut kinds = std::collections::HashSet::new();
        for d in defs {
            assert!(ids.insert(d.id), "duplicate id {}", d.id);
            assert!(kinds.insert(d.kind), "duplicate kind {}", d.kind);
            // Param-less donor ops (black-white, flips) carry no controls.
            let paramless = ["black-white", "horizontal-flip", "vertical-flip"];
            if !paramless.contains(&d.kind) {
                assert!(!d.controls.is_empty(), "effect {} has no controls", d.kind);
            }
        }
        // Source order anchors (first/last entries of VIDEO_EFFECTS_BASE).
        assert_eq!(defs.first().unwrap().kind, "extract");
        assert_eq!(defs.last().unwrap().kind, "metadata-burnin");
    }

    #[test]
    fn spot_defaults_match_ts_controls() {
        let b = effect_by_kind("brightness").unwrap();
        assert_eq!(b.id, "adjust-brightness");
        let c = b.controls.iter().find(|c| c.key == "brightness").unwrap();
        assert_eq!(c.default, EffectDefault::Num(100.0));
        assert_eq!((c.min, c.max, c.step), (Some(0.0), Some(200.0), Some(1.0)));
        let gb = effect_by_kind("gaussian-blur").unwrap();
        let dims = gb.controls.iter().find(|c| c.key == "dimensions").unwrap();
        assert_eq!(dims.kind, EffectControlType::Select);
        assert_eq!(dims.default, EffectDefault::Str("both"));
        // Batch B/C donor-adopted kinds mirror their TS controls.
        let bk = effect_by_kind("bokeh-blur").unwrap();
        assert_eq!(bk.id, "blur-bokeh");
        let shape = bk.controls.iter().find(|c| c.key == "shape").unwrap();
        assert_eq!(shape.default, EffectDefault::Str("hexagon"));
        let uk = effect_by_kind("ultra-key").unwrap();
        assert_eq!(uk.id, "key-ultra");
        let kc = uk.controls.iter().find(|c| c.key == "keyColor").unwrap();
        assert_eq!(kc.default, EffectDefault::Str("#00cc33"));
        let lk = effect_by_kind("luma-key").unwrap();
        let th = lk.controls.iter().find(|c| c.key == "threshold").unwrap();
        assert_eq!(th.default, EffectDefault::Num(0.0));
        // Wave 1 donor-adopted kinds mirror their TS controls.
        let cm = effect_by_kind("channel-mix").unwrap();
        assert_eq!(cm.id, "ic-channel-mix");
        assert_eq!(cm.controls.len(), 13);
        let uk = effect_by_kind("ultra-key").unwrap();
        let setting = uk.controls.iter().find(|c| c.key == "setting").unwrap();
        assert_eq!(setting.default, EffectDefault::Str("default"));
        assert!(uk.controls.iter().any(|c| c.key == "choke"));
        let hf = effect_by_kind("horizontal-flip").unwrap();
        assert_eq!(hf.id, "transform-hflip");
        assert!(hf.controls.is_empty());
        // Wave 3 donor-adopted kinds mirror their TS controls. The stylize
        // category is enabled now that every kind has a real CPU kernel.
        let bs = effect_by_kind("brush-strokes").unwrap();
        assert_eq!(bs.id, "stylize-brush-strokes");
        assert_eq!(bs.controls.len(), 7);
        let surf = bs.controls.iter().find(|c| c.key == "surface").unwrap();
        assert_eq!(surf.default, EffectDefault::Str("original"));
        let re = effect_by_kind("roughen-edges").unwrap();
        assert_eq!(re.controls.len(), 12);
        let et = re.controls.iter().find(|c| c.key == "edgeType").unwrap();
        assert_eq!(et.default, EffectDefault::Str("roughen"));
        let mo = effect_by_kind("mosaic").unwrap();
        assert_eq!(mo.id, "stylize-mosaic");
        let sk = effect_by_kind("stroke").unwrap();
        assert_eq!(sk.id, "utility-stroke");
        assert_eq!(sk.controls.len(), 5);
        // Wave 3 Batch 2 lights mirror their TS controls.
        let eg = effect_by_kind("echo-glow").unwrap();
        assert_eq!(eg.id, "lights-echo-glow");
        assert_eq!(eg.controls.len(), 7);
        let gl = effect_by_kind("glint").unwrap();
        let rays = gl.controls.iter().find(|c| c.key == "rays").unwrap();
        assert_eq!(rays.default, EffectDefault::Str("4"));
        let lf = effect_by_kind("lens-flare").unwrap();
        assert_eq!(lf.id, "lights-lens-flare");
        assert_eq!(lf.controls.len(), 8);
        let lt = lf.controls.iter().find(|c| c.key == "lensType").unwrap();
        assert_eq!(lt.default, EffectDefault::Str("zoom"));
        // Wave 3 Batch 3 generate + perspective mirror their TS controls.
        let gr = effect_by_kind("gradient").unwrap();
        assert_eq!(gr.id, "generate-gradient");
        assert_eq!(gr.controls.len(), 10);
        let sh = gr.controls.iter().find(|c| c.key == "shape").unwrap();
        assert_eq!(sh.default, EffectDefault::Str("linear"));
        let fc = effect_by_kind("four-color-gradient").unwrap();
        assert_eq!(fc.controls.len(), 6);
        let ds = effect_by_kind("drop-shadow").unwrap();
        assert_eq!(ds.id, "perspective-drop-shadow");
        let b3 = effect_by_kind("basic-3d").unwrap();
        assert_eq!(b3.controls.len(), 3);
    }

    #[test]
    fn disabled_gate_mirrors_ts_product_decision() {
        // blur-sharpen / adjust / color-correction stay applicable.
        assert!(!is_effect_disabled("gaussian-blur"));
        assert!(!is_effect_disabled("brightness"));
        assert!(!is_effect_disabled("extract"));
        // Distort is enabled now that every kind has a real CPU kernel
        // (Batch A); FilmImpact stays panel-disabled but renderable.
        assert!(is_effect_disabled("ocx-fx-velvet-blur"));
        assert!(is_effect_disabled("ocx-fx-tempest-shake"));
        assert!(!is_effect_disabled("lens-distortion"));
        assert!(!is_effect_disabled("twirl"));
        assert!(!is_effect_disabled("corner-pin"));
        // Batch B/C blur-sharpen + keying stay applicable (real CPU kernels).
        assert!(!is_effect_disabled("bokeh-blur"));
        assert!(!is_effect_disabled("channel-blur"));
        assert!(!is_effect_disabled("compound-blur"));
        assert!(!is_effect_disabled("focus-blur"));
        assert!(!is_effect_disabled("ultra-key"));
        assert!(!is_effect_disabled("color-key"));
        assert!(!is_effect_disabled("luma-key"));
        // Wave 1 image-control / keying / transform kinds stay applicable.
        assert!(!is_effect_disabled("black-white"));
        assert!(!is_effect_disabled("color-pass"));
        assert!(!is_effect_disabled("gamma-correction"));
        assert!(!is_effect_disabled("channel-mix"));
        assert!(!is_effect_disabled("color-replace"));
        assert!(!is_effect_disabled("alpha-adjust"));
        assert!(!is_effect_disabled("horizontal-flip"));
        assert!(!is_effect_disabled("vertical-flip"));
        assert!(!is_effect_disabled("logo-cutout"));
        // Stylize is enabled now that every kind has a real kernel
        // (posterize/sepia/glow were already fully supported; Wave 3
        // completes the category with donor ports).
        assert!(!is_effect_disabled("posterize"));
        assert!(!is_effect_disabled("sepia"));
        assert!(!is_effect_disabled("glow"));
        assert!(!is_effect_disabled("brush-strokes"));
        assert!(!is_effect_disabled("color-emboss"));
        assert!(!is_effect_disabled("roughen-edges"));
        assert!(!is_effect_disabled("mosaic"));
        assert!(!is_effect_disabled("find-edges"));
        assert!(!is_effect_disabled("strobe"));
        assert!(!is_effect_disabled("stroke"));
        // Wave 3 Batch 2 lights stay applicable (real CPU kernels).
        assert!(!is_effect_disabled("echo-glow"));
        assert!(!is_effect_disabled("edge-glow"));
        assert!(!is_effect_disabled("glint"));
        assert!(!is_effect_disabled("light-leaks"));
        assert!(!is_effect_disabled("rgb-split"));
        assert!(!is_effect_disabled("volumetric-rays"));
        assert!(!is_effect_disabled("wonder-glow"));
        assert!(!is_effect_disabled("lens-flare"));
        // Wave 3 Batch 3 generate + perspective stay applicable.
        assert!(!is_effect_disabled("gradient"));
        assert!(!is_effect_disabled("four-color-gradient"));
        assert!(!is_effect_disabled("long-shadow"));
        assert!(!is_effect_disabled("drop-shadow"));
        assert!(!is_effect_disabled("basic-3d"));
        // Unknown kinds are not disabled (TS Set.has parity).
        assert!(!is_effect_disabled("nope"));
    }

    #[test]
    fn resolve_param_prefers_override_then_ts_default() {
        let params = serde_json::json!({"brightness": 150});
        assert_eq!(
            resolve_param("brightness", "brightness", &params).and_then(|v| v.as_f64()),
            Some(150.0)
        );
        assert_eq!(
            resolve_param("brightness", "brightness", &serde_json::json!({}))
                .and_then(|v| v.as_f64()),
            Some(100.0)
        );
        assert_eq!(resolve_param("brightness", "missing", &params), None);
        // Overrides win even for unknown kinds (TS p() reads params first);
        // defaults need a known kind.
        assert_eq!(
            resolve_param("nope", "brightness", &params).and_then(|v| v.as_f64()),
            Some(150.0)
        );
        assert_eq!(resolve_param("nope", "missing", &params), None);
    }

    #[test]
    fn slider_clamp_uses_ts_control_range() {
        assert_eq!(
            clamp_param_to_range("brightness", "brightness", 999.0),
            200.0
        );
        assert_eq!(clamp_param_to_range("brightness", "brightness", -5.0), 0.0);
        assert_eq!(
            clamp_param_to_range("brightness", "brightness", 120.0),
            120.0
        );
        // Unknown control passes through (engine stores raw).
        assert_eq!(clamp_param_to_range("brightness", "nope", 999.0), 999.0);
    }
}
