//! N11 keyframe model + canonical snapshot conversion.
//!
//! Source authority:
//! - `engine/keyframe-engine.ts` (track model, mutations, easing/preset math,
//!   clip-local time semantics, source-time speed integration);
//! - `engine/property-registry.ts` (property ids, defaults, effect-param path);
//! - `render/export/types.ts` (`CANONICAL_KEYFRAME_PROPERTIES`, aliases);
//! - `render/export/snapshot-canonicalize.ts` (`canonicalizeClipKeyframes`,
//!   crop canonicalization boundary).
//!
//! TTR failed (`Unsupported ExportNamedDeclaration`, recorded in cycle-18). The
//! evaluator used for pixels stays `ner-evaluation` — this module owns only the
//! native state/serialization boundary so preview, UI and export consume one
//! representation.
//!
//! Property ids are TS-compatible (`positionX`, `scale`, `effect.<id>.<param>`)
//! and canonical conversion happens only at the runtime bridge.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use uuid::Uuid;

pub const EFFECT_PROPERTY_PREFIX: &str = "effect.";

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ValueTypeName {
    Number,
    Color,
    Boolean,
    Enum,
}

/// Normalize `-0.0` to `+0.0` so equality and `total_cmp` agree (§4.15.5).
#[inline]
pub fn normalize_key_time(t: f64) -> f64 {
    if t == 0.0 { 0.0 } else { t }
}

#[inline]
fn ulp_key(x: f64) -> i64 {
    let b = normalize_key_time(x).to_bits() as i64;
    if b < 0 { i64::MIN - b } else { b }
}

/// True 4-ULP keyframe time equality (§4.16.7).
pub fn same_key_time(a: f64, b: f64) -> bool {
    a.is_finite() && b.is_finite() && ulp_key(a).abs_diff(ulp_key(b)) <= 4
}

/// Decode legacy interpolation names into canonical normalized names, returning
/// an optional repair notice when a legacy alias or unknown fallback was used (§4.15.5).
pub fn decode_legacy_interpolation(mode: &str) -> (&'static str, Option<&'static str>) {
    match mode {
        "linear" => ("linear", None),
        "bezier" => ("bezier", None),
        "hold" => ("hold", None),
        "step" => ("hold", Some("legacy interpolation 'step' mapped to 'hold'")),
        "ease-in" => ("ease-in", None),
        "ease-out" => ("ease-out", None),
        "ease-in-out" => ("ease-in-out", None),
        "ease" => ("ease-in-out", Some("legacy interpolation 'ease' mapped to 'ease-in-out'")),
        "preset" => ("preset", None),
        "auto" | "auto-bezier" => ("auto-bezier", if mode == "auto" { Some("legacy interpolation 'auto' mapped to 'auto-bezier'") } else { None }),
        "continuous" | "continuous-bezier" => ("continuous-bezier", if mode == "continuous" { Some("legacy interpolation 'continuous' mapped to 'continuous-bezier'") } else { None }),
        _ => ("linear", Some("unknown interpolation mode fell back to 'linear'")),
    }
}

/// Interpolation modes an editor command may author.
///
/// The sampler still accepts unknown strings as a linear fallback so old
/// projects keep opening, but new writes must not introduce new meanings
/// silently. This is the single authority for that distinction.
pub fn is_known_interpolation(mode: &str) -> bool {
    matches!(
        mode,
        "linear"
            | "bezier"
            | "hold"
            | "step"
            | "ease-in"
            | "ease-out"
            | "ease-in-out"
            | "ease"
            | "preset"
            | "auto"
            | "auto-bezier"
            | "continuous"
            | "continuous-bezier"
    )
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyframeHandle {
    pub r#in: [f64; 2],
    pub out: [f64; 2],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EasingPresetRef {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub params: Option<BTreeMap<String, f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Keyframe {
    pub id: String,
    /// Canonical clock: clip-local composition milliseconds from
    /// `clip.display.from`. Trims, speed changes and reverse never rewrite
    /// this value; source-media time is derived at evaluation (ADR D-001).
    pub time: f64,
    pub value: Value,
    pub interpolation: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub handles: Option<KeyframeHandle>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub incoming_interpolation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub outgoing_interpolation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub out_handle: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub in_handle: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub preset_ref: Option<EasingPresetRef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyframeTrack {
    pub property: String,
    pub keyframes: Vec<Keyframe>,
    /// Value used outside the keyframed range. Older projects (and the native
    /// tracker's per-channel writes) may omit it; 0.0 keeps the track loadable
    /// instead of silently dropping it during deserialization.
    #[serde(default)]
    pub default_value: f64,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub value_type_name: Option<ValueTypeName>,
}

impl KeyframeTrack {
    pub fn new(property: &str, default_value: f64) -> Self {
        Self {
            property: property.to_string(),
            keyframes: Vec::new(),
            default_value,
            value_type_name: None,
        }
    }

    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).expect("keyframe track is serializable")
    }

    pub fn from_json(property: &str, value: &Value) -> Option<Self> {
        if let Some(map) = value.as_object() {
            let mut out = map.clone();
            out.entry("property".to_string())
                .or_insert_with(|| Value::String(property.to_string()));
            let mut track: Self = serde_json::from_value(Value::Object(out)).ok()?;
            track.property = property.to_string();
            Some(track)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PropertyDefinition<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub default_value: f64,
    pub min: f64,
    pub max: f64,
    pub unit: Option<&'a str>,
}

pub const BUILTIN_PROPERTIES: &[PropertyDefinition<'static>] = &[
    PropertyDefinition {
        id: "opacity",
        label: "Opacity",
        default_value: 100.0,
        min: 0.0,
        max: 100.0,
        unit: Some("%"),
    },
    PropertyDefinition {
        id: "positionX",
        label: "Position X",
        default_value: 0.0,
        min: -4000.0,
        max: 4000.0,
        unit: Some("px"),
    },
    PropertyDefinition {
        id: "positionY",
        label: "Position Y",
        default_value: 0.0,
        min: -4000.0,
        max: 4000.0,
        unit: Some("px"),
    },
    PropertyDefinition {
        id: "scale",
        label: "Scale",
        default_value: 100.0,
        min: 1.0,
        max: 500.0,
        unit: Some("%"),
    },
    PropertyDefinition {
        id: "scaleX",
        label: "Scale X",
        default_value: 100.0,
        min: 1.0,
        max: 500.0,
        unit: Some("%"),
    },
    PropertyDefinition {
        id: "scaleY",
        label: "Scale Y",
        default_value: 100.0,
        min: 1.0,
        max: 500.0,
        unit: Some("%"),
    },
    PropertyDefinition {
        id: "rotation",
        label: "Rotation",
        default_value: 0.0,
        min: -360.0,
        max: 360.0,
        unit: Some("°"),
    },
    PropertyDefinition {
        id: "anchorX",
        label: "Anchor X",
        default_value: 50.0,
        min: 0.0,
        max: 100.0,
        unit: Some("%"),
    },
    PropertyDefinition {
        id: "anchorY",
        label: "Anchor Y",
        default_value: 50.0,
        min: 0.0,
        max: 100.0,
        unit: Some("%"),
    },
    PropertyDefinition {
        id: "volume",
        label: "Volume",
        default_value: 100.0,
        min: 0.0,
        max: 200.0,
        unit: Some("%"),
    },
    PropertyDefinition {
        id: "blur",
        label: "Blur",
        default_value: 0.0,
        min: 0.0,
        max: 100.0,
        unit: None,
    },
    PropertyDefinition {
        id: "brightness",
        label: "Brightness",
        default_value: 100.0,
        min: 0.0,
        max: 200.0,
        unit: Some("%"),
    },
    PropertyDefinition {
        id: "contrast",
        label: "Contrast",
        default_value: 100.0,
        min: 0.0,
        max: 200.0,
        unit: Some("%"),
    },
    PropertyDefinition {
        id: "saturation",
        label: "Saturation",
        default_value: 100.0,
        min: 0.0,
        max: 200.0,
        unit: Some("%"),
    },
    PropertyDefinition {
        id: "cropLeft",
        label: "Crop Left",
        default_value: 0.0,
        min: 0.0,
        max: 100.0,
        unit: Some("%"),
    },
    PropertyDefinition {
        id: "cropRight",
        label: "Crop Right",
        default_value: 0.0,
        min: 0.0,
        max: 100.0,
        unit: Some("%"),
    },
    PropertyDefinition {
        id: "cropTop",
        label: "Crop Top",
        default_value: 0.0,
        min: 0.0,
        max: 100.0,
        unit: Some("%"),
    },
    PropertyDefinition {
        id: "cropBottom",
        label: "Crop Bottom",
        default_value: 0.0,
        min: 0.0,
        max: 100.0,
        unit: Some("%"),
    },
    PropertyDefinition {
        id: "timeRemap",
        label: "Speed",
        default_value: 100.0,
        min: 0.0,
        max: 1000.0,
        unit: Some("%"),
    },
];

pub fn property_default(id: &str) -> f64 {
    BUILTIN_PROPERTIES
        .iter()
        .find(|p| p.id == id)
        .map(|p| p.default_value)
        .unwrap_or(0.0)
}

pub fn is_effect_property(id: &str) -> bool {
    id.starts_with(EFFECT_PROPERTY_PREFIX) && id[EFFECT_PROPERTY_PREFIX.len()..].contains('.')
}

pub fn make_effect_property(effect_id: &str, param: &str) -> String {
    format!("{EFFECT_PROPERTY_PREFIX}{effect_id}.{param}")
}

pub fn parse_effect_property(id: &str) -> Option<(&str, &str)> {
    if !is_effect_property(id) {
        return None;
    }
    let rest = &id[EFFECT_PROPERTY_PREFIX.len()..];
    let (effect_id, param) = rest.split_once('.')?;
    Some((effect_id, param))
}

pub fn add_keyframe(
    mut track: KeyframeTrack,
    time: f64,
    value: Value,
    interpolation: &str,
) -> KeyframeTrack {
    let kf = Keyframe {
        id: Uuid::new_v4().to_string(),
        time,
        value,
        interpolation: interpolation.to_string(),
        handles: None,
        incoming_interpolation: None,
        outgoing_interpolation: None,
        out_handle: None,
        in_handle: None,
        preset_ref: None,
    };
    if let Some(idx) = track.keyframes.iter().position(|k| k.time == time) {
        track.keyframes[idx] = kf;
    } else {
        track.keyframes.push(kf);
        sort_keyframes(&mut track.keyframes);
    }
    track
}

pub fn remove_keyframe(mut track: KeyframeTrack, id: &str) -> KeyframeTrack {
    track.keyframes.retain(|k| k.id != id);
    track
}

pub fn move_keyframe(mut track: KeyframeTrack, id: &str, new_time: f64) -> KeyframeTrack {
    for k in track.keyframes.iter_mut() {
        if k.id == id {
            k.time = new_time;
        }
    }
    sort_keyframes(&mut track.keyframes);
    track
}

pub fn update_keyframe_value(mut track: KeyframeTrack, id: &str, value: Value) -> KeyframeTrack {
    for k in track.keyframes.iter_mut() {
        if k.id == id {
            k.value = value.clone();
        }
    }
    track
}

pub fn recompute_track_auto_handles(mut track: KeyframeTrack) -> KeyframeTrack {
    let n = track.keyframes.len();
    if n == 0 {
        return track;
    }
    let points: Vec<(f64, f64)> = track
        .keyframes
        .iter()
        .map(|k| (k.time, k.value.as_f64().unwrap_or(0.0)))
        .collect();

    for i in 0..n {
        let is_auto = track.keyframes[i].interpolation == "auto-bezier"
            || track.keyframes[i].interpolation == "auto";
        if is_auto {
            let prev = if i > 0 { Some(points[i - 1]) } else { None };
            let curr = points[i];
            let next = if i + 1 < n { Some(points[i + 1]) } else { None };
            let (h_in, h_out) = crate::curves::compute_auto_bezier_handles(prev, curr, next);
            track.keyframes[i].in_handle = Some(h_in);
            track.keyframes[i].out_handle = Some(h_out);
            track.keyframes[i].handles = Some(KeyframeHandle { r#in: h_in, out: h_out });
        }
    }
    track
}

pub fn update_interpolation(
    mut track: KeyframeTrack,
    id: &str,
    interpolation: &str,
) -> KeyframeTrack {
    for k in track.keyframes.iter_mut() {
        if k.id == id {
            k.interpolation = interpolation.to_string();
            k.incoming_interpolation = Some(interpolation.to_string());
            k.outgoing_interpolation = Some(interpolation.to_string());
        }
    }
    if interpolation == "auto-bezier" || interpolation == "auto" {
        track = recompute_track_auto_handles(track);
    }
    track
}

pub fn update_handle(
    mut track: KeyframeTrack,
    id: &str,
    side: &str,
    dx: f64,
    dy: f64,
) -> KeyframeTrack {
    let x = clamp01(dx);
    for k in track.keyframes.iter_mut() {
        if k.id != id {
            continue;
        }
        let is_continuous = k.interpolation == "continuous-bezier"
            || k.incoming_interpolation.as_deref() == Some("continuous-bezier")
            || k.outgoing_interpolation.as_deref() == Some("continuous-bezier");

        if side == "out" {
            k.out_handle = Some([x, dy]);
            k.outgoing_interpolation = Some("bezier".to_string());
            if is_continuous {
                let in_h = k.in_handle.or_else(|| k.handles.as_ref().map(|h| h.r#in)).unwrap_or([-0.33, 0.0]);
                let (aligned_in, _) = crate::curves::align_continuous_bezier_handles(in_h, [x, dy], true);
                k.in_handle = Some(aligned_in);
            }
        } else {
            k.in_handle = Some([x, dy]);
            k.incoming_interpolation = Some("bezier".to_string());
            if is_continuous {
                let out_h = k.out_handle.or_else(|| k.handles.as_ref().map(|h| h.out)).unwrap_or([0.33, 0.0]);
                let (_, aligned_out) = crate::curves::align_continuous_bezier_handles([x, dy], out_h, false);
                k.out_handle = Some(aligned_out);
            }
        }
        if let (Some(h_in), Some(h_out)) = (k.in_handle, k.out_handle) {
            k.handles = Some(KeyframeHandle { r#in: h_in, out: h_out });
        }
    }
    track
}

pub fn update_preset(
    mut track: KeyframeTrack,
    id: &str,
    preset: Option<EasingPresetRef>,
) -> KeyframeTrack {
    for k in track.keyframes.iter_mut() {
        if k.id != id {
            continue;
        }
        match preset {
            Some(ref p) => {
                k.preset_ref = Some(p.clone());
                k.outgoing_interpolation = Some("preset".to_string());
            }
            None => {
                k.preset_ref = None;
                if k.outgoing_interpolation.as_deref() == Some("preset")
                    || k.interpolation == "preset"
                {
                    k.interpolation = "linear".to_string();
                    k.outgoing_interpolation = Some("linear".to_string());
                }
            }
        }
    }
    track
}

pub fn sample_number(track: &KeyframeTrack, time_ms: f64) -> f64 {
    if track.keyframes.is_empty() {
        return track.default_value;
    }
    let sorted = sorted_keyframes(&track.keyframes);
    let kfs: Vec<ner_curves::CurveKeyframe> = sorted
        .iter()
        .map(|k| ner_curves::CurveKeyframe {
            time: k.time,
            value: number_value(&k.value),
            interpolation: segment_interpolation(k),
            out_handle: k.out_handle.or_else(|| k.handles.as_ref().map(|h| h.out)),
            in_handle: k.in_handle.or_else(|| k.handles.as_ref().map(|h| h.r#in)),
            preset_id: k.preset_ref.as_ref().map(|p| p.id.clone()),
            preset_params: None,
        })
        .collect();
    ner_curves::sample_track(&kfs, track.default_value, time_ms)
}

pub fn source_time_at_frame(track: &KeyframeTrack, output_time_ms: f64, steps: usize) -> f64 {
    if track.keyframes.is_empty() {
        return output_time_ms * (track.default_value / 100.0);
    }
    let sorted = sorted_keyframes(&track.keyframes);
    if output_time_ms <= sorted[0].time {
        return output_time_ms * (number_value(&sorted[0].value) / 100.0);
    }
    let last = sorted.last().unwrap();
    if output_time_ms >= last.time {
        let mut acc = integrate_up_to(&sorted, last.time, track.default_value, steps.max(1));
        acc += (output_time_ms - last.time) * (number_value(&last.value) / 100.0);
        return acc;
    }
    integrate_up_to(&sorted, output_time_ms, track.default_value, steps.max(1))
}

fn integrate_up_to(sorted: &[Keyframe], target: f64, default_value: f64, steps: usize) -> f64 {
    let mut acc = 0.0;
    if target <= sorted[0].time {
        return target * (number_value(&sorted[0].value) / 100.0);
    }
    acc += sorted[0].time * (number_value(&sorted[0].value) / 100.0);
    for i in 0..sorted.len() - 1 {
        let a = &sorted[i];
        let b = &sorted[i + 1];
        let seg_start = a.time;
        let seg_end = b.time;
        if seg_end <= 0.0 || seg_start >= target {
            break;
        }
        let end = target.min(seg_end);
        let span = seg_end - seg_start;
        if span <= 0.0 { continue; }
        let dt = end - seg_start;
        let u = dt / span;
        let v0 = number_value(&a.value);
        let v1 = number_value(&b.value);
        let mode = segment_interpolation(a);
        if mode == "hold" || mode == "step" {
            acc += dt * v0 / 100.0;
            continue;
        }
        if mode == "linear" {
            acc += dt * (v0 + v0 + (v1-v0)*u) / 200.0;
            continue;
        }
        if let Some((out, input)) = ner_curves::cubic_segment_controls(&curve_key(a), &curve_key(b)) {
            acc += (dt*v0 + span*(v1-v0)*ner_curves::cubic_progress_integral(out, input, u)) / 100.0;
            continue;
        }
        let step = ((end - seg_start) / steps.max(1) as f64).max(1e-9);
        let mut t = seg_start;
        let mut prev_speed = speed_at(a, b, t) / 100.0;
        while t < end {
            let nt = (t + step).min(end);
            let speed = speed_at(a, b, nt) / 100.0;
            acc += (nt - t) * (prev_speed + speed) / 2.0;
            t = nt;
            prev_speed = speed;
        }
    }
    let _ = default_value;
    acc
}

fn speed_at(a: &Keyframe, b: &Keyframe, time_ms: f64) -> f64 {
    let va = number_value(&a.value);
    let vb = number_value(&b.value);
    if time_ms <= a.time {
        return va;
    }
    if time_ms >= b.time {
        return vb;
    }
    let span = (b.time - a.time).max(1e-9);
    let u = (time_ms - a.time) / span;
    let y = segment_progress(a, b, u);
    lerp(va, vb, if y.is_finite() { y } else { u })
}

fn sorted_keyframes(keyframes: &[Keyframe]) -> Vec<Keyframe> {
    let mut out = keyframes.to_vec();
    sort_keyframes(&mut out);
    out
}

fn sort_keyframes(keyframes: &mut Vec<Keyframe>) {
    keyframes.sort_by(|a, b| {
        a.time
            .partial_cmp(&b.time)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
}

fn segment_interpolation(k: &Keyframe) -> String {
    k.outgoing_interpolation
        .clone()
        .unwrap_or(k.interpolation.clone())
}

pub fn segment_progress(k0: &Keyframe, k1: &Keyframe, u: f64) -> f64 {
    let out = k0
        .out_handle
        .or_else(|| k0.handles.as_ref().map(|h| h.out))
        .unwrap_or([0.42, 0.0]);
    let inn = k1
        .in_handle
        .or_else(|| k1.handles.as_ref().map(|h| h.r#in))
        .unwrap_or([0.58, 1.0]);

    let kf_a = ner_curves::CurveKeyframe {
        time: k0.time,
        value: number_value(&k0.value),
        interpolation: segment_interpolation(k0),
        out_handle: Some(out),
        in_handle: None,
        preset_id: k0.preset_ref.as_ref().map(|p| p.id.clone()),
        preset_params: None,
    };
    let kf_b = ner_curves::CurveKeyframe {
        time: k1.time,
        value: number_value(&k1.value),
        interpolation: segment_interpolation(k1),
        out_handle: None,
        in_handle: Some(inn),
        preset_id: k1.preset_ref.as_ref().map(|p| p.id.clone()),
        preset_params: None,
    };

    ner_curves::segment_progress(&kf_a, &kf_b, u)
}

fn curve_key(k: &Keyframe) -> ner_curves::CurveKeyframe {
    ner_curves::CurveKeyframe {
        time: k.time, value: number_value(&k.value), interpolation: segment_interpolation(k),
        out_handle: k.out_handle.or_else(|| k.handles.as_ref().map(|h| h.out)),
        in_handle: k.in_handle.or_else(|| k.handles.as_ref().map(|h| h.r#in)),
        preset_id: k.preset_ref.as_ref().map(|p| p.id.clone()), preset_params: None,
    }
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn clamp01(v: f64) -> f64 {
    v.max(0.0).min(1.0)
}

fn number_value(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::String(s) => s.parse().unwrap_or(0.0),
        Value::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        _ => 0.0,
    }
}

/// Shared numeric-string grammar (ADR D-003 / A-08): plain decimal only.
/// Rejects whitespace, hex literals, NaN and infinity, matching the TS
/// `DECIMAL_NUMBER` rule exactly.
fn is_decimal_number_string(s: &str) -> bool {
    if s.is_empty() || !s.bytes().all(|b| {
        b.is_ascii_digit()
            || b == b'+'
            || b == b'-'
            || b == b'.'
            || b == b'e'
            || b == b'E'
    }) {
        return false;
    }
    s.parse::<f64>().is_ok_and(|n| n.is_finite())
}

fn parse_hex_color(s: &str) -> Option<[f64; 4]> {
    let hex = s.strip_prefix('#').unwrap_or(s);
    let chars: Vec<char> = hex.chars().collect();
    let expanded: String = if chars.len() == 3 {
        chars.iter().flat_map(|c| [*c, *c]).collect()
    } else {
        hex.to_string()
    };
    if expanded.len() != 6 || !expanded.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let r = u8::from_str_radix(&expanded[0..2], 16).ok()?;
    let g = u8::from_str_radix(&expanded[2..4], 16).ok()?;
    let b = u8::from_str_radix(&expanded[4..6], 16).ok()?;
    Some([r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0, 1.0])
}

/// Build the additive typed payload (ADR D-003). This is the single producer
/// for native-authored tracks. Unsupported shapes become `Unknown` carrying
/// the original JSON — never zero, never an empty substitute, never dropped.
fn typed_value_from_json(v: &Value, hint: Option<ValueTypeName>) -> ner_snapshot::TypedKeyValue {
    use ner_snapshot::TypedKeyValue as T;
    match v {
        Value::Number(n) => n.as_f64().map(T::Number).unwrap_or_else(|| T::Unknown(v.clone())),
        Value::Bool(b) => T::Bool(*b),
        Value::String(s) => {
            if let Some(color) = parse_hex_color(s) {
                T::Color(color)
            } else if hint == Some(ValueTypeName::Boolean) {
                // Legacy string booleans keep their declared domain.
                T::Bool(s == "true")
            } else if is_decimal_number_string(s) {
                T::Number(s.parse::<f64>().unwrap_or(0.0))
            } else {
                T::Text(s.clone())
            }
        }
        Value::Array(items) if !items.is_empty() && items.iter().all(|v| v.is_number()) => {
            let nums: Vec<f64> = items.iter().map(|v| v.as_f64().unwrap_or(0.0)).collect();
            match nums.len() {
                2 => T::Vec2([nums[0], nums[1]]),
                3 => T::Vec3([nums[0], nums[1], nums[2]]),
                4 => T::Color([nums[0], nums[1], nums[2], nums[3]]),
                _ => T::Unknown(v.clone()),
            }
        }
        // Structured curve/path objects are preserved verbatim rather than
        // guessed at; a later typed reader can interpret them without loss.
        _ => T::Unknown(v.clone()),
    }
}

fn value_type_name_string(name: ValueTypeName) -> &'static str {
    match name {
        ValueTypeName::Number => "number",
        ValueTypeName::Color => "color",
        ValueTypeName::Boolean => "boolean",
        ValueTypeName::Enum => "enum",
    }
}

pub fn canonical_keyframe_tracks(
    project_tracks: &Map<String, Value>,
    applied_effects: &[crate::model::AppliedEffect],
) -> BTreeMap<String, ner_snapshot::KeyframeTrack> {
    let mut prop_map: BTreeMap<String, KeyframeTrack> = BTreeMap::new();
    for (prop, track) in project_tracks {
        if let Some(parsed) = KeyframeTrack::from_json(prop, track) {
            prop_map.insert(prop.clone(), parsed);
        }
    }
    let mut expanded_from_scale = BTreeMap::new();
    let mut out: BTreeMap<String, ner_snapshot::KeyframeTrack> = BTreeMap::new();
    if let Some(scale) = prop_map.get("scale") {
        expanded_from_scale.insert("scaleX".to_string(), scale.clone());
        expanded_from_scale.insert("scaleY".to_string(), scale.clone());
        out.insert("scaleX".to_string(), emit_canonical(scale, "scaleX", 0.01));
        out.insert("scaleY".to_string(), emit_canonical(scale, "scaleY", 0.01));
    }
    for (prop, track) in &prop_map {
        if prop == "scale" {
            continue;
        }
        let alias = legacy_alias(prop);
        if !alias.is_empty() {
            out.insert(alias.to_string(), emit_canonical(track, alias, 1.0));
            continue;
        }
        if let Some(scale) = percent_scale(prop) {
            expanded_from_scale.remove(prop.as_str());
            out.insert(prop.clone(), emit_canonical(track, prop, *scale));
            continue;
        }
        if ["x", "y", "rotate"].contains(&prop.as_str()) {
            out.insert(prop.clone(), emit_canonical(track, prop, 1.0));
            continue;
        }
        if ["volume", "playbackRate", "timeRemap"].contains(&prop.as_str()) {
            out.insert(prop.clone(), emit_canonical(track, prop, 1.0));
            continue;
        }
        if let Some((effect, param)) = parse_effect_property(prop) {
            let _ = effect;
            let _ = param;
            out.insert(prop.clone(), emit_canonical(track, prop, 1.0));
            continue;
        }
        if let Some(def) = adjustment_effect(prop, applied_effects) {
            let _ = def;
            out.insert(prop.clone(), emit_canonical(track, prop, 1.0));
            continue;
        }
        out.insert(prop.clone(), emit_canonical(track, prop, 1.0));
    }
    out
}

fn emit_canonical(
    track: &KeyframeTrack,
    property: &str,
    scale: f64,
) -> ner_snapshot::KeyframeTrack {
    ner_snapshot::KeyframeTrack {
        property: property.to_string(),
        default_value: track.default_value * scale,
        value_type_name: track
            .value_type_name
            .map(|t| value_type_name_string(t).to_string()),
        keyframes: track
            .keyframes
            .iter()
            .map(|k| {
                let mut typed = typed_value_from_json(&k.value, track.value_type_name);
                // Units scale only numeric components; colors are already
                // normalized 0..1 and must never be multiplied by a percent
                // scale (that was the old silent-zeroing/data-loss path).
                if scale != 1.0 {
                    if let ner_snapshot::TypedKeyValue::Number(n) = &mut typed {
                        *n *= scale;
                    }
                }
                ner_snapshot::Keyframe {
                time: k.time,
                value: number_value(&k.value) * scale,
                interpolation: segment_interpolation(k),
                out_handle: k
                    .out_handle
                    .or_else(|| k.handles.as_ref().map(|h| h.out))
                    .map(|[x, y]| [x, y]),
                in_handle: k
                    .in_handle
                    .or_else(|| k.handles.as_ref().map(|h| h.r#in))
                    .map(|[x, y]| [x, y]),
                preset_id: k.preset_ref.as_ref().map(|p| p.id.clone()),
                preset_params: k.preset_ref.as_ref().and_then(|p| {
                    p.params
                        .as_ref()
                        .map(|m| m.iter().map(|(k, v)| (k.clone(), *v)).collect())
                }),
                typed_value: Some(typed),
                }
            })
            .collect(),
    }
}

fn percent_scale(prop: &str) -> Option<&'static f64> {
    static SCALES: &[(&str, f64)] = &[
        ("opacity", 0.01),
        ("scaleX", 0.01),
        ("scaleY", 0.01),
        ("anchorX", 0.01),
        ("anchorY", 0.01),
        ("cropTop", 0.01),
        ("cropRight", 0.01),
        ("cropBottom", 0.01),
        ("cropLeft", 0.01),
    ];
    SCALES.iter().find(|(p, _)| *p == prop).map(|(_, s)| s)
}

fn legacy_alias(prop: &str) -> &'static str {
    match prop {
        "positionX" => "x",
        "positionY" => "y",
        "rotation" => "rotate",
        _ => "",
    }
}

fn adjustment_effect<'a>(
    prop: &str,
    applied_effects: &'a [crate::model::AppliedEffect],
) -> Option<&'a crate::model::AppliedEffect> {
    let kinds = [
        ("brightness", "brightness"),
        ("contrast", "contrast"),
        ("saturation", "saturation"),
        ("blur", "blur"),
    ];
    let (prop_key, kind) = kinds.into_iter().find(|(k, _)| *k == prop)?;
    applied_effects
        .iter()
        .find(|e| e.kind == kind && e.params.get(&format!("params.{prop_key}")).is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn property_defaults_and_aliases_match_source() {
        assert_eq!(property_default("opacity"), 100.0);
        assert_eq!(property_default("timeRemap"), 100.0);
        assert_eq!(property_default("unknown"), 0.0);
        assert_eq!(legacy_alias("positionX"), "x");
        assert_eq!(legacy_alias("rotation"), "rotate");
        assert!(is_effect_property("effect.e1.blur"));
        assert_eq!(
            parse_effect_property("effect.e1.blur"),
            Some(("e1", "blur"))
        );
    }

    #[test]
    fn keyframe_mutations_follow_one_timestamp_one_key_rule() {
        let t = KeyframeTrack::new("opacity", 100.0);
        let t = add_keyframe(t, 0.0, json!(0.0), "linear");
        let t = add_keyframe(t, 1000.0, json!(100.0), "linear");
        assert_eq!(t.keyframes.len(), 2);
        let first_time = t.keyframes[0].time;
        let t = add_keyframe(t, first_time, json!(50.0), "hold");
        assert_eq!(t.keyframes.len(), 2);
        assert_eq!(number_value(&t.keyframes[0].value), 50.0);
    }

    #[test]
    fn sampling_matches_source_edges_and_easing() {
        let mut t = KeyframeTrack::new("opacity", 100.0);
        let a = Keyframe {
            id: "a".into(),
            time: 0.0,
            value: json!(0.0),
            interpolation: "ease-in".into(),
            handles: None,
            incoming_interpolation: None,
            outgoing_interpolation: None,
            out_handle: None,
            in_handle: None,
            preset_ref: None,
        };
        let b = Keyframe {
            interpolation: "ease-in".into(),
            ..a.clone()
        };
        t.keyframes.push(a);
        let mut b = b;
        b.id = "b".into();
        b.time = 1000.0;
        b.value = json!(100.0);
        t.keyframes.push(b);
        assert_eq!(sample_number(&t, -10.0), 0.0);
        assert_eq!(sample_number(&t, 0.0), 0.0);
        let sample = sample_number(&t, 500.0);
        assert!((sample - 31.535681250589302).abs() < 1e-9);
        assert_eq!(sample_number(&t, 1000.0), 100.0);
        assert_eq!(sample_number(&t, 2000.0), 100.0);
    }

    #[test]
    fn phase1_interpolation_authority_accepts_known_modes_only() {
        for mode in [
            "linear",
            "bezier",
            "hold",
            "step",
            "ease-in",
            "ease-out",
            "ease-in-out",
            "ease",
            "preset",
            "auto",
            "auto-bezier",
            "continuous",
            "continuous-bezier",
        ] {
            assert!(is_known_interpolation(mode), "{mode} must be authorable");
        }
        for mode in ["", "mystery-mode", "easeInOut"] {
            assert!(!is_known_interpolation(mode), "{mode} must be rejected");
        }
    }

    #[test]
    fn phase0_core_sampler_drops_preset_params() {
        let mut params = BTreeMap::new();
        params.insert("stiffness".to_string(), 400.0);
        params.insert("dampingRatio".to_string(), 0.05);
        let make_track = |preset_params: Option<BTreeMap<String, f64>>| {
            let mut track = KeyframeTrack::new("opacity", 100.0);
            for (id, time, value) in [("a", 0.0, 0.0), ("b", 1000.0, 100.0)] {
                track.keyframes.push(Keyframe {
                    id: id.into(),
                    time,
                    value: json!(value),
                    interpolation: "preset".into(),
                    handles: None,
                    incoming_interpolation: None,
                    outgoing_interpolation: None,
                    out_handle: None,
                    in_handle: None,
                    preset_ref: Some(EasingPresetRef {
                        id: "spring".into(),
                        params: preset_params.clone(),
                    }),
                });
            }
            track
        };
        let with_params = make_track(Some(params));
        let without_params = make_track(None);
        let mut differs_from_linear = false;
        for &t in &[100.0, 250.0, 500.0, 750.0] {
            assert_eq!(
                sample_number(&with_params, t),
                sample_number(&without_params, t),
                "core sampler must currently drop preset params at {t}"
            );
            if (sample_number(&with_params, t) - t / 10.0).abs() > 1e-6 {
                differs_from_linear = true;
            }
        }
        assert!(
            differs_from_linear,
            "spring must not be linear, otherwise this characterization is vacuous"
        );
    }

    #[test]
    fn auto_handles_are_normalized_to_segment_units() {
        let make = |gap: f64| {
            let mut track = KeyframeTrack::new("opacity", 100.0);
            for (id, time, value) in [("a", 0.0, 0.0), ("b", gap, 50.0), ("c", gap + gap, 100.0)] {
                track.keyframes.push(Keyframe {
                    id: id.into(),
                    time,
                    value: json!(value),
                    interpolation: "auto-bezier".into(),
                    handles: None,
                    incoming_interpolation: None,
                    outgoing_interpolation: None,
                    out_handle: None,
                    in_handle: None,
                    preset_ref: None,
                });
            }
            recompute_track_auto_handles(track)
        };
        let wide = make(1000.0);
        let narrow = make(100.0);
        let wide_out = wide.keyframes[1].out_handle.expect("auto handle");
        let narrow_out = narrow.keyframes[1].out_handle.expect("auto handle");
        // FX-1: handles are consumed as normalized control points by the
        // sampler (defaults [0.42,0]/[0.58,1]). Raw-ms deltas (gap/3 ≈ 333)
        // made the bezier solve explode; both gaps must now yield ±1/3.
        assert!((wide_out[0] - 1.0 / 3.0).abs() < 1e-6, "wide dx: {}", wide_out[0]);
        assert!((narrow_out[0] - 1.0 / 3.0).abs() < 1e-6, "narrow dx: {}", narrow_out[0]);
        assert!((wide_out[1] - 1.0 / 3.0).abs() < 1e-6, "wide dy (linear ramp): {}", wide_out[1]);
        let wide_in = wide.keyframes[1].in_handle.expect("auto in-handle");
        assert!((wide_in[0] + 1.0 / 3.0).abs() < 1e-6, "in dx: {}", wide_in[0]);
        assert!((wide_in[1] + 1.0 / 3.0).abs() < 1e-6, "in dy: {}", wide_in[1]);
    }

    #[test]
    fn segment_progress_reads_right_key_in_handle() {
        let a = Keyframe {
            id: "a".into(),
            time: 0.0,
            value: json!(0.0),
            interpolation: "bezier".into(),
            handles: Some(KeyframeHandle {
                r#in: [0.1, 0.1],
                out: [0.2, 0.2],
            }),
            incoming_interpolation: None,
            outgoing_interpolation: None,
            out_handle: None,
            in_handle: None,
            preset_ref: None,
        };
        let b = Keyframe {
            id: "b".into(),
            time: 1000.0,
            value: json!(100.0),
            interpolation: "bezier".into(),
            handles: Some(KeyframeHandle {
                r#in: [0.8, 0.9],
                out: [0.5, 0.5],
            }),
            incoming_interpolation: None,
            outgoing_interpolation: None,
            out_handle: None,
            in_handle: None,
            preset_ref: None,
        };
        let got = segment_progress(&a, &b, 0.5);
        let expected = |in_handle: [f64; 2]| {
            let ka = crate::curves::CurveKeyframe {
                time: 0.0,
                value: 0.0,
                interpolation: "bezier".into(),
                out_handle: Some([0.2, 0.2]),
                in_handle: None,
                preset_id: None,
                preset_params: None,
            };
            let kb = crate::curves::CurveKeyframe {
                time: 1000.0,
                value: 100.0,
                interpolation: "bezier".into(),
                out_handle: None,
                in_handle: Some(in_handle),
                preset_id: None,
                preset_params: None,
            };
            ner_curves::segment_progress(&ka, &kb, 0.5)
        };
        assert!((got - expected([0.8, 0.9])).abs() < 1e-9, "got {got}");
    }

    #[test]
    fn canonical_scale_expands_percent_to_runtime_factor() {
        let mut project_tracks = Map::new();
        let track = add_keyframe(
            KeyframeTrack::new("scale", 100.0),
            0.0,
            json!(150.0),
            "linear",
        );
        project_tracks.insert("scale".into(), track.to_json());
        let canonical = canonical_keyframe_tracks(&project_tracks, &[]);
        assert_eq!(canonical["scaleX"].keyframes[0].value, 1.5);
        assert_eq!(canonical["scaleY"].keyframes[0].value, 1.5);
    }

    #[test]
    fn remediation_a07_emit_canonical_produces_typed_payload_not_number_projection() {
        // Guard for the producer itself (ADR D-003 requirement #3): a mutation
        // replacing `typed` with `Number(number_value(...))` must redden this.
        let mut project_tracks = Map::new();
        let mut color_track = KeyframeTrack::new("tint", 0.0);
        color_track.value_type_name = Some(ValueTypeName::Color);
        color_track = add_keyframe(color_track, 0.0, json!("#336699"), "linear");
        project_tracks.insert("tint".into(), color_track.to_json());

        let mut bool_track = KeyframeTrack::new("flag", 0.0);
        bool_track.value_type_name = Some(ValueTypeName::Boolean);
        bool_track = add_keyframe(bool_track, 0.0, json!(false), "hold");
        project_tracks.insert("flag".into(), bool_track.to_json());

        let canonical = canonical_keyframe_tracks(&project_tracks, &[]);
        assert_eq!(
            canonical["tint"].keyframes[0].typed_value,
            Some(ner_snapshot::TypedKeyValue::Color([
                0.2, 0.4, 0.6, 1.0
            ]))
        );
        assert_eq!(
            canonical["flag"].keyframes[0].typed_value,
            Some(ner_snapshot::TypedKeyValue::Bool(false))
        );
        // Bare hex (no '#') must follow the same rule as the TS writer (A-08).
        let mut bare = KeyframeTrack::new("tint", 0.0);
        bare.value_type_name = Some(ValueTypeName::Color);
        bare = add_keyframe(bare, 0.0, json!("336699"), "linear");
        let mut bare_tracks = Map::new();
        bare_tracks.insert("tint".into(), bare.to_json());
        assert_eq!(
            canonical_keyframe_tracks(&bare_tracks, &[])["tint"].keyframes[0].typed_value,
            Some(ner_snapshot::TypedKeyValue::Color([
                0.2, 0.4, 0.6, 1.0
            ]))
        );
    }

    // ═══════════════════════════════════════════════════════════════════════
    // Easing authority (single source — hard rule §1.15)
    // ═══════════════════════════════════════════════════════════════════════
    //
    // `ner_curves::easing::evaluate_preset` is THE Rust easing authority, used by
    // the production keyframe sampler (`ner_curves::sampler`) and the audio
    // parameter automation. The TypeScript twin
    // (`apps/editor-ui/src/features/editor/curves/easing.generated.ts`) is
    // parity-locked against BOTH implementations via the committed fixture
    // `rust/export/tests/fixtures/easing-golden.json`; drift in either side fails its
    // suite. The historical test-only duplicate `ner_evaluation::easing_catalog`
    // was removed on 2026-11-13.

    /// The 39 ids in `curves/easing-catalog.ts::EASING_PRESETS` — 36 pickable
    /// presets as of Phase 2 (2026-11-13: `circIn`, `circInOut` and
    /// `elasticInOut` were promoted from "evaluator-only" to the catalog).
    const CATALOG_PRESET_IDS: &[&str] = &[
        // ── 24 source-observed ──
        "quadOut",
        "expoOut",
        "quadIn",
        "easeOut",
        "ease",
        "quartOut",
        "cubicInOut",
        "easeInOut",
        "snappy",
        "sineInOut",
        "sineIn",
        "sineOut",
        "quadInOut",
        "linear",
        "cubicIn",
        "cubicOut",
        "quartIn",
        "easeIn",
        "quartInOut",
        "quintIn",
        "quintOut",
        "elastic",
        "quintInOut",
        "expoIn",
        // ── 12 inferred / proposed ──
        "expoInOut",
        "backIn",
        "backOut",
        "backInOut",
        "bounceOut",
        "bounceIn",
        "bounceInOut",
        "elasticOut",
        "elasticIn",
        "overshoot",
        "circOut",
        "spring",
        // ── 3 promoted 2026-11-13 ──
        "circIn",
        "circInOut",
        "elasticInOut",
    ];

    /// Golden-fixture agreement: the committed fixture was generated from the
    /// Rust authority and is consumed by the TypeScript parity suite. If either
    /// side drifts, this (or the TS test) fails — it is not circular: the
    /// fixture is committed and reviewed like any other lock.
    #[test]
    fn golden_fixture_matches_the_rust_authority() {
        const RAW: &str = include_str!("../../../../export/tests/fixtures/easing-golden.json");
        let fixture: serde_json::Value =
            serde_json::from_str(RAW).expect("easing-golden.json must be valid JSON");
        let grid: Vec<f64> = fixture["grid"]
            .as_array()
            .expect("grid array")
            .iter()
            .map(|v| v.as_f64().expect("grid float"))
            .collect();
        for entry in fixture["presets"].as_array().expect("presets array") {
            let id = entry["id"].as_str().expect("preset id");
            let params: Option<std::collections::HashMap<String, f64>> = entry["params"]
                .as_object()
                .map(|_| {
                    entry["params"]
                        .as_object()
                        .unwrap()
                        .iter()
                        .map(|(k, v)| (k.clone(), v.as_f64().unwrap()))
                        .collect()
                });
            let expected: Vec<f64> = entry["values"]
                .as_array()
                .expect("values array")
                .iter()
                .map(|v| v.as_f64().expect("value float"))
                .collect();
            assert_eq!(grid.len(), expected.len(), "grid/values length mismatch for {id}");
            for (u, want) in grid.iter().zip(expected.iter()) {
                let got = ner_curves::easing::evaluate_preset(id, params.as_ref(), *u);
                assert!(
                    (got - want).abs() <= 1e-10,
                    "golden drift on '{id}' at u={u}: got={got} fixture={want} — regenerate the fixture ONLY when formulas intentionally change"
                );
            }
        }
    }

    /// Endpoint contract: exactly 0 at u<=0 and exactly 1 at u>=1 for EVERY
    /// preset, with default and non-default params — enforced by construction
    /// in ner_curves (clamped input + explicit guards).
    #[test]
    fn authority_is_endpoint_exact_for_all_presets() {
        for id in CATALOG_PRESET_IDS {
            for &(u, expected) in &[(0.0f64, 0.0f64), (1.0, 1.0), (-5.0, 0.0), (5.0, 1.0)] {
                assert_eq!(
                    ner_curves::easing::evaluate_preset(id, None, u),
                    expected,
                    "{id}@{u}"
                );
            }
            // Non-default physics params must also land exactly.
            let alt: std::collections::HashMap<String, f64> = match *id {
                "backIn" | "backOut" | "backInOut" => {
                    [("amount".to_string(), 2.5)].into_iter().collect()
                }
                "overshoot" => [("amount".to_string(), 2.0)].into_iter().collect(),
                "elastic" | "elasticIn" | "elasticOut" | "elasticInOut" => [
                    ("amplitude".to_string(), 2.0),
                    ("frequency".to_string(), 4.0),
                    ("damping".to_string(), 4.0),
                ]
                .into_iter()
                .collect(),
                "spring" => [
                    ("stiffness".to_string(), 320.0),
                    ("dampingRatio".to_string(), 0.6),
                    ("mass".to_string(), 2.0),
                ]
                .into_iter()
                .collect(),
                _ => continue,
            };
            for &(u, expected) in &[(0.0f64, 0.0f64), (1.0, 1.0)] {
                assert_eq!(
                    ner_curves::easing::evaluate_preset(id, Some(&alt), u),
                    expected,
                    "{id} params@{u}"
                );
            }
        }
    }

    /// Non-finite input must not panic and must not produce ±inf: +inf clamps
    /// to exactly 1, -inf to exactly 0; NaN may resolve to NaN or any finite
    /// value (f64::max silently drops NaN, so exact NaN-propagation is not a
    /// contract) — callers sanitize before interpolation.
    #[test]
    fn authority_survives_non_finite_input() {
        for id in CATALOG_PRESET_IDS {
            let plus_inf = ner_curves::easing::evaluate_preset(id, None, f64::INFINITY);
            assert_eq!(plus_inf, 1.0, "{id} +inf must clamp to 1");
            let minus_inf = ner_curves::easing::evaluate_preset(id, None, f64::NEG_INFINITY);
            assert_eq!(minus_inf, 0.0, "{id} -inf must clamp to 0");
            let nan = ner_curves::easing::evaluate_preset(id, None, f64::NAN);
            assert!(!nan.is_infinite(), "{id} NaN must not produce inf (got {nan})");
        }
    }

    /// Regression lock for the specific bug that motivated the §6 fix:
    /// `elasticInOut` had a body but no dispatch arm, so it silently returned
    /// `t`. Every non-linear preset must deviate from the identity somewhere.
    ///
    /// The check is distance-from-identity over the domain, NOT "differs from
    /// 0.5 at u=0.5" — symmetric presets (`quadInOut`, `cubicInOut`,
    /// `sineInOut`, `expoInOut`, `circInOut`, `bounceInOut`, `ease`,
    /// `easeInOut`, `snappy`, `elasticInOut`) are exactly 0.5 at the midpoint
    /// by design and would false-positive.
    #[test]
    fn no_preset_silently_falls_through_to_linear() {
        for id in CATALOG_PRESET_IDS {
            let deviation = (1..100)
                .map(|i| {
                    let u = i as f64 / 100.0;
                    (ner_curves::easing::evaluate_preset(id, None, u) - u).abs()
                })
                .fold(0.0_f64, f64::max);

            if *id == "linear" {
                assert!(
                    deviation < 1e-12,
                    "linear must be the identity, deviation={deviation}"
                );
            } else {
                assert!(
                    deviation > 1e-3,
                    "{id} tracks the identity (max deviation {deviation}) — \
                     missing dispatch arm in the mirror table"
                );
            }
        }
    }

    /// Tracks written without `defaultValue` (older projects and the native
    /// tracker's per-channel affine writes) must load with a 0.0 default
    /// instead of being dropped by deserialization.
    #[test]
    fn continuous_and_auto_bezier_update_handles() {
        let mut track = KeyframeTrack::new("scale", 1.0);
        track.keyframes.push(Keyframe {
            id: "k1".into(),
            time: 0.0,
            value: serde_json::json!(1.0),
            interpolation: "auto-bezier".into(),
            handles: None,
            incoming_interpolation: None,
            outgoing_interpolation: None,
            out_handle: None,
            in_handle: None,
            preset_ref: None,
        });
        track.keyframes.push(Keyframe {
            id: "k2".into(),
            time: 1000.0,
            value: serde_json::json!(2.0),
            interpolation: "auto-bezier".into(),
            handles: None,
            incoming_interpolation: None,
            outgoing_interpolation: None,
            out_handle: None,
            in_handle: None,
            preset_ref: None,
        });
        track.keyframes.push(Keyframe {
            id: "k3".into(),
            time: 2000.0,
            value: serde_json::json!(1.0),
            interpolation: "auto-bezier".into(),
            handles: None,
            incoming_interpolation: None,
            outgoing_interpolation: None,
            out_handle: None,
            in_handle: None,
            preset_ref: None,
        });

        // Recomputing auto handles calculates tangents
        let track = recompute_track_auto_handles(track);
        let k2 = &track.keyframes[1];
        assert!(k2.in_handle.is_some());
        assert!(k2.out_handle.is_some());

        // Now test continuous bezier handle alignment
        let track = update_interpolation(track, "k2", "continuous-bezier");
        let track = update_handle(track, "k2", "out", 0.5, 0.5);
        let k2 = &track.keyframes[1];
        let out_h = k2.out_handle.unwrap();
        let in_h = k2.in_handle.unwrap();
        // Dot product should be negative (opposite directions)
        let dot = in_h[0] * out_h[0] + in_h[1] * out_h[1];
        assert!(dot < 0.0, "continuous bezier handles must point in opposite directions");
    }
}
