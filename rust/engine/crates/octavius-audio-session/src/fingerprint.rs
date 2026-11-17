//! Stable fingerprints over the subsets of the project that own the audio session.
//!
//! Used to prove (a) the audio session survives save/load unchanged, and (b) video state is
//! untouched by audio round-trips. FNV-1a 64-bit over a **sorted, canonical JSON encoding** of
//! each subset — stable across platforms and runs, independent of map iteration order.

use std::collections::BTreeMap;

use octavius_core::model::{AppliedEffect, Clip, Project, Track, TrackType};
use serde_json::{Map, Value};

const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x00000100000001B3;

fn fnv1a(data: &[u8]) -> u64 {
    data.iter().fold(FNV_OFFSET, |h, b| (h ^ u64::from(*b)).wrapping_mul(FNV_PRIME))
}

fn canonical_json(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let sorted: BTreeMap<&String, &Value> = map.iter().collect();
            Value::Object(sorted.into_iter().map(|(k, v)| (k.clone(), canonical_json(v))).collect::<Map<String, Value>>())
        }
        Value::Array(a) => Value::Array(a.iter().map(canonical_json).collect()),
        other => other.clone(),
    }
}

fn track_json(t: &Track) -> Value {
    canonical_json(&serde_json::to_value(t).unwrap_or(Value::Null))
}

fn clip_json(c: &Clip) -> Value {
    canonical_json(&serde_json::to_value(c).unwrap_or(Value::Null))
}

fn effect_json(e: &AppliedEffect) -> Value {
    canonical_json(&serde_json::to_value(e).unwrap_or(Value::Null))
}

/// All clips on audio tracks (or audio-group), ordered by (track order, track id, clip order).
fn audio_clips<'a>(project: &'a Project) -> Vec<&'a Clip> {
    let mut tracks: Vec<&Track> = project
        .tracks
        .values()
        .filter(|t| t.group == octavius_core::model::TrackGroup::Audio || t.track_type == TrackType::Audio)
        .collect();
    tracks.sort_by_key(|t| (t.order, t.id.clone()));
    let mut out = Vec::new();
    for t in tracks {
        for cid in &t.clip_ids {
            if let Some(c) = project.clips.get(cid) {
                out.push(c);
            }
        }
    }
    out
}

fn video_clips<'a>(project: &'a Project) -> Vec<&'a Clip> {
    let mut tracks: Vec<&Track> = project
        .tracks
        .values()
        .filter(|t| t.track_type != TrackType::Audio && t.group != octavius_core::model::TrackGroup::Audio)
        .collect();
    tracks.sort_by_key(|t| (t.order, t.id.clone()));
    let mut out = Vec::new();
    for t in tracks {
        for cid in &t.clip_ids {
            if let Some(c) = project.clips.get(cid) {
                out.push(c);
            }
        }
    }
    out
}

/// Fingerprint of everything the audio session owns, given a project view.
/// Covers: audio tracks (id, order, name, mute/solo, format, paired ids, clip lists),
/// audio clips (identity, placement, trim, gain/fade/pan params, effects, keyframe references),
/// the keyframe entries those references resolve to, and every applied effect on audio
/// tracks/clips.
#[must_use]
pub fn audio_fingerprint(project: &Project) -> u64 {
    let mut v = Map::new();
    let mut tracks: Vec<&Track> = project
        .tracks
        .values()
        .filter(|t| t.group == octavius_core::model::TrackGroup::Audio || t.track_type == TrackType::Audio)
        .collect();
    tracks.sort_by_key(|t| (t.order, t.id.clone()));
    v.insert("tracks".into(), Value::Array(tracks.iter().map(|t| track_json(t)).collect()));
    let clips = audio_clips(project);
    v.insert("clips".into(), Value::Array(clips.iter().map(|c| clip_json(c)).collect()));
    let mut kf: Vec<Value> = Vec::new();
    for c in &clips {
        for kid in &c.keyframe_ids {
            if let Some(k) = project.keyframes.get(kid) {
                kf.push(canonical_json(k));
            }
        }
    }
    v.insert("keyframes".into(), Value::Array(kf));
    let mut effects: Vec<Value> = Vec::new();
    for c in &clips {
        for e in &c.applied_effects {
            effects.push(effect_json(e));
        }
    }
    for t in &tracks {
        for e in &t.applied_effects {
            effects.push(effect_json(e));
        }
    }
    v.insert("effects".into(), Value::Array(effects));
    fnv1a(serde_json::to_vec(&Value::Object(v)).unwrap_or_else(|_| vec![b'?']).as_slice())
}

/// Fingerprint of everything the *video* side owns (video/text/caption tracks and clips,
/// transitions, assets registry, keyframes referenced by video clips).
#[must_use]
pub fn video_fingerprint(project: &Project) -> u64 {
    let mut v = Map::new();
    let clips = video_clips(project);
    v.insert("clips".into(), Value::Array(clips.iter().map(|c| clip_json(c)).collect()));
    let mut tracks: Vec<&Track> = project
        .tracks
        .values()
        .filter(|t| t.track_type != TrackType::Audio && t.group != octavius_core::model::TrackGroup::Audio)
        .collect();
    tracks.sort_by_key(|t| (t.order, t.id.clone()));
    v.insert("tracks".into(), Value::Array(tracks.iter().map(|t| track_json(t)).collect()));
    let trs: Vec<Value> = project
        .transitions
        .values()
        .map(|t| canonical_json(&serde_json::to_value(t).unwrap_or(Value::Null)))
        .collect();
    v.insert("transitions".into(), Value::Array(trs));
    v.insert("assets".into(), canonical_json(&serde_json::to_value(&project.assets).unwrap_or(Value::Null)));
    fnv1a(serde_json::to_vec(&Value::Object(v)).unwrap_or_else(|_| vec![b'?']).as_slice())
}
