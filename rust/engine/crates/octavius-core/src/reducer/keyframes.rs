#![allow(non_snake_case)]

use crate::model::Project;
use serde_json::{Map, Value};

/// Merge two adjacent clip-local keyframe bags (`keyframes_by_clip[clip]`)
/// into one for a compound clip. The second bag's keyframe times shift by
/// `shift_ms` (its local origin moved with the merge); keyframe lists are
/// unioned and sorted by time (stable). Property bag metadata (defaults,
/// notes…) comes from the first bag when present, otherwise the second.
/// Returns `None` when both inputs are empty.
pub(crate) fn merge_keyframe_values(
    a: Option<Value>,
    b: Option<Value>,
    shift_ms: f64,
) -> Option<Value> {
    let a_obj = a
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let mut b_obj = b.and_then(|v| v.as_object().cloned()).unwrap_or_default();
    if a_obj.is_empty() && b_obj.is_empty() {
        return None;
    }
    for (_, track) in b_obj.iter_mut() {
        let Some(track_obj) = track.as_object_mut() else {
            continue;
        };
        let Some(kfs) = track_obj.get_mut("keyframes").and_then(Value::as_array_mut) else {
            continue;
        };
        for k in kfs {
            if let Some(t) = k.get("time").and_then(Value::as_f64) {
                if let Some(o) = k.as_object_mut() {
                    o.insert("time".to_string(), Value::from(t + shift_ms));
                }
            }
        }
    }
    let mut order: Vec<String> = a_obj.keys().cloned().collect();
    order.extend(b_obj.keys().filter(|k| !a_obj.contains_key(*k)).cloned());
    let mut out = Map::new();
    for prop in order {
        let av = a_obj.get(&prop).cloned();
        let bv = b_obj.get(&prop).cloned();
        match (av, bv) {
            (Some(mut at), Some(bt)) => {
                let a_kfs = at
                    .get("keyframes")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let b_kfs = bt
                    .get("keyframes")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut all: Vec<Value> = a_kfs;
                all.extend(b_kfs);
                all.sort_by(|x, y| {
                    let tx = x.get("time").and_then(Value::as_f64).unwrap_or(0.0);
                    let ty = y.get("time").and_then(Value::as_f64).unwrap_or(0.0);
                    tx.partial_cmp(&ty).unwrap_or(std::cmp::Ordering::Equal)
                });
                if let Some(obj) = at.as_object_mut() {
                    obj.insert("keyframes".to_string(), Value::Array(all));
                }
                out.insert(prop, at);
            }
            (Some(at), None) => {
                out.insert(prop, at);
            }
            (None, Some(bt)) => {
                out.insert(prop, bt);
            }
            (None, None) => {}
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(Value::Object(out))
    }
}

/// Partition a compound clip's keyframe bag (`keyframes_by_clip[merged]`)
/// across the children the merged clip is being split/restored back into.
/// Children must be in display order; the merged bag's time base equals the
/// first child's local origin. Assignment to children is left-biased (a
/// keyframe exactly on a boundary lands in the earlier child, consistent with
/// `partition_keyframe_value`). Returns `(child_id, bag)` pairs; children
/// receiving no keyframes are omitted.
pub(crate) fn partition_keyframe_values_multi(
    source: Option<&Value>,
    children: &[crate::model::Clip],
) -> Vec<(String, Value)> {
    let Some(obj) = source.and_then(|v| v.as_object()) else {
        return Vec::new();
    };
    if children.is_empty() {
        return Vec::new();
    }
    let mut offsets = Vec::with_capacity(children.len());
    let mut acc = 0.0;
    for c in children {
        offsets.push(acc);
        acc += c.display.to - c.display.from;
    }
    let mut bags: Vec<Map<String, Value>> = vec![Map::new(); children.len()];
    for (prop, track) in obj {
        let Some(track_obj) = track.as_object() else {
            continue;
        };
        let Some(kfs) = track_obj.get("keyframes").and_then(Value::as_array) else {
            continue;
        };
        let mut per_child: Vec<Vec<Value>> = vec![Vec::new(); children.len()];
        for k in kfs {
            let Some(u) = k.get("time").and_then(Value::as_f64) else {
                continue;
            };
            let mut target = children.len() - 1;
            for (i, c) in children.iter().enumerate() {
                let end = offsets[i] + (c.display.to - c.display.from);
                // Left-biased: a keyframe exactly on a boundary lands in the earlier child.
                if u <= end || i + 1 == children.len() {
                    target = i;
                    break;
                }
            }
            let mut moved = k.clone();
            if let Some(o) = moved.as_object_mut() {
                o.insert("time".to_string(), Value::from(u - offsets[target]));
            }
            per_child[target].push(moved);
        }
        for (i, list) in per_child.into_iter().enumerate() {
            if list.is_empty() {
                continue;
            }
            let mut next = track_obj.clone();
            next.insert("keyframes".to_string(), Value::Array(list));
            bags[i].insert(prop.clone(), Value::Object(next));
        }
    }
    children
        .iter()
        .zip(bags)
        .filter_map(|(c, b)| if b.is_empty() { None } else { Some((c.id.clone(), Value::Object(b))) })
        .collect()
}

fn split_boundary_id(key: &Value, time: f64, side: &str) -> Option<String> {
    let id = key.get("id")?.as_str()?;
    Some(format!("split-{id}-{:016x}-{side}", time.to_bits()))
}

/// Subdivide a scalar cubic in normalized time and value coordinates.
fn split_cubic_handles(
    out: [f64; 2], input: [f64; 2], u: f64,
) -> Option<(f64, [f64; 2], [f64; 2], [f64; 2], [f64; 2])> {
    if !out.iter().chain(input.iter()).all(|n| n.is_finite())
        || !(0.0..=1.0).contains(&out[0]) || !(0.0..=1.0).contains(&input[0])
        || !(0.0..1.0).contains(&u) { return None; }
    let mix = |a: [f64; 2], b: [f64; 2], t: f64| [
        a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t,
    ];
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..60 {
        let t = (lo + hi) * 0.5;
        let a = mix([0.0, 0.0], out, t);
        let b = mix(out, input, t);
        let c = mix(input, [1.0, 1.0], t);
        let p = mix(mix(a, b, t), mix(b, c, t), t);
        if p[0] < u { lo = t; } else { hi = t; }
    }
    let t = (lo + hi) * 0.5;
    let a = mix([0.0, 0.0], out, t);
    let b = mix(out, input, t);
    let c = mix(input, [1.0, 1.0], t);
    let d = mix(a, b, t);
    let e = mix(b, c, t);
    let p = mix(d, e, t);
    if p[0].abs() < 1e-12 || (1.0-p[0]).abs() < 1e-12
        || p[1].abs() < 1e-12 || (1.0-p[1]).abs() < 1e-12 { return None; }
    let left = |v: [f64; 2]| [v[0] / p[0], v[1] / p[1]];
    let right = |v: [f64; 2]| [(v[0]-p[0])/(1.0-p[0]), (v[1]-p[1])/(1.0-p[1])];
    Some((p[1], left(a), left(d), right(e), right(c)))
}

fn cubic_controls(a: &Value, b: &Value, mode: &str) -> Option<([f64; 2], [f64; 2])> {
    let handle = |key: &Value, direct: &str, nested: &str, default: [f64; 2]| {
        key.get(direct).or_else(|| key.get("handles").and_then(|h| h.get(nested)))
            .and_then(|v| serde_json::from_value::<[f64; 2]>(v.clone()).ok()).unwrap_or(default)
    };
    match mode {
        "bezier" | "auto-bezier" | "continuous-bezier" | "auto" | "continuous" =>
            Some((handle(a, "outHandle", "out", [0.42, 0.0]), handle(b, "inHandle", "in", [0.58, 1.0]))),
        "ease-in" => Some(([0.42, 0.0], [1.0, 1.0])),
        "ease-out" => Some(([0.0, 0.0], [0.58, 1.0])),
        "ease-in-out" | "ease" => Some(([0.42, 0.0], [0.58, 1.0])),
        "preset" => match a.get("presetRef")?.get("id")?.as_str()? {
            "ease" => Some(([0.25, 0.1], [0.25, 1.0])),
            "easeIn" | "ease-in" => Some(([0.42, 0.0], [1.0, 1.0])),
            "easeOut" | "ease-out" => Some(([0.0, 0.0], [0.58, 1.0])),
            "easeInOut" | "ease-in-out" => Some(([0.42, 0.0], [0.58, 1.0])),
            "snappy" => Some(([0.22, 1.0], [0.36, 1.0])),
            _ => None,
        },
        _ => None,
    }
}

/// Split clip-local tracks without changing their sampled values. Linear and
/// held segments can be subdivided exactly. Unsupported interior curves are
/// rejected before the caller mutates any clip.
pub(crate) fn partition_keyframe_value(
    source: &Value, local_split: f64, duration: f64,
) -> Option<(Value, Value)> {
    let tracks = source.as_object()?;
    let mut left = Map::new();
    let mut right = Map::new();
    for (property, track) in tracks {
        let object = track.as_object()?;
        let keys = object.get("keyframes")?.as_array()?;
        if property == "timeRemap" && !keys.is_empty() && keys.len() < 2 {
            return None;
        }
        let mut sorted = keys.clone();
        if sorted.iter().any(|k| !k.get("time").and_then(Value::as_f64).is_some_and(f64::is_finite)) {
            return None;
        }
        sorted.sort_by(|a, b| a["time"].as_f64().unwrap().total_cmp(&b["time"].as_f64().unwrap()));
        if sorted.windows(2).any(|w| w[0]["time"] == w[1]["time"]) {
            return None;
        }
        if sorted.is_empty() {
            left.insert(property.clone(), track.clone());
            right.insert(property.clone(), track.clone());
            continue;
        }
        let mut cubic_boundary = None;
        if property == "timeRemap" && !sorted.is_empty() {
            split_speed_source_delta(track, local_split)?;
        }
        {
            if let Some(i) = sorted.windows(2).position(|w|
                w[0]["time"].as_f64().unwrap() < local_split &&
                local_split < w[1]["time"].as_f64().unwrap())
            {
                let mode = sorted[i].get("outgoingInterpolation").and_then(Value::as_str)
                    .or_else(|| sorted[i].get("interpolation").and_then(Value::as_str)).unwrap_or("linear");
                if let Some((out, input)) = cubic_controls(&sorted[i], &sorted[i+1], mode) {
                    let at = sorted[i]["time"].as_f64()?;
                    let bt = sorted[i+1]["time"].as_f64()?;
                    let (progress, left_out, left_in, right_out, right_in) =
                        split_cubic_handles(out, input, (local_split-at)/(bt-at))?;
                    let obj = sorted[i].as_object_mut()?;
                    obj.insert("interpolation".into(), Value::from("bezier"));
                    obj.insert("outgoingInterpolation".into(), Value::from("bezier"));
                    obj.insert("outHandle".into(), serde_json::json!(left_out));
                    sorted[i+1].as_object_mut()?.insert("inHandle".into(), serde_json::json!(right_in));
                    cubic_boundary = Some((progress, left_in, right_out));
                }
            }
        }
        let exact = sorted.iter().find(|k| k["time"].as_f64() == Some(local_split));
        let mut boundary = if let Some(key) = exact {
            key.clone()
        } else {
            let before = sorted.iter().rev().find(|k| k["time"].as_f64().unwrap() < local_split);
            let after = sorted.iter().find(|k| k["time"].as_f64().unwrap() > local_split);
            match (before, after) {
                (Some(a), Some(b)) => {
                    let mode = a.get("outgoingInterpolation").and_then(Value::as_str)
                        .or_else(|| a.get("interpolation").and_then(Value::as_str)).unwrap_or("linear");
                    let mut key = a.clone();
                    let value = if let Some((progress, left_in, right_out)) = cubic_boundary {
                        let av = a.get("value")?.as_f64()?;
                        let bv = b.get("value")?.as_f64()?;
                        let obj = key.as_object_mut()?;
                        obj.insert("inHandle".into(), serde_json::json!(left_in));
                        obj.insert("outHandle".into(), serde_json::json!(right_out));
                        Value::from(av + (bv - av) * progress)
                    } else { match mode {
                        "hold" | "step" => a.get("value")?.clone(),
                        "linear" => {
                            let av = a.get("value")?.as_f64()?;
                            let bv = b.get("value")?.as_f64()?;
                            let at = a["time"].as_f64()?;
                            let bt = b["time"].as_f64()?;
                            Value::from(av + (bv - av) * ((local_split - at) / (bt - at)))
                        }
                        _ => return None,
                    }};
                    key.as_object_mut()?.insert("value".into(), value);
                    key
                }
                (Some(a), None) => a.clone(),
                (None, Some(b)) => {
                    let mut key = b.clone();
                    let obj = key.as_object_mut()?;
                    obj.insert("interpolation".into(), Value::from("hold"));
                    obj.remove("outgoingInterpolation");
                    key
                }
                _ => return None,
            }
        };
        boundary.as_object_mut()?.insert("time".into(), Value::from(local_split));
        let mut left_keys: Vec<Value> = sorted.iter()
            .filter(|k| k["time"].as_f64().unwrap() < local_split).cloned().collect();
        if exact.is_none() {
            let id = split_boundary_id(&boundary, local_split, "left")?;
            boundary.as_object_mut()?.insert("id".into(), Value::from(id));
        }
        left_keys.push(boundary.clone());
        let mut right_boundary = boundary;
        let right_id = split_boundary_id(&right_boundary, local_split, "right")?;
        let right_obj = right_boundary.as_object_mut()?;
        right_obj.insert("id".into(), Value::from(right_id));
        right_obj.insert("time".into(), Value::from(0));
        let mut right_keys = vec![right_boundary];
        for mut key in sorted.into_iter().filter(|k| k["time"].as_f64().unwrap() > local_split) {
            let time = key["time"].as_f64()? - local_split;
            key.as_object_mut()?.insert("time".into(), Value::from(time));
            right_keys.push(key);
        }
        // The source-time evaluator treats a one-key speed track as static.
        // Keep two keys on each piece, including constant portions of a ramp.
        if property == "timeRemap" {
            if left_keys.first()?.get("time")?.as_f64()? > 0.0 {
                let mut key = left_keys[0].clone();
                let id = split_boundary_id(&key, 0.0, "start")?;
                let obj = key.as_object_mut()?;
                obj.insert("id".into(), Value::from(id));
                obj.insert("time".into(), Value::from(0));
                obj.insert("interpolation".into(), Value::from("hold"));
                obj.remove("outgoingInterpolation");
                left_keys.insert(0, key);
            }
            if right_keys.len() == 1 {
                let mut key = right_keys[0].clone();
                let id = split_boundary_id(&key, duration - local_split, "end")?;
                let obj = key.as_object_mut()?;
                obj.insert("id".into(), Value::from(id));
                obj.insert("time".into(), Value::from(duration - local_split));
                obj.insert("interpolation".into(), Value::from("hold"));
                obj.remove("outgoingInterpolation");
                right_keys.push(key);
            }
        }
        let mut l = object.clone();
        let mut r = object.clone();
        l.insert("keyframes".into(), Value::Array(left_keys));
        r.insert("keyframes".into(), Value::Array(right_keys));
        left.insert(property.clone(), Value::Object(l));
        right.insert(property.clone(), Value::Object(r));
    }
    Some((Value::Object(left), Value::Object(right)))
}

pub(crate) fn split_bag_key_ids(bag: &Value) -> Vec<String> {
    bag.as_object().into_iter().flat_map(|tracks| tracks.values())
        .filter_map(|track| track.get("keyframes").and_then(Value::as_array))
        .flatten()
        .filter_map(|key| key.get("id").and_then(Value::as_str).map(str::to_string))
        .collect()
}

/// Integrate only speed curves that can be subdivided without changing their
/// source clock. Reject overshooting controls that could produce negative speed.
pub(crate) fn split_speed_source_delta(source: &Value, target: f64) -> Option<f64> {
    let keys = source.get("keyframes")?.as_array()?;
    if keys.len() < 2 || !target.is_finite() || target < 0.0 { return None; }
    let mut keys = keys.clone();
    if keys.iter().any(|k| {
        !k.get("time").and_then(Value::as_f64).is_some_and(|v| v.is_finite() && v >= 0.0)
            || !k.get("value").and_then(Value::as_f64).is_some_and(|v| v.is_finite() && v >= 0.0)
    }) { return None; }
    keys.sort_by(|a, b| a["time"].as_f64().unwrap().total_cmp(&b["time"].as_f64().unwrap()));
    for pair in keys.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if a["time"].as_f64()? >= b["time"].as_f64()? { return None; }
        let mode = a.get("outgoingInterpolation").and_then(Value::as_str)
            .or_else(|| a.get("interpolation").and_then(Value::as_str)).unwrap_or("linear");
        if !matches!(mode, "linear" | "hold" | "step") {
            let (out, input) = cubic_controls(a, b, mode)?;
            if !(0.0..=1.0).contains(&out[1]) || !(0.0..=1.0).contains(&input[1]) { return None; }
        }
    }
    let track = crate::keyframes::KeyframeTrack::from_json("timeRemap", source)?;
    let delta = crate::keyframes::source_time_at_frame(&track, target, 16);
    delta.is_finite().then_some(delta)
}

pub(crate) fn clone_keyframe_value(source: &Value) -> Option<Value> {
    let obj = source.as_object()?;
    let mut copied = Map::new();
    for (prop, track) in obj {
        let Some(track_obj) = track.as_object() else {
            continue;
        };
        let Some(keyframes) = track_obj.get("keyframes").and_then(Value::as_array) else {
            continue;
        };
        let mut next_kfs = Vec::with_capacity(keyframes.len());
        for k in keyframes {
            let mut next = k.clone();
            if let Some(o) = next.as_object_mut() {
                o.insert(
                    "id".to_string(),
                    Value::String(uuid::Uuid::new_v4().to_string()),
                );
            }
            next_kfs.push(next);
        }
        let mut next_track = track_obj.clone();
        next_track.insert("keyframes".to_string(), Value::Array(next_kfs));
        copied.insert(prop.clone(), Value::Object(next_track));
    }
    if copied.is_empty() {
        None
    } else {
        Some(Value::Object(copied))
    }
}

pub(crate) fn clone_keyframes_for_clip(project: &mut Project, source_id: &str, clone_id: &str) {
    let Some(source) = project.keyframes_by_clip.get(source_id).cloned() else {
        return;
    };
    if let Some(copied) = clone_keyframe_value(&source) {
        project
            .keyframes_by_clip
            .insert(clone_id.to_string(), copied);
    }
}

/// Merge `property -> track` into the clip's keyframe bag in one step. Returns
/// false only when the payload carries nothing to write, so the caller can
/// report "not applied" without touching history.
pub(crate) fn valid_authored_track(project: &Project, clip_id: &str, property: &str, track: &Value) -> bool {
    let Some(clip) = project.clips.get(clip_id) else { return false; };
    let Some(obj) = track.as_object() else { return false; };
    if property.is_empty() || obj.get("property").and_then(Value::as_str).is_some_and(|p| p != property) {
        return false;
    }
    let effect = if let Some(rest) = property.strip_prefix("effect.") {
        let Some((id, param)) = rest.split_once('.') else { return false; };
        let effect = clip.applied_effects.iter().find(|e| e.id == id).or_else(|| {
            let src = clip.details.get("src").and_then(Value::as_str)?;
            project.clips.values().filter(|other|
                other.details.get("src").and_then(Value::as_str) == Some(src)
            ).flat_map(|other| other.applied_effects.iter()).find(|e| e.id == id)
        });
        let Some(effect) = effect else { return false; };
        Some((effect, param))
    } else { None };
    let Some(keys) = obj.get("keyframes").and_then(Value::as_array) else { return false; };
    let value_type = obj.get("valueTypeName").and_then(Value::as_str);
    keys.iter().all(|key| {
        let Some(time) = key.get("time").and_then(Value::as_f64) else { return false; };
        let Some(value) = key.get("value") else { return false; };
        if !time.is_finite() || time < 0.0 || value.is_null() { return false; }
        let typed = match value_type {
            Some("number") => value.as_f64().is_some_and(f64::is_finite),
            Some("boolean") => value.is_boolean(),
            Some("color" | "enum") => value.is_string(),
            Some(_) => false,
            None => true,
        };
        let numeric_property = crate::keyframes::BUILTIN_PROPERTIES.iter().any(|p| p.id == property)
            || matches!(property, "transform.x" | "transform.y" | "transform.scaleX" | "transform.scaleY"
                | "transform.rotate" | "transform.opacity" | "transform.anchorX" | "transform.anchorY");
        let boolean_property = matches!(property, "transform.flipX" | "transform.flipY");
        typed && (!numeric_property || value.as_f64().is_some_and(f64::is_finite))
            && (!boolean_property || value.is_boolean()) && effect.is_none_or(|(e, param)| {
            crate::effects::validate_param_patch(&e.kind, &serde_json::json!({(param): value})).is_ok()
        })
    })
}

pub(crate) fn apply_keyframe_track_batch(
    project: &mut Project,
    clip_id: &str,
    tracks: &Value,
) -> bool {
    let Some(next) = tracks.as_object() else {
        return false;
    };
    if next.is_empty() || next.iter().any(|(property, track)| !valid_authored_track(project, clip_id, property, track)) {
        return false;
    }
    let entry = project
        .keyframes_by_clip
        .entry(clip_id.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }
    let Some(obj) = entry.as_object_mut() else {
        return false;
    };
    for (property, track) in next {
        obj.insert(property.clone(), track.clone());
    }
    true
}

/// Drop several channels of one clip at once (a deleted mask must lose all six
/// affine tracks, not five of six). Returns false when nothing was removed.
pub(crate) fn remove_keyframe_track_batch(
    project: &mut Project,
    clip_id: &str,
    properties: &[String],
) -> bool {
    let Some(entry) = project.keyframes_by_clip.get_mut(clip_id) else {
        return false;
    };
    let Some(obj) = entry.as_object_mut() else {
        return false;
    };
    let before = obj.len();
    for property in properties {
        obj.remove(property);
    }
    obj.len() != before
}
